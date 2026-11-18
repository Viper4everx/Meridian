//! Locking the screen when the lid closes or the computer goes to sleep.
//!
//! logind (systemd's sign-in manager, part of every Debian system) decides
//! when the computer sleeps: lid closed, power button, low battery, or a
//! program asking. Before it does, it sends a "PrepareForSleep" message.
//!
//! To be sure the screen is covered *before* the computer sleeps, Meridian
//! holds a "delay lock" (logind calls it an inhibitor): logind then waits for
//! us, at most 5 seconds by default, before sleeping. When the message
//! comes, the compositor covers every screen at once, and only after a
//! covered picture has really been shown do we let go of the delay lock.
//! After waking up we take a new delay lock for next time.
//!
//! Closing the lid does not always mean sleep (for example with an external
//! monitor attached, or when IT configured "do nothing"), so the lid is also
//! watched on its own and closing it locks too. Battery or mains power makes
//! no difference to either.
//!
//! The D-Bus conversation runs on its own thread (Rust concept: a second
//! line of work running at the same time), so a slow reply never freezes the
//! screen. It talks to the compositor through a channel, which is like a
//! mailbox: the thread posts events, the compositor's main loop reads them.

use std::time::Duration;

use futures_util::StreamExt;
use smithay::reexports::calloop::{channel, LoopHandle};
use tokio::sync::oneshot;
use tracing::{info, warn};

use crate::state::Meridian;

const LOGIND: &str = "org.freedesktop.login1";
const LOGIND_PATH: &str = "/org/freedesktop/login1";
const MANAGER: &str = "org.freedesktop.login1.Manager";

/// The longest we hold up sleep. logind stops waiting after 5 seconds
/// anyway (its `InhibitDelayMaxSec`); covering the screen takes one frame.
const MAX_WAIT: Duration = Duration::from_secs(4);

/// What the watcher thread tells the compositor.
#[derive(Debug)]
pub enum Event {
    /// The computer is about to sleep. Send on `reply` once the screen is
    /// covered; sleep waits for it.
    GoingToSleep(oneshot::Sender<()>),
    /// The lid was closed.
    LidClosed,
}

/// Remembers who is waiting for the screen to be covered.
#[derive(Debug, Default)]
pub struct SleepGate {
    waiting: Vec<oneshot::Sender<()>>,
}

impl SleepGate {
    /// Someone waits until the screen is covered.
    pub fn wait(&mut self, reply: oneshot::Sender<()>) {
        self.waiting.push(reply);
    }

    /// The screen is now covered: let everyone waiting go on.
    pub fn covered(&mut self) {
        for reply in self.waiting.drain(..) {
            // The other side may have stopped waiting (time-out); fine.
            let _ = reply.send(());
        }
    }

    pub fn is_waiting(&self) -> bool {
        !self.waiting.is_empty()
    }
}

/// Starts watching for sleep and the lid. Called once, for a signed-in
/// session (not for the sign-in screen).
pub fn watch(handle: &LoopHandle<'static, Meridian>) {
    let (sender, receiver) = channel::channel::<Event>();
    let inserted = handle.insert_source(receiver, |event, _, state| {
        if let channel::Event::Msg(event) = event {
            match event {
                Event::GoingToSleep(reply) => {
                    info!("computer is about to sleep: locking first");
                    state.lock_for_sleep(reply);
                }
                Event::LidClosed => {
                    info!("lid closed: locking");
                    state.lock_now();
                }
            }
        }
    });
    if let Err(err) = inserted {
        warn!("cannot watch for sleep: {err}");
        return;
    }
    let started = std::thread::Builder::new()
        .name("sleep-watch".into())
        .spawn(move || {
            if let Err(err) = run(sender) {
                warn!("sleep watch stopped: {err:#}");
            }
        });
    if let Err(err) = started {
        warn!("cannot start the sleep watch: {err}");
    }
}

/// Asks logind for a delay lock. The lock lasts as long as the returned file
/// handle is kept open.
async fn take_delay_lock(manager: &zbus::Proxy<'_>) -> anyhow::Result<zbus::zvariant::OwnedFd> {
    let fd: zbus::zvariant::OwnedFd = manager
        .call(
            "Inhibit",
            &("sleep", "Meridian", "Locking the screen first", "delay"),
        )
        .await?;
    Ok(fd)
}

fn run(sender: channel::Sender<Event>) -> anyhow::Result<()> {
    let runtime = tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .build()?;
    runtime.block_on(async move {
        let connection = zbus::Connection::system().await?;
        let manager = zbus::Proxy::new(&connection, LOGIND, LOGIND_PATH, MANAGER).await?;
        let mut sleep = manager.receive_signal("PrepareForSleep").await?;
        let mut lid = manager.receive_property_changed::<bool>("LidClosed").await;
        let mut delay_lock = Some(take_delay_lock(&manager).await?);
        info!("watching for sleep and the lid");
        loop {
            tokio::select! {
                Some(message) = sleep.next() => {
                    let starting: bool = message.body().deserialize()?;
                    if starting {
                        let (reply, covered) = oneshot::channel();
                        sender.send(Event::GoingToSleep(reply))?;
                        if tokio::time::timeout(MAX_WAIT, covered).await.is_err() {
                            warn!("screen not covered in time; sleeping anyway");
                        }
                        // Closing the handle tells logind to go ahead.
                        drop(delay_lock.take());
                    } else if delay_lock.is_none() {
                        // Awake again: be ready for the next sleep.
                        delay_lock = Some(take_delay_lock(&manager).await?);
                    }
                }
                Some(change) = lid.next() => {
                    if change.get().await.unwrap_or(false) {
                        sender.send(Event::LidClosed)?;
                    }
                }
                else => break,
            }
        }
        Ok(())
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn everyone_waiting_is_released_once_covered() {
        let mut gate = SleepGate::default();
        let (first, mut first_done) = oneshot::channel();
        let (second, mut second_done) = oneshot::channel();
        gate.wait(first);
        gate.wait(second);
        assert!(gate.is_waiting());
        assert!(
            first_done.try_recv().is_err(),
            "not released before covering"
        );
        gate.covered();
        assert!(first_done.try_recv().is_ok());
        assert!(second_done.try_recv().is_ok());
        assert!(!gate.is_waiting());
    }

    #[test]
    fn a_waiter_that_gave_up_does_no_harm() {
        let mut gate = SleepGate::default();
        let (reply, gave_up) = oneshot::channel();
        drop(gave_up);
        gate.wait(reply);
        gate.covered();
        assert!(!gate.is_waiting());
    }
}
