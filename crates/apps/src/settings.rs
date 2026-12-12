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
    button, column, container, image, row, scrollable, text, text_input, Column, Row, Space,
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
        self.info().title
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
            || self.info().words.split(' ').any(|w| w.starts_with(&q))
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

// ------------------------------------------------------------ D-Bus

fn detail(e: zbus::Error) -> String {
    match e {
        zbus::Error::MethodError(_, Some(detail), _) => detail,
        other => other.to_string(),
    }
}

async fn call<B>(
    system: bool,
    (name, path, iface): (&str, &str, &str),
    method: &str,
    body: B,
) -> Result<zbus::Message, String>
where
    B: serde::Serialize + zbus::zvariant::DynamicType + Send + Sync,
{
    let conn = if system {
        zbus::Connection::system().await
    } else {
        zbus::Connection::session().await
    }
    .map_err(|e| e.to_string())?;
    conn.call_method(Some(name), path, Some(iface), method, &body)
        .await
        .map_err(detail)
}

const AUDIT: (&str, &str, &str) = (
    meridian_audit::client::BUS_NAME,
    meridian_audit::client::AUDIT_PATH,
    meridian_audit::client::AUDIT_INTERFACE,
);
const REMOTE: (&str, &str, &str) = (
    meridian_audit::client::BUS_NAME,
    "/org/meridian/RemoteHelp",
    "org.meridian.RemoteHelp1",
);
const FIREWALL: (&str, &str, &str) = (
    meridian_audit::client::BUS_NAME,
    "/org/meridian/Firewall",
    "org.meridian.Firewall1",
);
const DISK: (&str, &str, &str) = (
    meridian_audit::client::BUS_NAME,
    "/org/meridian/Disk",
    "org.meridian.Disk1",
);
const TIMEDATE: (&str, &str, &str) = (
    "org.freedesktop.timedate1",
    "/org/freedesktop/timedate1",
    "org.freedesktop.timedate1",
);
/// Saving the language and keyboard layouts (Meridian's system service:
/// Debian switches off saving them through the system's locale service).
const LANGUAGE: (&str, &str, &str) = (
    meridian_audit::client::BUS_NAME,
    "/org/meridian/Language",
    "org.meridian.Language1",
);

async fn system_unit<B>(target: (&str, &str, &str), method: &str, body: B) -> Result<(), String>
where
    B: serde::Serialize + zbus::zvariant::DynamicType + Send + Sync,
{
    call(true, target, method, body).await.map(|_| ())
}

/// How the disk unlocks, whether there is a security chip, whether the
/// PIN needs setting up again (D90), and the recovery key's state (D93).
async fn disk_state() -> (String, bool, bool, String) {
    let Ok(conn) = zbus::Connection::system().await else {
        return (String::new(), false, false, String::new());
    };
    let Ok(proxy) = zbus::Proxy::new(&conn, DISK.0, DISK.1, DISK.2).await else {
        return (String::new(), false, false, String::new());
    };
    (
        proxy
            .get_property::<String>("Unlocking")
            .await
            .unwrap_or_default(),
        proxy.get_property::<bool>("Chip").await.unwrap_or(false),
        proxy.get_property::<bool>("PinAgain").await.unwrap_or(false),
        proxy
            .get_property::<String>("RecoveryKey")
            .await
            .unwrap_or_default(),
    )
}

/// Asks the disk service for a recovery key (D93): the one made when Amana
/// was installed, or a new one.
async fn recovery_key(method: &'static str, passphrase: Option<String>) -> Result<String, String> {
    let reply = match passphrase {
        Some(p) => call(true, DISK, method, (p,)).await?,
        None => call(true, DISK, method, ()).await?,
    };
    reply.body().deserialize::<String>().map_err(|e| e.to_string())
}

/// Whether the firewall is on; None when its service can't be asked.
async fn firewall_on() -> Option<bool> {
    let conn = zbus::Connection::system().await.ok()?;
    zbus::Proxy::new(&conn, FIREWALL.0, FIREWALL.1, FIREWALL.2)
        .await
        .ok()?
        .get_property::<bool>("Enabled")
        .await
        .ok()
}

async fn load(page: Page) -> Option<Loaded> {
    Some(match page {
        Page::Account => {
            let user = settings_sys::user_name();
            let organization_address = match call(true, AUDIT, "Organization", ()).await {
                Ok(r) => r.body().deserialize().unwrap_or_default(),
                Err(_) => String::new(),
            };
            let auditors = match call(true, AUDIT, "Auditors", ()).await {
                Ok(r) => r.body().deserialize().unwrap_or_default(),
                Err(_) => Vec::new(),
            };
            let people = match call(true, AUDIT, "People", ()).await {
                Ok(r) => r.body().deserialize().unwrap_or_default(),
                Err(_) => Vec::new(),
            };
            Loaded::Account(Account {
                people,
                fingerprints: fprint::enrolled(&user).await,
                name: settings_sys::real_name(&user),
                user,
                organization_address,
                auditors,
            })
        }
        Page::Network => Loaded::Network(
            settings_sys::network().await,
            tokio::task::spawn_blocking(meridian_shell::home_source::status)
                .await
                .ok()
                .flatten(),
        ),
        Page::Sound => Loaded::Sound(sound::devices().await),
        Page::Power => {
            let conn = zbus::Connection::system().await.ok()?;
            Loaded::Power(battery::modes(&conn).await)
        }
        Page::DateTime => Loaded::Clock(settings_sys::clock().await),
        Page::Language | Page::Keyboard => Loaded::Language(settings_sys::language().await),
        Page::Security => {
            let sign_ins = match call(true, AUDIT, "SignIns", ()).await {
                Ok(r) => r.body().deserialize().unwrap_or_default(),
                Err(_) => Vec::new(),
            };
            let remote: Vec<String> = match call(true, REMOTE, "History", ()).await {
                Ok(r) => r.body().deserialize().unwrap_or_default(),
                Err(_) => Vec::new(),
            };
            let about = settings_sys::about().await;
            let firewall = firewall_on().await;
            let (disk, chip, pin_again, recovery) = disk_state().await;
            Loaded::Security(Security {
                firewall,
                disk,
                chip,
                pin_again,
                recovery,
                sign_ins,
                remote: remote
                    .iter()
                    .filter_map(|l| serde_json::from_str(l).ok())
                    .take(10)
                    .collect(),
                lost: settings_sys::lost_device_details(&about),
            })
        }
        Page::About => Loaded::About(settings_sys::about().await),
        Page::Display | Page::Touchpad | Page::Desktops | Page::OnlineAccounts => return None,
    })
}

fn load_page(page: Page) -> Task<Message> {
    Task::perform(load(page), |l| match l {
        Some(l) => Message::Loaded(l),
        None => Message::SettingsChanged,
    })
}

// ------------------------------------------------------------ settings

impl App {
    fn reload_layers(&mut self) {
        let (purpose, _) =
            meridian_config::read_purpose(std::path::Path::new(meridian_config::PURPOSE_FILE));
        self.purpose = purpose;
        self.layers = Layers::load(&SettingsDirs::installed(true), purpose);
        self.speed = self.number("touchpad", "pointer_speed") as f32;
    }

    fn organization(&self) -> bool {
        self.purpose.is_organization()
    }

    fn value(&self, section: &str, key: &str) -> Option<toml::Value> {
        self.layers.get(section, key).map(|e| e.value)
    }

    fn flag(&self, section: &str, key: &str) -> bool {
        self.value(section, key)
            .and_then(|v| v.as_bool())
            .unwrap_or(false)
    }

    fn number(&self, section: &str, key: &str) -> i64 {
        self.value(section, key)
            .and_then(|v| v.as_integer())
            .unwrap_or(0)
    }

    fn text(&self, section: &str, key: &str) -> String {
        match self.value(section, key) {
            Some(toml::Value::String(s)) => s,
            Some(other) => other.to_string(),
            None => String::new(),
        }
    }

    /// IT fixed this setting: shown as "Managed" (organization computers
    /// only; personal computers never lock anything).
    fn managed(&self, section: &str, key: &str) -> bool {
        self.organization() && self.layers.get(section, key).is_some_and(|e| e.locked)
    }

    /// IT's maximum for this setting, if any.
    fn limit(&self, section: &str, key: &str) -> Option<i64> {
        if !self.organization() {
            return None;
        }
        self.layers.get(section, key).and_then(|e| e.limit)
    }
}

fn save(section: &'static str, key: &'static str, toml: String) -> Task<Message> {
    Task::perform(
        async move {
            call(
                false,
                (SETTINGS_NAME, SETTINGS_PATH, SETTINGS_IFACE),
                "Set",
                (section, key, toml.as_str()),
            )
            .await
            .map(|_| ())
        },
        Message::Saved,
    )
}

fn quoted(s: &str) -> String {
    format!("\"{}\"", s.replace(['\\', '"'], ""))
}

fn spawn(program: &str, args: &[&str]) {
    if let Err(e) = std::process::Command::new(program).args(args).spawn() {
        tracing::warn!("{program}: {e}");
    }
}

/// Runs a command, then reloads the page.
fn command(program: &'static str, args: Vec<String>, good: &'static str) -> Task<Message> {
    Task::perform(
        async move {
            let args: Vec<&str> = args.iter().map(String::as_str).collect();
            settings_sys::run(program, &args).await.map(|_| ())
        },
        move |r| Message::Done(r, good),
    )
}

// ------------------------------------------------------------ update

