//! Appearance Studio (blueprint 7.2, Milestone 10, decisions D32 and D33):
//! themes, colours (with a colour wheel), transparency, fonts, top bar
//! designs and icon packs. See docs/architecture/milestone-10.md.
//!
//! Choices are saved through the settings service, which applies IT's
//! locks, records each change on organization computers and tells the
//! desktop to redraw. When IT protects this app it opens to
//! "Administrator access needed"; the settings service itself refuses
//! changes until an administrator unlocks it.

use std::collections::HashMap;

use iced::widget::{
    button, container, image, mouse_area, pick_list, row, slider, text,
    text_input,
    Column, Row, Space,
};
use iced::{
    Alignment, Background, Border, Color, Element, Font, Length, Point, Subscription, Task, Theme,
};
use meridian_config::appearance::{self, Appearance, FONTS, THEMES};
use meridian_config::settings::{Layers, SettingsDirs};
use meridian_shell::apps::App as CatalogueApp;
use meridian_shell::icon_packs::{self, Report};
use meridian_shell::style::Look;
use meridian_shell::symbols::{self, Symbol};

// Each part lives in its own file (named after it).
mod colours;
mod dbus;
mod update;
mod widgets;
mod themes;
mod switcher;
mod fonts;
mod bar;
mod wallpaper;
mod window;
mod packs;

use colours::*;
use dbus::*;
use update::*;
use widgets::*;
use themes::*;
use switcher::*;
use fonts::*;
use bar::*;
use wallpaper::*;
use window::*;
use packs::*;
use meridian_config::words::{t, word};

const SETTINGS_NAME: &str = "org.meridian.Settings";
const SETTINGS_PATH: &str = "/org/meridian/Settings";
const SETTINGS_IFACE: &str = "org.meridian.Settings1";
const CONTENT_W: f32 = 900.0;
const SIDEBAR_W: f32 = 190.0;

/// The pages in the side list (your request: one page at a time, D83).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Page {
    Theme,
    Wallpaper,
    Colors,
    TopBar,
    Windows,
    FontAndTransparency,
    Icons,
}

impl Page {
    const ALL: [Page; 7] = [
        Page::Theme,
        Page::Wallpaper,
        Page::Colors,
        Page::TopBar,
        Page::Windows,
        Page::FontAndTransparency,
        Page::Icons,
    ];

    fn title(self) -> &'static str {
        match self {
            Page::Theme => t("Theme"),
            Page::Wallpaper => t("Wallpaper"),
            Page::Colors => t("Colors"),
            Page::TopBar => t("Top bar"),
            Page::Windows => t("Windows"),
            Page::FontAndTransparency => t("Font & transparency"),
            Page::Icons => "Icons",
        }
    }

    /// The small picture next to the name, like Settings' (your request).
    fn symbol(self) -> Symbol {
        match self {
            Page::Theme => Symbol::Layers,
            Page::Wallpaper => Symbol::Picture,
            Page::Colors => Symbol::Pencil,
            Page::TopBar => Symbol::Screen,
            Page::Windows => Symbol::Layers,
            Page::FontAndTransparency => Symbol::Document,
            Page::Icons => Symbol::Apps,
        }
    }
}
const WHEEL_PX: u32 = 180;

// ------------------------------------------------------------ the window

/// Settings kept in the `switcher` section (the window switcher's colours,
/// moved here from Settings → Keyboard in Milestone 14, D42).
const SWITCHER_KEYS: [(&str, &str); 2] = [
    ("button_color", word("Button color")),
    ("border_and_icon_color", word("Border and icon color")),
];

fn section_of(key: &str) -> &'static str {
    if SWITCHER_KEYS.iter().any(|(k, _)| *k == key) {
        "switcher"
    } else {
        "appearance"
    }
}

