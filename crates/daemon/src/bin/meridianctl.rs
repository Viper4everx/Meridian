//! `meridianctl`: look at and manage Meridian's background services.
//!
//! ```text
//! meridianctl status                    purpose, records, server, backlog
//! meridianctl log [--last N]            newest records (administrator password)
//! meridianctl verify                    check the log's chain (administrator password)
//! meridianctl purpose                   show what the computer is for
//! meridianctl purpose personal|organization   change it (administrator password)
//! meridianctl settings list
//! meridianctl settings get SECTION KEY
//! meridianctl settings set SECTION KEY VALUE
//! meridianctl settings reset SECTION KEY
//! meridianctl remote-help request [--staff NAME] [--team TEAM] [--ticket T] [--problem TEXT]
//! meridianctl remote-help control | end | status | history
//! ```
//!
//! `remote-help request`, `control` and `end` stand in for the IT
//! management system (Milestone 13, D41) and need the administrator
//! account (`sudo`).

use meridian_audit::client::{
    AUDIT_INTERFACE, AUDIT_PATH, BUS_NAME, SETTINGS_BUS_NAME, SETTINGS_INTERFACE, SETTINGS_PATH,
};
use meridian_audit::Integrity;

const USAGE: &str = "usage:
  meridianctl status
  meridianctl log [--last N]
  meridianctl verify
  meridianctl purpose [personal|organization]
  meridianctl settings list
  meridianctl settings get SECTION KEY
  meridianctl settings set SECTION KEY VALUE
  meridianctl settings reset SECTION KEY
  meridianctl auditor list | add NAME | remove NAME
  meridianctl it-admin list | add NAME | remove NAME
  meridianctl remote-help request [--staff NAME] [--team TEAM] [--ticket T] [--problem TEXT]
  meridianctl remote-help control | end | status | history";

async fn audit(
    method: &str,
    body: &(impl serde::Serialize + zbus::zvariant::DynamicType),
) -> anyhow::Result<zbus::message::Message> {
    let conn = zbus::Connection::system().await?;
    Ok(conn
        .call_method(
            Some(BUS_NAME),
            AUDIT_PATH,
            Some(AUDIT_INTERFACE),
            method,
            body,
        )
        .await?)
}

async fn settings(
    method: &str,
    body: &(impl serde::Serialize + zbus::zvariant::DynamicType),
) -> anyhow::Result<zbus::message::Message> {
    let conn = zbus::Connection::session().await?;
    Ok(conn
        .call_method(
            Some(SETTINGS_BUS_NAME),
            SETTINGS_PATH,
            Some(SETTINGS_INTERFACE),
            method,
            body,
        )
        .await?)
}

/// Turns D-Bus errors into the plain message the service sent.
fn plain(err: anyhow::Error) -> anyhow::Error {
    if let Some(zbus::Error::MethodError(_, Some(message), _)) = err.downcast_ref::<zbus::Error>() {
        return anyhow::anyhow!("{message}");
    }
    err
}

async fn status() -> anyhow::Result<i32> {
    let reply = audit("Status", &()).await?;
    let json: String = reply.body().deserialize()?;
    let s: serde_json::Value = serde_json::from_str(&json)?;
    let purpose = s["purpose"].as_str().unwrap_or("?");
    println!("Purpose:            {purpose}");
    if purpose == "organization" {
        println!("Records:            {}", s["records"]);
        println!(
            "Central log server: {}",
            s["server"].as_str().unwrap_or("?")
        );
        println!("Not yet sent:       {}", s["waiting_for_server"]);
        println!("Kept for:           {} days", s["retention_days"]);
    } else {
        println!("Nothing is recorded on a personal computer.");
    }
    Ok(0)
}

async fn log(count: u32) -> anyhow::Result<i32> {
    let reply = audit("Recent", &(count,)).await?;
    let json: String = reply.body().deserialize()?;
    let records: Vec<serde_json::Value> = serde_json::from_str(&json)?;
    if records.is_empty() {
        println!("No records (personal computer, or nothing recorded yet).");
    }
    println!(
        "{:<6} {:<21} {:<10} {:<12} What",
        "#", "Time (UTC)", "User", "Category"
    );
    for r in records {
        println!(
            "{:<6} {:<21} {:<10} {:<12} {}",
            r["seq"],
            r["time"].as_str().unwrap_or(""),
            r["user"].as_str().unwrap_or(""),
            r["category"].as_str().unwrap_or(""),
            r["description"].as_str().unwrap_or("")
        );
    }
    Ok(0)
}

