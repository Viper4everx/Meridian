//! Settings (blueprint sections 7.6 and 8, Milestone 14, decision D42): a
//! window with a sidebar of pages. See docs/architecture/milestone-14.md.
//!
//! - Choices are saved through the settings service (`org.meridian.Settings1`),
//!   which applies IT's locks and records changes on organization computers.
//! - Anything IT locked shows a padlock and "Managed", **on organization
//!   computers only**; personal computers never show IT wording.
//! - No appearance options here (your answer): they live in Appearance
//!   Studio.
//! - Changes that need the administrator password (Work or school, time
//!   zone, language) are asked by the system's own password prompt.
//!
//! `meridian-settings --page security` opens at a page (Search uses this).

mod fprint;
mod settings_sys;

use std::collections::HashSet;

use iced::widget::{
    button, container, image, row, text, text_input, Column, Row, Space,
};
use iced::{
    Alignment, Background, Border, Color, Element, Font, Length, Subscription, Task, Theme,
};
use meridian_config::settings::{Layers, SettingsDirs};
use meridian_config::Purpose;
use meridian_remote::{Outcome, Summary};
use meridian_shell::settings_pages::{SettingsPage, PAGES};
use meridian_shell::status::{battery, sound};
use meridian_shell::style::Look;
use meridian_shell::symbols::{self, Symbol};
use settings_sys::{About, Clock, Language, Network};

// Each part lives in its own file (named after it).
mod dbus;
mod saving;
mod update;
mod widgets;
mod account;
mod network;
mod sound_page;
mod display;
mod datetime;
mod language;
mod touchpad;
mod desktops;
mod security;
mod about;
mod window;

use dbus::*;
use update::*;
use widgets::*;
use account::*;
use network::*;
use sound_page::*;
use display::*;
use datetime::*;
use language::*;
use touchpad::*;
use desktops::*;
use saving::*;
use security::*;
use about::*;
use window::*;

const SETTINGS_NAME: &str = "org.meridian.Settings";
const SETTINGS_PATH: &str = "/org/meridian/Settings";
const SETTINGS_IFACE: &str = "org.meridian.Settings1";
const CONTENT_W: f32 = 700.0;
const SIDEBAR_W: f32 = 230.0;
/// Below this width the sidebar and the page take turns (window-sizes.md).
const NARROW: f32 = 700.0;

// ------------------------------------------------------------ pages

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Page {
    Account,
    Network,
    Sound,
    Display,
    Power,
    DateTime,
    Language,
    Keyboard,
    Touchpad,
    Desktops,
    Security,
    OnlineAccounts,
    About,
}

impl Page {
    const ALL: [Page; 13] = [
        Page::Account,
        Page::Network,
        Page::Sound,
        Page::Display,
        Page::Power,
        Page::DateTime,
        Page::Language,
        Page::Keyboard,
        Page::Touchpad,
        Page::Desktops,
        Page::Security,
        Page::OnlineAccounts,
        Page::About,
    ];

    fn info(self) -> &'static SettingsPage {
        &PAGES[Page::ALL.iter().position(|p| *p == self).unwrap_or(0)]
    }

    fn title(self) -> &'static str {
        self.info().title()
    }

    /// The name used by `--page` and by Search.
    fn id(self) -> &'static str {
        self.info().id
    }

    fn symbol(self) -> Symbol {
        match self {
            Page::Account => Symbol::Padlock,
            Page::Network => Symbol::Wifi(3),
            Page::Sound => Symbol::Speaker(2),
            Page::Display | Page::Desktops => Symbol::Screen,
            Page::Power => Symbol::Plug,
            Page::DateTime => Symbol::History,
            Page::Language => Symbol::Search,
            Page::Keyboard => Symbol::Apps,
            Page::Touchpad => Symbol::Arrange,
            Page::Security => Symbol::Padlock,
            Page::OnlineAccounts => Symbol::Folder,
            Page::About => Symbol::Layers,
        }
    }

    fn from_id(id: &str) -> Option<Page> {
        Page::ALL.into_iter().find(|p| p.id() == id)
    }

    fn matches(self, query: &str) -> bool {
        let q = query.trim().to_lowercase();
        q.is_empty()
            || self.title().to_lowercase().contains(&q)
            || self.info().names().any(|w| w.to_lowercase().starts_with(&q))
    }
}

// ------------------------------------------------------------ state