fn update(a: &mut App, message: Message) -> Task<Message> {
    match message {
        Message::Open(page) => {
            a.page = page;
            a.list_open = false;
            a.note = None;
            return load_page(page);
        }
        Message::ShowList => a.list_open = true,
        Message::Query(q) => {
            a.query = q;
            // Typing in the search box opens the first page that matches.
            if let Some(page) = Page::ALL.into_iter().find(|p| p.matches(&a.query)) {
                if page != a.page && !a.query.trim().is_empty() {
                    a.page = page;
                    a.note = None;
                    return load_page(page);
                }
            }
        }
        Message::Loaded(l) => {
            a.busy = false;
            match l {
                Loaded::Account(acc) => {
                    a.name_edit.clone_from(&acc.name);
                    a.account = acc;
                }
                Loaded::Network(n, home) => {
                    a.network = n;
                    a.homenet = home;
                }
                Loaded::Sound(d) => a.devices = d,
                Loaded::Power(m) => a.modes = m,
                Loaded::Clock(c) => a.clock = c,
                Loaded::Language(l) => a.language = l,
                Loaded::Security(s) => a.security = s,
                Loaded::About(ab) => a.about = ab,
            }
        }
        Message::InstallNvidia => {
            a.nvidia_job = NvidiaJob::Working;
            return Task::perform(settings_sys::install_nvidia(), Message::NvidiaDone);
        }
        Message::NvidiaDone(result) => {
            let added_key = matches!(&result, Ok(code) if !code.is_empty());
            a.nvidia_job = match result {
                Ok(code) => NvidiaJob::Done(code),
                Err(why) => NvidiaJob::Failed(why),
            };
            if added_key {
                return Task::perform(disk_state(), |(disk, _, _, _)| {
                    Message::NvidiaChip(disk == "chip")
                });
            }
        }
        Message::NvidiaChip(chip) => a.nvidia_chip = chip,
        Message::Set(section, key, value) => return save(section, key, value),
        Message::Saved(result) => {
            a.reload_layers();
            a.note = result.err().map(|e| (e, false));
        }
        Message::Done(result, good) => {
            a.busy = false;
            a.reload_layers();
            a.note = Some(match result {
                Ok(()) => (good.to_string(), true),
                Err(e) if e.contains("Not authorized") || e.contains("dismissed") => (
                    "Nothing was changed: the password was not given.".into(),
                    false,
                ),
                Err(e) => (e, false),
            });
            return load_page(a.page);
        }
        Message::SettingsChanged => a.reload_layers(),
        Message::Resized(w) => a.width = w,
        Message::Focus(f) => a.focused = f,
        Message::NameEdit(n) => a.name_edit = n,
        Message::SaveName => {
            let name = a.name_edit.clone();
            a.busy = true;
            return Task::perform(
                async move { system_unit(AUDIT, "SetRealName", (name,)).await },
                |r| Message::Done(r, "Your name was changed."),
            );
        }
        Message::PersonForm(open) => {
            a.person = open.then(NewPerson::default);
        }
        Message::PersonName(n) => {
            if let Some(p) = a.person.as_mut() {
                if !p.user_typed {
                    p.user = suggest_account(&n);
                }
                p.name = n;
            }
        }
        Message::PersonUser(u) => {
            if let Some(p) = a.person.as_mut() {
                p.user_typed = !u.is_empty();
                p.user = u;
            }
        }
        Message::PersonPassword(pw) => {
            if let Some(p) = a.person.as_mut() {
                p.password = pw;
            }
        }
        Message::PersonAgain(pw) => {
            if let Some(p) = a.person.as_mut() {
                p.again = pw;
            }
        }
        Message::PersonAdmin(on) => {
            if let Some(p) = a.person.as_mut() {
                p.admin = on;
            }
        }
        Message::PersonAdd => {
            let Some(p) = a.person.as_mut() else {
                return Task::none();
            };
            if p.name.trim().is_empty() || p.user.is_empty() {
                a.note = Some(("Type the person's name and account name.".into(), false));
                return Task::none();
            }
            if p.password != p.again {
                a.note = Some(("The two passwords are not the same.".into(), false));
                return Task::none();
            }
            if p.password.chars().count() < 8 {
                a.note = Some(("Use at least 8 characters.".into(), false));
                return Task::none();
            }
            let body = (
                p.name.trim().to_string(),
                p.user.clone(),
                std::mem::take(&mut p.password),
                p.admin,
            );
            p.again.clear();
            a.busy = true;
            return Task::perform(
                async move { system_unit(AUDIT, "AddPerson", body).await },
                Message::PersonAdded,
            );
        }
        Message::PersonAdded(result) => {
            if result.is_ok() {
                a.person = None;
            }
            return update(
                a,
                Message::Done(result, "The person was added. They can sign in now."),
            );
        }
        Message::Password(p) => a.password = p,
        Message::PasswordAgain(p) => a.password_again = p,
        Message::SavePassword => {
            if a.password != a.password_again {
                a.note = Some(("The two passwords are not the same.".into(), false));
                return Task::none();
            }
            if a.password.chars().count() < 8 {
                a.note = Some(("Use at least 8 characters.".into(), false));
                return Task::none();
            }
            let pw = std::mem::take(&mut a.password);
            a.password_again.clear();
            a.busy = true;
            return Task::perform(
                async move { system_unit(AUDIT, "SetPassword", (pw,)).await },
                |r| Message::Done(r, "Your password was changed."),
            );
        }
        Message::Address(t) => a.address = t,
        Message::Connect => {
            if let Err(e) = meridian_config::organization::check_address(&a.address) {
                a.note = Some((e.to_string(), false));
                return Task::none();
            }
            let address = a.address.trim().to_string();
            a.busy = true;
            return Task::perform(
                async move { system_unit(AUDIT, "ConnectOrganization", (address,)).await },
                |r| Message::Done(r, "Connected. This is now an organization computer."),
            );
        }
        Message::SetAuditor(user, on) => {
            a.busy = true;
            return Task::perform(
                async move { system_unit(AUDIT, "SetAuditor", (user, on)).await },
                move |r| {
                    Message::Done(
                        r,
                        if on {
                            "Saved. They can read the audit log from their next sign-in."
                        } else {
                            "Saved. They can no longer read the audit log."
                        },
                    )
                },
            );
        }
        Message::Disconnect => {
            a.busy = true;
            return Task::perform(
                async move { system_unit(AUDIT, "DisconnectOrganization", ()).await },
                |r| Message::Done(r, "Disconnected. This is now a personal computer."),
            );
        }
        Message::ForgetWifi(name) => {
            return command(
                "nmcli",
                vec!["connection".into(), "delete".into(), "id".into(), name],
                "The network was forgotten.",
            )
        }
        Message::VpnUp(name) => {
            return command(
                "nmcli",
                vec!["connection".into(), "up".into(), "id".into(), name],
                "The VPN is connected.",
            )
        }
        Message::VpnDown(name) => {
            return command(
                "nmcli",
                vec!["connection".into(), "down".into(), "id".into(), name],
                "The VPN is disconnected.",
            )
        }
        Message::ForgetBluetooth(address) => {
            return command(
                "bluetoothctl",
                vec!["remove".into(), address],
                "The device was forgotten.",
            )
        }
        Message::OutputDevice(id) | Message::InputDevice(id) => {
            return Task::perform(
                sound::wpctl(vec!["set-default".into(), id.to_string()]),
                |()| Message::Open(Page::Sound),
            );
        }
        Message::PowerMode(mode) => {
            a.modes.active.clone_from(&mode);
            return Task::perform(
                async move {
                    let conn = zbus::Connection::system()
                        .await
                        .map_err(|e| e.to_string())?;
                    battery::set_mode(&conn, mode).await
                },
                |r| Message::Done(r, "The power mode was changed."),
            );
        }
        Message::ZoneQuery(q) => a.zone_query = q,
        Message::Zone(zone) => {
            a.zone_query.clear();
            return Task::perform(
                async move { system_unit(TIMEDATE, "SetTimezone", (zone, true)).await },
                |r| Message::Done(r, "The time zone was changed."),
            );
        }
        Message::Automatic(on) => {
            return Task::perform(
                async move { system_unit(TIMEDATE, "SetNTP", (on, true)).await },
                |r| Message::Done(r, "Saved."),
            );
        }
        Message::LanguagePick(locale) => {
            let formats = if a.language.formats.is_empty() {
                a.language.language.clone()
            } else {
                a.language.formats.clone()
            };
            return set_locale(
                locale,
                formats,
                "Language changed. Apps already open switch when you open them again.",
            );
        }
        Message::FormatsPick(formats) => {
            let lang = a.language.language.clone();
            return set_locale(
                lang,
                formats,
                "Formats changed. Apps already open switch when you open them again.",
            );
        }
        Message::LayoutQuery(q) => a.layout_query = q,
        Message::Layout(layout) => {
            let layouts = settings_sys::toggle_layout(&a.language.layouts, &layout);
            a.layout_query.clear();
            return Task::perform(
                async move { system_unit(LANGUAGE, "SetKeyboardLayouts", (layouts,)).await },
                |r| Message::Done(r, "Keyboard layouts changed."),
            );
        }
        Message::Report(when) => {
            a.reported.insert(when);
            let text = settings_sys::when(u64::try_from(when).unwrap_or(0));
            return Task::perform(
                async move { system_unit(AUDIT, "ReportSignIn", (text,)).await },
                |r| Message::Done(r, "Reported. Your IT department will see it."),
            );
        }
        Message::Firewall(on) => {
            a.busy = true;
            return Task::perform(
                async move { system_unit(FIREWALL, "SetEnabled", (on,)).await },
                move |r| {
                    Message::Done(
                        r,
                        if on {
                            "The firewall is on."
                        } else {
                            "The firewall is off. Turn it back on soon."
                        },
                    )
                },
            );
        }
        Message::FingerAdd => {
            a.finger = Some(fprint::Step::Touch(0));
            return Task::run(fprint::enroll(a.account.user.clone()), Message::FingerStep);
        }
        Message::FingerStep(step) => {
            let done = step == fprint::Step::Done;
            a.finger = Some(step);
            if done {
                a.finger = None;
                a.note = Some(("Fingerprint added.".into(), true));
                return load_page(a.page);
            }
        }
        Message::FingerRemove => {
            a.busy = true;
            a.finger = None;
            let user = a.account.user.clone();
            return Task::perform(fprint::remove_all(user), |r| {
                Message::Done(r, "Fingerprints removed.")
            });
        }
        Message::DiskPass(t) => a.disk_pass = t,
        Message::DiskPin(t) => a.disk_pin = t,
        Message::DiskPin2(t) => a.disk_pin2 = t,
        Message::DiskSetUp => {
            if a.disk_pin != a.disk_pin2 {
                a.note = Some(("The two PINs are not the same.".into(), false));
                return Task::none();
            }
            a.busy = true;
            let pass = std::mem::take(&mut a.disk_pass);
            let pin = std::mem::take(&mut a.disk_pin);
            a.disk_pin2.clear();
            return Task::perform(
                async move { system_unit(DISK, "SetUpChipPin", (pass, pin)).await },
                |r| Message::Done(r, "Done. At start-up, type your PIN to unlock the disk."),
            );
        }
        Message::RecoveryShow => {
            a.busy = true;
            return Task::perform(recovery_key("ShowRecoveryKey", None), Message::RecoveryShown);
        }
        Message::RecoveryPass(t) => a.recovery_pass = t,
        Message::RecoveryNew => {
            a.busy = true;
            let pass = std::mem::take(&mut a.recovery_pass);
            return Task::perform(
                recovery_key("NewRecoveryKey", Some(pass)),
                Message::RecoveryShown,
            );
        }
        Message::RecoveryShown(result) => {
            a.busy = false;
            match result {
                Ok(key) => {
                    a.recovery_key = Some(key);
                    a.note = None;
                }
                Err(e) if e.contains("Not authorized") || e.contains("dismissed") => {
                    a.note = Some(("Nothing was shown: the password was not given.".into(), false));
                }
                Err(e) => a.note = Some((e, false)),
            }
        }
        Message::RecoverySaved => {
            a.busy = true;
            a.recovery_key = None;
            return Task::perform(
                async move { system_unit(DISK, "RecoveryKeySaved", ()).await },
                |r| {
                    Message::Done(
                        r,
                        "Keep your recovery key somewhere safe. This computer no longer keeps a copy.",
                    )
                },
            );
        }
        Message::HomeName(t) => a.hn_name = t,
        Message::HomeCode(t) => a.hn_code = t,
        Message::HomeCreate | Message::HomeJoin | Message::HomeShowCode | Message::HomeLeave => {
            let (method, arg, good) = match message {
                Message::HomeCreate => (
                    "Create",
                    a.hn_name.trim().to_string(),
                    "Your home network is ready.",
                ),
                Message::HomeJoin => (
                    "Join",
                    a.hn_code.clone(),
                    "This computer joined the home network.",
                ),
                Message::HomeShowCode => (
                    "ShowCode",
                    String::new(),
                    "Type the code on the other computer.",
                ),
                _ => (
                    "Leave",
                    String::new(),
                    "This computer left the home network.",
                ),
            };
            a.busy = true;
            if method == "Join" {
                a.note = Some(("Looking for the computer showing the code…".into(), true));
            }
            return Task::perform(
                async move {
                    tokio::task::spawn_blocking(move || {
                        meridian_shell::home_source::call(method, (arg, Vec::new())).map(|_| ())
                    })
                    .await
                    .unwrap_or_else(|e| Err(e.to_string()))
                },
                move |r| Message::Done(r, good),
            );
        }
        Message::CopyLost => {
            a.note = Some(("Copied.".into(), true));
            return iced::clipboard::write(a.security.lost.clone());
        }
        Message::OpenShortcuts => spawn("meridian-shortcuts", &[]),
        Message::PlaySound(name) => meridian_shell::sounds::play(&name),
        Message::Speed(v) => a.speed = v,
        Message::SpeedDone => {
            return save(
                "touchpad",
                "pointer_speed",
                (a.speed.round() as i64).clamp(-100, 100).to_string(),
            )
        }
        Message::OpenAppearance => spawn("meridian-appearance", &[]),
    }
    Task::none()
}

