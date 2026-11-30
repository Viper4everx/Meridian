//! Notifications (Milestone 9, part 1): the standard service apps use
//! (`org.freedesktop.Notifications`), plus what Meridian's Clock panel and
//! the notification cards read (`org.meridian.Notifications1`).
//!
//! Blueprint 4.10: the Clock panel keeps **calendar and system notifications
//! only, never messages**. Every notification may show briefly as a card
//! under the top bar, unless Do not disturb is on. See
//! docs/architecture/milestone-9.md.

use std::collections::VecDeque;

/// Who sent it, as the panel sorts it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Kind {
    /// Meridian itself, or a system service (battery, network, devices).
    System,
    Calendar,
    /// Chat apps; Messages has its own panel (Milestone 12).
    Message,
    /// Any other app ("Download finished").
    App,
}

impl Kind {
    pub fn as_str(self) -> &'static str {
        match self {
            Kind::System => "system",
            Kind::Calendar => "calendar",
            Kind::Message => "message",
            Kind::App => "app",
        }
    }

    /// Kept in the Clock panel (blueprint: calendar and system only).
    pub fn kept(self) -> bool {
        matches!(self, Kind::System | Kind::Calendar)
    }
}

/// Senders that are Meridian or the system.
const SYSTEM_SENDERS: &[&str] = &["meridian", "networkmanager", "upower", "systemd"];

