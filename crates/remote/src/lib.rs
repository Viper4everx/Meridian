//! Remote help, consent first (blueprint section 8, Milestone 13, decision
//! D41): the rules for one session, as a **state machine**, a fixed list of
//! situations ([`Phase`]) and the only allowed ways to move between them
//! ([`Action`]). The service in meridian-daemon holds one [`RemoteHelp`] for
//! the computer and feeds it actions; the screens show its [`Status`].
//!
//! Time is passed in (seconds since 1970), so the rules are tested without
//! waiting, and nothing here reads a clock.

use serde::{Deserialize, Serialize};

/// How long a request waits for an answer before it declines itself
/// (blueprint: "auto-decline after 60 seconds").
pub const ANSWER_SECS: u64 = 60;

/// Who is asking and why, as the management system sends it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Request {
    /// The IT staff member, for example "Sam Patel".
    pub staff: String,
    /// Their team, for example "IT Service Desk".
    pub team: String,
    pub ticket: String,
    /// The problem, in the ticket's words.
    pub problem: String,
}

/// Where a session is.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum Phase {
    /// No session.
    Idle,
    /// IT asked to see the screen; waiting for your answer.
    AskingToView,
    /// IT sees the screen (orange).
    Viewing,
    /// IT, while viewing, asked to control the mouse and keyboard.
    AskingToControl,
    /// IT sees the screen and controls the mouse and keyboard (red).
    Controlling,
    /// You hid your screen: IT sees nothing and can do nothing (grey).
    Paused,
}

impl Phase {
    /// Whether IT can see the screen now.
    pub fn sees(self) -> bool {
        matches!(
            self,
            Phase::Viewing | Phase::AskingToControl | Phase::Controlling
        )
    }

    /// Whether IT can use the mouse and keyboard now.
    pub fn controls(self) -> bool {
        self == Phase::Controlling
    }
}

/// The colours of the pill and the frame around the screen.
pub const ORANGE: (u8, u8, u8) = (0xF0, 0x8C, 0x2E);
pub const RED: (u8, u8, u8) = (0xE5, 0x48, 0x4D);
pub const GREY: (u8, u8, u8) = (0x8A, 0x8F, 0x98);

/// How a phase is shown: the top bar pill's words and colour, and whether
/// the frame around the screen is dashed (blueprint: orange while viewing,
/// red while controlling, grey dashed while paused).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Indicator {
    pub label: &'static str,
    pub rgb: (u8, u8, u8),
    pub dashed: bool,
}

impl Phase {
    /// The pill and frame for this phase; None when nothing is shown (no
    /// session, or IT is still only asking).
    pub fn indicator(self) -> Option<Indicator> {
        match self {
            Phase::Idle | Phase::AskingToView => None,
            Phase::Viewing | Phase::AskingToControl => Some(Indicator {
                label: "IT is viewing",
                rgb: ORANGE,
                dashed: false,
            }),
            Phase::Controlling => Some(Indicator {
                label: "IT is controlling",
                rgb: RED,
                dashed: false,
            }),
            Phase::Paused => Some(Indicator {
                label: "Screen hidden",
                rgb: GREY,
                dashed: true,
            }),
        }
    }
}

/// Who ended a session.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum By {
    You,
    It,
}

/// Something that happens to a session.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Action {
    /// The management system: IT asks to see the screen.
    RequestView(Request),
    /// The management system: IT asks to control (only while viewing).
    RequestControl,
    /// You: yes to the open question.
    Allow,
    /// You: no to the open question.
    Decline,
    /// You: IT stops controlling, keeps viewing.
    TakeBackControl,
    /// You: hide the screen.
    Pause,
    /// You: show the screen again (viewing only).
    Resume,
    /// You or IT: the session ends.
    End(By),
}

/// Why an action was refused.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum Refused {
    #[error("there is already a remote help session")]
    Busy,
    #[error("there is no remote help session")]
    NoSession,
    #[error("that isn't possible right now")]
    NotNow,
    #[error("a request needs the IT staff member's name and a ticket number")]
    Incomplete,
}

/// How a finished session went.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum Outcome {
    /// You allowed viewing; the session later ended.
    Completed,
    Declined,
    /// Nobody answered within 60 seconds.
    DeclinedAutomatically,
}

