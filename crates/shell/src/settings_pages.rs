//! Settings' pages (Milestone 14): the name `meridian-settings --page`
//! takes, the title, and words that find the page. Shared by Settings' own
//! page search and by Search (Ctrl+Space).

pub struct SettingsPage {
    pub id: &'static str,
    pub title: &'static str,
    pub words: &'static str,
}

const fn page(id: &'static str, title: &'static str, words: &'static str) -> SettingsPage {
    SettingsPage { id, title, words }
}

/// In the sidebar's order.
pub const PAGES: [SettingsPage; 14] = [
    page(
        "account",
        "Account",
        "name password fingerprint work school organization connect disconnect auditors user",
    ),
    page(
        "network",
        "Network & Bluetooth",
        "wifi wi-fi wireless vpn bluetooth devices forget internet",
    ),
    page(
        "sound",
        "Sound",
        "speakers headphones microphone volume output input chime messages",
    ),
    page(
        "display",
        "Display",
        "screen scale scaling size zoom turn off monitor reduce motion animation",
    ),
    page(
        "power",
        "Power",
        "battery mode saver balanced performance sleep lock suspend",
    ),
    page(
        "notifications",
        "Notifications",
        "do not disturb dnd schedule quiet",
    ),
    page(
        "datetime",
        "Date & time",
        "time zone timezone clock 24-hour 12-hour automatic date",
    ),
    page(
        "language",
        "Language & region",
        "language region formats keyboard layouts locale",
    ),
    page(
        "keyboard",
        "Keyboard",
        "layouts window switcher shortcuts keys",
    ),
    page(
        "touchpad",
        "Mouse & touchpad",
        "mouse touchpad trackpad tap click natural scrolling pointer speed gestures swipe",
    ),
    page(
        "desktops",
        "Desktops & windows",
        "desktops windows snapping workspaces",
    ),
    page(
        "security",
        "Security",
        "firewall malware safe browsing phishing sign-ins lost device remote help protected apps",
    ),
    page(
        "online-accounts",
        "Online accounts",
        "google drive box dropbox cloud",
    ),
    page(
        "about",
        "About",
        "version computer name processor memory disk system",
    ),
];

impl SettingsPage {
    /// The page's title and words, for scoring a search.
    pub fn names(&self) -> impl Iterator<Item = &'static str> {
        std::iter::once(self.title).chain(self.words.split(' '))
    }
}
