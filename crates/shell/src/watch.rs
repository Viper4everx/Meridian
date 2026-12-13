//! Being told about changes instead of checking on a timer (D100, your
//! plan's "eliminate polling"). Three kinds of news, each a stream that
//! yields `()` when something may have changed:
//!
//! - [`system_bus`]: any signal from a system service (NetworkManager,
//!   UPower...), which announce every change of theirs on D-Bus.
//! - [`files`]: a folder's or file's contents changed (the kernel's
//!   inotify, through the `notify` crate).
//! - [`sound`]: PipeWire, the sound service, changed something (volume,
//!   mute, a device plugged in), from `pw-mon`'s report.
//!
//! Each also yields at its start, and after a slow `fallback` time with no
//! news, as a safety net (a network drive doesn't report changes; a
//! service may restart). Bursts are gathered: many changes within a
//! quarter of a second give one `()`.

use std::path::PathBuf;
use std::time::Duration;

use iced::futures::{SinkExt, StreamExt};

/// Changes closer together than this are reported once.
const GATHER: Duration = Duration::from_millis(250);

/// Sends `()`, then waits until news or `fallback` passes, and again.
/// `news` is a channel the watcher feeds.
async fn forward(
    mut out: iced::futures::channel::mpsc::Sender<()>,
    mut news: tokio::sync::mpsc::UnboundedReceiver<()>,
    fallback: Duration,
) {
    loop {
        if out.send(()).await.is_err() {
            return;
        }
        // The watcher stopped: fall back to the slow timer alone.
        if let Ok(None) = tokio::time::timeout(fallback, news.recv()).await {
            loop {
                tokio::time::sleep(fallback).await;
                if out.send(()).await.is_err() {
                    return;
                }
            }
        }
        // Gather a burst.
        tokio::time::sleep(GATHER).await;
        while news.try_recv().is_ok() {}
    }
}

/// News when the system service `sender` (a well-known D-Bus name such as
/// "org.freedesktop.NetworkManager") sends any signal.
pub fn system_bus(
    sender: &'static str,
    fallback: Duration,
) -> impl futures_util::Stream<Item = ()> {
    signals(Bus::System, Some(sender), None, fallback)
}

/// Which D-Bus: the computer's (system services) or the person's own.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Bus {
    System,
    Session,
}

/// News when a signal of `interface` (such as "org.meridian.Audit1")
/// arrives on `bus`, whoever sends it.
pub fn interface(
    bus: Bus,
    interface: &'static str,
    fallback: Duration,
) -> impl futures_util::Stream<Item = ()> {
    signals(bus, None, Some(interface), fallback)
}

/// The two above: signals on `bus`, from `sender` and of `interface` when
/// given.
fn signals(
    bus: Bus,
    sender: Option<&'static str>,
    interface: Option<&'static str>,
    fallback: Duration,
) -> impl futures_util::Stream<Item = ()> {
    iced::stream::channel(4, move |out| async move {
        let (tx, rx) = tokio::sync::mpsc::unbounded_channel();
        tokio::spawn(async move {
            let conn = match bus {
                Bus::System => zbus::Connection::system().await,
                Bus::Session => zbus::Connection::session().await,
            };
            let Ok(conn) = conn else {
                return;
            };
            let mut builder = zbus::MatchRule::builder().msg_type(zbus::message::Type::Signal);
            if let Some(sender) = sender {
                let Ok(b) = builder.sender(sender) else {
                    return;
                };
                builder = b;
            }
            if let Some(interface) = interface {
                let Ok(b) = builder.interface(interface) else {
                    return;
                };
                builder = b;
            }
            let Ok(mut signals) =
                zbus::MessageStream::for_match_rule(builder.build(), &conn, Some(64)).await
            else {
                return;
            };
            while let Some(Ok(_)) = signals.next().await {
                if tx.send(()).is_err() {
                    return;
                }
            }
        });
        forward(out, rx, fallback).await;
    })
}

