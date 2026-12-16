//! App Center (Milestone 15, decision D46): our own app store for Flathub
//! apps only. Discover, Categories, Search, an app page with screenshots
//! and permissions in plain words, Installed and Updates.
//!
//! The catalogue comes from Flathub's website API (`meridian-appcenter`);
//! installing, removing and updating are done for the whole computer by
//! meridian-daemon (`org.meridian.Apps1`), which asks for the administrator
//! password on organization computers.
//!
//! `meridian-app-center --updates` opens on Updates (the update notice).

use std::collections::{HashMap, HashSet};

use iced::widget::{
    button, column, container, image, row, scrollable, text, text_input, Column, Row, Space,
};
use iced::{
    Alignment, Background, Border, Color, Element, Font, Length, Subscription, Task, Theme,
};
use meridian_appcenter::catalogue::{self, AppDetails, AppSummary, Collection, CATEGORIES};
use meridian_appcenter::flatpak::{self, Installed};
use meridian_config::words::{t, tf, word};
use meridian_shell::style::{over, solid, Look};

const DAEMON: &str = "org.meridian.Daemon";
const APPS_PATH: &str = "/org/meridian/Apps";
const APPS_IFACE: &str = "org.meridian.Apps1";
const CARD_W: f32 = 270.0;
const CONTENT_W: f32 = 1120.0;
/// Below this width the tabs show without the search box beside them.
const NARROW: f32 = 760.0;
/// Flathub's own lists on Discover, after our Featured list.
const DISCOVER: [Collection; 3] = [Collection::Popular, Collection::New, Collection::Updated];

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Tab {
    Discover,
    Categories,
    Search,
    Installed,
    Updates,
}

/// A running job: the app (or "all"), percent (-1 unknown) and stage.
#[derive(Debug, Clone)]
struct Job {
    /// "Install", "Remove" or "Update".
    method: &'static str,
    app: String,
    percent: i32,
    stage: String,
    /// Cancel was pressed (installs only).
    cancelling: bool,
}

/// What the install service answers when an install was cancelled (the
/// same words as in the service).
const CANCELLED: &str = word("Installing was cancelled. Nothing was installed.");