/// The colour settings, with the name shown.
const COLOR_KEYS: [(&str, &str); 4] = [
    ("accent", word("Accent color")),
    ("title_bar", word("Title bar color")),
    ("window_highlight", word("Window highlight color")),
    ("text_color", word("Text color")),
];

#[derive(Debug, Clone, PartialEq)]
enum Access {
    Checking,
    Open,
    Locked(Option<String>),
    Unlocked,
    Hidden,
    /// A User in an organization (Milestone 19): the look is shown, but
    /// only an Admin changes it.
    ViewOnly,
}

#[derive(Debug, Clone)]
struct Editor {
    key: &'static str,
    h: f32,
    s: f32,
    v: f32,
    hex: String,
    wheel: image::Handle,
    /// Where the pointer is over the wheel, and whether the button is down.
    pointer: Point,
    dragging: bool,
}

impl Editor {
    fn new(key: &'static str, rgb: (u8, u8, u8)) -> Self {
        let (h, s, v) = rgb_to_hsv(rgb);
        Editor {
            key,
            h,
            s,
            v,
            hex: hex(rgb),
            wheel: image::Handle::from_rgba(WHEEL_PX, WHEEL_PX, wheel_pixels(WHEEL_PX, v)),
            pointer: Point::ORIGIN,
            dragging: false,
        }
    }

    fn rgb(&self) -> (u8, u8, u8) {
        hsv_to_rgb(self.h, self.s, self.v)
    }

    /// Takes the colour under the pointer.
    fn pick(&mut self) {
        if let Some((h, s)) = wheel_pick(self.pointer.x, self.pointer.y, WHEEL_PX as f32) {
            self.h = h;
            self.s = s;
            self.hex = hex(self.rgb());
        }
    }
}

struct App {
    look: Look,
    rtl: bool,
    /// Whether this window is in front (the dividing line follows the
    /// window outline's colour).
    focused: bool,
    access: Access,
    /// The page shown (D83).
    page: Page,
    organization: bool,
    appearance: Appearance,
    layers: Layers,
    apps: Vec<CatalogueApp>,
    editing: Option<Editor>,
    transparency: f32,
    /// The top bar slider while it is dragged (saved when let go).
    bar_transparency: f32,
    /// The window title bar height slider while it is dragged (saved when let go).
    title_bar_height: f32,
    pack_folder: String,
    pack_name: String,
    report: Option<Result<Report, String>>,
    note: Option<(String, bool)>,
    previews: HashMap<String, Vec<image::Handle>>,
    /// Wallpaper previews, by setting value.
    walls: HashMap<String, image::Handle>,
    /// The "use my own picture" box.
    own_picture: String,
    /// Every font on the computer people can choose (D80), once found.
    fonts: Vec<String>,
}