/// What each page shows, read when the page opens.
#[derive(Debug, Clone, Default)]
struct Account {
    user: String,
    name: String,
    organization_address: String,
    auditors: Vec<String>,
    /// Fingers added (Milestone 16); None when there is no reader.
    fingerprints: Option<usize>,
    /// People on this computer (D74): account name, name, administrator.
    people: Vec<(String, String, bool)>,
}

#[cfg(test)]
mod people_tests {
    use super::suggest_account;

    #[test]
    fn account_names_are_suggested_from_names() {
        assert_eq!(suggest_account("Dana Kim"), "dana");
        assert_eq!(suggest_account("  Ériç 2"), "ri");
        assert_eq!(suggest_account("42bob"), "bob");
        assert_eq!(suggest_account(""), "");
    }
}

/// Settings → Account → Add a person (D74): the form while it is open.
#[derive(Debug, Clone, Default)]
struct NewPerson {
    name: String,
    user: String,
    /// The account name was typed (not suggested from the name).
    user_typed: bool,
    password: String,
    again: String,
    admin: bool,
}

/// An account name suggested from a name: "Dana Kim" → "dana".
fn suggest_account(name: &str) -> String {
    let first = name.split_whitespace().next().unwrap_or_default();
    first
        .chars()
        .filter(|c| c.is_ascii_alphanumeric())
        .map(|c| c.to_ascii_lowercase())
        .skip_while(|c| !c.is_ascii_lowercase())
        .take(32)
        .collect()
}

#[derive(Debug, Clone, Default)]
struct Security {
    sign_ins: Vec<i64>,
    remote: Vec<Summary>,
    lost: String,
    /// Whether the firewall is on (Milestone 16, D50); None when the
    /// firewall service could not be asked.
    firewall: Option<bool>,
    /// How the disk unlocks: "none", "passphrase" or "chip" (empty when
    /// unknown); whether there is a security chip (Milestone 16, D51).
    disk: String,
    chip: bool,
    /// The start-up PIN needs setting up again after NVIDIA's driver added
    /// a key (D90).
    pin_again: bool,
    /// The disk's recovery key (D93): "waiting" (made when Amana was
    /// installed, not yet written down), "saved" or "none".
    recovery: String,
}

#[derive(Debug, Clone)]
enum Loaded {
    Account(Account),
    Network(Network, Option<meridian_shell::home_source::Status>),
    Sound(sound::Devices),
    Power(battery::Modes),
    Clock(Clock),
    Language(Language),
    Security(Security),
    About(About),
}

struct App {
    look: Look,
    rtl: bool,
    /// Whether this window is in front (the dividing line follows the
    /// window outline's colour).
    focused: bool,
    width: f32,
    page: Page,
    /// Narrow windows: the page list is showing instead of a page.
    list_open: bool,
    query: String,
    purpose: Purpose,
    layers: Layers,
    /// A message under the page title: text and whether it is good news.
    note: Option<(String, bool)>,
    busy: bool,
    /// Installing NVIDIA's driver (D68).
    nvidia_job: NvidiaJob,
    /// The disk unlocks with the chip: the NVIDIA screen explains the one
    /// password prompt after the restart (D90).
    nvidia_chip: bool,
    account: Account,
    /// Add a person form (D74), while open.
    person: Option<NewPerson>,
    name_edit: String,
    password: String,
    password_again: String,
    address: String,
    network: Network,
    /// Home network chat (Milestone 17): its status (None: the service
    /// can't be reached), the name and code typed, and the code shown.
    homenet: Option<meridian_shell::home_source::Status>,
    hn_name: String,
    hn_code: String,
    devices: sound::Devices,
    modes: battery::Modes,
    clock: Clock,
    zone_query: String,
    language: Language,
    layout_query: String,
    security: Security,
    reported: HashSet<i64>,
    /// Adding a fingerprint: the latest step (Milestone 16).
    finger: Option<fprint::Step>,
    /// Disk unlocking form: passphrase, PIN, PIN again (Milestone 16).
    disk_pass: String,
    disk_pin: String,
    disk_pin2: String,
    /// The recovery key on screen, to write down (D93).
    recovery_key: Option<String>,
    /// The disk password typed to make a new recovery key.
    recovery_pass: String,
    about: About,
    /// Pointer speed, -100 to 100, while the slider moves.
    speed: f32,
}

