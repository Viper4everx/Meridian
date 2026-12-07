//! Home-network chat, the computer's side (Milestone 17, D57/D58): on the
//! system bus as `org.meridian.HomeNet1` at `/org/meridian/HomeNet`.
//!
//! - Keeps each person's book (contacts, rooms, messages) in
//!   `/var/lib/meridian/homenet/`, readable only by this service. People
//!   only ever see their own book: the service checks who is asking.
//! - Announces this computer on the home network, finds the others, accepts
//!   their encrypted connections and delivers what waits for them (every
//!   15 seconds, and right after something is sent).
//! - Opens the firewall (D50) only for the local network, only for chat, and
//!   only while the computer is in a home network (or joining one).
//! - Home computers only: on organization computers it does nothing (work
//!   chat goes through the organization's server, D58).
//! - People anywhere (D75): the same books also travel over Tor, with
//!   friend codes (see `tor.rs`).

use std::net::{SocketAddr, TcpListener};
use std::path::PathBuf;
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use meridian_homenet::book::{Answer, Conversation};
use meridian_homenet::discovery;
use meridian_homenet::network::{self, NetworkInfo, CHAT_PORT, CODE_SECONDS, PAIRING_PORT};
use meridian_homenet::node::{self, Node};
use tracing::{info, warn};
use zbus::message::Header;
use zbus::object_server::SignalEmitter;

use crate::caller::identify;
use crate::system::Audit;

pub const PATH: &str = "/org/meridian/HomeNet";
const DIR: &str = "/var/lib/meridian/homenet";
/// How often waiting messages are tried again.
const EVERY: Duration = Duration::from_secs(15);

/// A person's full name from /etc/passwd (or their account name).
fn real_name(uid: u32) -> String {
    std::fs::read_to_string("/etc/passwd")
        .ok()
        .and_then(|text| {
            text.lines().find_map(|line| {
                let f: Vec<&str> = line.split(':').collect();
                let id = f.get(2)?.parse::<u32>().ok()?;
                (id == uid).then(|| {
                    let gecos = f.get(4).and_then(|g| g.split(',').next()).unwrap_or("");
                    if gecos.trim().is_empty() {
                        f[0].to_string()
                    } else {
                        gecos.trim().to_string()
                    }
                })
            })
        })
        .unwrap_or_else(|| format!("Person {uid}"))
}

fn computer_name() -> String {
    std::fs::read_to_string("/etc/hostname")
        .map(|h| h.trim().to_string())
        .unwrap_or_else(|_| "computer".into())
}

/// The firewall openings for chat (D50): which ports, from the local
/// network only. `None` closes them.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Opening {
    Closed,
    /// Joining: hearing other computers' announcements.
    Announcements,
    /// In a network: announcements and chat.
    Chat,
    /// Showing a code: also the pairing port.
    ChatAndPairing,
}

/// The firewall rules (nft commands) for an opening.
pub fn rules(opening: Opening) -> Vec<String> {
    const LOCAL4: &str = "{ 10.0.0.0/8, 172.16.0.0/12, 192.168.0.0/16, 169.254.0.0/16 }";
    const LOCAL6: &str = "{ fe80::/10, fc00::/7 }";
    let mut out = vec!["flush chain inet meridian homenet".to_string()];
    let mut add = |what: &str| {
        out.push(format!(
            "add rule inet meridian homenet ip saddr {LOCAL4} {what} accept"
        ));
        out.push(format!(
            "add rule inet meridian homenet ip6 saddr {LOCAL6} {what} accept"
        ));
    };
    match opening {
        Opening::Closed => {}
        Opening::Announcements => add("udp dport 5353"),
        Opening::Chat => {
            add("udp dport 5353");
            add(&format!("tcp dport {CHAT_PORT}"));
        }
        Opening::ChatAndPairing => {
            add("udp dport 5353");
            add(&format!("tcp dport {{ {CHAT_PORT}, {PAIRING_PORT} }}"));
        }
    }
    out
}