/// The language (LANG) and the formats (LC_TIME, LC_NUMERIC,
/// LC_MONETARY, LC_PAPER, LC_MEASUREMENT).
fn set_locale(lang: String, formats: String, good: &'static str) -> Task<Message> {
    let mut list = vec![format!("LANG={lang}")];
    if !formats.is_empty() && formats != lang {
        for part in [
            "LC_TIME",
            "LC_NUMERIC",
            "LC_MONETARY",
            "LC_PAPER",
            "LC_MEASUREMENT",
        ] {
            list.push(format!("{part}={formats}"));
        }
    }
    Task::perform(
        async move { system_unit(LANGUAGE, "SetLanguage", (list,)).await },
        move |r| Message::Done(r, good),
    )
}

// ------------------------------------------------------------ widgets

fn bold() -> Font {
    Font {
        weight: iced::font::Weight::Bold,
        ..Font::DEFAULT
    }
}

type El<'a> = Element<'a, Message>;

fn heading(look: Look, label: &str) -> El<'_> {
    container(text(label).size(14).font(bold()).color(look.text))
        .padding(iced::Padding::from([16, 0]).bottom(6))
        .into()
}

/// A card holding rows, with lines between them.
fn card<'a>(look: Look, rows: Vec<El<'a>>) -> El<'a> {
    let mut col = Column::new();
    let n = rows.len();
    for (i, r) in rows.into_iter().enumerate() {
        col = col.push(container(r).padding([10, 14]).width(Length::Fill));
        if i + 1 < n {
            col = col.push(container(Space::new()).width(Length::Fill).height(1).style(
                move |_: &Theme| container::Style {
                    background: Some(Background::Color(look.line)),
                    ..container::Style::default()
                },
            ));
        }
    }
    container(col).width(Length::Fill).style(look.card()).into()
}

/// The padlock and "Managed" (organization computers only).
fn managed_badge(look: Look) -> El<'static> {
    row![
        image(symbols::handle(
            Symbol::Padlock,
            14,
            meridian_shell::style::rgb(look.text_2)
        ))
        .width(14)
        .height(14),
        text("Managed").size(12).color(look.text_2)
    ]
    .spacing(4)
    .align_y(Alignment::Center)
    .into()
}

/// A row: a label (and a line of explanation) with a control at the end.
fn line<'a>(a: &App, label: &'a str, explain: Option<String>, control: El<'a>) -> El<'a> {
    let look = a.look;
    let mut words = Column::new()
        .spacing(2)
        .push(text(label).size(14).color(look.text));
    if let Some(e) = explain {
        words = words.push(text(e).size(12).color(look.text_2));
    }
    let mut items: Vec<El<'a>> = vec![container(words).width(Length::Fill).into(), control];
    if a.rtl {
        items.reverse();
    }
    Row::with_children(items)
        .spacing(12)
        .align_y(Alignment::Center)
        .into()
}

/// A row whose control IT may have locked: the control, or "Managed".
fn setting_line<'a>(
    a: &App,
    section: &str,
    key: &str,
    label: &'a str,
    explain: Option<String>,
    control: El<'a>,
) -> El<'a> {
    if a.managed(section, key) {
        line(a, label, explain, managed_badge(a.look))
    } else {
        line(a, label, explain, control)
    }
}

/// Side-by-side choices; the chosen one is filled with the accent.
fn segments<'a>(look: Look, items: Vec<(String, bool, Option<Message>)>) -> El<'a> {
    let mut r = Row::new().spacing(4);
    for (label, chosen, press) in items {
        r = r.push(
            button(text(label).size(13))
                .padding([5, 12])
                .style(if chosen {
                    Box::new(look.primary()) as Box<dyn Fn(&Theme, button::Status) -> button::Style>
                } else {
                    Box::new(look.secondary())
                })
                // The chosen one stays pressable (choosing it again changes
                // nothing), so it is not drawn faded like an unavailable one.
                .on_press_maybe(press),
        );
    }
    r.wrap().into()
}

/// On and Off.
fn switch<'a>(look: Look, on: bool, section: &'static str, key: &'static str) -> El<'a> {
    segments(
        look,
        vec![
            (
                "On".into(),
                on,
                Some(Message::Set(section, key, "true".into())),
            ),
            (
                "Off".into(),
                !on,
                Some(Message::Set(section, key, "false".into())),
            ),
        ],
    )
}

/// Minute choices (0 = never), with IT's maximum respected.
fn minutes<'a>(
    a: &App,
    section: &'static str,
    key: &'static str,
    choices: &[i64],
    never: bool,
) -> El<'a> {
    let now = a.number(section, key);
    let limit = a.limit(section, key);
    let mut items: Vec<(String, bool, Option<Message>)> = choices
        .iter()
        .map(|m| {
            let allowed = limit.is_none_or(|l| *m <= l);
            (
                if *m >= 60 {
                    format!("{} h", m / 60)
                } else {
                    format!("{m} min")
                },
                now == *m,
                allowed.then(|| Message::Set(section, key, m.to_string())),
            )
        })
        .collect();
    if never && limit.is_none() {
        items.push((
            "Never".into(),
            now == 0,
            Some(Message::Set(section, key, "0".into())),
        ));
    }
    segments(a.look, items)
}

fn small_button<'a>(look: Look, label: &'a str, press: Option<Message>) -> El<'a> {
    button(text(label).size(13))
        .padding([5, 12])
        .style(look.secondary())
        .on_press_maybe(press)
        .into()
}

fn primary_button<'a>(look: Look, label: &'a str, press: Option<Message>) -> El<'a> {
    button(text(label).size(13))
        .padding([6, 14])
        .style(look.primary())
        .on_press_maybe(press)
        .into()
}

