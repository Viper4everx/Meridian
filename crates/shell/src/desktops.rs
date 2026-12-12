//! Talking to the compositor about desktops (org.meridian.Desktops1 on the
//! session bus; see crates/comp/src/desktops_bus.rs).

use std::time::Duration;

use futures_util::StreamExt;

const BUS_NAME: &str = "org.meridian.Compositor";
const PATH: &str = "/org/meridian/Desktops";
const INTERFACE: &str = "org.meridian.Desktops1";

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DesktopEvent {
    State { current: u8, count: u8 },
    Arrived(u8),
}

async fn follow(send: &mut impl FnMut(DesktopEvent)) -> zbus::Result<()> {
    let conn = zbus::Connection::session().await?;
    // Listen first, so no change between reading and listening is missed.
    let rule = zbus::MatchRule::builder()
        .msg_type(zbus::message::Type::Signal)
        .interface(INTERFACE)?
        .path(PATH)?
        .build();
    let mut signals = zbus::MessageStream::for_match_rule(rule, &conn, Some(16)).await?;
    let reply = conn
        .call_method(
            Some(BUS_NAME),
            PATH,
            Some("org.freedesktop.DBus.Properties"),
            "GetAll",
            &(INTERFACE,),
        )
        .await?;
    let props: std::collections::HashMap<String, zbus::zvariant::OwnedValue> =
        reply.body().deserialize()?;
    let get = |name: &str| props.get(name).and_then(|v| u8::try_from(v).ok());
    if let (Some(current), Some(count)) = (get("Current"), get("Count")) {
        send(DesktopEvent::State { current, count });
    }
    while let Some(message) = signals.next().await {
        let message = message?;
        let header = message.header();
        match header.member().map(|m| m.as_str()) {
            Some("Changed") => {
                let (current, count): (u8, u8) = message.body().deserialize()?;
                send(DesktopEvent::State { current, count });
            }
            Some("WindowArrived") => {
                let desktop: u8 = message.body().deserialize()?;
                send(DesktopEvent::Arrived(desktop));
            }
            _ => {}
        }
    }
    Ok(())
}

/// A never-ending stream of desktop events. Reconnects if the compositor
/// restarts.
pub fn events() -> impl futures_util::Stream<Item = DesktopEvent> {
    iced::stream::channel(32, async |mut output| loop {
        let mut send = |event| {
            let _ = output.try_send(event);
        };
        if let Err(err) = follow(&mut send).await {
            tracing::warn!("desktops: {err}; retrying");
        }
        tokio::time::sleep(Duration::from_secs(2)).await;
    })
}

/// Asks the compositor to show `desktop`.
pub async fn switch(desktop: u8) {
    let result = async {
        let conn = zbus::Connection::session().await?;
        conn.call_method(Some(BUS_NAME), PATH, Some(INTERFACE), "Switch", &(desktop,))
            .await?;
        zbus::Result::Ok(())
    }
    .await;
    if let Err(err) = result {
        tracing::warn!("could not switch to desktop {desktop}: {err}");
    }
}

/// Which desktop is showing (1 = the first).
pub async fn current() -> u8 {
    let result = async {
        let conn = zbus::Connection::session().await?;
        let reply = conn
            .call_method(
                Some(BUS_NAME),
                PATH,
                Some("org.freedesktop.DBus.Properties"),
                "Get",
                &(INTERFACE, "Current"),
            )
            .await?;
        let value: zbus::zvariant::OwnedValue = reply.body().deserialize()?;
        zbus::Result::Ok(u8::try_from(value).unwrap_or(1))
    }
    .await;
    result.unwrap_or(1)
}