fn open(opening: Opening) {
    let script = rules(opening).join("\n") + "\n";
    let result = std::process::Command::new("nft")
        .arg("-f")
        .arg("-")
        .stdin(std::process::Stdio::piped())
        .spawn()
        .and_then(|mut child| {
            use std::io::Write;
            if let Some(mut stdin) = child.stdin.take() {
                stdin.write_all(script.as_bytes())?;
            }
            child.wait()
        });
    if let Err(e) = result {
        warn!(%e, "home network: firewall");
    }
}

/// What the service keeps besides the node.
pub(crate) struct Shared {
    pub(crate) node: Mutex<Node>,
    mdns: Option<mdns_sd::ServiceDaemon>,
    announced: Mutex<Option<String>>,
    /// The code shown now, and until when.
    code: Mutex<Option<(String, Instant)>>,
    /// Tells the D-Bus side that something changed.
    changed: tokio::sync::mpsc::UnboundedSender<()>,
    /// Wakes the delivery loop.
    wake: std::sync::mpsc::Sender<()>,
    /// Wakes the Tor delivery loop (D75).
    pub(crate) tor_wake: tokio::sync::Notify,
    /// Where Tor stands.
    tor: Mutex<crate::tor::State>,
}

impl Shared {
    fn in_network(&self) -> bool {
        self.node.lock().is_ok_and(|n| n.network.is_some())
    }

    fn announce(&self) {
        let (computer, net) = match self.node.lock() {
            Ok(n) => match &n.network {
                Some(net) => (net.computer.clone(), net.short_id()),
                None => return,
            },
            Err(_) => return,
        };
        if let Some(mdns) = &self.mdns {
            match discovery::announce(mdns, &computer, &net, false) {
                Ok(name) => {
                    if let Ok(mut a) = self.announced.lock() {
                        *a = Some(name);
                    }
                }
                Err(e) => warn!(%e, "home network: announcing"),
            }
        }
        open(Opening::Chat);
    }

    pub(crate) fn notify(&self) {
        let _ = self.changed.send(());
        let _ = self.wake.send(());
        self.tor_wake.notify_one();
    }

    pub(crate) fn set_tor(&self, state: crate::tor::State) {
        if let Ok(mut s) = self.tor.lock() {
            *s = state;
        }
        let _ = self.changed.send(());
    }

    pub(crate) fn tor_state(&self) -> crate::tor::State {
        self.tor.lock().map_or(crate::tor::State::Off, |s| *s)
    }
}

pub struct HomeNetService {
    shared: Arc<Shared>,
    audit: Audit,
}

fn failed(e: impl std::fmt::Display) -> zbus::fdo::Error {
    zbus::fdo::Error::Failed(e.to_string())
}

/// Starts the service's background work. Returns the D-Bus side and the
/// receiver for "changed" notices.
pub fn start(audit: Audit) -> (HomeNetService, tokio::sync::mpsc::UnboundedReceiver<()>) {
    let (changed, changed_rx) = tokio::sync::mpsc::unbounded_channel();
    let (wake, wake_rx) = std::sync::mpsc::channel();
    let node = Node::load(&PathBuf::from(DIR), &computer_name());
    let mdns = discovery::start()
        .map_err(|e| warn!(%e, "home network: mDNS"))
        .ok();
    let shared = Arc::new(Shared {
        node: Mutex::new(node),
        mdns,
        announced: Mutex::new(None),
        code: Mutex::new(None),
        changed,
        wake,
        tor_wake: tokio::sync::Notify::new(),
        tor: Mutex::new(crate::tor::State::Off),
    });
    // Tor runs on the service's async side (D75).
    let handle = tokio::runtime::Handle::try_current().ok();
    let service = HomeNetService {
        shared: shared.clone(),
        audit: audit.clone(),
    };
    std::thread::spawn({
        let shared = shared.clone();
        let audit = audit.clone();
        move || {
            // Organization computers: nothing (D58).
            let organization = tokio::runtime::Builder::new_current_thread()
                .build()
                .map(|rt| rt.block_on(audit.is_organization()))
                .unwrap_or(false);
            if organization {
                open(Opening::Closed);
                return;
            }
            if let Some(h) = &handle {
                let dir = PathBuf::from(DIR).join("tor");
                if private_dir(&dir).is_ok() {
                    h.spawn(crate::tor::run(shared.clone(), dir));
                } else {
                    warn!("Tor: can't make its folder");
                }
            }
            if shared.in_network() {
                shared.announce();
            } else {
                open(Opening::Closed);
            }
            std::thread::spawn({
                let shared = shared.clone();
                move || listen(&shared)
            });
            std::thread::spawn({
                let shared = shared.clone();
                move || watch(&shared)
            });
            deliver_forever(&shared, &wake_rx);
        }
    });
    (service, changed_rx)
}