fn note_text(look: Look, s: impl Into<String>) -> El<'static> {
    text(s.into()).size(12).color(look.text_2).into()
}

fn input<'a>(
    look: Look,
    hint: &str,
    value: &str,
    on: fn(String) -> Message,
) -> iced::widget::TextInput<'a, Message> {
    let _ = look;
    text_input(hint, value).on_input(on).padding(8).size(14)
}

// ------------------------------------------------------------ pages

/// Settings → Account → Fingerprint (Milestone 16, D51).
fn fingerprint_line(a: &App) -> El<'_> {
    let look = a.look;
    let ready = !a.busy;
    if let Some(step) = &a.finger {
        // Adding one now.
        let (words, more) = match step {
            fprint::Step::Touch(0) => (
                "Touch the fingerprint reader with your finger.".into(),
                true,
            ),
            fprint::Step::Touch(n) => (
                format!("Good. Lift your finger and touch the reader again ({n} so far)."),
                true,
            ),
            fprint::Step::Retry(why) => (why.clone(), true),
            fprint::Step::Done => ("Fingerprint added.".into(), false),
            fprint::Step::Failed(why) => (why.clone(), false),
        };
        return line(
            a,
            "Fingerprint",
            Some(words),
            if more {
                Space::new().into()
            } else {
                small_button(look, "Try again", ready.then_some(Message::FingerAdd))
            },
        );
    }
    match a.account.fingerprints {
        None => line(
            a,
            "Fingerprint",
            Some("No fingerprint reader found on this computer.".into()),
            Space::new().into(),
        ),
        Some(0) => line(
            a,
            "Fingerprint",
            Some("Sign in and unlock by touching the reader.".into()),
            small_button(look, "Add fingerprint", ready.then_some(Message::FingerAdd)),
        ),
        Some(n) => line(
            a,
            "Fingerprint",
            Some(if n == 1 {
                "1 finger added. Use it at sign-in and on the lock screen.".into()
            } else {
                format!("{n} fingers added. Use them at sign-in and on the lock screen.")
            }),
            row![
                small_button(look, "Add another", ready.then_some(Message::FingerAdd)),
                small_button(look, "Remove all", ready.then_some(Message::FingerRemove)),
            ]
            .spacing(8)
            .into(),
        ),
    }
}

/// Settings → Account → People on this computer (D74).
/// Who may read the audit log (D32), chosen here with the administrator
/// password (D96): each person on this computer, with Allow or Stop.
fn auditor_section(a: &App) -> Vec<El<'_>> {
    let look = a.look;
    let ready = !a.busy;
    let acc = &a.account;
    let mut rows: Vec<El<'_>> = vec![note_text(
        look,
        if acc.auditors.is_empty() {
            "Nobody can read the audit log yet. Choose who can; the administrator \
             password is needed, and each change is recorded in the log."
        } else {
            "The people below marked \u{201c}Can read the audit log\u{201d} can open \
             the Audit Log app with their own password. Each change is recorded."
        },
    )];
    // Everyone on this computer, then any auditor who isn't listed there.
    let mut people: Vec<(&str, &str)> = acc
        .people
        .iter()
        .map(|(user, name, _)| (user.as_str(), name.as_str()))
        .collect();
    for user in &acc.auditors {
        if !people.iter().any(|(u, _)| u == user) {
            people.push((user, user));
        }
    }
    for (user, name) in people {
        let auditor = acc.auditors.iter().any(|u| u == user);
        rows.push(line(
            a,
            name,
            Some(if auditor {
                "Can read the audit log".into()
            } else {
                "Can\u{2019}t read the audit log".into()
            }),
            small_button(
                look,
                if auditor { "Stop" } else { "Allow" },
                ready.then_some(Message::SetAuditor(user.to_string(), !auditor)),
            ),
        ));
    }
    vec![heading(look, "Audit log readers"), card(look, rows)]
}

fn people_section(a: &App) -> Vec<El<'_>> {
    let look = a.look;
    let ready = !a.busy;
    let mut rows: Vec<El<'_>> = Vec::new();
    if a.organization() {
        rows.push(note_text(
            look,
            "Your organization manages the accounts on this computer.",
        ));
        return vec![heading(look, "People on this computer"), card(look, rows)];
    }
    for (user, name, admin) in &a.account.people {
        let me = *user == a.account.user;
        let mut about = if *admin {
            "Administrator".to_string()
        } else {
            "Standard account".to_string()
        };
        if me {
            about.push_str(" · You");
        }
        rows.push(line(
            a,
            name,
            Some(about),
            text(user.clone()).size(13).color(look.text_2).into(),
        ));
    }
    match &a.person {
        None => rows.push(line(
            a,
            "Add a person",
            Some("They get their own account, files and settings.".into()),
            small_button(
                look,
                "Add a person",
                ready.then_some(Message::PersonForm(true)),
            ),
        )),
        Some(p) => {
            let ok =
                ready && !p.name.trim().is_empty() && !p.user.is_empty() && !p.password.is_empty();
            rows.push(
                column![
                    text("Add a person").size(14).color(look.text),
                    input(look, "Their name", &p.name, Message::PersonName),
                    input(
                        look,
                        "Account name (to sign in)",
                        &p.user,
                        Message::PersonUser
                    ),
                    note_text(
                        look,
                        "Small letters and numbers. It can't be changed later."
                    ),
                    input(
                        look,
                        "Password (at least 8 characters)",
                        &p.password,
                        Message::PersonPassword
                    )
                    .secure(true),
                    input(look, "Password again", &p.again, Message::PersonAgain)
                        .secure(true)
                        .on_submit(Message::PersonAdd),
                    iced::widget::checkbox(p.admin)
                        .label("Administrator: can install apps and change settings for everyone")
                        .size(16)
                        .text_size(13)
                        .on_toggle(Message::PersonAdmin),
                    note_text(
                        look,
                        "The administrator password is needed to add a person."
                    ),
                    row![
                        small_button(look, "Cancel", ready.then_some(Message::PersonForm(false))),
                        primary_button(look, "Add person", ok.then_some(Message::PersonAdd)),
                    ]
                    .spacing(8),
                ]
                .spacing(6)
                .into(),
            );
        }
    }
    vec![heading(look, "People on this computer"), card(look, rows)]
}

fn account_page(a: &App) -> Vec<El<'_>> {
    let look = a.look;
    let acc = &a.account;
    let ready = !a.busy;
    let mut out = vec![
        heading(look, "You"),
        card(
            look,
            vec![
                line(
                    a,
                    "Account name",
                    Some("Used to sign in. It cannot be changed.".into()),
                    text(acc.user.clone()).size(14).color(look.text_2).into(),
                ),
                column![
                    text("Your name").size(14).color(look.text),
                    row![
                        input(look, "Your name", &a.name_edit, Message::NameEdit)
                            .on_submit(Message::SaveName),
                        small_button(
                            look,
                            "Save",
                            (ready && a.name_edit.trim() != acc.name).then_some(Message::SaveName)
                        ),
                    ]
                    .spacing(8)
                    .align_y(Alignment::Center),
                ]
                .spacing(6)
                .into(),
                column![
                    text("Change password").size(14).color(look.text),
                    note_text(
                        look,
                        "At least 8 characters. You will be asked for your current password."
                    ),
                    input(look, "New password", &a.password, Message::Password).secure(true),
                    input(
                        look,
                        "New password again",
                        &a.password_again,
                        Message::PasswordAgain
                    )
                    .secure(true)
                    .on_submit(Message::SavePassword),
                    primary_button(
                        look,
                        "Change password",
                        (ready && !a.password.is_empty()).then_some(Message::SavePassword)
                    ),
                ]
                .spacing(6)
                .into(),
                fingerprint_line(a),
            ],
        ),
    ];
    out.extend(people_section(a));
    out.push(heading(look, "Work or school"));
    if a.organization() {
        let rows = vec![line(
            a,
            "Connected to an organization",
            Some(if acc.organization_address.is_empty() {
                "This computer is managed by your organization.".into()
            } else {
                format!("Managed by {}.", acc.organization_address)
            }),
            small_button(look, "Disconnect", ready.then_some(Message::Disconnect)),
        )];
        out.push(card(look, rows));
        out.extend(auditor_section(a));
    } else {
        out.push(card(
            look,
            vec![column![
                text("Connect to an organization").size(14).color(look.text),
                note_text(
                    look,
                    "For a computer from your work or school. Type the address IT gave you; \
                     an administrator password is needed. Your organization can then manage \
                     security settings and see an activity log."
                ),
                row![
                    input(look, "organization.example", &a.address, Message::Address)
                        .on_submit(Message::Connect),
                    primary_button(
                        look,
                        "Connect",
                        (ready && !a.address.trim().is_empty()).then_some(Message::Connect)
                    ),
                ]
                .spacing(8)
                .align_y(Alignment::Center),
            ]
            .spacing(6)
            .into()],
        ));
    }
    out
}

