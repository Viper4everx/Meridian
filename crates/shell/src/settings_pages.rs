//! Settings' pages (Milestone 14): the name `meridian-settings --page`
//! takes, the title, and words that find the page. Shared by Settings' own
//! page search and by Search (Ctrl+Space).

use meridian_config::words::{t, word};

pub struct SettingsPage {
    pub id: &'static str,
    pub title: &'static str,
    pub words: &'static str,
}

const fn page(id: &'static str, title: &'static str, words: &'static str) -> SettingsPage {
    SettingsPage { id, title, words }
}

/// In the sidebar's order.
pub const PAGES: [SettingsPage; 13] = [
    page(
        "account",
        word("Account"),
        word("name password fingerprint work school organization connect disconnect auditors user"),
    ),
    page(
        "network",
        word("Network & Bluetooth"),
        word("wifi wi-fi wireless vpn bluetooth devices forget internet"),
    ),
    page(
        "sound",
        word("Sound"),
        word("speakers headphones microphone volume output input chime messages"),
    ),
    page(
        "display",
        word("Display"),
        word("screen scale scaling size zoom turn off monitor reduce motion animation"),
    ),
    page(
        "power",
        word("Power"),
        word("battery mode saver balanced performance sleep lock suspend"),
    ),
    page(
        "datetime",
        word("Date & time"),
        word("time zone timezone clock 24-hour 12-hour automatic date"),
    ),
    page(
        "language",
        word("Language & region"),
        word("language region formats keyboard layouts locale"),
    ),
    page(
        "keyboard",
        word("Keyboard"),
        word("layouts window switcher shortcuts keys"),
    ),
    page(
        "touchpad",
        word("Mouse & touchpad"),
        word("mouse touchpad trackpad tap click natural scrolling pointer speed gestures swipe"),
    ),
    page(
        "desktops",
        word("Desktops & windows"),
        word("desktops windows snapping workspaces"),
    ),
    page(
        "security",
        word("Security"),
        word("firewall malware safe browsing phishing sign-ins lost device remote help protected apps"),
    ),
    page(
        "online-accounts",
        word("Online accounts"),
        word("google drive box dropbox cloud"),
    ),
    page(
        "about",
        word("About"),
        word("version computer name processor memory disk system"),
    ),
];

impl SettingsPage {
    /// The page's title and words, for scoring a search: in the person's
    /// language and in English (so English words still find a page).
    pub fn names(&self) -> impl Iterator<Item = &'static str> {
        let (title, words) = (self.title(), t(self.words));
        std::iter::once(title)
            .chain(std::iter::once(self.title))
            .chain(words.split(' '))
            .chain(self.words.split(' '))
    }

    /// The page's title in the person's language.
    pub fn title(&self) -> &'static str {
        t(self.title)
    }
}