/// A folder only this service can open (Tor checks this).
fn private_dir(dir: &std::path::Path) -> std::io::Result<()> {
    use std::os::unix::fs::PermissionsExt;
    std::fs::create_dir_all(dir)?;
    std::fs::set_permissions(dir, std::fs::Permissions::from_mode(0o700))
}

/// Accepts other computers' connections.
fn listen(shared: &Arc<Shared>) {
    let listener = match TcpListener::bind(("0.0.0.0", CHAT_PORT)) {
        Ok(l) => l,
        Err(e) => {
            warn!(%e, "home network: chat port");
            return;
        }
    };
    for stream in listener.incoming().flatten() {
        let shared = shared.clone();
        std::thread::spawn(move || match node::serve(&shared.node, stream) {
            Ok(_) => shared.notify(),
            Err(e) => info!(%e, "home network: a connection ended"),
        });
    }
}

/// Learns where the other computers of this network are.
fn watch(shared: &Arc<Shared>) {
    let Some(mdns) = &shared.mdns else { return };
    let Ok(events) = discovery::watch(mdns) else {
        return;
    };
    loop {
        let Some(found) = discovery::next(&events, Duration::from_secs(3600)) else {
            continue;
        };
        if found.pairing {
            continue;
        }
        let ours = shared.node.lock().is_ok_and(|n| {
            n.network
                .as_ref()
                .is_some_and(|net| net.short_id() == found.net && net.computer != found.computer)
        });
        if !ours {
            continue;
        }
        let Some(addr) = found
            .addrs
            .iter()
            .find(|a| a.is_ipv4())
            .or(found.addrs.first())
        else {
            continue;
        };
        if let Ok(mut n) = shared.node.lock() {
            n.seen(&found.computer, SocketAddr::new(addr.ip(), CHAT_PORT));
        }
        let _ = shared.wake.send(());
    }
}

/// Calls the other computers: every 15 seconds, and when woken.
fn deliver_forever(shared: &Arc<Shared>, wake: &std::sync::mpsc::Receiver<()>) {
    loop {
        let _ = wake.recv_timeout(EVERY);
        while wake.try_recv().is_ok() {}
        let computers = match shared.node.lock() {
            Ok(n) if n.network.is_some() => n.computers_to_call(),
            _ => continue,
        };
        let mut any = false;
        for (_, addr) in computers {
            match node::exchange(&shared.node, addr) {
                Ok(true) => any = true,
                Ok(false) => {}
                Err(e) => info!(%e, %addr, "home network: computer not reachable now"),
            }
        }
        if any {
            let _ = shared.changed.send(());
        }
    }
}

impl HomeNetService {
    async fn caller(&self, conn: &zbus::Connection, header: &Header<'_>) -> zbus::fdo::Result<u32> {
        if self.audit.is_organization().await {
            return Err(zbus::fdo::Error::NotSupported(
                "Home-network chat is for home computers.".into(),
            ));
        }
        let caller = identify(conn, header).await?;
        if caller.uid < 1000 {
            return Err(zbus::fdo::Error::AccessDenied("people only".into()));
        }
        Ok(caller.uid)
    }

    /// Runs `f` on the caller's book and saves.
    fn with_book<T>(
        &self,
        uid: u32,
        f: impl FnOnce(&mut meridian_homenet::Book) -> Result<T, meridian_homenet::Problem>,
    ) -> zbus::fdo::Result<T> {
        let result = {
            let mut n = self.shared.node.lock().map_err(failed)?;
            let book = n.person(uid, &real_name(uid)).map_err(failed)?;
            let r = f(book).map_err(|p| zbus::fdo::Error::Failed(p.to_string()))?;
            n.save().map_err(failed)?;
            r
        };
        self.shared.notify();
        Ok(result)
    }
}