fn network_page(a: &App) -> Vec<El<'_>> {
    let look = a.look;
    let n = &a.network;
    let mut wifi: Vec<El<'_>> = n
        .wifi
        .iter()
        .map(|name| {
            line(
                a,
                name,
                None,
                small_button(look, "Forget", Some(Message::ForgetWifi(name.clone()))),
            )
        })
        .collect();
    if wifi.is_empty() {
        wifi.push(note_text(
            look,
            "No saved networks. Join one from the Wi-Fi panel on the top bar.",
        ));
    }
    let mut out = vec![heading(look, "Saved Wi-Fi networks"), card(look, wifi)];
    if a.organization() {
        let mut vpn: Vec<El<'_>> = n
            .vpn
            .iter()
            .map(|name| {
                line(
                    a,
                    name,
                    None,
                    row![
                        small_button(look, "Connect", Some(Message::VpnUp(name.clone()))),
                        small_button(look, "Disconnect", Some(Message::VpnDown(name.clone()))),
                    ]
                    .spacing(6)
                    .into(),
                )
            })
            .collect();
        if vpn.is_empty() {
            vpn.push(note_text(
                look,
                "Your organization has not set up a VPN on this computer.",
            ));
        }
        out.push(heading(look, "VPN"));
        out.push(card(look, vpn));
    }
    let mut bt: Vec<El<'_>> = n
        .bluetooth
        .iter()
        .map(|(address, name)| {
            line(
                a,
                if name.is_empty() { address } else { name },
                None,
                small_button(
                    look,
                    "Forget",
                    Some(Message::ForgetBluetooth(address.clone())),
                ),
            )
        })
        .collect();
    if bt.is_empty() {
        bt.push(note_text(
            look,
            "No paired devices. Pair one from the Bluetooth panel on the top bar.",
        ));
    }
    out.push(heading(look, "Paired Bluetooth devices"));
    out.push(card(look, bt));
    if !a.organization() {
        out.extend(home_network_section(a));
    }
    out
}

/// Settings → Network & Bluetooth → Home network (Milestone 17, D57):
/// chat with the people on the other computers at home.
fn home_network_section(a: &App) -> Vec<El<'_>> {
    let look = a.look;
    let ready = !a.busy;
    let Some(status) = &a.homenet else {
        return vec![
            heading(look, "Home network"),
            card(
                look,
                vec![note_text(look, "The home network service isn't running.")],
            ),
        ];
    };
    let rows: Vec<El<'_>> = match &status.network {
        None => vec![
            note_text(
                look,
                "Chat with the people on the other computers at home, and add them \
                 to Contacts. Messages stay on your own network.",
            ),
            column![
                text("Start a home network").size(14).color(look.text),
                row![
                    input(
                        look,
                        "A name, for example Smith Home",
                        &a.hn_name,
                        Message::HomeName
                    )
                    .on_submit(Message::HomeCreate),
                    primary_button(
                        look,
                        "Create",
                        (ready && !a.hn_name.trim().is_empty()).then_some(Message::HomeCreate)
                    ),
                ]
                .spacing(8)
                .align_y(Alignment::Center),
            ]
            .spacing(6)
            .into(),
            column![
                text("Join the home network").size(14).color(look.text),
                note_text(
                    look,
                    "On a computer that's already in it, choose Add a computer, \
                     then type the 6-digit code it shows."
                ),
                row![
                    input(look, "6-digit code", &a.hn_code, Message::HomeCode)
                        .on_submit(Message::HomeJoin),
                    primary_button(
                        look,
                        "Join",
                        (ready && a.hn_code.chars().filter(char::is_ascii_digit).count() == 6)
                            .then_some(Message::HomeJoin)
                    ),
                ]
                .spacing(8)
                .align_y(Alignment::Center),
            ]
            .spacing(6)
            .into(),
        ],
        Some(name) => {
            let mut rows = vec![
                line(
                    a,
                    "Network",
                    None,
                    text(name.clone()).size(14).color(look.text_2).into(),
                ),
                line(
                    a,
                    "This computer",
                    None,
                    text(status.computer.clone())
                        .size(14)
                        .color(look.text_2)
                        .into(),
                ),
                line(
                    a,
                    "Other computers",
                    Some("Seen on this network so far.".into()),
                    text(status.computers.to_string())
                        .size(14)
                        .color(look.text_2)
                        .into(),
                ),
            ];
            match &status.code {
                Some(code) => rows.push(
                    column![
                        text("Type this code on the other computer")
                            .size(14)
                            .color(look.text),
                        text(code.clone()).size(32).color(look.text),
                        note_text(look, "It works once, for 5 minutes."),
                    ]
                    .spacing(6)
                    .into(),
                ),
                None => rows.push(line(
                    a,
                    "Add a computer",
                    Some("Shows a code to type on the other computer.".into()),
                    small_button(
                        look,
                        "Add a computer",
                        ready.then_some(Message::HomeShowCode),
                    ),
                )),
            }
            rows.push(line(
                a,
                "Leave",
                Some("This computer stops chatting with the others. Your contacts and messages stay here.".into()),
                small_button(look, "Leave home network", ready.then_some(Message::HomeLeave)),
            ));
            rows
        }
    };
    vec![heading(look, "Home network"), card(look, rows)]
}

fn device_list<'a>(
    a: &'a App,
    devices: &'a [sound::Device],
    pick: fn(u32) -> Message,
    none: &'a str,
) -> El<'a> {
    let look = a.look;
    if devices.is_empty() {
        return note_text(look, none);
    }
    let items = devices
        .iter()
        .map(|d| (d.name.clone(), d.default, Some(pick(d.id))))
        .collect();
    let _ = look;
    container(segments(a.look, items)).into()
}

fn sound_page(a: &App) -> Vec<El<'_>> {
    let look = a.look;
    vec![
        heading(look, "Devices"),
        card(
            look,
            vec![
                column![
                    text("Output").size(14).color(look.text),
                    device_list(
                        a,
                        &a.devices.outputs,
                        Message::OutputDevice,
                        "No speakers or headphones found."
                    ),
                ]
                .spacing(6)
                .into(),
                column![
                    text("Input").size(14).color(look.text),
                    device_list(
                        a,
                        &a.devices.inputs,
                        Message::InputDevice,
                        "No microphone found."
                    ),
                ]
                .spacing(6)
                .into(),
            ],
        ),
        heading(look, "Messages"),
        card(
            look,
            vec![
                // Messaging on or off (D67), moved here from Appearance
                // Studio (your request, D83).
                setting_line(
                    a,
                    "appearance",
                    "messages",
                    "Messages",
                    Some(
                        "Off removes the Messages icon from the top bar and turns off its shortcut."
                            .into(),
                    ),
                    messages_on_off(a),
                ),
                setting_line(
                    a,
                    "messages",
                    "sound",
                    "Group chat sound",
                    Some("Plays when a group message arrives while Messages is open.".into()),
                    sound_choices(a),
                ),
            ],
        ),
    ]
}

/// Messages On or Off.
fn messages_on_off(a: &App) -> El<'_> {
    let on = a.text("appearance", "messages") != "off";
    segments(
        a.look,
        vec![
            (
                "On".into(),
                on,
                Some(Message::Set("appearance", "messages", quoted("on"))),
            ),
            (
                "Off".into(),
                !on,
                Some(Message::Set("appearance", "messages", quoted("off"))),
            ),
        ],
    )
}

/// Chime, Bell, Pop, Rising or Off, and Play to hear the chosen one.
fn sound_choices(a: &App) -> El<'_> {
    let look = a.look;
    let now = a.text("messages", "sound");
    let mut items: Vec<(String, bool, Option<Message>)> = meridian_shell::sounds::SOUNDS
        .iter()
        .map(|(key, name)| {
            (
                (*name).to_string(),
                now == *key,
                Some(Message::Set("messages", "sound", quoted(key))),
            )
        })
        .collect();
    items.push((
        "Off".into(),
        now == "off",
        Some(Message::Set("messages", "sound", quoted("off"))),
    ));
    column![
        segments(look, items),
        small_button(
            look,
            "\u{25B6} Play",
            (now != "off").then(|| Message::PlaySound(now.clone()))
        ),
    ]
    .spacing(6)
    .align_x(Alignment::End)
    .into()
}

fn display_page(a: &App) -> Vec<El<'_>> {
    let look = a.look;
    let scale = a.number("display", "scale");
    let scales = [100, 125, 150]
        .into_iter()
        .map(|s| {
            (
                format!("{s}%"),
                scale == s,
                Some(Message::Set("display", "scale", s.to_string())),
            )
        })
        .collect();
    vec![
        heading(look, "Screen"),
        card(
            look,
            vec![
                setting_line(
                    a,
                    "display",
                    "scale",
                    "Scaling",
                    Some("Makes everything on the screen bigger.".into()),
                    segments(look, scales),
                ),
                setting_line(
                    a,
                    "display",
                    "reduce_motion",
                    "Reduce motion",
                    Some(
                        "Menus and panels appear at once instead of fading and sliding in.".into(),
                    ),
                    switch(
                        look,
                        a.flag("display", "reduce_motion"),
                        "display",
                        "reduce_motion",
                    ),
                ),
                setting_line(
                    a,
                    "display",
                    "screen_off_minutes",
                    "Turn the screen off after",
                    Some("When the computer is not used.".into()),
                    minutes(
                        a,
                        "display",
                        "screen_off_minutes",
                        &[2, 5, 10, 15, 30],
                        true,
                    ),
                ),
            ],
        ),
        container(
            row![
                note_text(
                    look,
                    "Theme, colours and wallpaper are in Appearance Studio. "
                ),
                button(text("Open Appearance Studio").size(12))
                    .padding(0)
                    .style(move |_, _| button::Style {
                        text_color: look.accent,
                        ..button::Style::default()
                    })
                    .on_press(Message::OpenAppearance),
            ]
            .align_y(Alignment::Center)
            .wrap(),
        )
        .padding(iced::Padding::from([10, 0]))
        .into(),
    ]
}