/// What is kept after a session (the summary, and Settings → Security).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Summary {
    pub request: Request,
    pub outcome: Outcome,
    /// When IT asked, and when it ended (seconds since 1970).
    pub asked: u64,
    pub ended: u64,
    /// Seconds IT could see the screen (including while controlling).
    pub viewed: u64,
    /// Seconds IT controlled the mouse and keyboard.
    pub controlled: u64,
    /// Seconds the screen was hidden.
    pub paused: u64,
    /// Who ended it (None if it was declined).
    pub ended_by: Option<By>,
}

/// What the screens show (sent as JSON by the service).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Status {
    pub phase: Phase,
    pub request: Option<Request>,
    /// Seconds left to answer the open question.
    pub answer_left: Option<u64>,
    /// Seconds since viewing started (the panel's timer).
    pub elapsed: u64,
    /// The session that just finished, until its summary is closed.
    pub summary: Option<Summary>,
}

/// One line for the audit log (never anything shown on the screen).
pub type Record = String;

#[derive(Debug, Clone)]
struct Session {
    request: Request,
    phase: Phase,
    asked: u64,
    /// When the open question was asked.
    question_at: u64,
    /// When viewing first started.
    started: Option<u64>,
    /// When the current phase began.
    since: u64,
    viewed: u64,
    controlled: u64,
    paused: u64,
}

/// The computer's remote help: no session, or one.
#[derive(Debug, Clone, Default)]
pub struct RemoteHelp {
    session: Option<Session>,
    /// The last finished session, until its summary is closed.
    finished: Option<Summary>,
}

fn who(r: &Request) -> String {
    format!("{} ({}), ticket {}", r.staff, r.team, r.ticket)
}

impl Session {
    /// Adds the time spent in the current phase to the totals.
    fn settle(&mut self, now: u64) {
        let spent = now.saturating_sub(self.since);
        if self.phase.sees() {
            self.viewed += spent;
        }
        if self.phase.controls() {
            self.controlled += spent;
        }
        if self.phase == Phase::Paused {
            self.paused += spent;
        }
        self.since = now;
    }

    fn enter(&mut self, phase: Phase, now: u64) {
        self.settle(now);
        self.phase = phase;
        if phase == Phase::AskingToControl {
            self.question_at = now;
        }
        if phase.sees() && self.started.is_none() {
            self.started = Some(now);
        }
    }

    fn summary(&self, outcome: Outcome, ended: u64, by: Option<By>) -> Summary {
        Summary {
            request: self.request.clone(),
            outcome,
            asked: self.asked,
            ended,
            viewed: self.viewed,
            controlled: self.controlled,
            paused: self.paused,
            ended_by: by,
        }
    }
}

impl RemoteHelp {
    pub fn phase(&self) -> Phase {
        self.session.as_ref().map_or(Phase::Idle, |s| s.phase)
    }

    /// What the screens show at `now`.
    pub fn status(&self, now: u64) -> Status {
        let s = self.session.as_ref();
        Status {
            phase: self.phase(),
            request: s.map(|s| s.request.clone()),
            answer_left: s
                .filter(|s| matches!(s.phase, Phase::AskingToView | Phase::AskingToControl))
                .map(|s| ANSWER_SECS.saturating_sub(now.saturating_sub(s.question_at))),
            elapsed: s
                .and_then(|s| s.started)
                .map_or(0, |t| now.saturating_sub(t)),
            summary: self.finished.clone(),
        }
    }

    /// The summary has been seen: it is no longer shown.
    pub fn close_summary(&mut self) {
        self.finished = None;
    }