#[zbus::interface(name = "org.meridian.HomeNet1")]
impl HomeNetService {
    /// The network as JSON: {"network": name or null, "computer": this
    /// computer's name, "computers": how many others, "code": shown code}.
    async fn status(
        &self,
        #[zbus(connection)] conn: &zbus::Connection,
        #[zbus(header)] header: Header<'_>,
    ) -> zbus::fdo::Result<String> {
        self.caller(conn, &header).await?;
        let n = self.shared.node.lock().map_err(failed)?;
        let code = self
            .shared
            .code
            .lock()
            .ok()
            .and_then(|c| c.clone())
            .filter(|(_, until)| Instant::now() < *until)
            .map(|(c, _)| format!("{} {}", &c[..3], &c[3..]));
        Ok(serde_json::json!({
            "network": n.network.as_ref().map(|x| x.name.clone()),
            "computer": n.computer_name,
            "computers": n.peers.len(),
            "code": code,
            "tor": self.shared.tor_state().word(),
        })
        .to_string())
    }

    /// The caller's own book, as JSON.
    async fn book(
        &self,
        #[zbus(connection)] conn: &zbus::Connection,
        #[zbus(header)] header: Header<'_>,
    ) -> zbus::fdo::Result<String> {
        let uid = self.caller(conn, &header).await?;
        let mut n = self.shared.node.lock().map_err(failed)?;
        let book = n.person(uid, &real_name(uid)).map_err(failed)?;
        serde_json::to_string(book).map_err(failed)
    }

    /// The caller's friend code (D75), in groups of four; empty until Tor
    /// has made their address.
    async fn friend_code(
        &self,
        #[zbus(connection)] conn: &zbus::Connection,
        #[zbus(header)] header: Header<'_>,
    ) -> zbus::fdo::Result<String> {
        let uid = self.caller(conn, &header).await?;
        let code = {
            let mut n = self.shared.node.lock().map_err(failed)?;
            let book = n.person(uid, &real_name(uid)).map_err(failed)?;
            book.my_code()
        };
        // A new person: Tor makes their address now.
        self.shared.tor_wake.notify_one();
        Ok(code
            .map(|c| meridian_homenet::friend::pretty(&c))
            .unwrap_or_default())
    }

    /// Creates a home network with a name, on this computer.
    async fn create(
        &self,
        name: String,
        #[zbus(connection)] conn: &zbus::Connection,
        #[zbus(header)] header: Header<'_>,
    ) -> zbus::fdo::Result<()> {
        self.caller(conn, &header).await?;
        let name = name.trim().to_string();
        if name.is_empty() || name.chars().count() > 40 {
            return Err(zbus::fdo::Error::InvalidArgs(
                "Give the network a name (up to 40 characters).".into(),
            ));
        }
        {
            let mut n = self.shared.node.lock().map_err(failed)?;
            if n.network.is_some() {
                return Err(failed("This computer is already in a home network."));
            }
            n.network = Some(NetworkInfo::create(&name).map_err(failed)?);
            n.save().map_err(failed)?;
        }
        self.shared.announce();
        self.shared.notify();
        info!("home network created");
        Ok(())
    }

    /// Shows a 6-digit code for 5 minutes, so one more computer can join.
    async fn show_code(
        &self,
        #[zbus(connection)] conn: &zbus::Connection,
        #[zbus(header)] header: Header<'_>,
    ) -> zbus::fdo::Result<String> {
        self.caller(conn, &header).await?;
        let net = self
            .shared
            .node
            .lock()
            .map_err(failed)?
            .network
            .clone()
            .ok_or_else(|| failed("This computer is not in a home network."))?;
        let code = network::new_code().map_err(failed)?;
        let until = Instant::now() + Duration::from_secs(CODE_SECONDS);
        *self.shared.code.lock().map_err(failed)? = Some((code.clone(), until));
        open(Opening::ChatAndPairing);
        let listener = TcpListener::bind(("0.0.0.0", PAIRING_PORT)).map_err(failed)?;
        let pairing_name = self
            .shared
            .mdns
            .as_ref()
            .and_then(|m| discovery::announce(m, &net.computer, &net.short_id(), true).ok());
        let shared = self.shared.clone();
        let secret = code.clone();
        std::thread::spawn(move || {
            let _ = listener.set_nonblocking(false);
            // One computer may join per code; a wrong try uses it up too.
            let done = std::thread::spawn(move || network::give(&listener, &secret, &net));
            let deadline = until;
            while Instant::now() < deadline && !done.is_finished() {
                std::thread::sleep(Duration::from_millis(500));
            }
            if let (Some(m), Some(name)) = (&shared.mdns, pairing_name) {
                discovery::withdraw(m, &name);
            }
            if let Ok(mut c) = shared.code.lock() {
                *c = None;
            }
            open(Opening::Chat);
            shared.notify();
        });
        self.shared.notify();
        Ok(format!("{} {}", &code[..3], &code[3..]))
    }