/// Where installing NVIDIA's driver is (D68).
#[derive(Debug, Clone, Default, PartialEq)]
enum NvidiaJob {
    #[default]
    Idle,
    Working,
    /// Installed; the one-time code for the key approval ("" = none).
    Done(String),
    Failed(String),
}

#[derive(Debug, Clone)]
enum Message {
    Open(Page),
    /// Install NVIDIA's driver, and its result (D68).
    InstallNvidia,
    NvidiaDone(Result<String, String>),
    /// Whether the disk unlocks with the chip, asked after NVIDIA's driver
    /// was installed (D90).
    NvidiaChip(bool),
    ShowList,
    Query(String),
    Loaded(Loaded),
    /// Saves a setting: section, key and the value as TOML text.
    Set(&'static str, &'static str, String),
    /// The setting service answered, then the page reloads.
    Saved(Result<(), String>),
    /// Something outside the settings service finished: the result, and the
    /// note to show when it worked.
    Done(Result<(), String>, &'static str),
    SettingsChanged,
    Resized(f32),
    /// The window came to the front (true) or went behind (false).
    Focus(bool),
    NameEdit(String),
    SaveName,
    /// Add a person (D74): open (true) or close the form; its fields; add.
    PersonForm(bool),
    PersonName(String),
    PersonUser(String),
    PersonPassword(String),
    PersonAgain(String),
    PersonAdmin(bool),
    PersonAdd,
    PersonAdded(Result<(), String>),
    Password(String),
    PasswordAgain(String),
    SavePassword,
    Address(String),
    Connect,
    Disconnect,
    /// Let an account read the audit log, or stop it (D96).
    SetAuditor(String, bool),
    ForgetWifi(String),
    VpnUp(String),
    VpnDown(String),
    ForgetBluetooth(String),
    OutputDevice(u32),
    InputDevice(u32),
    PowerMode(String),
    ZoneQuery(String),
    Zone(String),
    Automatic(bool),
    LanguagePick(String),
    FormatsPick(String),
    LayoutQuery(String),
    Layout(String),
    Report(i64),
    /// Turn the firewall on (true) or off (false).
    Firewall(bool),
    /// Home network (Milestone 17): the name and code typed; create, join,
    /// add a computer (show a code), leave.
    HomeName(String),
    HomeCode(String),
    HomeCreate,
    HomeJoin,
    HomeShowCode,
    HomeLeave,
    /// Fingerprints (Milestone 16): add one, its steps, remove all.
    FingerAdd,
    FingerStep(fprint::Step),
    FingerRemove,
    /// Disk unlocking with the security chip + PIN (Milestone 16).
    DiskPass(String),
    DiskPin(String),
    DiskPin2(String),
    DiskSetUp,
    /// The disk's recovery key (D93): show the one made when Amana was
    /// installed, the key to show (or why not), "I've written it down",
    /// and a new one (the disk password typed for it).
    RecoveryShow,
    RecoveryShown(Result<String, String>),
    RecoverySaved,
    RecoveryPass(String),
    RecoveryNew,
    CopyLost,
    OpenShortcuts,
    OpenAppearance,
    PlaySound(String),
    /// The pointer speed slider while dragged, and let go (saved then).
    Speed(f32),
    SpeedDone,
}

// ------------------------------------------------------------ window

fn view(a: &App) -> El<'_> {
    let look = a.look;
    let narrow = a.width < NARROW;
    let body: El<'_> = if narrow {
        if a.list_open {
            sidebar(a, true)
        } else {
            page_view(a, true)
        }
    } else {
        let mut items: Vec<El<'_>> = vec![
            sidebar(a, false),
            meridian_shell::style::divider(look, a.focused),
            page_view(a, false),
        ];
        if a.rtl {
            items.reverse();
        }
        Row::with_children(items).height(Length::Fill).into()
    };
    container(body)
        .width(Length::Fill)
        .height(Length::Fill)
        .style(move |_: &Theme| container::Style {
            background: (!look.islands).then_some(Background::Color(look.dark)),
            text_color: Some(look.text),
            ..container::Style::default()
        })
        .into()
}

/// Settings changed elsewhere (another window, IT): read them again.
fn setting_changes() -> impl futures_util::Stream<Item = Message> {
    iced::stream::channel(4, async |mut out| {
        use futures_util::StreamExt;
        let Ok(conn) = zbus::Connection::session().await else {
            return;
        };
        let rule = zbus::MatchRule::builder()
            .msg_type(zbus::message::Type::Signal)
            .interface(SETTINGS_IFACE)
            .and_then(|b| b.member("Changed"))
            .map(|b| b.build());
        let Ok(rule) = rule else { return };
        let Ok(mut signals) = zbus::MessageStream::for_match_rule(rule, &conn, Some(16)).await
        else {
            return;
        };
        while let Some(Ok(_)) = signals.next().await {
            let _ = out.try_send(Message::SettingsChanged);
        }
    })
}