struct App {
    look: Look,
    width: f32,
    tab: Tab,
    query: String,
    discover: HashMap<&'static str, Vec<AppSummary>>,
    category: Option<(&'static str, Vec<AppSummary>)>,
    results: Option<Vec<AppSummary>>,
    installed: Vec<Installed>,
    updates: Option<Vec<String>>,
    page: Option<AppDetails>,
    loading: bool,
    /// Pictures by address (icons and screenshots), and those asked for.
    pictures: HashMap<String, image::Handle>,
    asked: HashSet<String>,
    job: Option<Job>,
    note: Option<(String, bool)>,
    /// Flathub didn't answer the last time it was asked.
    offline: bool,
    /// Moves the "working" bar while a job runs without a percentage.
    tick: u32,
}

#[derive(Debug, Clone)]
enum Message {
    Tab(Tab),
    Query(String),
    Search,
    Listed(&'static str, Result<Vec<AppSummary>, String>),
    Searched(Result<Vec<AppSummary>, String>),
    Category(&'static str),
    CategoryListed(&'static str, Result<Vec<AppSummary>, String>),
    Open(String),
    Details(Result<Box<AppDetails>, String>),
    Back,
    Picture(String, Option<Vec<u8>>),
    Installed(Vec<Installed>),
    Updates(Vec<String>),
    Install(String),
    Remove(String),
    Update(String),
    Launch(String),
    Finished(&'static str, String, Result<(), String>),
    Progress(String, i32, String),
    Cancel,
    CancelAnswered(Result<(), String>),
    Resized(f32),
    Retry,
    Tick,
}

// ------------------------------------------------------------ work

async fn blocking<T: Send + 'static>(f: impl FnOnce() -> T + Send + 'static) -> Option<T> {
    tokio::task::spawn_blocking(f).await.ok()
}

const FEATURED: &str = word("Featured");

/// Our Featured list (`appcenter.featured` in the settings): Flathub app
/// IDs in order.
fn featured_ids() -> Vec<String> {
    use meridian_config::settings::{Layers, SettingsDirs};
    let (purpose, _) =
        meridian_config::read_purpose(std::path::Path::new(meridian_config::PURPOSE_FILE));
    Layers::load(&SettingsDirs::installed(true), purpose)
        .get("appcenter", "featured")
        .and_then(|e| {
            e.value.as_array().map(|a| {
                a.iter()
                    .filter_map(|v| v.as_str().map(str::to_string))
                    .filter(|id| flatpak::is_app_id(id))
                    .collect()
            })
        })
        .unwrap_or_default()
}

/// Fetches the Featured apps (in parallel, keeping the order); apps Flathub
/// no longer has are left out. Empty list: Flathub's own trending apps.
fn featured() -> Task<Message> {
    let ids = featured_ids();
    if ids.is_empty() {
        return Task::perform(
            blocking(|| catalogue::collection(Collection::Trending, 12).map_err(|e| e.to_string())),
            |r| Message::Listed(FEATURED, r.unwrap_or_else(|| Err("stopped".into()))),
        );
    }
    Task::perform(
        blocking(move || {
            let found: Vec<Option<AppSummary>> = std::thread::scope(|s| {
                let jobs: Vec<_> = ids
                    .iter()
                    .map(|id| s.spawn(move || catalogue::summary(id).ok()))
                    .collect();
                jobs.into_iter().map(|j| j.join().ok().flatten()).collect()
            });
            let apps: Vec<AppSummary> = found.into_iter().flatten().collect();
            if apps.is_empty() {
                Err(t("no featured app could be read").to_string())
            } else {
                Ok(apps)
            }
        }),
        |r| Message::Listed(FEATURED, r.unwrap_or_else(|| Err("stopped".into()))),
    )
}

fn list(which: Collection) -> Task<Message> {
    let key = which.title();
    Task::perform(
        blocking(move || catalogue::collection(which, 12).map_err(|e| e.to_string())),
        move |r| Message::Listed(key, r.unwrap_or_else(|| Err("stopped".into()))),
    )
}

fn load_installed() -> Task<Message> {
    Task::perform(blocking(flatpak::installed), |r| {
        Message::Installed(r.unwrap_or_default())
    })
}

fn load_updates() -> Task<Message> {
    Task::perform(blocking(flatpak::updates), |r| {
        Message::Updates(r.unwrap_or_default())
    })
}

fn fetch_pictures(a: &mut App, urls: Vec<String>) -> Task<Message> {
    let tasks: Vec<Task<Message>> = urls
        .into_iter()
        .filter(|u| a.asked.insert(u.clone()))
        .map(|u| {
            let url = u.clone();
            Task::perform(blocking(move || catalogue::picture(&url).ok()), move |b| {
                Message::Picture(u.clone(), b.flatten())
            })
        })
        .collect();
    Task::batch(tasks)
}

fn icons_of(apps: &[AppSummary]) -> Vec<String> {
    apps.iter().filter_map(|a| a.icon.clone()).collect()
}

/// Asks meridian-daemon to install, remove or update.
async fn job(method: &'static str, app: String) -> Result<(), String> {
    let conn = zbus::Connection::system()
        .await
        .map_err(|e| e.to_string())?;
    let answer = if method == "Cancel" {
        conn.call_method(Some(DAEMON), APPS_PATH, Some(APPS_IFACE), method, &())
            .await
    } else {
        conn.call_method(Some(DAEMON), APPS_PATH, Some(APPS_IFACE), method, &(app,))
            .await
    };
    answer.map(|_| ()).map_err(|e| match e {
        zbus::Error::MethodError(name, Some(detail), _) => {
            if name.as_str().contains("NotAuthorized")
                || name.as_str().contains("AccessDenied")
                || detail.contains("Not authorized")
                || detail.contains("administrator password")
            {
                t("Nothing was changed: the administrator password was not given.").into()
            } else {
                detail
            }
        }
        other => other.to_string(),
    })
}

fn start_job(a: &mut App, method: &'static str, app: String, stage: &str) -> Task<Message> {
    a.job = Some(Job {
        method,
        cancelling: false,
        app: if app.is_empty() {
            "all".into()
        } else {
            app.clone()
        },
        // Working; flatpak gives no percentage outside a terminal.
        percent: -2,
        stage: stage.into(),
    });
    a.note = None;
    let label = app.clone();
    Task::perform(job(method, app), move |r| {
        Message::Finished(method, label.clone(), r)
    })
}

/// Flathub didn't answer: a plain message (the details go to the log).
fn offline(a: &mut App, detail: &str) {
    tracing::warn!("Flathub: {detail}");
    a.offline = true;
    a.note = Some((
        t("Flathub can't be reached right now. Check that this computer is connected to the internet.")
            .into(),
        false,
    ));
}

impl App {
    fn is_installed(&self, app_id: &str) -> bool {
        self.installed.iter().any(|i| i.app_id == app_id)
    }

    fn has_update(&self, app_id: &str) -> bool {
        self.updates
            .as_ref()
            .is_some_and(|u| u.iter().any(|x| x == app_id))
    }

    fn name_of(&self, app_id: &str) -> String {
        self.installed
            .iter()
            .find(|i| i.app_id == app_id)
            .map(|i| i.name.clone())
            .or_else(|| {
                self.page
                    .as_ref()
                    .filter(|p| p.app_id == app_id)
                    .map(|p| p.name.clone())
            })
            .unwrap_or_else(|| app_id.to_string())
    }
}

fn update(a: &mut App, message: Message) -> Task<Message> {
    match message {
        Message::Tab(tab) => {
            a.tab = tab;
            a.page = None;
            a.note = None;
            match tab {
                Tab::Installed => return load_installed(),
                Tab::Updates if a.updates.is_none() => return load_updates(),
                Tab::Categories => a.category = None,
                _ => {}
            }
        }
        Message::Query(q) => a.query = q,
        Message::Search => {
            let q = a.query.trim().to_string();
            if q.is_empty() {
                return Task::none();
            }
            a.tab = Tab::Search;
            a.page = None;
            a.results = None;
            a.loading = true;
            return Task::perform(
                blocking(move || catalogue::search(&q).map_err(|e| e.to_string())),
                |r| Message::Searched(r.unwrap_or_else(|| Err("stopped".into()))),
            );
        }
        Message::Listed(key, result) => match result {
            Ok(apps) => {
                let urls = icons_of(&apps);
                a.discover.insert(key, apps);
                return fetch_pictures(a, urls);
            }
            Err(e) => offline(a, &e),
        },
        Message::Searched(result) => {
            a.loading = false;
            match result {
                Ok(apps) => {
                    let urls = icons_of(&apps);
                    a.results = Some(apps);
                    return fetch_pictures(a, urls);
                }
                Err(e) => offline(a, &e),
            }
        }
        Message::Category(id) => {
            a.category = Some((id, Vec::new()));
            a.loading = true;
            return Task::perform(
                blocking(move || catalogue::category(id, 1, 48).map_err(|e| e.to_string())),
                move |r| Message::CategoryListed(id, r.unwrap_or_else(|| Err("stopped".into()))),
            );
        }
        Message::CategoryListed(id, result) => {
            a.loading = false;
            match result {
                Ok(apps) => {
                    let urls = icons_of(&apps);
                    a.category = Some((id, apps));
                    return fetch_pictures(a, urls);
                }
                Err(e) => {
                    a.note = Some((
                        tf("Flathub can't be reached right now. ({e})", &[("e", &e)]),
                        false,
                    ))
                }
            }
        }
        Message::Open(app_id) => {
            a.loading = true;
            a.note = None;
            return Task::perform(
                blocking(move || {
                    catalogue::details(&app_id)
                        .map(Box::new)
                        .map_err(|e| e.to_string())
                }),
                |r| Message::Details(r.unwrap_or_else(|| Err("stopped".into()))),
            );
        }
        Message::Details(result) => {
            a.loading = false;
            match result {
                Ok(d) => {
                    let mut urls = d.screenshots.clone();
                    urls.extend(d.icon.clone());
                    a.page = Some(*d);
                    return fetch_pictures(a, urls);
                }
                Err(e) => offline(a, &e),
            }
        }
        Message::Back => a.page = None,
        Message::Picture(url, bytes) => {
            if let Some(b) = bytes {
                a.pictures.insert(url, image::Handle::from_bytes(b));
            }
        }
        Message::Installed(list) => a.installed = list,
        Message::Updates(list) => a.updates = Some(list),
        Message::Install(id) => {
            if a.job.is_none() {
                return start_job(a, t("Install"), id, t("Installing"));
            }
        }
        Message::Remove(id) => {
            if a.job.is_none() {
                return start_job(a, t("Remove"), id, t("Removing"));
            }
        }
        Message::Update(id) => {
            if a.job.is_none() {
                return start_job(a, t("Update"), id, t("Updating"));
            }
        }
        Message::Launch(id) => {
            if let Err(e) = flatpak::open(&id) {
                a.note = Some((tf("It didn't open: {e}", &[("e", &e)]), false));
            }
        }
        Message::Finished(method, app, result) => {
            a.job = None;
            let name = if app.is_empty() {
                t("Your apps").to_string()
            } else {
                a.name_of(&app)
            };
            a.note = Some(match result {
                Ok(()) => (
                    match method {
                        "Install" => tf(
                            "{name} is installed. It's in the All apps drawer.",
                            &[("name", &name)],
                        ),
                        "Remove" => tf("{name} was removed.", &[("name", &name)]),
                        _ => tf("{name} updated.", &[("name", &name)]),
                    },
                    true,
                ),
                // Cancelled on purpose: not shown as a problem.
                Err(e) if e == CANCELLED => (t(CANCELLED).to_string(), true),
                Err(e) => (e, false),
            });
            if method == "Update" {
                a.updates = None;
                return Task::batch([load_installed(), load_updates()]);
            }
            return load_installed();
        }
        Message::Progress(app, percent, stage) => {
            if let Some(j) = a.job.as_mut() {
                // Once Cancel is pressed, it keeps saying "Cancelling".
                let still = !j.cancelling || stage == "Cancelling";
                if still && (j.app == app || app == "all" || j.app == "all") {
                    j.percent = percent;
                    j.stage = stage;
                }
            }
        }
        Message::Cancel => {
            if let Some(j) = a.job.as_mut() {
                if j.method == "Install" && !j.cancelling {
                    j.cancelling = true;
                    j.percent = -2;
                    j.stage = t("Cancelling").into();
                    return Task::perform(job(t("Cancel"), String::new()), Message::CancelAnswered);
                }
            }
        }
        Message::CancelAnswered(result) => {
            if let Err(e) = result {
                if let Some(j) = a.job.as_mut() {
                    j.cancelling = false;
                }
                a.note = Some((tf("It couldn't be cancelled: {e}", &[("e", &e)]), false));
            }
        }
        Message::Resized(w) => a.width = w,
        Message::Tick => a.tick = a.tick.wrapping_add(1),
        Message::Retry => {
            a.note = None;
            a.offline = false;
            let mut again: Vec<Task<Message>> = DISCOVER.map(list).into();
            again.push(featured());
            return Task::batch(again);
        }
    }
    Task::none()
}

// ------------------------------------------------------------ view

type El<'a> = Element<'a, Message>;

fn bold() -> Font {
    Font {
        weight: iced::font::Weight::Bold,
        ..Font::DEFAULT
    }
}

fn icon<'a>(a: &'a App, url: Option<&String>, px: f32) -> El<'a> {
    match url.and_then(|u| a.pictures.get(u)) {
        Some(h) => image(h.clone()).width(px).height(px).into(),
        None => container(Space::new())
            .width(px)
            .height(px)
            .style(move |_: &Theme| container::Style {
                background: Some(Background::Color(a.look.surface_3)),
                border: Border {
                    radius: (px / 5.0).into(),
                    ..Border::default()
                },
                ..container::Style::default()
            })
            .into(),
    }
}

fn verified_badge(look: Look) -> El<'static> {
    text(t("\u{2713} Verified")).size(11).color(look.green).into()
}

fn app_card<'a>(a: &'a App, app: &'a AppSummary) -> El<'a> {
    let look = a.look;
    let mut name = row![text(app.name.clone())
        .size(14)
        .font(bold())
        .color(look.text)]
    .spacing(6)
    .align_y(Alignment::Center);
    if app.verified() {
        name = name.push(verified_badge(look));
    }
    let mut summary = app.summary.clone();
    if summary.chars().count() > 70 {
        summary = summary.chars().take(68).collect::<String>() + "…";
    }
    let body = row![
        icon(a, app.icon.as_ref(), 48.0),
        column![name, text(summary).size(12).color(look.text_2)].spacing(3),
    ]
    .spacing(12)
    .align_y(Alignment::Center);
    button(container(body).padding(12).width(CARD_W).height(84))
        .padding(0)
        .style(move |_, status| {
            let hover = matches!(status, button::Status::Hovered | button::Status::Pressed);
            button::Style {
                background: Some(Background::Color(if hover {
                    look.surface_3
                } else {
                    look.surface
                })),
                text_color: look.text,
                border: Border {
                    color: look.line,
                    width: 1.0,
                    radius: look.radius.into(),
                },
                ..button::Style::default()
            }
        })
        .on_press(Message::Open(app.app_id.clone()))
        .into()
}

fn grid<'a>(a: &'a App, apps: &'a [AppSummary]) -> El<'a> {
    let mut r = Row::new().spacing(12);
    for app in apps {
        r = r.push(app_card(a, app));
    }
    r.wrap().vertical_spacing(12).into()
}

fn heading(look: Look, label: &str) -> El<'_> {
    container(text(label).size(16).font(bold()).color(look.text))
        .padding(iced::Padding::from([18, 0]).bottom(10))
        .into()
}

