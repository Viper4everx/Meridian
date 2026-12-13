//! Talking to the compositor: asking for the windows and following its
//! news.

use super::*;

pub(super) async fn call<B>(method: &'static str, body: B)
where
    B: serde::Serialize + zbus::zvariant::DynamicType + Send + Sync,
{
    crate::desktops::call(method, body).await;
}

pub(super) async fn fetch(conn: &zbus::Connection) -> zbus::Result<(Vec<WindowInfo>, Vec<u8>)> {
    let windows: Vec<WindowInfo> = conn
        .call_method(Some(BUS_NAME), PATH, Some(INTERFACE), "Windows", &())
        .await?
        .body()
        .deserialize()?;
    let counts: Vec<u8> = conn
        .call_method(Some(BUS_NAME), PATH, Some(INTERFACE), "WindowCounts", &())
        .await?
        .body()
        .deserialize()?;
    Ok((windows, counts))
}

pub(super) async fn follow(send: &mut impl FnMut(Message)) -> zbus::Result<()> {
    let conn = zbus::Connection::session().await?;
    let rule = zbus::MatchRule::builder()
        .msg_type(zbus::message::Type::Signal)
        .interface(INTERFACE)?
        .path(PATH)?
        .build();
    // Listen first, so nothing between reading and listening is missed.
    let mut signals = zbus::MessageStream::for_match_rule(rule, &conn, Some(32)).await?;
    let (windows, counts) = fetch(&conn).await?;
    send(Message::Windows(windows, counts));
    send(Message::Desktop(crate::desktops::current().await));
    while let Some(message) = signals.next().await {
        let message = message?;
        let header = message.header();
        match header.member().map(|m| m.as_str()) {
            Some("WindowsChanged") => {
                let (windows, counts) = fetch(&conn).await?;
                send(Message::Windows(windows, counts));
            }
            Some("Changed") => {
                let (current, _count): (u8, u8) = message.body().deserialize()?;
                send(Message::Desktop(current));
            }
            Some("OpenSwitcher") => {
                let screen: String = message.body().deserialize().unwrap_or_default();
                if for_me(&screen) {
                    send(Message::OpenByKeyboard);
                }
            }
            Some("CycleByKeyboard") => {
                let (step, screen): (i32, String) = message.body().deserialize()?;
                if for_me(&screen) {
                    send(Message::CycleBy(step));
                }
            }
            _ => {}
        }
    }
    Ok(())
}

pub(super) fn compositor_events() -> impl futures_util::Stream<Item = Message> {
    iced::stream::channel(64, async |mut output| loop {
        let mut send = |message| {
            let _ = output.try_send(message);
        };
        if let Err(err) = follow(&mut send).await {
            tracing::warn!("switcher: {err}; retrying");
        }
        tokio::time::sleep(Duration::from_secs(2)).await;
    })
}