fn subscription(_: &App) -> Subscription<Message> {
    let resize = iced::event::listen_with(|event, _, _| match event {
        iced::Event::Window(
            iced::window::Event::Resized(size) | iced::window::Event::Opened { size, .. },
        ) => Some(Message::Resized(size.width)),
        iced::Event::Window(iced::window::Event::Focused) => Some(Message::Focus(true)),
        iced::Event::Window(iced::window::Event::Unfocused) => Some(Message::Focus(false)),
        _ => None,
    });
    Subscription::batch([resize, Subscription::run(setting_changes)])
}

/// `--page NAME`, if given and known.
fn page_argument() -> Option<Page> {
    let args: Vec<String> = std::env::args().collect();
    let i = args.iter().position(|a| a == "--page")?;
    Page::from_id(args.get(i + 1)?)
}

fn main() -> iced::Result {
    tracing_subscriber::fmt()
        .with_env_filter(
            tracing_subscriber::EnvFilter::try_from_default_env()
                .unwrap_or_else(|_| tracing_subscriber::EnvFilter::new("info")),
        )
        .init();
    let look = Look::load();
    let first = page_argument().unwrap_or(Page::Account);
    iced::application(
        move || {
            let mut app = App {
                look,
                rtl: meridian_shell::style::is_rtl(),
                focused: true,
                width: 900.0,
                page: first,
                list_open: false,
                query: String::new(),
                purpose: Purpose::Personal,
                layers: Layers::default(),
                note: None,
                busy: false,
                account: Account::default(),
                person: None,
                name_edit: String::new(),
                password: String::new(),
                password_again: String::new(),
                address: String::new(),
                network: Network::default(),
                homenet: None,
                hn_name: String::new(),
                hn_code: String::new(),
                devices: sound::Devices::default(),
                modes: battery::Modes::default(),
                clock: Clock::default(),
                zone_query: String::new(),
                language: Language::default(),
                layout_query: String::new(),
                security: Security::default(),
                reported: HashSet::new(),
                finger: None,
                disk_pass: String::new(),
                disk_pin: String::new(),
                disk_pin2: String::new(),
                recovery_key: None,
                recovery_pass: String::new(),
                about: About::default(),
                nvidia_job: NvidiaJob::Idle,
                nvidia_chip: false,
                speed: 0.0,
            };
            app.reload_layers();
            (app, load_page(first))
        },
        update,
        view,
    )
    .title(|_: &App| meridian_config::words::t("Settings").to_string())
    .theme(|a: &App| a.look.theme())
    .style(|_: &App, t: &Theme| iced::theme::Style {
        background_color: Color::TRANSPARENT,
        text_color: t.palette().text,
    })
    .default_font(look.font)
    .subscription(subscription)
    .window(iced::window::Settings {
        // See-through themes, with blur behind (D88).
        transparent: true,
        size: iced::Size::new(940.0, 680.0),
        // Never smaller than its content needs (window-sizes.md).
        min_size: Some(iced::Size::new(420.0, 480.0)),
        platform_specific: iced::window::settings::PlatformSpecific {
            application_id: "meridian-settings".into(),
            ..Default::default()
        },
        ..iced::window::Settings::default()
    })
    .run()
}

#[cfg(test)]
mod tests {
    use super::Page;

    #[test]
    fn page_search_finds_titles_and_words() {
        assert!(Page::Network.matches("blue"));
        assert!(Page::Security.matches("phishing"));
        assert!(Page::DateTime.matches("Date"));
        assert!(!Page::About.matches("bluetooth"));
        assert!(Page::ALL.into_iter().all(|p| p.matches("")));
    }

    #[test]
    fn the_shared_list_matches_the_pages() {
        assert_eq!(super::PAGES.len(), Page::ALL.len());
        assert_eq!(Page::Security.title(), "Security");
        assert_eq!(Page::About.id(), "about");
    }

    #[test]
    fn every_page_has_a_unique_name_for_search() {
        for p in Page::ALL {
            assert_eq!(Page::from_id(p.id()), Some(p));
        }
    }
}