#[derive(Debug, Clone)]
enum Message {
    Access(String),
    Unlock,
    Unlocked(Result<(), String>),
    Lock,
    Set(&'static str, String),
    /// A page in the side list.
    Page(Page),
    /// The fonts on the computer were found.
    Fonts(Vec<String>),
    /// A font chosen in the font list (by the name shown).
    Font(String),
    /// A theme card (also sets Light or Dark, Milestone 14).
    Theme(&'static str),
    /// A top bar design and, for islands, its shape.
    SetBar(&'static str, &'static str),
    Reset(&'static str),
    Saved(Result<(), String>),
    Changed,
    /// The window came to the front (true) or went behind (false).
    Focus(bool),
    Edit(&'static str),
    WheelAt(Point),
    WheelDown,
    WheelUp,
    Brightness(f32),
    Hex(String),
    UseColor,
    CancelEdit,
    Transparency(f32),
    TransparencyDone,
    BarTransparency(f32),
    BarTransparencyDone,
    TitleBarHeight(f32),
    TitleBarHeightDone,
    ResetWindows,
    PackFolder(String),
    PackName(String),
    MakePack,
    PackMade(Result<Report, String>),
    DeletePack(String),
    OwnPicture(String),
    UseOwnPicture,
    /// Nexus's Open window (Milestone 11): `true` for a picture, `false` for
    /// an icon-pack folder.
    Browse(bool),
    Browsed(bool, Option<String>),
    Nothing,
}

fn view(a: &App) -> Element<'_, Message> {
    let look = a.look;
    let body: Element<'_, Message> = match a.access {
        Access::Open | Access::Unlocked | Access::ViewOnly => {
            // No name heading: the title bar already says "Appearance
            // Studio" (your request). Only the Lock button, when unlocked.
            let mut page = Column::new().spacing(0);
            if a.access == Access::Unlocked {
                let mut top: Vec<Element<'_, Message>> = vec![
                    Space::new().width(Length::Fill).into(),
                    small_button(look, t("Lock"), Some(Message::Lock)),
                ];
                if a.rtl {
                    top.reverse();
                }
                page = page.push(Row::with_children(top).align_y(Alignment::Center));
            }
            if a.access == Access::ViewOnly {
                page = page.push(
                    text(t("Your organization's admin chooses the look. You choose your own wallpaper."))
                        .size(14)
                        .color(look.text_2),
                );
            }
            if let Some((n, good)) = &a.note {
                page = page.push(text(n.clone()).size(13).color(if *good {
                    look.green
                } else {
                    look.red
                }));
            }
            page = page
                .push(heading(look, a.page.title()))
                .push(page_body(a))
                .push(Space::new().height(24));
            let content: Element<'_, Message> = meridian_shell::style::scroll(look, 
                container(page.max_width(CONTENT_W))
                    .center_x(Length::Fill)
                    .padding(20),
            )
            .height(Length::Fill)
            .into();
            let main_pane: Element<'_, Message> = container(content)
                .width(Length::Fill)
                .height(Length::Fill)
                .style(look.pane(look.dark))
                .into();
            let mut parts = vec![
                side_list(a),
                meridian_shell::style::divider(look, a.focused),
                main_pane,
            ];
            if a.rtl {
                parts.reverse();
            }
            Row::with_children(parts).height(Length::Fill).into()
        }
        _ => locked_view(a),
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

fn subscription(_: &App) -> Subscription<Message> {
    let focus = iced::event::listen_with(|event, _, _| match event {
        iced::Event::Window(iced::window::Event::Focused) => Some(Message::Focus(true)),
        iced::Event::Window(iced::window::Event::Unfocused) => Some(Message::Focus(false)),
        _ => None,
    });
    Subscription::batch([
        Subscription::run(meridian_shell::style::appearance_changes).map(|()| Message::Changed),
        focus,
    ])
}

fn main() -> iced::Result {
    tracing_subscriber::fmt()
        .with_env_filter(
            tracing_subscriber::EnvFilter::try_from_default_env()
                .unwrap_or_else(|_| tracing_subscriber::EnvFilter::new("info")),
        )
        .init();
    let look = Look::load();
    iced::application(
        move || {
            let apps = meridian_shell::apps::load();
            let home = std::env::var("HOME").unwrap_or_default();
            let (purpose, _) =
                meridian_config::read_purpose(std::path::Path::new(meridian_config::PURPOSE_FILE));
            let mut app = App {
                look,
                rtl: meridian_shell::style::is_rtl(),
                focused: true,
                access: Access::Checking,
                organization: purpose.is_organization(),
                appearance: Appearance::load(true),
                layers: Layers::load(&SettingsDirs::installed(true), purpose),
                apps,
                editing: None,
                page: Page::Theme,
                transparency: 0.0,
                bar_transparency: 0.0,
                title_bar_height: 28.0,
                pack_folder: format!("{home}/Pictures"),
                pack_name: String::new(),
                report: None,
                note: None,
                previews: HashMap::new(),
                walls: HashMap::new(),
                own_picture: String::new(),
                fonts: Vec::new(),
            };
            app.reload();
            let fonts = Task::perform(
                async { tokio::task::spawn_blocking(installed_fonts).await.unwrap_or_default() },
                Message::Fonts,
            );
            (
                app,
                Task::batch([Task::perform(check_access(), Message::Access), fonts]),
            )
        },
        update_with_previews,
        view,
    )
    .title(|_: &App| t("Appearance Studio").to_string())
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
        size: iced::Size::new(860.0, 760.0),
        // Never smaller than its content needs.
        min_size: Some(iced::Size::new(640.0, 480.0)),
        platform_specific: iced::window::settings::PlatformSpecific {
            application_id: "meridian-appearance".into(),
            ..Default::default()
        },
        ..iced::window::Settings::default()
    })
    .run()
}