fn small_button<'a>(look: Look, label: &'a str, press: Option<Message>) -> El<'a> {
    button(text(label).size(13))
        .padding([6, 14])
        .style(look.secondary())
        .on_press_maybe(press)
        .into()
}

fn primary_button<'a>(look: Look, label: &'a str, press: Option<Message>) -> El<'a> {
    button(text(label).size(14))
        .padding([8, 20])
        .style(look.primary())
        .on_press_maybe(press)
        .into()
}

fn loading(look: Look) -> El<'static> {
    text(t("Loading…")).size(14).color(look.text_2).into()
}

/// The running job, as a bar with words.
fn job_bar(a: &App) -> Option<El<'_>> {
    let look = a.look;
    let j = a.job.as_ref()?;
    let segment = |portion: u16, on: bool| {
        container(Space::new())
            .width(Length::FillPortion(portion.max(1)))
            .height(6)
            .style(move |_: &Theme| container::Style {
                background: on.then_some(Background::Color(look.accent)),
                border: Border {
                    radius: 3.0.into(),
                    ..Border::default()
                },
                ..container::Style::default()
            })
    };
    let filled = if j.percent > 0 {
        // A known percentage: the filled part and the rest.
        let done = j.percent.clamp(0, 100) as u16;
        row![segment(done, done > 0), segment(100 - done, false)]
    } else {
        // Working, no progress known yet: a short piece sliding along.
        let pos = (a.tick % 70) as u16;
        row![
            segment(pos, false),
            segment(30, true),
            segment(70 - pos, false)
        ]
    };
    let bar = container(filled)
        .width(220)
        .style(move |_: &Theme| container::Style {
            background: Some(Background::Color(look.surface_3)),
            border: Border {
                radius: 3.0.into(),
                ..Border::default()
            },
            ..container::Style::default()
        });
    let words = if j.percent > 0 && j.percent <= 100 {
        format!("{}… {}%", j.stage, j.percent)
    } else {
        format!("{}…", j.stage)
    };
    let progress = column![text(words).size(13).color(look.text_2), bar].spacing(6);
    // Installs can be cancelled (not removing or updating, which flatpak
    // finishes quickly and would leave half done). The button sits beside
    // the bar, at its own size (found in testing: squeezed into the bar's
    // width, it could only be pressed on part of it).
    if j.method == "Install" {
        return Some(
            row![
                progress,
                small_button(
                    look,
                    t("Cancel"),
                    (!j.cancelling).then_some(Message::Cancel),
                )
            ]
            .spacing(14)
            .align_y(iced::Alignment::Center)
            .into(),
        );
    }
    Some(progress.into())
}

