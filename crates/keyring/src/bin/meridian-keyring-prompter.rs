//! The keyring's password window service (your request, after D72).
//!
//! When an app needs a password from the keyring while it is locked (for
//! example after a fingerprint sign-in), the keyring (oo7-daemon) asks the
//! standard "system prompter" on the session bus
//! (`org.gnome.keyring.SystemPrompter`, the interface every Secret Service
//! keyring uses; no GNOME program is involved). This service answers it:
//!
//! 1. `BeginPrompting`: says it is ready.
//! 2. `PerformPrompt`: shows Meridian's window (`meridian-shell
//!    keyring-ask`), then sends the typed password back encrypted (see
//!    `meridian_keyring::exchange`), or "no" when the person cancels. A
//!    wrong password makes the keyring ask again, with a warning.
//! 3. `StopPrompting`: closes the window if it is still open; done.
//!
//! Started by D-Bus when first needed; stops after two idle minutes.

use std::collections::HashMap;
use std::sync::Arc;
use std::time::Duration;

use tokio::io::AsyncReadExt;
use tokio::sync::Mutex;
use tracing::{info, warn};
use zbus::message::Header;
use zbus::zvariant::{ObjectPath, OwnedObjectPath, OwnedValue, Value};
use zeroize::Zeroizing;

const NAME: &str = "org.gnome.keyring.SystemPrompter";
const PATH: &str = "/org/gnome/keyring/Prompter";
const CALLBACK: &str = "org.gnome.keyring.internal.Prompter.Callback";
const IDLE: Duration = Duration::from_secs(120);

/// One keyring request: who asked, and the window task while it is open.
struct Prompt {
    sender: String,
    window: Option<tokio::task::JoinHandle<()>>,
}

#[derive(Clone, Default)]
struct Prompter {
    prompts: Arc<Mutex<HashMap<OwnedObjectPath, Prompt>>>,
    last_used: Arc<Mutex<Option<tokio::time::Instant>>>,
}

/// A text or true/false property (gcr sends some wrapped twice).
fn text(props: &HashMap<String, OwnedValue>, key: &str) -> Option<String> {
    let mut v: &Value<'_> = props.get(key)?;
    while let Value::Value(inner) = v {
        v = inner;
    }
    match v {
        Value::Str(s) if !s.is_empty() => Some(s.to_string()),
        _ => None,
    }
}

fn flag(props: &HashMap<String, OwnedValue>, key: &str) -> bool {
    let Some(mut v) = props.get(key).map(|v| &**v) else {
        return false;
    };
    while let Value::Value(inner) = v {
        v = inner;
    }
    matches!(v, Value::Bool(true))
}

/// The window's arguments for this request.
fn window_args(kind: &str, props: &HashMap<String, OwnedValue>) -> Vec<String> {
    let mut args = vec!["keyring-ask".to_string()];
    for (key, arg) in [
        ("title", "--title"),
        ("description", "--description"),
        ("warning", "--warning"),
        ("continue-label", "--continue"),
    ] {
        if let Some(value) = text(props, key) {
            args.extend([arg.to_string(), value]);
        }
    }
    if flag(props, "password-new") {
        args.push("--new".into());
    }
    if kind == "confirm" {
        args.push("--confirm".into());
    }
    args
}

/// Shows the window; the typed password, or `None` when cancelled.
async fn ask(args: Vec<String>) -> Option<Zeroizing<Vec<u8>>> {
    let mut child = tokio::process::Command::new("meridian-shell")
        .args(&args)
        .stdout(std::process::Stdio::piped())
        .kill_on_drop(true)
        .spawn()
        .map_err(|e| warn!(%e, "could not open the keyring window"))
        .ok()?;
    let mut typed = Zeroizing::new(Vec::new());
    if let Some(mut out) = child.stdout.take() {
        let _ = out.read_to_end(&mut typed).await;
    }
    let status = child.wait().await.ok()?;
    status.success().then_some(typed)
}

async fn reply(conn: &zbus::Connection, to: &str, callback: &str, answer: &str, exchange: &str) {
    let props: HashMap<&str, Value<'_>> = HashMap::new();
    if let Err(e) = conn
        .call_method(
            Some(to),
            callback,
            Some(CALLBACK),
            "PromptReady",
            &(answer, props, exchange),
        )
        .await
    {
        warn!(%e, "the keyring did not take the answer");
    }
}

#[zbus::interface(name = "org.gnome.keyring.internal.Prompter")]
impl Prompter {
    async fn begin_prompting(
        &self,
        callback: ObjectPath<'_>,
        #[zbus(header)] header: Header<'_>,
        #[zbus(connection)] conn: &zbus::Connection,
    ) {
        let Some(sender) = header.sender().map(|s| s.to_string()) else {
            return;
        };
        self.touch().await;
        self.prompts.lock().await.insert(
            callback.clone().into(),
            Prompt {
                sender: sender.clone(),
                window: None,
            },
        );
        let conn = conn.clone();
        let callback = callback.to_string();
        // Answer after this call has returned.
        tokio::spawn(async move { reply(&conn, &sender, &callback, "", "").await });
    }