    /// Joins a home network with the code shown on one of its computers.
    async fn join(
        &self,
        code: String,
        #[zbus(connection)] conn: &zbus::Connection,
        #[zbus(header)] header: Header<'_>,
    ) -> zbus::fdo::Result<String> {
        self.caller(conn, &header).await?;
        if self.shared.in_network() {
            return Err(failed("This computer is already in a home network."));
        }
        let code = network::clean_code(&code);
        if code.len() != 6 {
            return Err(zbus::fdo::Error::InvalidArgs(
                "The code has 6 digits.".into(),
            ));
        }
        let shared = self.shared.clone();
        let result = tokio::task::spawn_blocking(move || -> Result<NetworkInfo, String> {
            open(Opening::Announcements);
            let mdns = shared.mdns.as_ref().ok_or("Can't look for computers on this network.")?;
            let events = discovery::watch(mdns).map_err(|e| e.to_string())?;
            let until = Instant::now() + Duration::from_secs(20);
            while Instant::now() < until {
                let Some(found) = discovery::next(&events, Duration::from_secs(2)) else {
                    continue;
                };
                if !found.pairing {
                    continue;
                }
                for addr in found.addrs.iter().filter(|a| a.is_ipv4()) {
                    let Ok(stream) = std::net::TcpStream::connect_timeout(addr, Duration::from_secs(5)) else {
                        continue;
                    };
                    match network::join(stream, &code) {
                        Ok(net) => return Ok(net),
                        Err(network::NetError::WrongCode) => {
                            return Err("That code didn't work. Check it and try again.".into())
                        }
                        Err(_) => continue,
                    }
                }
            }
            Err("No computer showing a code was found. Show a code on a computer that is already in the network, and try again.".into())
        })
        .await
        .map_err(failed)?;
        match result {
            Ok(net) => {
                let name = net.name.clone();
                {
                    let mut n = self.shared.node.lock().map_err(failed)?;
                    n.network = Some(net);
                    n.save().map_err(failed)?;
                }
                self.shared.announce();
                self.shared.notify();
                info!("joined a home network");
                Ok(name)
            }
            Err(why) => {
                open(Opening::Closed);
                Err(failed(why))
            }
        }
    }

    /// Leaves the home network (this computer); everything chat-related
    /// on this computer is kept but no longer connected.
    async fn leave(
        &self,
        #[zbus(connection)] conn: &zbus::Connection,
        #[zbus(header)] header: Header<'_>,
    ) -> zbus::fdo::Result<()> {
        self.caller(conn, &header).await?;
        {
            let mut n = self.shared.node.lock().map_err(failed)?;
            n.network = None;
            n.peers.clear();
            n.refresh_lists();
            n.save().map_err(failed)?;
        }
        if let (Some(m), Ok(mut a)) = (&self.shared.mdns, self.shared.announced.lock()) {
            if let Some(name) = a.take() {
                discovery::withdraw(m, &name);
            }
        }
        open(Opening::Closed);
        self.shared.notify();
        Ok(())
    }