fn top_bar(a: &App) -> El<'_> {
    let look = a.look;
    let tab = |label: String, t: Tab| -> El<'_> {
        let chosen = a.tab == t && a.page.is_none();
        button(text(label).size(14))
            .padding([7, 14])
            .style(move |_, status| {
                let hover = matches!(status, button::Status::Hovered | button::Status::Pressed);
                button::Style {
                    background: if chosen {
                        Some(Background::Color(look.accent))
                    } else if hover {
                        Some(Background::Color(look.surface_3))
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
            .on_press(Message::Tab(t))
            .into()
    };
    let updates = match a.updates.as_ref().map(Vec::len) {
        Some(n) if n > 0 => tf("Updates ({n})", &[("n", &n)]),
        _ => t("Updates").to_string(),
    };
    let tabs = row![
        tab(t("Discover").into(), Tab::Discover),
        tab(t("Categories").into(), Tab::Categories),
        tab(t("Installed").into(), Tab::Installed),
        tab(updates, Tab::Updates),
    ]
    .spacing(4)
    .wrap();
    let search = text_input(t("Search Flathub"), &a.query)
        .on_input(Message::Query)
        .on_submit(Message::Search)
        .padding(8)
        .size(14)
        .width(if a.width < NARROW {
            Length::Fill
        } else {
            Length::Fixed(280.0)
        });
    let bar: El<'_> = if a.width < NARROW {
        column![tabs, search].spacing(8).into()
    } else {
        row![tabs, Space::new().width(Length::Fill), search]
            .align_y(Alignment::Center)
            .into()
    };
    container(bar)
        .padding([10, 16])
        .width(Length::Fill)
        .style(move |_: &Theme| container::Style {
            background: Some(Background::Color(solid(look.surface))),
            border: Border {
                color: meridian_shell::style::strong_line(look),
                width: 0.0,
                radius: 0.0.into(),
            },
            ..container::Style::default()
        })
        .into()
}

fn discover(a: &App) -> El<'_> {
    let look = a.look;
    let mut col = Column::new();
    let titles = std::iter::once(FEATURED).chain(DISCOVER.iter().map(|c| c.title()));
    for title in titles {
        col = col.push(heading(look, t(title)));
        col = col.push(match a.discover.get(title) {
            Some(apps) => grid(a, apps),
            None if a.offline => text(t("Not available while Flathub can't be reached."))
                .size(13)
                .color(look.text_2)
                .into(),
            None => loading(look),
        });
    }
    col.into()
}