    /// Applies an action at `now`. Returns the audit records it causes and,
    /// when a session finished, its summary (to keep in the history).
    pub fn apply(
        &mut self,
        action: Action,
        now: u64,
    ) -> Result<(Vec<Record>, Option<Summary>), Refused> {
        use Phase::*;
        if let Action::RequestView(request) = action {
            if self.session.is_some() {
                return Err(Refused::Busy);
            }
            if request.staff.trim().is_empty() || request.ticket.trim().is_empty() {
                return Err(Refused::Incomplete);
            }
            let line = format!("{} asked to see the screen", who(&request));
            self.finished = None;
            self.session = Some(Session {
                request,
                phase: AskingToView,
                asked: now,
                question_at: now,
                started: None,
                since: now,
                viewed: 0,
                controlled: 0,
                paused: 0,
            });
            return Ok((vec![line], None));
        }
        let s = self.session.as_mut().ok_or(Refused::NoSession)?;
        let name = who(&s.request);
        let (records, end): (Vec<Record>, Option<(Outcome, Option<By>)>) = match (s.phase, action) {
            (AskingToView, Action::Allow) => {
                s.enter(Viewing, now);
                (vec![format!("Viewing allowed for {name}")], None)
            }
            (AskingToView, Action::Decline) => (
                vec![format!("Viewing declined for {name}")],
                Some((Outcome::Declined, None)),
            ),
            (Viewing, Action::RequestControl) => {
                s.enter(AskingToControl, now);
                (
                    vec![format!("{name} asked to control the mouse and keyboard")],
                    None,
                )
            }
            (AskingToControl, Action::Allow) => {
                s.enter(Controlling, now);
                (vec![format!("Control allowed for {name}")], None)
            }
            (AskingToControl, Action::Decline) => {
                s.enter(Viewing, now);
                (
                    vec![format!("Control declined for {name}; viewing goes on")],
                    None,
                )
            }
            (Controlling, Action::TakeBackControl) => {
                s.enter(Viewing, now);
                (vec![format!("Control taken back from {name}")], None)
            }
            (Viewing | AskingToControl | Controlling, Action::Pause) => {
                s.enter(Paused, now);
                (vec![format!("Screen hidden from {name}")], None)
            }
            // After a pause IT sees the screen again, but has to ask again
            // to control it (D41).
            (Paused, Action::Resume) => {
                s.enter(Viewing, now);
                (vec![format!("Screen shown again to {name}")], None)
            }
            (AskingToView, Action::End(By::It)) => (
                vec![format!("{name} withdrew the request")],
                Some((Outcome::Declined, Some(By::It))),
            ),
            (Viewing | AskingToControl | Controlling | Paused, Action::End(by)) => {
                s.settle(now);
                let who_ended = match by {
                    By::You => "you",
                    By::It => "IT",
                };
                (
                    vec![format!(
                        "Session with {name} ended by {who_ended} (viewed {}, controlled {})",
                        duration(s.viewed),
                        duration(s.controlled)
                    )],
                    Some((Outcome::Completed, Some(by))),
                )
            }
            _ => return Err(Refused::NotNow),
        };
        // The summary is made while the session is still borrowed as `s`;
        // only after that is the session itself dropped.
        let summary = end.map(|(outcome, by)| s.summary(outcome, now, by));
        if let Some(done) = &summary {
            self.session = None;
            self.finished = Some(done.clone());
        }
        Ok((records, summary))
    }

    /// Declines an unanswered question after 60 seconds. Call it every
    /// second or so.
    pub fn tick(&mut self, now: u64) -> (Vec<Record>, Option<Summary>) {
        let Some(s) = self.session.as_mut() else {
            return (Vec::new(), None);
        };
        if now.saturating_sub(s.question_at) < ANSWER_SECS {
            return (Vec::new(), None);
        }
        let name = who(&s.request);
        match s.phase {
            Phase::AskingToView => {
                let summary = s.summary(Outcome::DeclinedAutomatically, now, None);
                self.session = None;
                self.finished = Some(summary.clone());
                (
                    vec![format!(
                        "Viewing declined automatically for {name} (no answer in 60 seconds)"
                    )],
                    Some(summary),
                )
            }
            Phase::AskingToControl => {
                s.enter(Phase::Viewing, now);
                (
                    vec![format!(
                        "Control declined automatically for {name} (no answer in 60 seconds); viewing goes on"
                    )],
                    None,
                )
            }
            _ => (Vec::new(), None),
        }
    }
}