fn power_page(a: &App) -> Vec<El<'_>> {
    let look = a.look;
    let modes: Vec<(String, bool, Option<Message>)> = a
        .modes
        .available
        .iter()
        .map(|m| {
            let name = battery::MODE_NAMES
                .iter()
                .find(|(id, _)| id == m)
                .map_or(m.as_str(), |(_, n)| n);
            (
                name.to_string(),
                a.modes.active == *m,
                Some(Message::PowerMode(m.clone())),
            )
        })
        .collect();
    let lock_limit = a.limit("security", "lock_screen_timeout_minutes");
    vec![
        heading(look, "Power"),
        card(
            look,
            vec![
                line(
                    a,
                    "Power mode",
                    None,
                    if modes.is_empty() {
                        note_text(look, "Not available on this computer.")
                    } else {
                        segments(look, modes)
                    },
                ),
                setting_line(
                    a,
                    "power",
                    "sleep_minutes",
                    "Sleep after",
                    Some("When the computer is not used.".into()),
                    minutes(a, "power", "sleep_minutes", &[15, 30, 60, 120], true),
                ),
                setting_line(
                    a,
                    "security",
                    "lock_screen_timeout_minutes",
                    "Lock the screen after",
                    lock_limit.map(|l| format!("Your organization allows at most {l} min.")),
                    minutes(
                        a,
                        "security",
                        "lock_screen_timeout_minutes",
                        &[1, 2, 5, 10, 15, 30],
                        true,
                    ),
                ),
            ],
        ),
    ]
}

/// A searchable list: the first matches as buttons.
fn picker<'a>(
    look: Look,
    query: &str,
    on_query: fn(String) -> Message,
    hint: &str,
    all: &'a [String],
    chosen: &[&str],
    pick: fn(String) -> Message,
) -> El<'a> {
    let q = query.trim().to_lowercase();
    let mut col = Column::new()
        .spacing(6)
        .push(input(look, hint, query, on_query));
    if !q.is_empty() {
        let found: Vec<(String, bool, Option<Message>)> = all
            .iter()
            .filter(|z| z.to_lowercase().contains(&q))
            .take(12)
            .map(|z| {
                (
                    z.clone(),
                    chosen.contains(&z.as_str()),
                    Some(pick(z.clone())),
                )
            })
            .collect();
        col = col.push(if found.is_empty() {
            note_text(look, "Nothing matches.")
        } else {
            segments(look, found)
        });
    }
    col.into()
}

fn datetime_page(a: &App) -> Vec<El<'_>> {
    let look = a.look;
    let h24 = a.flag("datetime", "clock_24h");
    vec![
        heading(look, "Time"),
        card(
            look,
            vec![
                line(
                    a,
                    "Set the time automatically",
                    Some("From the internet.".into()),
                    segments(
                        look,
                        vec![
                            (
                                "On".into(),
                                a.clock.automatic,
                                Some(Message::Automatic(true)),
                            ),
                            (
                                "Off".into(),
                                !a.clock.automatic,
                                Some(Message::Automatic(false)),
                            ),
                        ],
                    ),
                ),
                column![
                    line(
                        a,
                        "Time zone",
                        None,
                        text(if a.clock.timezone.is_empty() {
                            "\u{2026}".to_string()
                        } else {
                            a.clock.timezone.replace('_', " ")
                        })
                        .size(14)
                        .color(look.text_2)
                        .into(),
                    ),
                    picker(
                        look,
                        &a.zone_query,
                        Message::ZoneQuery,
                        "Search for a city or region",
                        &a.clock.zones,
                        &[a.clock.timezone.as_str()],
                        Message::Zone,
                    ),
                ]
                .spacing(8)
                .into(),
                setting_line(
                    a,
                    "datetime",
                    "clock_24h",
                    "24-hour clock",
                    Some(if h24 {
                        "14:05".into()
                    } else {
                        "2:05 PM".into()
                    }),
                    switch(look, h24, "datetime", "clock_24h"),
                ),
            ],
        ),
    ]
}

fn locale_choices<'a>(a: &'a App, now: &str, pick: fn(String) -> Message) -> El<'a> {
    let items = a
        .language
        .locales
        .iter()
        .map(|l| {
            (
                settings_sys::locale_label(l).to_string(),
                l == now,
                Some(pick(l.clone())),
            )
        })
        .collect();
    segments(a.look, items)
}

fn language_page(a: &App) -> Vec<El<'_>> {
    let look = a.look;
    let lang = &a.language;
    let formats = if lang.formats.is_empty() {
        lang.language.as_str()
    } else {
        lang.formats.as_str()
    };
    vec![
        heading(look, "Language"),
        card(
            look,
            vec![
                column![
                    text("Language").size(14).color(look.text),
                    note_text(look, "Right-to-left languages turn the desktop around. Changes apply right away; apps already open switch when you open them again."),
                    locale_choices(a, &lang.language, Message::LanguagePick),
                ]
                .spacing(6)
                .into(),
                column![
                    text("Formats").size(14).color(look.text),
                    note_text(look, "Dates, numbers, money and measurements."),
                    locale_choices(a, formats, Message::FormatsPick),
                ]
                .spacing(6)
                .into(),
            ],
        ),
        heading(look, "Keyboard layouts"),
        card(look, vec![layouts_block(a)]),
    ]
}

fn layouts_block(a: &App) -> El<'_> {
    let look = a.look;
    let current: Vec<&str> = a
        .language
        .layouts
        .split(',')
        .filter(|s| !s.is_empty())
        .collect();
    let in_use: Vec<(String, bool, Option<Message>)> = current
        .iter()
        .map(|l| {
            (
                format!("{l}  \u{2715}"),
                false,
                (current.len() > 1).then(|| Message::Layout((*l).to_string())),
            )
        })
        .collect();
    column![
        text("In use").size(14).color(look.text),
        note_text(look, "Changes apply right away."),
        if in_use.is_empty() {
            note_text(look, "us")
        } else {
            segments(look, in_use)
        },
        picker(
            look,
            &a.layout_query,
            Message::LayoutQuery,
            "Add a layout (for example fr or de)",
            &a.language.all_layouts,
            &current,
            Message::Layout,
        ),
    ]
    .spacing(6)
    .into()
}

fn keyboard_page(a: &App) -> Vec<El<'_>> {
    let look = a.look;
    let style = a.text("switcher", "style");
    vec![
        heading(look, "Keyboard layouts"),
        card(look, vec![layouts_block(a)]),
        heading(look, "Window switcher"),
        card(
            look,
            vec![
                line(
                    a,
                    "Shown",
                    Some("The switcher is always on.".into()),
                    text("Always on").size(13).color(look.text_2).into(),
                ),
                setting_line(
                    a,
                    "switcher",
                    "style",
                    "Style",
                    None,
                    segments(
                        look,
                        vec![
                            (
                                "Icons".into(),
                                style == "icons",
                                Some(Message::Set("switcher", "style", quoted("icons"))),
                            ),
                            (
                                "List".into(),
                                style == "list",
                                Some(Message::Set("switcher", "style", quoted("list"))),
                            ),
                        ],
                    ),
                ),
                line(
                    a,
                    "Colors",
                    Some("Button and border colors are in Appearance Studio.".into()),
                    small_button(look, "Open", Some(Message::OpenAppearance)),
                ),
            ],
        ),
        heading(look, "Shortcuts"),
        card(
            look,
            vec![line(
                a,
                "Keyboard shortcuts",
                None,
                small_button(look, "Open Shortcuts", Some(Message::OpenShortcuts)),
            )],
        ),
    ]
}

fn touchpad_page(a: &App) -> Vec<El<'_>> {
    let look = a.look;
    let speed: El<'_> = row![
        text("Slow").size(12).color(look.text_2),
        iced::widget::slider(-100.0..=100.0, a.speed, Message::Speed)
            .step(5.0_f32)
            .on_release(Message::SpeedDone)
            .width(220),
        text("Fast").size(12).color(look.text_2),
    ]
    .spacing(8)
    .align_y(Alignment::Center)
    .into();
    let gesture = |label: &'static str, what: &'static str| {
        line(
            a,
            label,
            None,
            text(what).size(13).color(look.text_2).into(),
        )
    };
    vec![
        heading(look, "Touchpad"),
        card(
            look,
            vec![
                setting_line(
                    a,
                    "touchpad",
                    "tap_to_click",
                    "Tap to click",
                    Some("Tap the touchpad instead of pressing it.".into()),
                    switch(
                        look,
                        a.flag("touchpad", "tap_to_click"),
                        "touchpad",
                        "tap_to_click",
                    ),
                ),
                setting_line(
                    a,
                    "touchpad",
                    "natural_scrolling",
                    "Natural scrolling",
                    Some("Content moves with your fingers, like on a phone.".into()),
                    switch(
                        look,
                        a.flag("touchpad", "natural_scrolling"),
                        "touchpad",
                        "natural_scrolling",
                    ),
                ),
                setting_line(
                    a,
                    "touchpad",
                    "pointer_speed",
                    "Pointer speed",
                    Some("For the touchpad and mice.".into()),
                    speed,
                ),
            ],
        ),
        heading(look, "Three-finger gestures"),
        card(
            look,
            vec![
                gesture("Swipe left or right", "Next or previous desktop"),
                gesture("Swipe up", "Arrange windows into tiles"),
                gesture("Swipe down", "Minimize all windows"),
            ],
        ),
    ]
}

fn desktops_page(a: &App) -> Vec<El<'_>> {
    let look = a.look;
    let count = a.number("desktops", "count");
    let counts = (1..=9)
        .map(|n| {
            (
                n.to_string(),
                count == n,
                Some(Message::Set("desktops", "count", n.to_string())),
            )
        })
        .collect();
    vec![
        heading(look, "Desktops"),
        card(
            look,
            vec![
                setting_line(
                    a,
                    "desktops",
                    "count",
                    "Number of desktops",
                    Some("Windows on a removed desktop move to the last one.".into()),
                    segments(look, counts),
                ),
                setting_line(
                    a,
                    "desktops",
                    "snapping",
                    "Snapping",
                    Some("Drag a window to a screen edge to fill that half.".into()),
                    switch(look, a.flag("desktops", "snapping"), "desktops", "snapping"),
                ),
            ],
        ),
    ]
}