fn categories(a: &App) -> El<'_> {
    let look = a.look;
    if let Some((id, apps)) = &a.category {
        let name = CATEGORIES
            .iter()
            .find(|(c, _)| c == id)
            .map_or("", |(_, n)| n);
        return column![
            row![
                small_button(
                    look,
                    t("\u{2039} Categories"),
                    Some(Message::Tab(Tab::Categories))
                ),
                text(name).size(18).font(bold()).color(look.text),
            ]
            .spacing(12)
            .align_y(Alignment::Center),
            Space::new().height(12),
            if apps.is_empty() && a.loading {
                loading(look)
            } else {
                grid(a, apps)
            },
        ]
        .into();
    }
    let mut r = Row::new().spacing(12);
    for (id, name) in CATEGORIES {
        r = r.push(
            button(
                container(text(name).size(15).font(bold()))
                    .padding(18)
                    .width(200)
                    .center_x(Length::Fixed(200.0)),
            )
            .padding(0)
            .style(move |_, status| {
                let hover = matches!(status, button::Status::Hovered | button::Status::Pressed);
                button::Style {
                    background: Some(Background::Color(over(
                        look.accent,
                        if hover { 0.30 } else { 0.16 },
                        solid(look.surface),
                    ))),
                    text_color: look.text,
                    border: Border {
                        color: look.line,
                        width: 1.0,
                        radius: look.radius.into(),
                    },
                    ..button::Style::default()
                }
            })
            .on_press(Message::Category(id)),
        );
    }
    column![
        heading(look, t("Categories")),
        r.wrap().vertical_spacing(12)
    ]
    .into()
}

