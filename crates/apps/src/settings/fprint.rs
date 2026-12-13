//! Adding and removing fingerprints (Milestone 16, decision D51), for
//! Settings → Account. Talks to fprintd, the standard fingerprint service,
//! over the system bus. fprintd itself may ask for the person's password
//! first (through Meridian's password prompt).

use futures_util::StreamExt;
use meridian_config::words::{t, tf};
use zbus::zvariant::OwnedObjectPath;

const FPRINT: &str = "net.reactivated.Fprint";
const MANAGER_PATH: &str = "/net/reactivated/Fprint/Manager";
const MANAGER: &str = "net.reactivated.Fprint.Manager";
const DEVICE: &str = "net.reactivated.Fprint.Device";

/// One step while adding a fingerprint.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Step {
    /// Touch the reader (again); how many touches so far.
    Touch(u32),
    /// The touch didn't count; why, in plain words.
    Retry(String),
    /// The fingerprint is saved.
    Done,
    /// It failed; why.
    Failed(String),
}

/// fprintd's word for one enrolling result, as a step. `touches` counts
/// the touches that worked so far.
pub fn step_for(result: &str, done: bool, touches: u32) -> Step {
    match (result, done) {
        ("enroll-completed", _) => Step::Done,
        ("enroll-stage-passed", _) => Step::Touch(touches + 1),
        ("enroll-retry-scan", false) => Step::Retry(t("Touch the reader again.").into()),
        ("enroll-swipe-too-short", false) => Step::Retry(t("Swipe a little slower.").into()),
        ("enroll-finger-not-centered", false) => {
            Step::Retry(t("Put your finger in the middle of the reader.").into())
        }
        ("enroll-remove-and-retry", false) => {
            Step::Retry(t("Lift your finger and try again.").into())
        }
        ("enroll-duplicate", _) => Step::Failed(t("This finger is already added.").into()),
        ("enroll-data-full", _) => Step::Failed(t("The reader is full.").into()),
        ("enroll-disconnected", _) => Step::Failed(t("The reader was disconnected.").into()),
        (_, _) => Step::Failed(t("The fingerprint could not be added. Please try again.").into()),
    }
}

async fn device(conn: &zbus::Connection) -> zbus::Result<zbus::Proxy<'static>> {
    let path: OwnedObjectPath = conn
        .call_method(
            Some(FPRINT),
            MANAGER_PATH,
            Some(MANAGER),
            "GetDefaultDevice",
            &(),
        )
        .await?
        .body()
        .deserialize()?;
    zbus::Proxy::new(conn, FPRINT, path, DEVICE).await
}

/// How many fingers `user` has added; None when there is no reader.
pub async fn enrolled(user: &str) -> Option<usize> {
    let conn = zbus::Connection::system().await.ok()?;
    let dev = device(&conn).await.ok()?;
    // "No enrolled prints" is an error from fprintd: none then.
    Some(
        dev.call::<_, _, Vec<String>>("ListEnrolledFingers", &(user,))
            .await
            .map(|f| f.len())
            .unwrap_or(0),
    )
}

/// Removes all of `user`'s fingerprints.
pub async fn remove_all(user: String) -> Result<(), String> {
    let conn = zbus::Connection::system()
        .await
        .map_err(|e| e.to_string())?;
    let dev = device(&conn).await.map_err(|e| e.to_string())?;
    dev.call::<_, _, ()>("Claim", &(user.as_str(),))
        .await
        .map_err(|e| e.to_string())?;
    let result = dev
        .call::<_, _, ()>("DeleteEnrolledFingers2", &())
        .await
        .map_err(|e| e.to_string());
    let _ = dev.call::<_, _, ()>("Release", &()).await;
    result
}

/// Adds the right index finger (or the next free finger) for `user`,
/// reporting each step.
pub fn enroll(user: String) -> impl futures_util::Stream<Item = Step> {
    iced::stream::channel(8, async move |mut out| {
        use futures_util::SinkExt;
        let fail =
            |e: zbus::Error| Step::Failed(tf("The reader could not be used: {e}", &[("e", &e)]));
        let result: Result<(), Step> = async {
            let conn = zbus::Connection::system().await.map_err(fail)?;
            let dev = device(&conn).await.map_err(fail)?;
            let mut status = dev.receive_signal("EnrollStatus").await.map_err(fail)?;
            dev.call::<_, _, ()>("Claim", &(user.as_str(),))
                .await
                .map_err(fail)?;
            let taken: Vec<String> = dev
                .call("ListEnrolledFingers", &(user.as_str(),))
                .await
                .unwrap_or_default();
            let finger = [
                "right-index-finger",
                "left-index-finger",
                "right-thumb",
                "left-thumb",
                "right-middle-finger",
                "left-middle-finger",
            ]
            .into_iter()
            .find(|f| !taken.iter().any(|t| t == f))
            .unwrap_or("right-index-finger");
            if let Err(e) = dev.call::<_, _, ()>("EnrollStart", &(finger,)).await {
                let _ = dev.call::<_, _, ()>("Release", &()).await;
                return Err(fail(e));
            }
            let _ = out.send(Step::Touch(0)).await;
            let mut touches = 0;
            while let Some(signal) = status.next().await {
                let Ok((result, done)) = signal.body().deserialize::<(String, bool)>() else {
                    continue;
                };
                let step = step_for(&result, done, touches);
                if let Step::Touch(n) = step {
                    touches = n;
                }
                let finished = matches!(step, Step::Done | Step::Failed(_)) || done;
                let _ = out.send(step).await;
                if finished {
                    break;
                }
            }
            let _ = dev.call::<_, _, ()>("EnrollStop", &()).await;
            let _ = dev.call::<_, _, ()>("Release", &()).await;
            Ok(())
        }
        .await;
        if let Err(step) = result {
            let _ = out.send(step).await;
        }
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn fprintd_words_become_steps() {
        assert_eq!(step_for("enroll-stage-passed", false, 2), Step::Touch(3));
        assert_eq!(step_for("enroll-completed", true, 4), Step::Done);
        assert!(matches!(
            step_for("enroll-retry-scan", false, 1),
            Step::Retry(_)
        ));
        assert!(matches!(
            step_for("enroll-failed", true, 1),
            Step::Failed(_)
        ));
        assert!(matches!(
            step_for("enroll-duplicate", true, 0),
            Step::Failed(_)
        ));
    }
}
