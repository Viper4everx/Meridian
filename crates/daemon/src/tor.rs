//! Chatting with people anywhere over Tor (D75, your answers): the
//! computer's side.
//!
//! - Tor is built in (Arti, written in Rust): nothing to install or set up,
//!   no account, no server of ours. It keeps what it needs in
//!   `/var/lib/meridian/homenet/tor/`, readable only by this service.
//! - Each person who uses Messages gets their own Tor address (an "onion
//!   service"); their friend code holds it. Other people's computers reach
//!   it through Tor, which hides where both computers are.
//! - Runs while the computer is on, so messages can arrive (your answer);
//!   what waits is tried again every 30 seconds, and right after something
//!   is sent.
//! - Home computers only (your answer): organization computers never start
//!   it (see `homenet::start`).

use std::collections::{BTreeMap, BTreeSet};
use std::sync::{Arc, Mutex};
use std::time::Duration;

use arti_client::config::TorClientConfigBuilder;
use arti_client::TorClient;
use futures_util::StreamExt;
use meridian_homenet::friend::{self, FriendCode, FRIEND_PORT};
use safelog::DisplayRedacted;
use tor_hsservice::config::OnionServiceConfigBuilder;
use tor_hsservice::{HsNickname, RunningOnionService};
use tor_rtcompat::PreferredRuntime;
use tracing::{info, warn};

use crate::homenet::Shared;

/// How often waiting messages are tried again over Tor.
const EVERY: Duration = Duration::from_secs(30);
/// How long one call may take (Tor can be slow to find an address).
const CALL_LIMIT: Duration = Duration::from_secs(150);

/// Where Tor stands, for Messages and Contacts.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum State {
    /// Not running (organization computers).
    Off,
    Starting,
    Ready,
    /// Couldn't connect; trying again.
    Offline,
}

impl State {
    pub fn word(self) -> &'static str {
        match self {
            Self::Off => "off",
            Self::Starting => "starting",
            Self::Ready => "ready",
            Self::Offline => "offline",
        }
    }
}

/// The name Tor keeps a person's address under.
fn nickname(uid: u32) -> String {
    format!("amana-person-{uid}")
}

/// A Tor address without ".onion".
fn bare(address: &str) -> &str {
    address.strip_suffix(".onion").unwrap_or(address)
}

/// Starts Tor and keeps it working: runs until the service stops.
pub async fn run(shared: Arc<Shared>, dir: std::path::PathBuf) {
    shared.set_tor(State::Starting);
    // Tor's connections use rustls; say which encryption library it uses
    // (the same one as the log forwarding, D72). Found in testing: without
    // this, Tor stopped right away.
    let _ = rustls::crypto::ring::default_provider().install_default();
    let config = match TorClientConfigBuilder::from_directories(
        dir.join("state"),
        dir.join("cache"),
    )
    .build()
    {
        Ok(c) => c,
        Err(e) => {
            warn!(%e, "Tor: settings");
            shared.set_tor(State::Offline);
            return;
        }
    };
    // The client is made without waiting for the internet: each person's
    // address (and so their friend code) is made on this computer, and
    // shows even before Tor is connected.
    let client = match TorClient::builder().config(config).create_unbootstrapped() {
        Ok(c) => c,
        Err(e) => {
            warn!(%e, "Tor: starting");
            shared.set_tor(State::Offline);
            return;
        }
    };
    tokio::spawn({
        let (shared, client) = (shared.clone(), client.clone());
        async move {
            loop {
                match client.bootstrap().await {
                    Ok(()) => {
                        shared.set_tor(State::Ready);
                        shared.tor_wake.notify_one();
                        info!("Tor: connected");
                        return;
                    }
                    Err(e) => {
                        info!(%e, "Tor: can't connect yet; trying again in a minute");
                        shared.set_tor(State::Offline);
                        tokio::time::sleep(Duration::from_secs(60)).await;
                    }
                }
            }
        }
    });
    let services: Mutex<BTreeMap<u32, Arc<RunningOnionService>>> = Mutex::new(BTreeMap::new());
    let calling: Arc<Mutex<BTreeSet<(u32, String)>>> = Arc::new(Mutex::new(BTreeSet::new()));
    loop {
        // Everyone who uses Messages gets their address.
        let people: Vec<u32> = shared
            .node
            .lock()
            .map(|n| n.books.keys().copied().collect())
            .unwrap_or_default();
        for uid in people {
            let missing = services.lock().is_ok_and(|s| !s.contains_key(&uid));
            if missing {
                if let Some(running) = launch(&shared, &client, uid) {
                    if let Ok(mut s) = services.lock() {
                        s.insert(uid, running);
                    }
                }
            }
        }
        // Calls for what waits (one at a time per person and friend),
        // once Tor is connected.
        let calls = if shared.tor_state() != State::Ready {
            Vec::new()
        } else {
            shared
                .node
                .lock()
                .map(|n| n.friends_to_call())
                .unwrap_or_default()
        };
        for (uid, code) in calls {
            let key = (uid, code.id.clone());
            let fresh = calling.lock().is_ok_and(|mut c| c.insert(key.clone()));
            if !fresh {
                continue;
            }
            let (shared, client, calling) = (shared.clone(), client.clone(), calling.clone());
            tokio::spawn(async move {
                match tokio::time::timeout(CALL_LIMIT, call(&shared, &client, uid, &code)).await {
                    Ok(Ok(true)) => shared.notify(),
                    Ok(Ok(false)) => {}
                    Ok(Err(e)) => info!(%e, "Tor: a friend's computer isn't reachable now"),
                    Err(_) => info!("Tor: a call took too long"),
                }
                if let Ok(mut c) = calling.lock() {
                    c.remove(&key);
                }
            });
        }
        let _ = tokio::time::timeout(EVERY, shared.tor_wake.notified()).await;
    }
}

