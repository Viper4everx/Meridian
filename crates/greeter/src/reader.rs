//! Is there a fingerprint reader? (Milestone 16.) Asks fprintd, the
//! standard fingerprint service, over the system bus. The "Use fingerprint"
//! button only shows when there is one.

const FPRINT: &str = "net.reactivated.Fprint";
const MANAGER_PATH: &str = "/net/reactivated/Fprint/Manager";
const MANAGER: &str = "net.reactivated.Fprint.Manager";

pub async fn present() -> bool {
    let Ok(conn) = zbus::Connection::system().await else {
        return false;
    };
    let devices: Result<Vec<zbus::zvariant::OwnedObjectPath>, _> = async {
        conn.call_method(Some(FPRINT), MANAGER_PATH, Some(MANAGER), "GetDevices", &())
            .await?
            .body()
            .deserialize()
    }
    .await
    .map_err(|e: zbus::Error| e);
    devices.is_ok_and(|d| !d.is_empty())
}