fn search_view(a: &App) -> El<'_> {
    let look = a.look;
    let body: El<'_> = match &a.results {
        None => loading(look),
        Some(r) if r.is_empty() => text(tf(
            "Nothing on Flathub matches \u{201c}{v1}\u{201d}.",
            &[("v1", &(a.query.trim()))],
        ))
        .size(14)
        .color(look.text_2)
        .into(),
        Some(r) => grid(a, r),
    };
    column![heading(look, t("Search results")), body].into()
}

/// Install / Open / Remove / Update for one app, or the running job.
fn actions<'a>(a: &'a App, app_id: &str) -> El<'a> {
    if let Some(j) = &a.job {
        if j.app == app_id || j.app == "all" {
            return job_bar(a).unwrap_or_else(|| Space::new().into());
        }
    }
    let look = a.look;
    let free = a.job.is_none();
    let id = app_id.to_string();
    if a.is_installed(app_id) {
        let mut r = Row::new().spacing(8).align_y(Alignment::Center);
        if a.has_update(app_id) {
            r = r.push(primary_button(
                look,
                t("Update"),
                free.then(|| Message::Update(id.clone())),
            ));
        }
        r = r
            .push(small_button(
                look,
                t("Open"),
                Some(Message::Launch(id.clone())),
            ))
            .push(small_button(
                look,
                t("Remove"),
                free.then_some(Message::Remove(id)),
            ));
        r.into()
    } else {
        primary_button(look, t("Install"), free.then_some(Message::Install(id)))
    }
}