/// News when anything in `paths` changes (folders: their direct contents;
/// files: the file, even before it is made). Folders that don't exist are
/// skipped.
pub fn files(paths: Vec<PathBuf>, fallback: Duration) -> impl futures_util::Stream<Item = ()> {
    iced::stream::channel(4, move |out| async move {
        use notify::Watcher;
        let (tx, rx) = tokio::sync::mpsc::unbounded_channel();
        let handler = move |event: notify::Result<notify::Event>| {
            // Reading a file is news to nobody; only changes count.
            if let Ok(e) = event {
                if !matches!(e.kind, notify::EventKind::Access(_)) {
                    let _ = tx.send(());
                }
            }
        };
        // Kept alive for as long as the stream runs.
        let watcher = notify::recommended_watcher(handler).ok().map(|mut w| {
            for p in &paths {
                // A file is watched through its folder, so saving it by
                // replacing it (as most programs do) is still seen.
                // A file not made yet is watched the same way, so its
                // first save is seen too.
                let target = if p.is_dir() {
                    p.clone()
                } else {
                    p.parent().map(PathBuf::from).unwrap_or_else(|| p.clone())
                };
                if target.exists() {
                    let _ = w.watch(&target, notify::RecursiveMode::NonRecursive);
                }
            }
            w
        });
        forward(out, rx, fallback).await;
        drop(watcher);
    })
}

/// News when the sound service changes something, from `pw-mon` (part of
/// PipeWire). Without it, the slow `fallback` alone.
pub fn sound(fallback: Duration) -> impl futures_util::Stream<Item = ()> {
    iced::stream::channel(4, move |out| async move {
        use tokio::io::AsyncBufReadExt;
        let (tx, rx) = tokio::sync::mpsc::unbounded_channel();
        tokio::spawn(async move {
            let Ok(mut child) = tokio::process::Command::new("pw-mon")
                .arg("--no-colors")
                .stdout(std::process::Stdio::piped())
                .stderr(std::process::Stdio::null())
                .kill_on_drop(true)
                .spawn()
            else {
                return;
            };
            let Some(stdout) = child.stdout.take() else {
                return;
            };
            let mut lines = tokio::io::BufReader::new(stdout).lines();
            let mut report = PwReport::default();
            while let Ok(Some(line)) = lines.next_line().await {
                if report.line(&line) && tx.send(()).is_err() {
                    return;
                }
            }
        });
        forward(out, rx, fallback).await;
    })
}

/// Reads `pw-mon`'s report one line at a time. Only speakers, microphones,
/// sound cards and the default-device settings count: programs connecting
/// to the sound service (reading the volume does that) are not news, or
/// reading the volume would itself look like a change.
#[derive(Default)]
struct PwReport {
    /// The kind of report being read ("added", "changed", "removed").
    kind: &'static str,
    id: Option<u32>,
    /// What we were told about that counts.
    counted: std::collections::HashSet<u32>,
}

impl PwReport {
    /// Takes one line; true when it shows news.
    fn line(&mut self, line: &str) -> bool {
        let line = line.trim();
        for kind in ["added", "changed", "removed"] {
            if line.strip_suffix(':') == Some(kind) {
                self.kind = kind;
                self.id = None;
                return false;
            }
        }
        if let Some(id) = line.strip_prefix("id:") {
            self.id = id.trim().parse().ok();
            // A removed report (and a settings change) may give only the
            // number, so what counts is remembered by number.
            if let Some(id) = self.id {
                return match self.kind {
                    "removed" => self.counted.remove(&id),
                    "changed" => self.counted.contains(&id),
                    _ => false,
                };
            }
            return false;
        }
        if let Some(kind) = line.strip_prefix("type:") {
            let counts = ["Interface:Node", "Interface:Device", "Interface:Metadata"]
                .iter()
                .any(|t| kind.contains(t));
            if counts && self.kind != "removed" {
                if let Some(id) = self.id {
                    // Already told at its number.
                    return self.counted.insert(id);
                }
                return true;
            }
        }
        false
    }
}

#[cfg(test)]
mod tests {
    use super::PwReport;

    fn feed(r: &mut PwReport, text: &str) -> usize {
        text.lines().filter(|l| r.line(l)).count()
    }

    #[test]
    fn programs_connecting_are_not_news() {
        let mut r = PwReport::default();
        let client = "added:\n\tid: 90\n\ttype: PipeWire:Interface:Client/3\nremoved:\n\tid: 90\n";
        assert_eq!(feed(&mut r, client), 0);
    }

    #[test]
    fn speakers_and_their_changes_are_news() {
        let mut r = PwReport::default();
        let speaker = "added:\n\tid: 35\n\ttype: PipeWire:Interface:Node/3\n";
        assert_eq!(feed(&mut r, speaker), 1);
        let volume = "changed:\n\tid: 35\n\ttype: PipeWire:Interface:Node/3\n";
        assert_eq!(feed(&mut r, volume), 1);
        assert_eq!(feed(&mut r, "removed:\n\tid: 35\n"), 1);
    }
}
