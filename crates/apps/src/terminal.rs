//! `meridian-terminal`: how Terminal opens (blueprint 7.3, Milestone 10).
//!
//! Before starting the terminal (foot), it asks the system service: on an
//! organization computer IT may require the administrator password (the
//! usual Meridian password prompt appears) or have hidden Terminal
//! altogether. The service records every session, with whether a password
//! was asked. Personal computers open directly.
//!
//! The shell inside reads Meridian's Terminal settings
//! (`/usr/share/meridian/terminal.bashrc`), which on organization computers
//! record each command in the audit log (blueprint 7.4).

use std::os::unix::process::CommandExt;

use meridian_audit::client::{AUDIT_INTERFACE, AUDIT_PATH, BUS_NAME};
use meridian_config::words::{t, tf};

const BASHRC: &str = "/usr/share/meridian/terminal.bashrc";

/// What the service answered.
enum Answer {
    Open,
    Refused(String),
}

fn ask() -> Answer {
    let runtime = match tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .build()
    {
        Ok(rt) => rt,
        Err(err) => return Answer::Refused(err.to_string()),
    };
    runtime.block_on(async {
        let result = async {
            let conn = zbus::Connection::system().await?;
            conn.call_method(
                Some(BUS_NAME),
                AUDIT_PATH,
                Some(AUDIT_INTERFACE),
                "AuthorizeApp",
                &("terminal",),
            )
            .await
        }
        .await;
        match result {
            Ok(_) => Answer::Open,
            Err(zbus::Error::MethodError(name, text, _))
                if name.as_str().ends_with("AccessDenied") =>
            {
                Answer::Refused(text.unwrap_or_else(|| "not allowed".into()))
            }
            // The service cannot be reached. A personal computer opens
            // anyway; an organization computer stays closed.
            Err(err) => {
                let (purpose, _) = meridian_config::read_purpose(std::path::Path::new(
                    meridian_config::PURPOSE_FILE,
                ));
                if purpose.is_organization() {
                    Answer::Refused(tf(
                        "the security service did not answer ({err})",
                        &[("err", &err)],
                    ))
                } else {
                    Answer::Open
                }
            }
        }
    })
}

/// Says why Terminal did not open, as a notification.
fn tell(why: &str) {
    let body = if why.contains("turned this app off") {
        t("Your organization has turned Terminal off on this computer.").to_string()
    } else if why.contains("password") || why.contains("not allowed") {
        t("Terminal needs the administrator password on this computer.").to_string()
    } else {
        tf("Terminal could not open: {why}", &[("why", &why)])
    };
    let Ok(runtime) = tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .build()
    else {
        return;
    };
    runtime.block_on(async {
        let Ok(conn) = zbus::Connection::session().await else {
            return;
        };
        let hints: std::collections::HashMap<&str, zbus::zvariant::Value<'_>> =
            std::collections::HashMap::new();
        let _ = conn
            .call_method(
                Some("org.freedesktop.Notifications"),
                "/org/freedesktop/Notifications",
                Some("org.freedesktop.Notifications"),
                "Notify",
                &(
                    "meridian",
                    0u32,
                    "",
                    t("Terminal did not open"),
                    body.as_str(),
                    Vec::<&str>::new(),
                    hints,
                    -1i32,
                ),
            )
            .await;
    });
}

fn main() {
    match ask() {
        Answer::Open => {
            let err = std::process::Command::new("foot")
                .args(["bash", "--rcfile", BASHRC, "-i"])
                .exec();
            eprintln!("meridian-terminal: could not start foot: {err}");
            std::process::exit(1);
        }
        Answer::Refused(why) => {
            tell(&why);
            std::process::exit(1);
        }
    }
}