/// A duration for people: "45 seconds", "3 minutes", "1 hour 5 minutes".
pub fn duration(secs: u64) -> String {
    let plural = |n: u64, one: &str| {
        if n == 1 {
            format!("1 {one}")
        } else {
            format!("{n} {one}s")
        }
    };
    if secs < 60 {
        return plural(secs, "second");
    }
    let minutes = secs / 60;
    if minutes < 60 {
        return plural(minutes, "minute");
    }
    let hours = minutes / 60;
    let rest = minutes % 60;
    if rest == 0 {
        plural(hours, "hour")
    } else {
        format!("{} {}", plural(hours, "hour"), plural(rest, "minute"))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn request() -> Request {
        Request {
            staff: "Sam Patel".into(),
            team: "IT Service Desk".into(),
            ticket: "IT-2041".into(),
            problem: "The printer on floor 2 does not print".into(),
        }
    }

    fn asked() -> RemoteHelp {
        let mut r = RemoteHelp::default();
        r.apply(Action::RequestView(request()), 1000)
            .unwrap_or_else(|e| panic!("{e}"));
        r
    }

    fn ok(r: &mut RemoteHelp, a: Action, now: u64) -> (Vec<Record>, Option<Summary>) {
        r.apply(a, now).unwrap_or_else(|e| panic!("{e}"))
    }

    #[test]
    fn a_whole_session() {
        let mut r = asked();
        assert_eq!(r.phase(), Phase::AskingToView);
        assert_eq!(r.status(1010).answer_left, Some(50));
        ok(&mut r, Action::Allow, 1010);
        assert_eq!(r.phase(), Phase::Viewing);
        ok(&mut r, Action::RequestControl, 1070);
        assert_eq!(r.phase(), Phase::AskingToControl);
        assert!(r.phase().sees() && !r.phase().controls());
        ok(&mut r, Action::Allow, 1080);
        assert!(r.phase().controls());
        ok(&mut r, Action::TakeBackControl, 1200);
        assert_eq!(r.phase(), Phase::Viewing);
        assert_eq!(r.status(1250).elapsed, 240);
        let (records, summary) = ok(&mut r, Action::End(By::You), 1310);
        let s = summary.unwrap_or_else(|| panic!());
        assert_eq!(s.outcome, Outcome::Completed);
        assert_eq!((s.viewed, s.controlled, s.paused), (300, 120, 0));
        assert_eq!(s.ended_by, Some(By::You));
        assert!(records[0].contains("viewed 5 minutes, controlled 2 minutes"));
        assert_eq!(r.phase(), Phase::Idle);
        // The summary stays on screen until it is closed.
        assert_eq!(r.status(1320).summary, Some(s));
        r.close_summary();
        assert_eq!(r.status(1320).summary, None);
    }

    #[test]
    fn declining_and_the_sixty_seconds() {
        let mut r = asked();
        let (_, s) = ok(&mut r, Action::Decline, 1005);
        assert_eq!(s.map(|s| s.outcome), Some(Outcome::Declined));
        assert_eq!(r.phase(), Phase::Idle);

        let mut r = asked();
        assert_eq!(r.tick(1059), (Vec::new(), None), "59 seconds: still asking");
        let (records, s) = r.tick(1060);
        assert!(records[0].contains("declined automatically"));
        assert_eq!(s.map(|s| s.outcome), Some(Outcome::DeclinedAutomatically));
        assert_eq!(r.phase(), Phase::Idle);

        // The control question has its own 60 seconds; viewing goes on.
        let mut r = asked();
        ok(&mut r, Action::Allow, 1000);
        ok(&mut r, Action::RequestControl, 2000);
        assert_eq!(r.status(2030).answer_left, Some(30));
        r.tick(2060);
        assert_eq!(r.phase(), Phase::Viewing);
        ok(&mut r, Action::RequestControl, 2100);
        ok(&mut r, Action::Decline, 2101);
        assert_eq!(r.phase(), Phase::Viewing);
    }

    #[test]
    fn pause_hides_and_resume_shows_without_control() {
        let mut r = asked();
        ok(&mut r, Action::Allow, 1000);
        ok(&mut r, Action::RequestControl, 1010);
        ok(&mut r, Action::Allow, 1020);
        ok(&mut r, Action::Pause, 1080);
        assert_eq!(r.phase(), Phase::Paused);
        assert!(!r.phase().sees() && !r.phase().controls());
        assert_eq!(r.apply(Action::RequestControl, 1090), Err(Refused::NotNow));
        ok(&mut r, Action::Resume, 1140);
        assert_eq!(r.phase(), Phase::Viewing, "control has to be asked again");
        let (_, s) = ok(&mut r, Action::End(By::It), 1200);
        let s = s.unwrap_or_else(|| panic!());
        assert_eq!((s.viewed, s.controlled, s.paused), (140, 60, 60));
        assert_eq!(s.ended_by, Some(By::It));
    }

    #[test]
    fn what_is_refused() {
        let mut r = RemoteHelp::default();
        assert_eq!(r.apply(Action::Allow, 1), Err(Refused::NoSession));
        let mut empty = request();
        empty.ticket = " ".into();
        assert_eq!(
            r.apply(Action::RequestView(empty), 1),
            Err(Refused::Incomplete)
        );
        let mut r = asked();
        assert_eq!(
            r.apply(Action::RequestView(request()), 2),
            Err(Refused::Busy)
        );
        // Control only while viewing; nothing to take back or resume yet.
        assert_eq!(r.apply(Action::RequestControl, 2), Err(Refused::NotNow));
        assert_eq!(r.apply(Action::TakeBackControl, 2), Err(Refused::NotNow));
        assert_eq!(r.apply(Action::Resume, 2), Err(Refused::NotNow));
        assert_eq!(r.apply(Action::Pause, 2), Err(Refused::NotNow));
        // You decline a request; IT may withdraw it.
        assert_eq!(r.apply(Action::End(By::You), 2), Err(Refused::NotNow));
        let (_, s) = ok(&mut r, Action::End(By::It), 3);
        assert_eq!(s.map(|s| s.outcome), Some(Outcome::Declined));
    }

    #[test]
    fn every_move_is_recorded() {
        let mut r = RemoteHelp::default();
        let mut all = Vec::new();
        for (a, t) in [
            (Action::RequestView(request()), 0),
            (Action::Allow, 5),
            (Action::RequestControl, 10),
            (Action::Allow, 12),
            (Action::TakeBackControl, 20),
            (Action::Pause, 30),
            (Action::Resume, 40),
            (Action::End(By::You), 50),
        ] {
            let (records, _) = ok(&mut r, a, t);
            assert_eq!(records.len(), 1);
            all.extend(records);
        }
        assert!(all.iter().all(|l| l.contains("Sam Patel")));
        assert!(all[0].contains("ticket IT-2041"));
    }

    #[test]
    fn pill_and_frame_follow_the_phase() {
        assert_eq!(Phase::Idle.indicator(), None);
        assert_eq!(Phase::AskingToView.indicator(), None);
        let v = Phase::Viewing.indicator().unwrap_or_else(|| panic!());
        assert_eq!((v.label, v.rgb, v.dashed), ("IT is viewing", ORANGE, false));
        assert_eq!(Phase::AskingToControl.indicator(), Some(v));
        assert_eq!(Phase::Controlling.indicator().map(|i| i.rgb), Some(RED));
        let p = Phase::Paused.indicator().unwrap_or_else(|| panic!());
        assert!(p.dashed && p.rgb == GREY);
    }

    #[test]
    fn durations_for_people() {
        assert_eq!(duration(1), "1 second");
        assert_eq!(duration(45), "45 seconds");
        assert_eq!(duration(60), "1 minute");
        assert_eq!(duration(3599), "59 minutes");
        assert_eq!(duration(3600), "1 hour");
        assert_eq!(duration(3900), "1 hour 5 minutes");
        assert_eq!(duration(7260), "2 hours 1 minute");
    }

    #[test]
    fn status_travels_as_json() {
        let mut r = asked();
        ok(&mut r, Action::Allow, 1001);
        let st = r.status(1031);
        let text = serde_json::to_string(&st).unwrap_or_default();
        let back: Status = serde_json::from_str(&text).unwrap_or_else(|e| panic!("{e}"));
        assert_eq!(back, st);
        assert_eq!(back.phase, Phase::Viewing);
        assert_eq!(back.elapsed, 30);
    }
}