async fn verify() -> anyhow::Result<i32> {
    let reply = audit("Verify", &()).await?;
    let json: String = reply.body().deserialize()?;
    let integrity: Integrity = serde_json::from_str(&json)?;
    println!("Audit log: {}", integrity.describe());
    Ok(if integrity.is_intact() { 0 } else { 3 })
}

async fn purpose(new: Option<&str>) -> anyhow::Result<i32> {
    match new {
        None => {
            let conn = zbus::Connection::system().await?;
            let proxy = zbus::Proxy::new(&conn, BUS_NAME, AUDIT_PATH, AUDIT_INTERFACE).await?;
            let purpose: String = proxy.get_property("Purpose").await?;
            println!("This computer is for {purpose} use.");
        }
        Some(word) => {
            audit("SetPurpose", &(word,)).await?;
            println!("This computer is now for {word} use.");
        }
    }
    Ok(0)
}

/// Records one Terminal command (blueprint 7.4). Overlong commands are
/// shortened, so they are still recorded.
async fn record_command(command: &str) -> anyhow::Result<i32> {
    let command: String = command
        .chars()
        .take(meridian_audit::MAX_FIELD_CHARS)
        .collect();
    if command.trim().is_empty() {
        return Ok(0);
    }
    let client = meridian_audit::AuditClient::connect().await?;
    client
        .record(&meridian_audit::Event::TerminalCommand { command })
        .await?;
    Ok(0)
}

/// IT's administrator accounts (Milestone 16): on organization computers
/// only they are administrators.
async fn it_admin_cmd(args: &[&str]) -> anyhow::Result<i32> {
    match args {
        ["list"] => {
            let reply = audit("ItAdmins", &()).await?;
            let names: Vec<String> = reply.body().deserialize()?;
            if names.is_empty() {
                println!("No IT administrator accounts yet.");
            } else {
                println!("IT administrators: {}", names.join(", "));
            }
        }
        ["add", name] => {
            audit("SetItAdmin", &(name, true)).await?;
            println!("{name} is now an IT administrator (from their next sign-in).");
        }
        ["remove", name] => {
            audit("SetItAdmin", &(name, false)).await?;
            println!("{name} is no longer an IT administrator.");
        }
        _ => {
            eprintln!("usage: meridianctl it-admin list | add NAME | remove NAME");
            return Ok(2);
        }
    }
    Ok(0)
}

async fn auditor_cmd(args: &[&str]) -> anyhow::Result<i32> {
    match args {
        ["list"] => {
            let reply = audit("Auditors", &()).await?;
            let names: Vec<String> = reply.body().deserialize()?;
            if names.is_empty() {
                println!("No auditors yet: nobody can open the audit log.");
            } else {
                println!("Auditors: {}", names.join(", "));
            }
        }
        ["add", name] => {
            audit("SetAuditor", &(name, true)).await?;
            println!("{name} is now an auditor (from their next sign-in).");
        }
        ["remove", name] => {
            audit("SetAuditor", &(name, false)).await?;
            println!("{name} is no longer an auditor.");
        }
        _ => {
            eprintln!("usage: meridianctl auditor list | add NAME | remove NAME");
            return Ok(2);
        }
    }
    Ok(0)
}

async fn settings_cmd(args: &[&str]) -> anyhow::Result<i32> {
    match args {
        ["list"] => {
            let reply = settings("List", &()).await?;
            let json: String = reply.body().deserialize()?;
            let entries: Vec<serde_json::Value> = serde_json::from_str(&json)?;
            for e in entries {
                let mark = if e["locked"].as_bool() == Some(true) {
                    "  [Managed]".to_string()
                } else if let Some(limit) = e["limit"].as_i64() {
                    format!("  [at most {limit}]")
                } else {
                    String::new()
                };
                println!(
                    "{}.{} = {}  ({}){mark}",
                    e["section"].as_str().unwrap_or(""),
                    e["key"].as_str().unwrap_or(""),
                    e["value"].as_str().unwrap_or(""),
                    e["source"].as_str().unwrap_or("")
                );
            }
        }
        ["get", section, key] => {
            let reply = settings("Get", &(section, key)).await?;
            let (value, source, locked, limit): (String, String, bool, i64) =
                reply.body().deserialize()?;
            let mut line = format!("{value}  ({source})");
            if locked {
                line.push_str("  [Managed]");
            }
            if limit >= 0 {
                line.push_str(&format!("  [at most {limit}]"));
            }
            println!("{line}");
        }
        ["set", section, key, value] => {
            // Accept plain words for text settings: dark means "dark".
            let value = if meridian_value_ok(value) {
                value.to_string()
            } else {
                format!("{:?}", value)
            };
            settings("Set", &(section, key, value.as_str())).await?;
            println!("Saved.");
        }
        ["reset", section, key] => {
            settings("Reset", &(section, key)).await?;
            println!("Back to the default.");
        }
        _ => {
            eprintln!("{USAGE}");
            return Ok(2);
        }
    }
    Ok(0)
}

