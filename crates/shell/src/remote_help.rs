//! Talking to the remote help service (Milestone 13, D41): its status,
//! its changes as they happen, and your answers. The service is on the
//! system bus (it belongs to the whole computer); see
//! crates/daemon/src/remote.rs.

use meridian_remote::Status;

const BUS: &str = "org.meridian.Daemon";
const PATH: &str = "/org/meridian/RemoteHelp";
const IFACE: &str = "org.meridian.RemoteHelp1";

fn parse(text: &str) -> Option<Status> {
    serde_json::from_str(text).ok()
}

/// Where the session stands now (None if the service isn't reachable).
pub async fn status() -> Option<Status> {
    let conn = zbus::Connection::system().await.ok()?;
    let reply = conn
        .call_method(Some(BUS), PATH, Some(IFACE), "Status", &())
        .await
        .ok()?;
    let text: String = reply.body().deserialize().ok()?;
    parse(&text)
}

/// The status now and after every change (every second during a session),
/// forever. If the service goes away, it tries again every few seconds.
pub fn feed() -> impl futures_util::Stream<Item = Status> {
    use futures_util::StreamExt;
    iced::stream::channel(8, async |mut out| loop {
        let result: zbus::Result<()> = async {
            let conn = zbus::Connection::system().await?;
            let rule = zbus::MatchRule::builder()
                .msg_type(zbus::message::Type::Signal)
                .interface(IFACE)?
                .member("Changed")?
                .build();
            let mut signals = zbus::MessageStream::for_match_rule(rule, &conn, Some(16)).await?;
            if let Some(s) = status().await {
                let _ = out.try_send(s);
            }
            while let Some(Ok(message)) = signals.next().await {
                if let Some(s) = message
                    .body()
                    .deserialize::<String>()
                    .ok()
                    .and_then(|t| parse(&t))
                {
                    let _ = out.try_send(s);
                }
            }
            Ok(())
        }
        .await;
        if let Err(e) = result {
            tracing::debug!("remote help not reachable: {e}");
        }
        tokio::time::sleep(std::time::Duration::from_secs(5)).await;
    })
}

/// Your answer: "allow", "decline", "take-back", "pause", "resume" or
/// "end". Returns the problem, if any, in words.
pub async fn answer(what: &'static str) -> Option<String> {
    let result = async {
        let conn = zbus::Connection::system().await?;
        conn.call_method(Some(BUS), PATH, Some(IFACE), "Answer", &(what,))
            .await?;
        zbus::Result::Ok(())
    }
    .await;
    result.err().map(|e| e.to_string())
}

/// The summary was closed.
pub async fn close_summary() {
    if let Ok(conn) = zbus::Connection::system().await {
        let _ = conn
            .call_method(Some(BUS), PATH, Some(IFACE), "CloseSummary", &())
            .await;
    }
}

/// "3:05" or "1:02:09" for the panel's timer.
pub fn clock(secs: u64) -> String {
    let (h, m, s) = (secs / 3600, secs / 60 % 60, secs % 60);
    if h > 0 {
        format!("{h}:{m:02}:{s:02}")
    } else {
        format!("{m}:{s:02}")
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn timer_text() {
        assert_eq!(clock(0), "0:00");
        assert_eq!(clock(185), "3:05");
        assert_eq!(clock(3729), "1:02:09");
    }
}
