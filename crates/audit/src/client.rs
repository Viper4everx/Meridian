//! Sending events to the audit log, for other Meridian programs.
//!
//! The daemon finds out who is sending (user and program) from the system,
//! so callers only say what happened. On a personal computer the daemon
//! drops events without storing them; callers do not need to check.

use crate::Event;

/// The daemon's name on the system bus.
pub const BUS_NAME: &str = "org.meridian.Daemon";
/// The audit log object.
pub const AUDIT_PATH: &str = "/org/meridian/Audit";
/// Its interface.
pub const AUDIT_INTERFACE: &str = "org.meridian.Audit1";

/// The settings service's name on the session bus.
pub const SETTINGS_BUS_NAME: &str = "org.meridian.Settings";
pub const SETTINGS_PATH: &str = "/org/meridian/Settings";
pub const SETTINGS_INTERFACE: &str = "org.meridian.Settings1";

#[derive(Debug, thiserror::Error)]
pub enum ClientError {
    #[error("could not reach the audit service: {0}")]
    Bus(#[from] zbus::Error),
    #[error("could not start: {0}")]
    Runtime(std::io::Error),
}

/// A connection to the audit service.
#[derive(Debug, Clone)]
pub struct AuditClient {
    connection: zbus::Connection,
}

impl AuditClient {
    /// Connects to the system bus.
    pub async fn connect() -> Result<Self, ClientError> {
        Ok(Self {
            connection: zbus::Connection::system().await?,
        })
    }

    /// Records one event. Returns once the daemon has it on disk (or has
    /// dropped it, on a personal computer).
    pub async fn record(&self, event: &Event) -> Result<(), ClientError> {
        self.connection
            .call_method(
                Some(BUS_NAME),
                AUDIT_PATH,
                Some(AUDIT_INTERFACE),
                "Record",
                &(event.to_json(),),
            )
            .await?;
        Ok(())
    }
}

/// Records one event from a program that has no async runtime of its own
/// (for example `meridian-session`). Failures are returned, not hidden, so
/// the caller can log them; they should never stop the caller.
pub fn record_blocking(event: &Event) -> Result<(), ClientError> {
    let runtime = tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .build()
        .map_err(ClientError::Runtime)?;
    runtime.block_on(async {
        let client = AuditClient::connect().await?;
        client.record(event).await
    })
}