/// Is this already valid TOML (true, 5, "text", [..])?
fn meridian_value_ok(text: &str) -> bool {
    format!("value = {text}").parse::<toml::Table>().is_ok()
}

const REMOTE_PATH: &str = "/org/meridian/RemoteHelp";
const REMOTE_INTERFACE: &str = "org.meridian.RemoteHelp1";

async fn remote(
    method: &str,
    body: &(impl serde::Serialize + zbus::zvariant::DynamicType),
) -> anyhow::Result<zbus::message::Message> {
    let conn = zbus::Connection::system().await?;
    Ok(conn
        .call_method(
            Some(BUS_NAME),
            REMOTE_PATH,
            Some(REMOTE_INTERFACE),
            method,
            body,
        )
        .await?)
}

/// The pretend IT management system (D41), and a look at the session.
async fn remote_help_cmd(args: &[&str]) -> anyhow::Result<i32> {
    match args {
        ["request", rest @ ..] => {
            // Made-up defaults (D41); each can be given instead.
            let mut staff = "Sam Patel".to_string();
            let mut team = "IT Service Desk".to_string();
            let mut ticket = "IT-2041".to_string();
            let mut problem = "The printer on floor 2 does not print".to_string();
            let mut i = 0;
            while i < rest.len() {
                let value = rest
                    .get(i + 1)
                    .ok_or_else(|| anyhow::anyhow!("{} needs a value", rest[i]))?
                    .to_string();
                match rest[i] {
                    "--staff" => staff = value,
                    "--team" => team = value,
                    "--ticket" => ticket = value,
                    "--problem" => problem = value,
                    other => anyhow::bail!("unknown option {other}"),
                }
                i += 2;
            }
            remote(
                "Request",
                &(
                    staff.as_str(),
                    team.as_str(),
                    ticket.as_str(),
                    problem.as_str(),
                ),
            )
            .await?;
            println!("{staff} asked to see the screen (ticket {ticket}).");
            Ok(0)
        }
        ["control"] => {
            remote("RequestControl", &()).await?;
            println!("Asked to control the mouse and keyboard.");
            Ok(0)
        }
        ["end"] => {
            remote("EndByIt", &()).await?;
            println!("Remote help ended by IT.");
            Ok(0)
        }
        ["status"] => {
            let reply = remote("Status", &()).await?;
            let text: String = reply.body().deserialize()?;
            println!("{text}");
            Ok(0)
        }
        ["history"] => {
            let reply = remote("History", &()).await?;
            let lines: Vec<String> = reply.body().deserialize()?;
            for l in lines {
                println!("{l}");
            }
            Ok(0)
        }
        _ => {
            eprintln!("{USAGE}");
            Ok(2)
        }
    }
}

async fn run(args: &[&str]) -> anyhow::Result<i32> {
    match args {
        ["status"] => status().await,
        ["log"] => log(20).await,
        ["log", "--last", n] => {
            log(n
                .parse()
                .map_err(|_| anyhow::anyhow!("--last needs a number"))?)
            .await
        }
        ["verify"] => verify().await,
        ["purpose"] => purpose(None).await,
        ["purpose", word] => purpose(Some(word)).await,
        ["settings", rest @ ..] => settings_cmd(rest).await,
        ["auditor", rest @ ..] => auditor_cmd(rest).await,
        ["it-admin", rest @ ..] => it_admin_cmd(rest).await,
        ["remote-help", rest @ ..] => remote_help_cmd(rest).await,
        // Used by Terminal's shell settings on organization computers.
        ["record-command", command] => record_command(command).await,
        _ => {
            eprintln!("{USAGE}");
            Ok(2)
        }
    }
}

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let args: Vec<&str> = args.iter().map(String::as_str).collect();
    let result = tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .build()
        .map_err(anyhow::Error::from)
        .and_then(|rt| rt.block_on(run(&args)));
    match result {
        Ok(code) => std::process::exit(code),
        Err(err) => {
            eprintln!("meridianctl: {:#}", plain(err));
            std::process::exit(1);
        }
    }
}