fn app_page<'a>(a: &'a App, d: &'a AppDetails) -> El<'a> {
    let look = a.look;
    let mut who = row![text(if d.developer.is_empty() {
        d.app_id.clone()
    } else {
        d.developer.clone()
    })
    .size(13)
    .color(look.text_2)]
    .spacing(8)
    .align_y(Alignment::Center);
    if d.verified {
        who = who.push(verified_badge(look));
    }
    let header = row![
        icon(a, d.icon.as_ref(), 96.0),
        column![
            text(d.name.clone()).size(24).font(bold()).color(look.text),
            who,
            text(d.summary.clone()).size(14).color(look.text),
            Space::new().height(6),
            actions(a, &d.app_id),
        ]
        .spacing(4),
    ]
    .spacing(18)
    .align_y(Alignment::Center);

    let mut shots = Row::new().spacing(12);
    for url in &d.screenshots {
        shots = shots.push(match a.pictures.get(url) {
            Some(h) => El::from(image(h.clone()).height(300)),
            None => container(loading(look))
                .width(420)
                .height(300)
                .center(Length::Fixed(420.0))
                .into(),
        });
    }
    let mut col = Column::new()
        .push(small_button(look, t("\u{2039} Back"), Some(Message::Back)))
        .push(Space::new().height(14))
        .push(header);
    if !d.screenshots.is_empty() {
        col = col.push(Space::new().height(18)).push(
            meridian_shell::style::scroll(look, shots)
                .direction(scrollable::Direction::Horizontal(
                    scrollable::Scrollbar::default(),
                ))
                .height(316),
        );
    }
    col = col.push(heading(look, t("About")));
    for p in &d.description {
        col = col.push(
            container(text(p.clone()).size(14).color(look.text))
                .padding(iced::Padding::from([0, 0]).bottom(8)),
        );
    }
    col = col.push(heading(look, t("Permissions")));
    let mut perms = Column::new().spacing(6);
    for p in &d.permissions {
        perms = perms.push(
            row![
                text(if p.important { "\u{26A0}" } else { "\u{2022}" })
                    .size(14)
                    .color(if p.important { look.amber } else { look.text_2 })
                    .width(18),
                text(p.text.clone()).size(14).color(if p.important {
                    look.amber
                } else {
                    look.text
                }),
            ]
            .spacing(6),
        );
    }
    if d.permissions.is_empty() {
        perms = perms.push(text(t("Not known.")).size(14).color(look.text_2));
    }
    col = col.push(perms);
    col = col.push(heading(look, t("Details")));
    let detail = |label: &'static str, value: String| -> El<'_> {
        row![
            text(label).size(13).color(look.text_2).width(150),
            text(value).size(13).color(look.text)
        ]
        .into()
    };
    let mut details = Column::new().spacing(6);
    if let Some(v) = &d.version {
        details = details.push(detail(t("Version"), v.clone()));
    }
    if let Some(s) = d.download_text() {
        details = details.push(detail(t("Download size"), s));
    }
    if let Some(s) = d.installed_text() {
        details = details.push(detail(t("Installed size"), s));
    }
    if let Some((name, size)) = &d.runtime {
        details = details.push(detail(
            t("Also needs"),
            match size {
                Some(b) => tf(
                    "{name}, {size} (downloaded once, shared with other apps)",
                    &[("name", &name), ("size", &meridian_appcenter::text::size(*b))]
                ),
                None => tf(
                    "{name} (downloaded once, shared with other apps)",
                    &[("name", &name)],
                ),
            },
        ));
    }
    details = details.push(detail(
        t("Licence"),
        if d.free_licence {
            tf("{v1} (free software)", &[("v1", &d.licence)])
        } else if d.licence.starts_with("LicenseRef-proprietary") {
            t("Proprietary").to_string()
        } else {
            d.licence.clone()
        },
    ));
    if let Some(h) = &d.homepage {
        details = details.push(detail(t("Website"), h.clone()));
    }
    details = details.push(detail(t("Flathub ID"), d.app_id.clone()));
    col.push(details).into()
}

fn installed_view(a: &App) -> El<'_> {
    let look = a.look;
    let mut col = Column::new().push(heading(look, t("Installed apps")));
    if a.installed.is_empty() {
        return col
            .push(
                text(t("No apps from Flathub yet. Find some on Discover."))
                    .size(14)
                    .color(look.text_2),
            )
            .into();
    }
    for i in &a.installed {
        col = col.push(
            container(
                row![
                    column![
                        text(i.name.clone()).size(14).font(bold()).color(look.text),
                        text(format!("{} · {}", i.version, i.size))
                            .size(12)
                            .color(look.text_2),
                    ]
                    .spacing(2)
                    .width(Length::Fill),
                    actions(a, &i.app_id),
                ]
                .align_y(Alignment::Center),
            )
            .padding([10, 14])
            .style(look.card()),
        );
        col = col.push(Space::new().height(8));
    }
    col.into()
}

fn updates_view(a: &App) -> El<'_> {
    let look = a.look;
    let mut col = Column::new();
    let Some(list) = &a.updates else {
        return column![
            heading(look, t("Updates")),
            text(t("Checking for updates…")).size(14).color(look.text_2)
        ]
        .into();
    };
    let title = if list.is_empty() {
        t("Everything is up to date").to_string()
    } else if list.len() == 1 {
        t("1 update").to_string()
    } else {
        tf("{n} updates", &[("n", &list.len())])
    };
    let mut head = row![text(title).size(16).font(bold()).color(look.text)]
        .spacing(12)
        .align_y(Alignment::Center);
    if !list.is_empty() {
        head = head.push(Space::new().width(Length::Fill));
        head = head.push(match &a.job {
            Some(j) if j.app == "all" => job_bar(a).unwrap_or_else(|| Space::new().into()),
            _ => primary_button(
                look,
                t("Update all"),
                a.job.is_none().then(|| Message::Update(String::new())),
            ),
        });
    }
    col = col.push(container(head).padding(iced::Padding::from([18, 0]).bottom(10)));
    for id in list {
        col = col.push(
            container(
                row![
                    text(a.name_of(id))
                        .size(14)
                        .font(bold())
                        .color(look.text)
                        .width(Length::Fill),
                    actions(a, id),
                ]
                .align_y(Alignment::Center),
            )
            .padding([10, 14])
            .style(look.card()),
        );
        col = col.push(Space::new().height(8));
    }
    col.into()
}