/// How many desktops there are (for "Open on desktop").
pub async fn count() -> u8 {
    let result = async {
        let conn = zbus::Connection::session().await?;
        let reply = conn
            .call_method(
                Some(BUS_NAME),
                PATH,
                Some("org.freedesktop.DBus.Properties"),
                "Get",
                &(INTERFACE, "Count"),
            )
            .await?;
        let value: zbus::zvariant::OwnedValue = reply.body().deserialize()?;
        zbus::Result::Ok(u8::try_from(value).unwrap_or(3))
    }
    .await;
    result.unwrap_or(3)
}

/// Asks the compositor to start an app (`desktop` 0 = the current one).
pub async fn launch(argv: Vec<String>, desktop: u8) {
    let result = async {
        let conn = zbus::Connection::session().await?;
        conn.call_method(
            Some(BUS_NAME),
            PATH,
            Some(INTERFACE),
            "Launch",
            &(argv, desktop),
        )
        .await?;
        zbus::Result::Ok(())
    }
    .await;
    if let Err(err) = result {
        tracing::warn!("could not start the app: {err}");
    }
}

/// Asks the compositor to put `text` on the clipboard (D96).
pub async fn copy_text(text: String) {
    let result = async {
        let conn = zbus::Connection::session().await?;
        conn.call_method(Some(BUS_NAME), PATH, Some(INTERFACE), "CopyText", &(text,))
            .await?;
        zbus::Result::Ok(())
    }
    .await;
    if let Err(err) = result {
        tracing::warn!("could not copy: {err}");
    }
}

/// Asks the compositor to lock the screen.
pub async fn lock() {
    let result = async {
        let conn = zbus::Connection::session().await?;
        conn.call_method(Some(BUS_NAME), PATH, Some(INTERFACE), "Lock", &())
            .await?;
        zbus::Result::Ok(())
    }
    .await;
    if let Err(err) = result {
        tracing::warn!("could not lock: {err}");
    }
}

/// Calls one of the compositor's methods; failures are logged.
pub async fn call<B>(method: &'static str, body: B)
where
    B: serde::Serialize + zbus::zvariant::DynamicType + Send + Sync,
{
    let result = async {
        let conn = zbus::Connection::session().await?;
        conn.call_method(Some(BUS_NAME), PATH, Some(INTERFACE), method, &body)
            .await?;
        zbus::Result::Ok(())
    }
    .await;
    if let Err(err) = result {
        tracing::warn!("{method}: {err}");
    }
}

/// What the desktop menus need to know from the compositor.
#[derive(Debug, Clone, Default)]
pub struct MenuState {
    pub current: u8,
    pub count: u8,
    pub desktop_shown: bool,
    pub has_windows: bool,
    /// Newest first: (text, source app).
    pub clipboard: Vec<(String, String)>,
}

pub async fn menu_state() -> MenuState {
    let result = async {
        let conn = zbus::Connection::session().await?;
        let reply = conn
            .call_method(
                Some(BUS_NAME),
                PATH,
                Some("org.freedesktop.DBus.Properties"),
                "GetAll",
                &(INTERFACE,),
            )
            .await?;
        let props: std::collections::HashMap<String, zbus::zvariant::OwnedValue> =
            reply.body().deserialize()?;
        let byte = |name: &str| props.get(name).and_then(|v| u8::try_from(v).ok());
        let flag = |name: &str| props.get(name).and_then(|v| bool::try_from(v).ok());
        let history = conn
            .call_method(
                Some(BUS_NAME),
                PATH,
                Some(INTERFACE),
                "ClipboardHistory",
                &(),
            )
            .await?;
        let clipboard: Vec<(String, String)> = history.body().deserialize()?;
        zbus::Result::Ok(MenuState {
            current: byte("Current").unwrap_or(1),
            count: byte("Count").unwrap_or(1),
            desktop_shown: flag("DesktopShown").unwrap_or(false),
            has_windows: flag("HasWindows").unwrap_or(false),
            clipboard,
        })
    }
    .await;
    result.unwrap_or_else(|err| {
        tracing::warn!("desktop menu: {err}");
        MenuState {
            current: 1,
            count: 1,
            ..MenuState::default()
        }
    })
}
