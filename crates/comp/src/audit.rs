//! Sending events to the audit log without ever making the screen wait.
//!
//! Events go into a mailbox (a channel); a background thread posts them to
//! `meridian-daemon` over D-Bus. Whether anything is stored is decided
//! there: on personal computers nothing is (decision D15). If the daemon is
//! not running, events are dropped with a warning in the system journal.

use std::sync::mpsc;

use meridian_audit::{AuditClient, Event};
use tracing::warn;

/// The compositor's side of the mailbox.
#[derive(Debug, Default)]
pub struct AuditSender {
    mailbox: Option<mpsc::Sender<Event>>,
}

impl AuditSender {
    /// Starts the background thread. The sign-in screen records nothing
    /// itself (the session starter records sign-ins), so it passes `false`.
    pub fn start(enabled: bool) -> Self {
        if !enabled {
            return Self::default();
        }
        let (sender, receiver) = mpsc::channel::<Event>();
        let started = std::thread::Builder::new()
            .name("audit".into())
            .spawn(move || post_forever(&receiver));
        match started {
            Ok(_) => Self {
                mailbox: Some(sender),
            },
            Err(err) => {
                warn!("audit events disabled: {err}");
                Self::default()
            }
        }
    }

    pub fn send(&self, event: Event) {
        if let Some(mailbox) = &self.mailbox {
            let _ = mailbox.send(event);
        }
    }
}

fn post_forever(receiver: &mpsc::Receiver<Event>) {
    let Ok(runtime) = tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .build()
    else {
        warn!("audit events disabled: no runtime");
        return;
    };
    let mut client: Option<AuditClient> = None;
    let mut warned = false;
    // Ends when the compositor closes the mailbox (at exit).
    while let Ok(event) = receiver.recv() {
        let result = runtime.block_on(async {
            if client.is_none() {
                client = Some(AuditClient::connect().await?);
            }
            match &client {
                Some(c) => c.record(&event).await,
                None => Ok(()),
            }
        });
        match result {
            Ok(()) => warned = false,
            Err(err) => {
                // Reconnect next time; warn once per outage, not per event.
                client = None;
                if !warned {
                    warn!("audit service unreachable: {err}");
                    warned = true;
                }
            }
        }
    }
}
