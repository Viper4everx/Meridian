//! The firewall switch (Milestone 16, decision D50), on the system bus as
//! `org.meridian.Firewall1` at `/org/meridian/Firewall`.
//!
//! The rules themselves are in `/etc/nftables.conf` (Meridian's file, see
//! `system/firewall/`), loaded by the standard `nftables.service`. This
//! service only turns that on or off:
//!
//! - **Turning it on** is always allowed (it only makes the computer safer).
//! - **Turning it off** needs the administrator password every time, and is
//!   refused on organization computers.
//! - On organization computers the firewall is switched back on when this
//!   service starts, in case someone turned it off by hand.
//!
//! Rust concept: the changes are asked of systemd itself over D-Bus (not by
//! running `systemctl`), because this service may not write to `/etc`
//! (its sandbox, `ProtectSystem=strict`); systemd does the writing.

use tracing::{info, warn};
use zbus::message::Header;

use crate::caller::{authorize, identify};
use crate::system::Audit;

pub const PATH: &str = "/org/meridian/Firewall";
const ACTION_FIREWALL: &str = "org.meridian.firewall.manage";
const UNIT: &str = "nftables.service";

const SYSTEMD: &str = "org.freedesktop.systemd1";
const SYSTEMD_PATH: &str = "/org/freedesktop/systemd1";
const MANAGER: &str = "org.freedesktop.systemd1.Manager";

/// What may happen when someone flips the switch.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Rule {
    /// Go ahead.
    Allow,
    /// Ask for the administrator password first.
    AskAdministrator,
    /// Not allowed on this computer.
    Refuse,
}

/// Who may turn the firewall on or off (D50).
pub fn rule(organization: bool, turn_on: bool) -> Rule {
    match (turn_on, organization) {
        (true, _) => Rule::Allow,
        (false, true) => Rule::Refuse,
        (false, false) => Rule::AskAdministrator,
    }
}

fn failed(e: impl std::fmt::Display) -> zbus::fdo::Error {
    zbus::fdo::Error::Failed(e.to_string())
}

/// Whether the firewall rules are loaded right now.
pub async fn is_on(conn: &zbus::Connection) -> bool {
    let unit: zbus::zvariant::OwnedObjectPath = match conn
        .call_method(
            Some(SYSTEMD),
            SYSTEMD_PATH,
            Some(MANAGER),
            "LoadUnit",
            &(UNIT,),
        )
        .await
        .and_then(|r| r.body().deserialize())
    {
        Ok(path) => path,
        Err(_) => return false,
    };
    let Ok(proxy) = zbus::Proxy::new(conn, SYSTEMD, unit, "org.freedesktop.systemd1.Unit").await
    else {
        return false;
    };
    proxy
        .get_property::<String>("ActiveState")
        .await
        .map(|s| s == "active")
        .unwrap_or(false)
}

/// Turns the firewall on (now and at every start) or off.
async fn switch(conn: &zbus::Connection, on: bool) -> zbus::fdo::Result<()> {
    let units = vec![UNIT];
    if on {
        // (runtime only: no; replace existing links: yes)
        conn.call_method(
            Some(SYSTEMD),
            SYSTEMD_PATH,
            Some(MANAGER),
            "EnableUnitFiles",
            &(units, false, true),
        )
        .await
        .map_err(failed)?;
        conn.call_method(Some(SYSTEMD), SYSTEMD_PATH, Some(MANAGER), "Reload", &())
            .await
            .map_err(failed)?;
        conn.call_method(
            Some(SYSTEMD),
            SYSTEMD_PATH,
            Some(MANAGER),
            "RestartUnit",
            &(UNIT, "replace"),
        )
        .await
        .map_err(failed)?;
    } else {
        conn.call_method(
            Some(SYSTEMD),
            SYSTEMD_PATH,
            Some(MANAGER),
            "DisableUnitFiles",
            &(units, false),
        )
        .await
        .map_err(failed)?;
        conn.call_method(
            Some(SYSTEMD),
            SYSTEMD_PATH,
            Some(MANAGER),
            "StopUnit",
            &(UNIT, "replace"),
        )
        .await
        .map_err(failed)?;
    }
    Ok(())
}

pub struct FirewallService {
    audit: Audit,
}

impl FirewallService {
    pub fn new(audit: Audit) -> Self {
        Self { audit }
    }
}

#[zbus::interface(name = "org.meridian.Firewall1")]
impl FirewallService {
    /// Whether the firewall is on. Anyone may ask.
    #[zbus(property)]
    async fn enabled(&self, #[zbus(connection)] conn: &zbus::Connection) -> bool {
        is_on(conn).await
    }

    /// Whether people may turn it off here (false on organization
    /// computers). Anyone may ask.
    #[zbus(property)]
    async fn can_turn_off(&self) -> bool {
        !self.audit.is_organization().await
    }

    /// Turns the firewall on or off; see the rules at the top of this file.
    async fn set_enabled(
        &self,
        on: bool,
        #[zbus(connection)] conn: &zbus::Connection,
        #[zbus(header)] header: Header<'_>,
    ) -> zbus::fdo::Result<()> {
        let caller = identify(conn, &header).await?;
        match rule(self.audit.is_organization().await, on) {
            Rule::Allow => {}
            Rule::AskAdministrator => authorize(conn, &caller, ACTION_FIREWALL).await?,
            Rule::Refuse => {
                return Err(zbus::fdo::Error::AccessDenied(
                    "the firewall stays on on organization computers".into(),
                ))
            }
        }
        switch(conn, on).await?;
        info!(user = %caller.user, on, "firewall switched");
        Ok(())
    }
}

/// On organization computers, makes sure the firewall is on (D50).
pub async fn keep_on_for_organization(conn: zbus::Connection, audit: Audit) {
    if audit.is_organization().await && !is_on(&conn).await {
        match switch(&conn, true).await {
            Ok(()) => info!("firewall switched back on (organization computer)"),
            Err(e) => warn!(%e, "could not switch the firewall on"),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn who_may_switch() {
        // Turning on: always.
        assert_eq!(rule(false, true), Rule::Allow);
        assert_eq!(rule(true, true), Rule::Allow);
        // Turning off: the administrator password at home, never at work.
        assert_eq!(rule(false, false), Rule::AskAdministrator);
        assert_eq!(rule(true, false), Rule::Refuse);
    }

    /// The rules file Meridian ships says what D50 says.
    #[test]
    fn rules_file_blocks_incoming_and_allows_outgoing() {
        let rules = include_str!("../../../system/firewall/nftables.conf");
        assert!(rules.contains("hook input priority filter; policy drop;"));
        assert!(rules.contains("hook forward priority filter; policy drop;"));
        assert!(rules.contains("hook output priority filter; policy accept;"));
        assert!(rules.contains("ct state established,related accept"));
        assert!(rules.contains("include \"/etc/meridian/firewall.d/*.nft\""));
    }
}