/// Sorts a notification from the sender's name and the standard
/// `category` hint ("device.added", "network.connected", "im.received").
pub fn classify(app_name: &str, category: Option<&str>) -> Kind {
    let app = app_name.trim().to_lowercase();
    let category = category.unwrap_or("").to_lowercase();
    if category.starts_with("im") || app == "messages" {
        return Kind::Message;
    }
    if app == "calendar" {
        return Kind::Calendar;
    }
    if SYSTEM_SENDERS.contains(&app.as_str())
        || category.starts_with("device")
        || category.starts_with("network")
    {
        return Kind::System;
    }
    Kind::App
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum Urgency {
    Low,
    Normal,
    Critical,
}

impl Urgency {
    pub fn from_byte(b: u8) -> Self {
        match b {
            0 => Urgency::Low,
            2 => Urgency::Critical,
            _ => Urgency::Normal,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Note {
    pub id: u32,
    pub app: String,
    pub summary: String,
    pub body: String,
    /// Seconds since 1970 (UTC).
    pub time: u64,
    pub kind: Kind,
    pub urgency: Urgency,
    /// When its card goes away (milliseconds on the store's clock), or None
    /// for no card.
    pub card_until: Option<u64>,
    /// The app offered a default action (clicking the card opens something).
    pub has_default_action: bool,
    /// Buttons on the card: (action key, label), at most two (Milestone 16:
    /// "Restart now" / "Later"). A card with buttons stays until one is
    /// pressed or it is closed.
    pub buttons: Vec<(String, String)>,
}

/// How long a card shows. The app's own wish (`expire_timeout`, ms) is kept
/// between 3 and 30 seconds; -1 means "the server decides" (6 s), 0 means
/// "until dismissed", which for a card is 15 s (it stays in the panel if
/// kept). Critical ones stay 30 s.
pub fn card_time_ms(expire_timeout: i32, urgency: Urgency) -> u64 {
    if urgency == Urgency::Critical {
        return 30_000;
    }
    match expire_timeout {
        t if t < 0 => 6_000,
        0 => 15_000,
        t => u64::try_from(t).unwrap_or(6_000).clamp(3_000, 30_000),
    }
}

/// How many notifications the panel keeps at most.
pub const KEEP: usize = 50;

/// What a new notification asks for.
#[derive(Debug, Clone)]
pub struct Incoming {
    pub replaces: u32,
    pub app: String,
    pub summary: String,
    pub body: String,
    pub category: Option<String>,
    pub urgency: Urgency,
    pub expire_timeout: i32,
    pub has_default_action: bool,
    pub buttons: Vec<(String, String)>,
}

/// All notifications of the session (in memory only).
#[derive(Debug, Default)]
pub struct Store {
    notes: VecDeque<Note>,
    next_id: u32,
    pub do_not_disturb: bool,
}

impl Store {
    /// Adds (or replaces) a notification at `now_ms` (store clock) and
    /// `time` (wall clock, seconds). Returns its id.
    pub fn add(&mut self, n: Incoming, now_ms: u64, time: u64) -> u32 {
        let kind = classify(&n.app, n.category.as_deref());
        // Do not disturb: no card, except critical ones (a battery about to
        // run out).
        let card = !self.do_not_disturb || n.urgency == Urgency::Critical;
        let id = if n.replaces != 0 && self.notes.iter().any(|x| x.id == n.replaces) {
            n.replaces
        } else {
            self.next_id = self.next_id.wrapping_add(1).max(1);
            self.next_id
        };
        self.notes.retain(|x| x.id != id);
        let body = clean_body(&n.body);
        self.notes.push_front(Note {
            id,
            app: n.app.trim().to_string(),
            summary: n.summary.trim().to_string(),
            body,
            time,
            kind,
            urgency: n.urgency,
            card_until: card.then(|| {
                if n.buttons.is_empty() {
                    now_ms + card_time_ms(n.expire_timeout, n.urgency)
                } else {
                    // Waits for an answer (a day at most).
                    now_ms + 24 * 3600 * 1000
                }
            }),
            has_default_action: n.has_default_action,
            buttons: n.buttons.into_iter().take(2).collect(),
        });
        self.trim(now_ms);
        id
    }

    /// Forgets notifications that are neither kept nor showing a card, and
    /// keeps at most [`KEEP`] in the panel.
    fn trim(&mut self, now_ms: u64) {
        self.notes
            .retain(|n| n.kind.kept() || n.card_until.is_some_and(|until| until > now_ms));
        let mut kept = 0;
        self.notes.retain(|n| {
            if n.kind.kept() {
                kept += 1;
                kept <= KEEP
            } else {
                true
            }
        });
    }

    /// The Clock panel's list, newest first.
    pub fn panel(&self) -> Vec<&Note> {
        self.notes.iter().filter(|n| n.kind.kept()).collect()
    }

    /// Cards showing at `now_ms`, newest first.
    pub fn cards(&mut self, now_ms: u64) -> Vec<&Note> {
        self.trim(now_ms);
        self.notes
            .iter()
            .filter(|n| n.card_until.is_some_and(|until| until > now_ms))
            .collect()
    }

    /// Closes one (the app, the card's ✕, or the panel). Returns whether it
    /// existed.
    pub fn dismiss(&mut self, id: u32) -> bool {
        let before = self.notes.len();
        self.notes.retain(|n| n.id != id);
        before != self.notes.len()
    }

    /// Hides a card but keeps the notification in the panel.
    pub fn hide_card(&mut self, id: u32) {
        if let Some(n) = self.notes.iter_mut().find(|n| n.id == id) {
            n.card_until = None;
        }
        self.notes
            .retain(|n| n.kind.kept() || n.card_until.is_some());
    }

    /// "Clear all" in the panel. Returns the ids removed.
    pub fn clear_panel(&mut self) -> Vec<u32> {
        let ids: Vec<u32> = self
            .notes
            .iter()
            .filter(|n| n.kind.kept())
            .map(|n| n.id)
            .collect();
        self.notes.retain(|n| !n.kind.kept());
        ids
    }

    pub fn get(&self, id: u32) -> Option<&Note> {
        self.notes.iter().find(|n| n.id == id)
    }
}

/// Bodies may carry simple markup (`<b>`, `<a href>`); the panel shows text,
/// so tags are removed and the common entities decoded.
pub fn clean_body(body: &str) -> String {
    let mut out = String::with_capacity(body.len());
    let mut in_tag = false;
    for c in body.chars() {
        match c {
            '<' => in_tag = true,
            '>' if in_tag => in_tag = false,
            _ if !in_tag => out.push(c),
            _ => {}
        }
    }
    out.replace("&lt;", "<")
        .replace("&gt;", ">")
        .replace("&quot;", "\"")
        .replace("&apos;", "'")
        .replace("&amp;", "&")
        .trim()
        .to_string()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn incoming(app: &str, category: Option<&str>) -> Incoming {
        Incoming {
            replaces: 0,
            app: app.into(),
            summary: "Summary".into(),
            body: "Body".into(),
            category: category.map(Into::into),
            urgency: Urgency::Normal,
            expire_timeout: -1,
            has_default_action: false,
            buttons: Vec::new(),
        }
    }

    #[test]
    fn senders_are_sorted_as_the_blueprint_asks() {
        assert_eq!(classify("Meridian", None), Kind::System);
        assert_eq!(classify("NetworkManager", None), Kind::System);
        assert_eq!(classify("Brave", Some("device.added")), Kind::System);
        assert_eq!(classify("Calendar", None), Kind::Calendar);
        assert_eq!(classify("Messages", None), Kind::Message);
        assert_eq!(classify("Some chat", Some("im.received")), Kind::Message);
        assert_eq!(classify("Brave", Some("transfer.complete")), Kind::App);
        assert_eq!(classify("", None), Kind::App);
    }

    #[test]
    fn the_panel_keeps_calendar_and_system_only() {
        let mut s = Store::default();
        let sys = s.add(incoming("Meridian", None), 0, 100);
        let cal = s.add(incoming("Calendar", None), 0, 101);
        let app = s.add(incoming("Brave", None), 0, 102);
        let msg = s.add(incoming("Messages", None), 0, 103);
        let panel: Vec<u32> = s.panel().iter().map(|n| n.id).collect();
        assert_eq!(panel, vec![cal, sys], "newest first, no app or message");
        // Every one shows a card meanwhile.
        let cards: Vec<u32> = s.cards(1_000).iter().map(|n| n.id).collect();
        assert_eq!(cards, vec![msg, app, cal, sys]);
        // Once the cards are gone, app and message notifications are too.
        assert!(s.cards(60_000).is_empty());
        assert_eq!(s.panel().len(), 2);
        assert!(s.get(app).is_none() && s.get(msg).is_none());
    }

    #[test]
    fn do_not_disturb_hides_cards_but_keeps_notifications() {
        let mut s = Store {
            do_not_disturb: true,
            ..Store::default()
        };
        let quiet = s.add(incoming("Meridian", None), 0, 1);
        assert!(s.cards(0).is_empty());
        assert_eq!(s.panel().first().map(|n| n.id), Some(quiet));
        // Critical ones still show (a battery about to run out).
        let mut urgent = incoming("Meridian", None);
        urgent.urgency = Urgency::Critical;
        let id = s.add(urgent, 0, 2);
        assert_eq!(s.cards(0).first().map(|n| n.id), Some(id));
        // An app's notification under Do not disturb is simply dropped.
        let app = s.add(incoming("Brave", None), 0, 3);
        assert!(s.get(app).is_none());
    }

    #[test]
    fn replacing_dismissing_and_clearing() {
        let mut s = Store::default();
        let a = s.add(incoming("Meridian", None), 0, 1);
        let mut again = incoming("Meridian", None);
        again.replaces = a;
        again.summary = "Updated".into();
        assert_eq!(s.add(again, 0, 2), a);
        assert_eq!(s.panel().len(), 1);
        assert_eq!(s.panel()[0].summary, "Updated");
        // Replacing an unknown id gives a new one.
        let mut stale = incoming("Meridian", None);
        stale.replaces = 999;
        let b = s.add(stale, 0, 3);
        assert_ne!(b, 999);
        s.hide_card(a);
        assert!(s.cards(0).iter().all(|n| n.id != a));
        assert!(s.get(a).is_some(), "still in the panel");
        assert!(s.dismiss(b));
        assert!(!s.dismiss(b));
        assert_eq!(s.clear_panel(), vec![a]);
        assert!(s.panel().is_empty());
    }

    #[test]
    fn the_panel_keeps_fifty_at_most() {
        let mut s = Store::default();
        for i in 0..60 {
            s.add(incoming("Meridian", None), 0, i);
        }
        assert_eq!(s.panel().len(), KEEP);
        assert_eq!(s.panel()[0].time, 59, "the newest stay");
    }

    #[test]
    fn card_times() {
        assert_eq!(card_time_ms(-1, Urgency::Normal), 6_000);
        assert_eq!(card_time_ms(0, Urgency::Normal), 15_000);
        assert_eq!(card_time_ms(500, Urgency::Normal), 3_000);
        assert_eq!(card_time_ms(120_000, Urgency::Normal), 30_000);
        assert_eq!(card_time_ms(4_000, Urgency::Low), 4_000);
        assert_eq!(card_time_ms(-1, Urgency::Critical), 30_000);
    }

    #[test]
    fn markup_is_removed() {
        assert_eq!(
            clean_body("<b>Saved</b> to <a href=\"x\">Downloads</a> &amp; copied"),
            "Saved to Downloads & copied"
        );
        assert_eq!(clean_body("  a &lt; b  "), "a < b");
    }
}