    /// Changes the caller's contacts, rooms and messages. `op` and its
    /// `args`:
    /// - `request` id name, `add-friend` code, `answer` id add|reject|block, `block` id name,
    ///   `unblock` id, `remove` id
    /// - `create-room` name id..., `invite` room id, `accept` room,
    ///   `decline` room, `leave` room
    /// - `send` direct|room target text
    /// - `status` active|away|dnd (D77)
    async fn act(
        &self,
        op: String,
        args: Vec<String>,
        #[zbus(connection)] conn: &zbus::Connection,
        #[zbus(header)] header: Header<'_>,
    ) -> zbus::fdo::Result<()> {
        let uid = self.caller(conn, &header).await?;
        let arg = |i: usize| args.get(i).cloned().unwrap_or_default();
        let bad = || zbus::fdo::Error::InvalidArgs(format!("unknown action {op}"));
        match op.as_str() {
            "request" => self.with_book(uid, |b| b.request_contact(&arg(0), &arg(1))),
            // Contacts → Add with a friend code (D75).
            "add-friend" => self.with_book(uid, |b| b.add_friend(&arg(0)).map(|_| ())),
            "answer" => {
                let answer = match arg(1).as_str() {
                    "add" => Answer::Add,
                    "reject" => Answer::Reject,
                    "block" => Answer::Block,
                    _ => return Err(bad()),
                };
                self.with_book(uid, |b| b.answer(&arg(0), answer))
            }
            "block" => self.with_book(uid, |b| b.block(&arg(0), &arg(1))),
            "unblock" => self.with_book(uid, |b| b.unblock(&arg(0))),
            "remove" => self.with_book(uid, |b| b.remove_contact(&arg(0))),
            "create-room" => {
                let id = network::random_id().map_err(failed)?;
                let invite: Vec<String> = args.iter().skip(1).cloned().collect();
                self.with_book(uid, |b| b.create_room(&id, &arg(0), &invite))
            }
            "invite" => self.with_book(uid, |b| b.invite(&arg(0), &arg(1))),
            "accept" => self.with_book(uid, |b| b.accept_invitation(&arg(0))),
            "decline" => self.with_book(uid, |b| b.decline_invitation(&arg(0))),
            "leave" => self.with_book(uid, |b| b.leave_room(&arg(0))),
            // My status (D77): active, away or dnd.
            "status" => self.with_book(uid, |b| b.set_status(&arg(0))),
            "send" => {
                let to = match arg(0).as_str() {
                    "direct" => Conversation::Direct(arg(1)),
                    "room" => Conversation::Room(arg(1)),
                    _ => return Err(bad()),
                };
                let id = network::random_id().map_err(failed)?;
                let now = std::time::SystemTime::now()
                    .duration_since(std::time::UNIX_EPOCH)
                    .map(|d| u64::try_from(d.as_millis()).unwrap_or(u64::MAX))
                    .unwrap_or(0);
                self.with_book(uid, |b| b.send(&to, &id, now, &arg(2)).map(|_| ()))
            }
            _ => Err(bad()),
        }
    }

    /// Something changed (a message arrived, a request, a room...).
    #[zbus(signal)]
    async fn changed(emitter: &SignalEmitter<'_>) -> zbus::Result<()>;
}

/// Turns "changed" notices into the D-Bus signal.
pub async fn forward_changes(
    conn: zbus::Connection,
    mut rx: tokio::sync::mpsc::UnboundedReceiver<()>,
) {
    while rx.recv().await.is_some() {
        while rx.try_recv().is_ok() {}
        if let Ok(iface) = conn
            .object_server()
            .interface::<_, HomeNetService>(PATH)
            .await
        {
            let _ = HomeNetService::changed(iface.signal_emitter()).await;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn firewall_opens_only_for_the_local_network() {
        assert_eq!(
            rules(Opening::Closed),
            vec!["flush chain inet meridian homenet".to_string()]
        );
        let chat = rules(Opening::Chat).join("\n");
        assert!(chat.contains("192.168.0.0/16"));
        assert!(chat.contains("fe80::/10"));
        assert!(chat.contains("udp dport 5353"));
        assert!(chat.contains("tcp dport 47200"));
        assert!(!chat.contains("47201"));
        assert!(rules(Opening::ChatAndPairing).join("\n").contains("47201"));
        // Every rule is limited to local addresses.
        assert!(rules(Opening::ChatAndPairing)
            .iter()
            .skip(1)
            .all(|r| r.contains("saddr")));
    }
}