async fn call(
    shared: &Arc<Shared>,
    client: &TorClient<PreferredRuntime>,
    uid: u32,
    code: &FriendCode,
) -> anyhow::Result<bool> {
    let stream = client
        .connect((format!("{}.onion", code.onion), FRIEND_PORT))
        .await?;
    Ok(friend::call(&shared.node, uid, code, stream).await?)
}

/// Starts person `uid`'s Tor address and answers calls to it.
fn launch(
    shared: &Arc<Shared>,
    client: &Arc<TorClient<PreferredRuntime>>,
    uid: u32,
) -> Option<Arc<RunningOnionService>> {
    let name = HsNickname::new(nickname(uid)).ok()?;
    let config = OnionServiceConfigBuilder::default()
        .nickname(name)
        .build()
        .map_err(|e| warn!(%e, "Tor: address settings"))
        .ok()?;
    let (running, requests) = match client.launch_onion_service(config) {
        Ok(Some(x)) => x,
        Ok(None) => return None,
        Err(e) => {
            warn!(%e, "Tor: starting a person's address");
            return None;
        }
    };
    let address = running.onion_address()?.display_unredacted().to_string();
    if let Ok(mut n) = shared.node.lock() {
        n.set_onion(uid, bare(&address));
    }
    shared.notify();
    let shared = shared.clone();
    tokio::spawn(async move {
        let mut streams = Box::pin(tor_hsservice::handle_rend_requests(requests));
        while let Some(request) = streams.next().await {
            let wanted = matches!(
                request.request(),
                tor_proto::stream::IncomingStreamRequest::Begin(b) if b.port().get() == FRIEND_PORT
            );
            if !wanted {
                let _ = request
                    .reject(tor_cell::relaycell::msg::End::new_with_reason(
                        tor_cell::relaycell::msg::EndReason::DONE,
                    ))
                    .await;
                continue;
            }
            let shared = shared.clone();
            tokio::spawn(async move {
                let stream = match request
                    .accept(tor_cell::relaycell::msg::Connected::new_empty())
                    .await
                {
                    Ok(s) => s,
                    Err(e) => {
                        info!(%e, "Tor: a call didn't connect");
                        return;
                    }
                };
                match tokio::time::timeout(CALL_LIMIT, friend::answer(&shared.node, uid, stream))
                    .await
                {
                    Ok(Ok(_)) => shared.notify(),
                    Ok(Err(e)) => info!(%e, "Tor: a call ended"),
                    Err(_) => info!("Tor: a call took too long"),
                }
            });
        }
    });
    Some(running)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn names_and_addresses() {
        assert_eq!(nickname(1000), "amana-person-1000");
        assert!(HsNickname::new(nickname(1000)).is_ok());
        assert_eq!(bare("abc.onion"), "abc");
        assert_eq!(bare("abc"), "abc");
        assert_eq!(State::Ready.word(), "ready");
    }
}