fn view(a: &App) -> El<'_> {
    let look = a.look;
    let body: El<'_> = if let Some(d) = &a.page {
        app_page(a, d)
    } else if a.loading && a.tab != Tab::Search && a.tab != Tab::Categories {
        loading(look)
    } else {
        match a.tab {
            Tab::Discover => discover(a),
            Tab::Categories => categories(a),
            Tab::Search => search_view(a),
            Tab::Installed => installed_view(a),
            Tab::Updates => updates_view(a),
        }
    };
    let mut page = Column::new();
    if let Some((n, good)) = &a.note {
        let mut line = row![text(n.clone())
            .size(13)
            .color(if *good { look.green } else { look.red })
            .width(Length::Fill)]
        .spacing(12)
        .align_y(Alignment::Center);
        if !good && a.offline {
            line = line.push(
                button(text(t("Try again")).size(13).wrapping(text::Wrapping::None))
                    .padding([6, 14])
                    .style(look.secondary())
                    .on_press(Message::Retry),
            );
        }
        page = page.push(container(line).padding(iced::Padding::from([12, 0]).bottom(0)));
    }
    page = page.push(body).push(Space::new().height(24));
    let content = meridian_shell::style::scroll(look, 
        container(page.max_width(CONTENT_W))
            .center_x(Length::Fill)
            .padding([0, 20]),
    )
    .height(Length::Fill);
    container(column![top_bar(a), content])
        .width(Length::Fill)
        .height(Length::Fill)
        .style(move |_: &Theme| container::Style {
            background: Some(Background::Color(look.dark)),
            text_color: Some(look.text),
            ..container::Style::default()
        })
        .into()
}

// ------------------------------------------------------------ events

/// The install service's progress, from the system bus.
fn progress_feed() -> impl futures_util::Stream<Item = Message> {
    iced::stream::channel(16, async |mut out| {
        use futures_util::StreamExt;
        let Ok(conn) = zbus::Connection::system().await else {
            return;
        };
        let rule = zbus::MatchRule::builder()
            .msg_type(zbus::message::Type::Signal)
            .interface(APPS_IFACE)
            .and_then(|b| b.member("Progress"))
            .map(|b| b.build());
        let Ok(rule) = rule else { return };
        let Ok(mut signals) = zbus::MessageStream::for_match_rule(rule, &conn, Some(32)).await
        else {
            return;
        };
        while let Some(Ok(m)) = signals.next().await {
            if let Ok((app, pct, stage)) = m.body().deserialize::<(String, i32, String)>() {
                let _ = out.try_send(Message::Progress(app, pct, stage));
            }
        }
    })
}

fn subscription(a: &App) -> Subscription<Message> {
    let resize = iced::event::listen_with(|event, _, _| match event {
        iced::Event::Window(
            iced::window::Event::Resized(size) | iced::window::Event::Opened { size, .. },
        ) => Some(Message::Resized(size.width)),
        _ => None,
    });
    let mut subs = vec![resize, Subscription::run(progress_feed)];
    if a.job.is_some() {
        subs.push(iced::time::every(std::time::Duration::from_millis(60)).map(|_| Message::Tick));
    }
    Subscription::batch(subs)
}

fn main() -> iced::Result {
    tracing_subscriber::fmt()
        .with_env_filter(
            tracing_subscriber::EnvFilter::try_from_default_env()
                .unwrap_or_else(|_| tracing_subscriber::EnvFilter::new("warn")),
        )
        .init();
    let look = Look::load();
    let start_on_updates = std::env::args().any(|a| a == "--updates");
    iced::application(
        move || {
            let app = App {
                look,
                width: 1100.0,
                tab: if start_on_updates {
                    Tab::Updates
                } else {
                    Tab::Discover
                },
                query: String::new(),
                discover: HashMap::new(),
                category: None,
                results: None,
                installed: Vec::new(),
                updates: None,
                page: None,
                loading: false,
                pictures: HashMap::new(),
                asked: HashSet::new(),
                job: None,
                note: None,
                offline: false,
                tick: 0,
            };
            let mut first: Vec<Task<Message>> = DISCOVER.map(list).into();
            first.push(featured());
            first.push(load_installed());
            first.push(load_updates());
            (app, Task::batch(first))
        },
        update,
        view,
    )
    .title(|_: &App| t("App Center").to_string())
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
        size: iced::Size::new(1180.0, 760.0),
        // Never smaller than its content needs (window-sizes.md).
        min_size: Some(iced::Size::new(480.0, 480.0)),
        platform_specific: iced::window::settings::PlatformSpecific {
            application_id: "meridian-app-center".into(),
            ..Default::default()
        },
        ..iced::window::Settings::default()
    })
    .run()
}