    async fn perform_prompt(
        &self,
        callback: ObjectPath<'_>,
        kind: String,
        properties: HashMap<String, OwnedValue>,
        exchange: String,
        #[zbus(connection)] conn: &zbus::Connection,
    ) {
        self.touch().await;
        let key: OwnedObjectPath = callback.clone().into();
        let mut prompts = self.prompts.lock().await;
        let Some(prompt) = prompts.get_mut(&key) else {
            warn!(%callback, "a keyring request that never began");
            return;
        };
        let sender = prompt.sender.clone();
        let args = window_args(&kind, &properties);
        info!(%kind, "asking for the keyring password");
        let conn = conn.clone();
        let callback = callback.to_string();
        if let Some(old) = prompt.window.take() {
            old.abort();
        }
        prompt.window = Some(tokio::spawn(async move {
            let typed = ask(args).await;
            match (typed, kind.as_str()) {
                (None, _) => reply(&conn, &sender, &callback, "no", "").await,
                (Some(_), "confirm") => reply(&conn, &sender, &callback, "yes", "").await,
                (Some(password), _) => {
                    match meridian_keyring::exchange::answer(&exchange, &password) {
                        Some(answer) => reply(&conn, &sender, &callback, "yes", &answer).await,
                        None => {
                            warn!("the keyring's message could not be read");
                            reply(&conn, &sender, &callback, "no", "").await;
                        }
                    }
                }
            }
        }));
    }

    async fn stop_prompting(
        &self,
        callback: ObjectPath<'_>,
        #[zbus(connection)] conn: &zbus::Connection,
    ) {
        self.touch().await;
        let key: OwnedObjectPath = callback.clone().into();
        let Some(prompt) = self.prompts.lock().await.remove(&key) else {
            return;
        };
        if let Some(window) = prompt.window {
            window.abort(); // Closes the window if still open.
        }
        let conn = conn.clone();
        let callback = callback.to_string();
        tokio::spawn(async move {
            let _ = conn
                .call_method(
                    Some(prompt.sender.as_str()),
                    callback.as_str(),
                    Some(CALLBACK),
                    "PromptDone",
                    &(),
                )
                .await;
        });
    }
}

impl Prompter {
    async fn touch(&self) {
        *self.last_used.lock().await = Some(tokio::time::Instant::now());
    }

    async fn idle(&self) -> bool {
        if !self.prompts.lock().await.is_empty() {
            return false;
        }
        self.last_used
            .lock()
            .await
            .is_none_or(|t| t.elapsed() >= IDLE)
    }
}

#[tokio::main]
async fn main() -> anyhow::Result<()> {
    tracing_subscriber::fmt()
        .with_env_filter(
            tracing_subscriber::EnvFilter::try_from_default_env()
                .unwrap_or_else(|_| tracing_subscriber::EnvFilter::new("info")),
        )
        .init();
    let prompter = Prompter::default();
    prompter.touch().await;
    let _conn = zbus::connection::Builder::session()?
        .name(NAME)?
        .serve_at(PATH, prompter.clone())?
        .build()
        .await?;
    info!("keyring password window service ready");
    loop {
        tokio::time::sleep(Duration::from_secs(15)).await;
        if prompter.idle().await {
            info!("no keyring requests for a while; stopping");
            return Ok(());
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn props(list: &[(&str, Value<'static>)]) -> HashMap<String, OwnedValue> {
        list.iter()
            .filter_map(|(k, v)| Some((k.to_string(), OwnedValue::try_from(v.clone()).ok()?)))
            .collect()
    }

    #[test]
    fn the_window_gets_the_requests_words() {
        let p = props(&[
            ("title", Value::from("Unlock Keyring")),
            // gcr wraps some values twice.
            ("warning", Value::Value(Box::new(Value::from("Wrong")))),
            ("continue-label", Value::from("Unlock")),
            ("message", Value::from("ignored")),
            ("password-new", Value::from(false)),
        ]);
        assert_eq!(
            window_args("password", &p),
            [
                "keyring-ask",
                "--title",
                "Unlock Keyring",
                "--warning",
                "Wrong",
                "--continue",
                "Unlock"
            ]
        );
        let p = props(&[("password-new", Value::from(true))]);
        assert_eq!(window_args("password", &p), ["keyring-ask", "--new"]);
        assert_eq!(
            window_args("confirm", &props(&[])),
            ["keyring-ask", "--confirm"]
        );
    }
}