/// Settings → Security → Disk encryption (Milestone 16, D51).
fn disk_section(a: &App) -> Vec<El<'_>> {
    let look = a.look;
    let ready = !a.busy;
    let sec = &a.security;
    let status = match (sec.disk.as_str(), sec.chip) {
        ("none", _) => "This disk is not encrypted. Encryption is chosen when Amana is installed.",
        ("passphrase", true) => {
            "Encrypted. At start-up it unlocks with your passphrase. You can unlock it with the \
             security chip and a short PIN instead."
        }
        ("passphrase", false) => {
            "Encrypted. At start-up it unlocks with your passphrase. This computer has no \
             security chip, so a PIN can't be used."
        }
        ("chip", _) => {
            "Encrypted. At start-up it unlocks with the security chip and your PIN. Your \
             passphrase still works if you forget the PIN."
        }
        _ => "Unknown.",
    };
    // D90: after NVIDIA's driver added a key, the PIN is set up again.
    let status = if sec.pin_again {
        "Your computer asked for the disk password at start-up because NVIDIA's driver \
         added a new security key. That's normal, and your files are safe. Set up your PIN \
         below to use it again."
    } else {
        status
    };
    let mut rows: Vec<El<'_>> = vec![note_text(look, status)];
    let can_set_up = sec.chip && matches!(sec.disk.as_str(), "passphrase" | "chip");
    if can_set_up {
        rows.push(
            column![
                text(if sec.pin_again {
                    "Turn your PIN back on"
                } else if sec.disk == "chip" {
                    "Change the PIN"
                } else {
                    "Unlock with the security chip and a PIN"
                })
                .size(14)
                .color(look.text),
                note_text(
                    look,
                    if sec.pin_again {
                        "Type your disk password, then your PIN (the same one as before is \
                         fine). You will also be asked for the administrator password."
                    } else {
                        "At least 4 characters. You will also be asked for the administrator \
                         password."
                    }
                ),
                input(look, "Disk passphrase", &a.disk_pass, Message::DiskPass).secure(true),
                input(look, "New PIN", &a.disk_pin, Message::DiskPin).secure(true),
                input(look, "New PIN again", &a.disk_pin2, Message::DiskPin2)
                    .secure(true)
                    .on_submit(Message::DiskSetUp),
                primary_button(
                    look,
                    if sec.pin_again {
                        "Turn PIN back on"
                    } else if sec.disk == "chip" {
                        "Change PIN"
                    } else {
                        "Set up PIN"
                    },
                    (ready && !a.disk_pass.is_empty() && a.disk_pin.chars().count() >= 4)
                        .then_some(Message::DiskSetUp)
                ),
            ]
            .spacing(6)
            .into(),
        );
    }
    if sec.disk != "none" && !sec.disk.is_empty() {
        rows.push(recovery_rows(a));
    }
    vec![heading(look, "Disk encryption"), card(look, rows)]
}

/// The recovery key part of Disk encryption (D93).
fn recovery_rows(a: &App) -> El<'_> {
    let look = a.look;
    let ready = !a.busy;
    let what = "Your recovery key opens the disk if you ever forget your disk password or \
                PIN: at start-up, type it where the password is asked.";
    // On screen: write it down.
    if let Some(key) = &a.recovery_key {
        let mono = iced::Font::MONOSPACE;
        return column![
            text("Your recovery key").size(14).color(look.text),
            note_text(
                look,
                "Write it down exactly, or print it, and keep it somewhere safe, away from \
                 this computer. Anyone who has it can open the disk.",
            ),
            container(text(key.as_str()).font(mono).size(16).color(look.text))
                .padding([10, 12])
                .style(move |_: &Theme| container::Style {
                    background: Some(look.depth()),
                    border: iced::Border {
                        color: look.line,
                        width: 1.0,
                        radius: look.radius.into(),
                    },
                    ..container::Style::default()
                }),
            primary_button(look, "I've written it down", ready.then_some(Message::RecoverySaved)),
        ]
        .spacing(6)
        .into();
    }
    if a.security.recovery == "waiting" {
        return column![
            text("Write down your recovery key").size(14).color(look.text),
            note_text(
                look,
                "A recovery key was made when Amana was installed. You will be asked for \
                 the administrator password to see it.",
            ),
            note_text(look, what),
            primary_button(look, "Show my recovery key", ready.then_some(Message::RecoveryShow)),
        ]
        .spacing(6)
        .into();
    }
    let saved = a.security.recovery == "saved";
    column![
        text(if saved { "Recovery key" } else { "Make a recovery key" })
            .size(14)
            .color(look.text),
        note_text(look, what),
        note_text(
            look,
            if saved {
                "Lost it? Make a new one: the old one stops working. Type your disk \
                 password; you will also be asked for the administrator password."
            } else {
                "Type your disk password; you will also be asked for the administrator \
                 password."
            },
        ),
        input(look, "Disk password", &a.recovery_pass, Message::RecoveryPass)
            .secure(true)
            .on_submit(Message::RecoveryNew),
        primary_button(
            look,
            if saved { "Make a new recovery key" } else { "Make a recovery key" },
            (ready && !a.recovery_pass.is_empty()).then_some(Message::RecoveryNew),
        ),
    ]
    .spacing(6)
    .into()
}

fn security_page(a: &App) -> Vec<El<'_>> {
    let look = a.look;
    let org = a.organization();
    let on = || note_text(look, "On");
    let firewall_control: El<'_> = match a.security.firewall {
        None => text("Unknown").size(12).color(look.text_2).into(),
        // Organization computers: always on (D50).
        Some(_) if org => managed_badge(look),
        Some(on) => segments(
            look,
            vec![
                (
                    "On".into(),
                    on,
                    (!on && !a.busy).then_some(Message::Firewall(true)),
                ),
                (
                    "Off".into(),
                    !on,
                    (on && !a.busy).then_some(Message::Firewall(false)),
                ),
            ],
        ),
    };
    let firewall_note = match a.security.firewall {
        Some(false) => "Off: other computers on the network can try to connect to this one.",
        _ if org => {
            "Blocks connections nobody asked for. Always on; managed by your IT department."
        }
        _ => {
            "Blocks connections nobody asked for. Turning it off needs the administrator password."
        }
    };
    let mut out = vec![
        heading(look, "Protection"),
        card(
            look,
            vec![
                line(a, "Firewall", Some(firewall_note.into()), firewall_control),
                // D72: ClamAV checks new downloads and USB sticks; Brave,
                // the web browser, warns about dangerous and fake sites.
                line(
                    a,
                    "Malware protection",
                    Some(
                        "Checks new downloads and USB sticks, and moves harmful files away.".into(),
                    ),
                    if org { managed_badge(look) } else { on() },
                ),
                line(
                    a,
                    "Safe browsing",
                    Some(
                        "Brave, the web browser, warns before dangerous sites and downloads."
                            .into(),
                    ),
                    if org { managed_badge(look) } else { on() },
                ),
                line(
                    a,
                    "Phishing warnings",
                    Some("Brave warns about fake sites that try to steal passwords.".into()),
                    if org { managed_badge(look) } else { on() },
                ),
            ],
        ),
        heading(look, "Recent sign-ins"),
    ];
    let mut sign_ins: Vec<El<'_>> = a
        .security
        .sign_ins
        .iter()
        .map(|t| {
            let when = settings_sys::when(u64::try_from(*t).unwrap_or(0));
            let control: El<'_> = if !org {
                Space::new().into()
            } else if a.reported.contains(t) {
                text("Reported").size(12).color(look.text_2).into()
            } else {
                small_button(look, "Report to IT", Some(Message::Report(*t)))
            };
            line(a, "Signed in", Some(when), control)
        })
        .collect();
    if sign_ins.is_empty() {
        sign_ins.push(note_text(look, "No sign-ins recorded yet."));
    } else if org {
        sign_ins.insert(
            0,
            note_text(
                look,
                "Not you? Report it, and your IT department will look into it.",
            ),
        );
    }
    out.push(card(look, sign_ins));
    out.extend(disk_section(a));
    out.push(heading(look, "Lost device"));
    out.push(card(
        look,
        vec![column![
            note_text(
                look,
                if org {
                    "If this computer is lost or stolen, tell your IT department right away. \
                     These details identify it:"
                } else {
                    "Keep these details somewhere safe: they identify this computer if it is \
                     lost or stolen."
                }
            ),
            text(a.security.lost.clone()).size(13).color(look.text),
            small_button(look, "Copy details", Some(Message::CopyLost)),
        ]
        .spacing(8)
        .into()],
    ));
    if org {
        out.push(heading(look, "Remote help from IT"));
        let mut rows: Vec<El<'_>> = vec![note_text(
            look,
            "Your IT department can ask to see your screen to help you. You are always asked \
             first, you can pause or end it at any time, and your own mouse and keyboard keep \
             working.",
        )];
        if a.security.remote.is_empty() {
            rows.push(note_text(look, "No remote help sessions yet."));
        }
        for s in &a.security.remote {
            let what = match s.outcome {
                Outcome::Declined => "Declined".to_string(),
                Outcome::DeclinedAutomatically => "Not answered".to_string(),
                Outcome::Completed => {
                    let mut t = format!("Viewed {}", meridian_remote::duration(s.viewed));
                    if s.controlled > 0 {
                        t.push_str(&format!(
                            ", controlled {}",
                            meridian_remote::duration(s.controlled)
                        ));
                    }
                    t
                }
            };
            rows.push(line(
                a,
                "Session",
                Some(format!(
                    "{} · {} ({}) · ticket {} · {what}",
                    settings_sys::when(s.asked),
                    s.request.staff,
                    s.request.team,
                    s.request.ticket
                )),
                Space::new().into(),
            ));
        }
        out.push(card(look, rows));
        out.push(heading(look, "Protected apps"));
        let protected = meridian_config::protected::snapshot(&a.layers, a.purpose);
        let rows = meridian_config::protected::ProtectedApp::ALL
            .into_iter()
            .map(|app| {
                let name = match app {
                    meridian_config::protected::ProtectedApp::Terminal => "Terminal",
                    meridian_config::protected::ProtectedApp::AppearanceStudio => {
                        "Appearance Studio"
                    }
                };
                let state = match protected.get(app.key()).map(String::as_str) {
                    Some("password") => "Administrator password needed",
                    Some("hidden") => "Turned off",
                    _ => "Opens normally",
                };
                line(a, name, Some(state.into()), managed_badge(look))
            })
            .collect();
        out.push(card(look, rows));
    }
    out
}

