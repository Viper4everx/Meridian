//! Computers finding each other on the home network (Milestone 17, part 2),
//! with the standard local-network announcements (mDNS, "Bonjour"), so
//! nothing has to be set up on the router.
//!
//! Each computer announces `_amana-chat._tcp` with:
//! - `net`: its network's short id (so different home networks don't mix),
//! - `pairing=1` while it shows a code (then on the pairing port).

use std::net::SocketAddr;

use mdns_sd::{ServiceDaemon, ServiceEvent, ServiceInfo};

use crate::network::{CHAT_PORT, PAIRING_PORT, SERVICE};

/// A computer seen on the local network.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Found {
    pub computer: String,
    pub net: String,
    pub pairing: bool,
    pub addrs: Vec<SocketAddr>,
}

pub fn start() -> Result<ServiceDaemon, mdns_sd::Error> {
    ServiceDaemon::new()
}

/// Announces this computer. Returns the name to withdraw it with.
pub fn announce(
    daemon: &ServiceDaemon,
    computer: &str,
    net: &str,
    pairing: bool,
) -> Result<String, mdns_sd::Error> {
    let instance = if pairing {
        format!("pair-{computer}")
    } else {
        computer.to_string()
    };
    let port = if pairing { PAIRING_PORT } else { CHAT_PORT };
    let pairing_flag = if pairing { "1" } else { "0" };
    let props = [
        ("net", net),
        ("computer", computer),
        ("pairing", pairing_flag),
    ];
    let info = ServiceInfo::new(
        SERVICE,
        &instance,
        &format!("{computer}.local."),
        "",
        port,
        &props[..],
    )?
    .enable_addr_auto();
    let fullname = info.get_fullname().to_string();
    daemon.register(info)?;
    Ok(fullname)
}

pub fn withdraw(daemon: &ServiceDaemon, fullname: &str) {
    let _ = daemon.unregister(fullname);
}

/// What an announcement says, if it is one of ours.
pub fn found(info: &ServiceInfo) -> Option<Found> {
    let computer = info.get_property_val_str("computer")?.to_string();
    let net = info.get_property_val_str("net").unwrap_or("").to_string();
    let pairing = info.get_property_val_str("pairing") == Some("1");
    let addrs = info
        .get_addresses()
        .iter()
        .map(|ip| SocketAddr::new(*ip, info.get_port()))
        .collect();
    Some(Found {
        computer,
        net,
        pairing,
        addrs,
    })
}

/// Starts watching for announcements; call [`next`] to read them.
pub fn watch(daemon: &ServiceDaemon) -> Result<mdns_sd::Receiver<ServiceEvent>, mdns_sd::Error> {
    daemon.browse(SERVICE)
}

/// The next computer seen (or None after `timeout`).
pub fn next(
    events: &mdns_sd::Receiver<ServiceEvent>,
    timeout: std::time::Duration,
) -> Option<Found> {
    let until = std::time::Instant::now() + timeout;
    loop {
        let left = until.checked_duration_since(std::time::Instant::now())?;
        match events.recv_timeout(left) {
            Ok(ServiceEvent::ServiceResolved(info)) => {
                if let Some(f) = found(&info) {
                    return Some(f);
                }
            }
            Ok(_) => {}
            Err(_) => return None,
        }
    }
}