/// [`update`], then makes sure every pack's preview tiles are drawn (the
/// view can only read them).
fn update_with_previews(a: &mut App, message: Message) -> Task<Message> {
    let task = update(a, message);
    let mut keys = vec![
        "standard".to_string(),
        "outline".into(),
        "monochrome".into(),
    ];
    keys.extend(
        icon_packs::list()
            .into_iter()
            .map(|n| format!("custom:{n}")),
    );
    for k in keys {
        a.preview(&k);
    }
    // Wallpaper previews: Meridian's (drawn small by the image build) and
    // the person's own picture.
    use meridian_config::appearance::{Wallpaper, WALLPAPERS, WALLPAPER_DIR};
    for (key, _) in WALLPAPERS {
        if !a.walls.contains_key(key) {
            let path = std::path::PathBuf::from(format!("{WALLPAPER_DIR}/{key}-thumb.jpg"));
            if let Some(h) = preview_of(&path) {
                a.walls.insert(key.to_string(), h);
            }
        }
    }
    if let Wallpaper::Own(p) = &a.appearance.wallpaper {
        if let std::collections::hash_map::Entry::Vacant(slot) =
            a.walls.entry(a.appearance.wallpaper.setting())
        {
            if let Some(h) = preview_of(p) {
                slot.insert(h);
            }
        }
    }
    task
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn colours_survive_the_round_trip() {
        for rgb in [
            (0x8F, 0x86, 0xFF),
            (255, 0, 0),
            (0, 0, 0),
            (255, 255, 255),
            (18, 52, 86),
        ] {
            let (h, s, v) = rgb_to_hsv(rgb);
            assert_eq!(hsv_to_rgb(h, s, v), rgb);
        }
    }

    #[test]
    fn the_wheel_maps_angle_to_hue_and_distance_to_saturation() {
        // Right of centre: red, fully saturated at the edge.
        let (h, s) = wheel_pick(179.0, 90.0, 180.0).unwrap_or_default();
        assert!(h < 1.0 && s > 0.98);
        // The centre: no colour (white at full brightness).
        let (_, s) = wheel_pick(90.0, 90.0, 180.0).unwrap_or((0.0, 1.0));
        assert!(s < 0.01);
        // Outside the circle: nothing.
        assert!(wheel_pick(0.0, 0.0, 180.0).is_none());
        // The marker goes back where the pick came from.
        let (x, y) = wheel_spot(120.0, 0.5, 180.0);
        let (h, s) = wheel_pick(x, y, 180.0).unwrap_or_default();
        assert!((h - 120.0).abs() < 0.5 && (s - 0.5).abs() < 0.01);
        assert_eq!(wheel_pixels(20, 1.0).len(), 20 * 20 * 4);
    }

    #[test]
    fn hex_entry() {
        assert_eq!(parse_hex("#8f86ff"), Some((0x8F, 0x86, 0xFF)));
        assert_eq!(parse_hex(" 00AA55 "), Some((0, 0xAA, 0x55)));
        assert_eq!(parse_hex("#12345"), None);
        assert_eq!(parse_hex("purple"), None);
    }
}