fn online_page(a: &App) -> Vec<El<'_>> {
    let look = a.look;
    vec![
        heading(look, "Cloud drives"),
        card(
            look,
            ["Google Drive", "Box", "Dropbox"]
                .into_iter()
                .map(|name| {
                    line(
                        a,
                        name,
                        Some("Signing in comes in a later update.".into()),
                        Space::new().into(),
                    )
                })
                .collect(),
        ),
    ]
}

fn about_page(a: &App) -> Vec<El<'_>> {
    let look = a.look;
    let ab = &a.about;
    let item = |label: &'static str, value: &str| {
        line(
            a,
            label,
            None,
            text(value.to_string()).size(14).color(look.text_2).into(),
        )
    };
    let mut page = vec![
        heading(look, "This computer"),
        card(
            look,
            vec![
                item("System", &ab.system),
                item("Version", &ab.version),
                item("Computer name", &ab.computer),
                item("Processor", &ab.processor),
                item("Memory", &ab.memory),
                item("Disk", &ab.disk),
                item("Graphics", &ab.graphics),
            ],
        ),
    ];
    if let Some(rows) = nvidia_rows(a) {
        page.push(heading(look, "Graphics driver"));
        page.push(card(look, rows));
    }
    page
}

/// NVIDIA's own driver (D68, your answers): offered on computers with an
/// NVIDIA card; every computer starts on the open driver.
fn nvidia_rows(a: &App) -> Option<Vec<El<'_>>> {
    let look = a.look;
    let explain = match (a.about.nvidia.as_str(), &a.nvidia_job) {
        (_, NvidiaJob::Working) => {
            return Some(vec![line(
                a,
                "Installing NVIDIA's driver…",
                Some(
                    "This takes a few minutes. Keep the computer on and connected to \
                     the internet."
                        .into(),
                ),
                Space::new().into(),
            )])
        }
        (_, NvidiaJob::Done(code)) => {
            let mut rows = vec![line(
                a,
                "NVIDIA's driver is installed",
                Some("Restart the computer to start using it.".into()),
                Space::new().into(),
            )];
            if !code.is_empty() {
                rows.push(
                    column![
                        text("One more step at the next restart")
                            .size(14)
                            .color(look.text),
                        note_text(
                            look,
                            "Secure Boot checks every driver. At the next restart a blue \
                             screen asks about a new key: choose \"Enroll MOK\", then \
                             \"Continue\", then \"Yes\", type the code below and choose \
                             \"Reboot\". This is needed only once.",
                        ),
                        text(format!(
                            "{} {}",
                            &code[..code.len().min(4)],
                            &code[code.len().min(4)..]
                        ))
                        .size(22)
                        .color(look.text),
                        note_text(
                            look,
                            "Write the code down now; it is not shown again. If you skip \
                             the blue screen, the open driver keeps working.",
                        ),
                    ]
                    .spacing(6)
                    .into(),
                );
                if a.nvidia_chip {
                    // D90: the chip checks the key list, so it will ask
                    // for the disk password once. Said kindly, in advance.
                    rows.push(
                        column![
                            text("Then, one time only: your disk password")
                                .size(14)
                                .color(look.text),
                            note_text(
                                look,
                                "Because a new key was added, your computer will ask for \
                                 your disk password (the long one from when Amana was \
                                 installed) instead of your short PIN, just this once. \
                                 That's normal and keeps your files safe.",
                            ),
                            note_text(
                                look,
                                "After you sign in, a message will offer to turn your PIN \
                                 back on. Click it and follow the steps; it takes about a \
                                 minute.",
                            ),
                        ]
                        .spacing(6)
                        .into(),
                    );
                }
            }
            return Some(rows);
        }
        ("offer", _) => {
            "This computer's NVIDIA card uses the open driver. NVIDIA's own driver is \
             often faster, especially in games. Installing needs the administrator \
             password and the internet."
        }
        ("installed", _) => "NVIDIA's driver is installed.",
        ("managed", _) => "Your organization chooses the graphics driver.",
        ("live", _) => "To use NVIDIA's driver, install the system first.",
        _ => return None,
    };
    let mut rows = vec![line(
        a,
        "NVIDIA's driver",
        Some(explain.into()),
        if a.about.nvidia == "offer" {
            small_button(
                look,
                "Install NVIDIA's driver",
                Some(Message::InstallNvidia),
            )
        } else {
            Space::new().into()
        },
    )];
    if let NvidiaJob::Failed(why) = &a.nvidia_job {
        rows.push(text(why.clone()).size(12).color(look.red).into());
    }
    Some(rows)
}

// ------------------------------------------------------------ window

fn sidebar(a: &App, full: bool) -> El<'_> {
    let look = a.look;
    let mut col = Column::new().spacing(2).push(
        container(
            text_input("Search settings", &a.query)
                .on_input(Message::Query)
                .padding(8)
                .size(14),
        )
        .padding(iced::Padding::from([0, 0]).bottom(8)),
    );
    let shown: Vec<Page> = Page::ALL
        .into_iter()
        .filter(|p| p.matches(&a.query))
        .collect();
    if shown.is_empty() {
        col = col.push(note_text(look, "No settings match."));
    }
    for page in shown {
        let chosen = page == a.page && !full;
        let mut items: Vec<El<'_>> = vec![
            image(symbols::handle(
                page.symbol(),
                16,
                meridian_shell::style::rgb(if chosen { look.on_accent } else { look.text_2 }),
            ))
            .width(16)
            .height(16)
            .into(),
            text(page.title()).size(14).into(),
        ];
        if a.rtl {
            items.reverse();
        }
        col = col.push(
            button(
                Row::with_children(items)
                    .spacing(10)
                    .align_y(Alignment::Center),
            )
            .width(Length::Fill)
            .padding([7, 10])
            .style(move |_, status| {
                let hover = matches!(status, button::Status::Hovered | button::Status::Pressed);
                button::Style {
                    background: if chosen {
                        Some(Background::Color(look.accent))
                    } else if hover {
                        Some(Background::Color(look.surface_2))
                    } else {
                        None
                    },
                    text_color: if chosen { look.on_accent } else { look.text },
                    border: Border {
                        radius: 6.0.into(),
                        ..Border::default()
                    },
                    ..button::Style::default()
                }
            })
            .on_press(Message::Open(page)),
        );
    }
    let width = if full {
        Length::Fill
    } else {
        Length::Fixed(SIDEBAR_W)
    };
    container(scrollable(col.padding(12)).height(Length::Fill))
        .width(width)
        .height(Length::Fill)
        .style(move |_: &Theme| container::Style {
            background: Some(Background::Color(look.surface)),
            ..container::Style::default()
        })
        .into()
}

fn page_view(a: &App, narrow: bool) -> El<'_> {
    let look = a.look;
    let mut title: Vec<El<'_>> = Vec::new();
    if narrow {
        title.push(small_button(
            look,
            "\u{2039} All settings",
            Some(Message::ShowList),
        ));
    }
    title.push(
        text(a.page.title())
            .size(22)
            .font(bold())
            .color(look.text)
            .into(),
    );
    if a.rtl {
        title.reverse();
    }
    let mut col = Column::new().push(
        Row::with_children(title)
            .spacing(12)
            .align_y(Alignment::Center),
    );
    if let Some((n, good)) = &a.note {
        col = col.push(
            container(
                text(n.clone())
                    .size(13)
                    .color(if *good { look.green } else { look.red }),
            )
            .padding(iced::Padding::from([8, 0]).bottom(0)),
        );
    }
    let sections = match a.page {
        Page::Account => account_page(a),
        Page::Network => network_page(a),
        Page::Sound => sound_page(a),
        Page::Display => display_page(a),
        Page::Power => power_page(a),
        Page::DateTime => datetime_page(a),
        Page::Language => language_page(a),
        Page::Keyboard => keyboard_page(a),
        Page::Touchpad => touchpad_page(a),
        Page::Desktops => desktops_page(a),
        Page::Security => security_page(a),
        Page::OnlineAccounts => online_page(a),
        Page::About => about_page(a),
    };
    for s in sections {
        col = col.push(s);
    }
    col = col.push(Space::new().height(24));
    scrollable(
        container(col.max_width(CONTENT_W))
            .center_x(Length::Fill)
            .padding(20),
    )
    .height(Length::Fill)
    .into()
}

/// The line between the side list and the page, in the window outline's
/// colour (your request, as in Nexus).
fn divider<'a>(a: &App) -> El<'a> {
    let colour = meridian_shell::style::outline(a.look, a.focused);
    container(Space::new())
        .width(2)
        .height(Length::Fill)
        .style(move |_: &Theme| container::Style {
            background: Some(Background::Color(colour)),
            ..container::Style::default()
        })
        .into()
}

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
        let mut items: Vec<El<'_>> = vec![sidebar(a, false), divider(a), page_view(a, false)];
        if a.rtl {
            items.reverse();
        }
        Row::with_children(items).height(Length::Fill).into()
    };
    container(body)
        .width(Length::Fill)
        .height(Length::Fill)
        .style(move |_: &Theme| container::Style {
            background: Some(Background::Color(look.dark)),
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
    .title(|_: &App| "Settings".to_string())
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
