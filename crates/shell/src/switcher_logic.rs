//! The floating window switcher's rules, without any drawing (blueprint 4.7,
//! docs/architecture/milestone-7.md). Everything here is tested below.

/// The button's diameter.
pub const BUTTON: f32 = 52.0;
/// The surface around the button: the button plus room for its glow.
pub const SURFACE: f32 = 76.0;
/// The top bar's height; the button always stays below it.
pub const TOP: f32 = 32.0;
/// Space kept between things and the screen edge.
pub const EDGE: f32 = 8.0;
/// Icons style: a window tile's size.
pub const TILE: f32 = 44.0;
/// Icons style: the smallest gap between two tiles.
const TILE_GAP: f32 = 10.0;

pub type Rgb = (u8, u8, u8);

// ------------------------------------------------------------------ colours

/// `"#8F86FF"` (or `"8F86FF"`) as red, green, blue.
pub fn parse_hex(text: &str) -> Option<Rgb> {
    let hex = text.trim().trim_start_matches('#');
    if hex.len() != 6 || !hex.chars().all(|c| c.is_ascii_hexdigit()) {
        return None;
    }
    let byte = |i: usize| u8::from_str_radix(&hex[i..i + 2], 16).ok();
    Some((byte(0)?, byte(2)?, byte(4)?))
}

/// How bright a colour looks (WCAG relative luminance, 0 = black, 1 = white).
pub fn luminance((r, g, b): Rgb) -> f32 {
    let channel = |c: u8| {
        let c = f32::from(c) / 255.0;
        if c <= 0.039_28 {
            c / 12.92
        } else {
            ((c + 0.055) / 1.055).powf(2.4)
        }
    };
    0.2126 * channel(r) + 0.7152 * channel(g) + 0.0722 * channel(b)
}

pub const WHITE: Rgb = (0xFF, 0xFF, 0xFF);
/// The dark used on light buttons (near-black, slightly blue like the theme).
pub const DARK: Rgb = (0x1B, 0x1C, 0x22);

/// "Automatic" border and icon colour. The blueprint's button has a white
/// symbol, so white is kept unless the button is genuinely light (yellow,
/// mint, white), where it would be hard to see; then a near-black.
pub fn auto_icon_color(button: Rgb) -> Rgb {
    if luminance(button) > LIGHT_BUTTON {
        DARK
    } else {
        WHITE
    }
}

/// Above this brightness a button counts as light. The default accent
/// (#8F86FF, about 0.30) stays below it.
const LIGHT_BUTTON: f32 = 0.5;

/// The colours from the settings: `button_color` ("accent" or "#RRGGBB")
/// and `border_and_icon_color` ("auto" or "#RRGGBB"). Anything unreadable
/// falls back to the default.
pub fn resolve_colors(button: &str, border: &str, accent: Rgb) -> (Rgb, Rgb) {
    let button = if button.trim().eq_ignore_ascii_case("accent") {
        accent
    } else {
        parse_hex(button).unwrap_or(accent)
    };
    let border = if border.trim().eq_ignore_ascii_case("auto") {
        auto_icon_color(button)
    } else {
        parse_hex(border).unwrap_or_else(|| auto_icon_color(button))
    };
    (button, border)
}

// ------------------------------------------------------------------ geometry

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Pt {
    pub x: f32,
    pub y: f32,
}

impl Pt {
    pub const fn new(x: f32, y: f32) -> Self {
        Self { x, y }
    }
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Sz {
    pub w: f32,
    pub h: f32,
}

impl Sz {
    pub const fn new(w: f32, h: f32) -> Self {
        Self { w, h }
    }
}

/// Where the button is, as fractions of the free space: (0, 0) is the top
/// left just below the bar, (1, 0.5) the middle of the right edge (the
/// default). Fractions keep the place sensible on any screen size.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Spot {
    pub x: f32,
    pub y: f32,
}

impl Default for Spot {
    fn default() -> Self {
        Self { x: 1.0, y: 0.5 }
    }
}

impl Spot {
    /// The surface's top-left corner in pixels on a screen of `screen`.
    pub fn to_px(self, screen: Sz) -> Pt {
        let (free_w, free_h) = free(screen);
        Pt::new(
            (self.x.clamp(0.0, 1.0) * free_w).round(),
            (TOP + self.y.clamp(0.0, 1.0) * free_h).round(),
        )
    }

    /// The spot for a surface whose top-left corner is at `at`; anything
    /// off screen or over the bar is pulled back in.
    pub fn from_px(at: Pt, screen: Sz) -> Self {
        let (free_w, free_h) = free(screen);
        let frac = |v: f32, len: f32| {
            if len > 0.0 {
                (v / len).clamp(0.0, 1.0)
            } else {
                0.0
            }
        };
        Self {
            x: frac(at.x, free_w),
            y: frac(at.y - TOP, free_h),
        }
    }

    /// The button's centre in pixels.
    pub fn center(self, screen: Sz) -> Pt {
        let at = self.to_px(screen);
        Pt::new(at.x + SURFACE / 2.0, at.y + SURFACE / 2.0)
    }
}

fn free(screen: Sz) -> (f32, f32) {
    (
        (screen.w - SURFACE).max(0.0),
        (screen.h - TOP - SURFACE).max(0.0),
    )
}

/// The List panel's top-left corner: beside the button on the side with
/// more room, centred on it vertically, always on screen.
pub fn panel_origin(button: Pt, panel: Sz, screen: Sz) -> Pt {
    let gap = 10.0;
    let right_side = button.x < screen.w / 2.0;
    let x = if right_side {
        button.x + BUTTON / 2.0 + gap
    } else {
        button.x - BUTTON / 2.0 - gap - panel.w
    };
    let y = button.y - panel.h / 2.0;
    Pt::new(
        x.clamp(EDGE, (screen.w - panel.w - EDGE).max(EDGE)),
        y.clamp(TOP + EDGE, (screen.h - panel.h - EDGE).max(TOP + EDGE)),
    )
}

/// A submenu's top-left corner beside a row (`row` = the row's top-left and
/// size): on the side away from the button if it fits, else the other side.
pub fn menu_origin(row: Pt, row_size: Sz, menu: Sz, screen: Sz, prefer_left: bool) -> Pt {
    let left = row.x - menu.w - 4.0;
    let right = row.x + row_size.w + 4.0;
    let x = if prefer_left {
        if left >= EDGE {
            left
        } else {
            right
        }
    } else if right + menu.w <= screen.w - EDGE {
        right
    } else {
        left
    };
    Pt::new(
        x.clamp(EDGE, (screen.w - menu.w - EDGE).max(EDGE)),
        row.y
            .clamp(TOP + EDGE, (screen.h - menu.h - EDGE).max(TOP + EDGE)),
    )
}

/// Icons style: the centres of `n` window tiles around the button at
/// `button`, on an arc facing away from the nearest screen edges. Up to 6 on
/// the first arc, the rest on a wider second arc. Every tile is fully on
/// screen (below the bar) and no two overlap.
pub fn fan(button: Pt, n: usize, screen: Sz) -> Vec<Pt> {
    if n == 0 {
        return Vec::new();
    }
    // Which way is "into the screen": towards the edges with more room.
    let room_left = button.x;
    let room_right = screen.w - button.x;
    let room_up = button.y - TOP;
    let room_down = screen.h - button.y;
    // Near an edge, face straight away from it; in a corner, along the
    // diagonal; in the open, towards the side with more room.
    let reach = 200.0;
    let near_x = room_left.min(room_right) < reach;
    let near_y = room_up.min(room_down) < reach;
    let away = |more: f32, less: f32| if more >= less { 1.0_f32 } else { -1.0 };
    let fx = if near_x || !near_y {
        away(room_right, room_left)
    } else {
        0.0
    };
    let fy: f32 = if near_y {
        away(room_down, room_up)
    } else {
        0.0
    };
    let facing = fy.atan2(fx);
    // In a corner there is a quarter circle to use; along one edge, a half
    // circle (a little less, so tiles keep off the edge).
    let span = if near_x && near_y {
        80f32.to_radians()
    } else if near_x || near_y {
        150f32.to_radians()
    } else {
        300f32.to_radians()
    };
    // Square tiles never touch when their centres are at least a diagonal
    // (plus the gap) apart.
    let apart = TILE * std::f32::consts::SQRT_2 + TILE_GAP;
    let first = n.min(6);
    let mut rings = vec![first];
    if n > first {
        rings.push(n - first);
    }
    let mut out = Vec::with_capacity(n);
    let mut radius = BUTTON / 2.0 + TILE / 2.0 + 14.0;
    for count in rings {
        let angle_step = if count > 1 {
            span / (count as f32 - 1.0)
        } else {
            0.0
        };
        // Wide enough that neighbours (a chord of angle_step apart) do not
        // touch.
        if count > 1 {
            radius = radius.max(apart / (2.0 * (angle_step / 2.0).sin()));
        }
        let start = facing - angle_step * (count as f32 - 1.0) / 2.0;
        for i in 0..count {
            let a = start + angle_step * i as f32;
            let p = Pt::new(button.x + radius * a.cos(), button.y + radius * a.sin());
            out.push(keep_tile_on_screen(p, screen));
        }
        radius += apart;
    }
    out
}

fn keep_tile_on_screen(p: Pt, screen: Sz) -> Pt {
    let half = TILE / 2.0;
    Pt::new(
        p.x.clamp(EDGE + half, (screen.w - EDGE - half).max(EDGE + half)),
        p.y.clamp(
            TOP + EDGE + half,
            (screen.h - EDGE - half).max(TOP + EDGE + half),
        ),
    )
}

// ------------------------------------------------------------- navigation

/// The window menu's items, in order.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum MenuItem {
    /// Maximize, or "Restore size" when the window is maximized.
    Maximize,
    Close,
    /// Opens the desktops submenu (only with more than one desktop).
    MoveTo,
}

pub const MENU: [MenuItem; 3] = [MenuItem::Maximize, MenuItem::Close, MenuItem::MoveTo];

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Level {
    List,
    Menu,
    Desktops,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Key {
    Up,
    Down,
    /// "Forward": the Right arrow, or Left in right-to-left languages.
    Forward,
    Back,
    Enter,
    Escape,
}

/// What a key press asks for.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Outcome {
    Nothing,
    /// Bring window `row` to the front and close the switcher.
    Activate(usize),
    /// A window-menu action on window `row`.
    Action(MenuItem, usize),
    /// Move window `row` to the `index`-th other desktop.
    MoveTo(usize, usize),
    Close,
}

/// Where the keyboard highlight is.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Nav {
    pub level: Level,
    pub row: usize,
    pub menu_row: usize,
    pub desk_row: usize,
}

impl Nav {
    /// Opening with Ctrl+Alt+W: the window after the current one is
    /// highlighted (blueprint), so Enter switches straight away.
    pub fn opened(focused: Option<usize>, rows: usize) -> Self {
        let row = match focused {
            Some(f) if rows > 0 => (f + 1) % rows,
            _ => 0,
        };
        Self {
            level: Level::List,
            row,
            menu_row: 0,
            desk_row: 0,
        }
    }

    /// The window menu's items that can be chosen: Move to desktop needs
    /// another desktop.
    fn menu_items(other_desktops: usize) -> Vec<MenuItem> {
        MENU.iter()
            .copied()
            .filter(|i| *i != MenuItem::MoveTo || other_desktops > 0)
            .collect()
    }

    /// `rows`: windows listed; `other_desktops`: desktops a window can move
    /// to. Up and Down wrap around.
    pub fn press(&mut self, key: Key, rows: usize, other_desktops: usize) -> Outcome {
        if key == Key::Escape {
            return Outcome::Close;
        }
        if rows == 0 {
            return Outcome::Nothing;
        }
        self.row = self.row.min(rows - 1);
        let wrap = |i: usize, len: usize, down: bool| {
            if len == 0 {
                0
            } else if down {
                (i + 1) % len
            } else {
                (i + len - 1) % len
            }
        };
        let items = Self::menu_items(other_desktops);
        match self.level {
            Level::List => match key {
                Key::Up | Key::Down => {
                    self.row = wrap(self.row, rows, key == Key::Down);
                    Outcome::Nothing
                }
                Key::Forward => {
                    self.level = Level::Menu;
                    self.menu_row = 0;
                    Outcome::Nothing
                }
                Key::Enter => Outcome::Activate(self.row),
                _ => Outcome::Nothing,
            },
            Level::Menu => {
                self.menu_row = self.menu_row.min(items.len().saturating_sub(1));
                let item = items.get(self.menu_row).copied();
                match key {
                    Key::Up | Key::Down => {
                        self.menu_row = wrap(self.menu_row, items.len(), key == Key::Down);
                        Outcome::Nothing
                    }
                    Key::Back => {
                        self.level = Level::List;
                        Outcome::Nothing
                    }
                    Key::Forward | Key::Enter if item == Some(MenuItem::MoveTo) => {
                        self.level = Level::Desktops;
                        self.desk_row = 0;
                        Outcome::Nothing
                    }
                    Key::Enter => match item {
                        Some(item) => Outcome::Action(item, self.row),
                        None => Outcome::Nothing,
                    },
                    _ => Outcome::Nothing,
                }
            }
            Level::Desktops => match key {
                Key::Up | Key::Down => {
                    self.desk_row = wrap(self.desk_row, other_desktops, key == Key::Down);
                    Outcome::Nothing
                }
                Key::Back => {
                    self.level = Level::Menu;
                    Outcome::Nothing
                }
                Key::Enter | Key::Forward if other_desktops > 0 => {
                    Outcome::MoveTo(self.row, self.desk_row.min(other_desktops - 1))
                }
                _ => Outcome::Nothing,
            },
        }
    }

    /// The list changed (a window closed or moved): keep the highlight on a
    /// window that exists, back in the list.
    pub fn list_changed(&mut self, rows: usize) {
        self.level = Level::List;
        self.row = self.row.min(rows.saturating_sub(1));
    }
}

// ------------------------------------------------------------------ text

/// The label shown while scrolling over the button: "Title, 3 of 6".
pub fn cycle_label(title: &str, index: u32, count: u32) -> String {
    let title = crate::desktop_menu::one_line(title, 40);
    let title = if title.is_empty() {
        "Window".to_string()
    } else {
        title
    };
    format!("{title}, {index} of {count}")
}

/// "Desktop 2 · 1 window" / "· 3 windows" for the Move to desktop submenu.
pub fn desktop_label(desktop: u8, windows: u8) -> String {
    match windows {
        0 => format!("Desktop {desktop}"),
        1 => format!("Desktop {desktop} · 1 window"),
        n => format!("Desktop {desktop} · {n} windows"),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const LAPTOP: Sz = Sz::new(1366.0, 768.0);
    const VM: Sz = Sz::new(1280.0, 800.0);

    #[test]
    fn colours_parse_and_pick_a_readable_icon() {
        assert_eq!(parse_hex("#8F86FF"), Some((0x8F, 0x86, 0xFF)));
        assert_eq!(parse_hex("8f86ff"), Some((0x8F, 0x86, 0xFF)));
        assert_eq!(parse_hex("#8F86F"), None);
        assert_eq!(parse_hex("purple"), None);
        // Dark and saturated buttons get white; light ones get dark.
        assert_eq!(auto_icon_color((0x5B, 0x4F, 0xE8)), WHITE);
        assert_eq!(auto_icon_color((0x20, 0x20, 0x28)), WHITE);
        assert_eq!(auto_icon_color((0xF5, 0xD0, 0x2E)), DARK);
        assert_eq!(auto_icon_color((0xFF, 0xFF, 0xFF)), DARK);
        assert_eq!(auto_icon_color((0xB8, 0xF0, 0xC8)), DARK);
        // The default accent keeps the blueprint's white symbol.
        assert_eq!(auto_icon_color((0x8F, 0x86, 0xFF)), WHITE);
        assert!(luminance(WHITE) > 0.99 && luminance((0, 0, 0)) < 0.01);
    }

    #[test]
    fn colour_settings_resolve_with_fallbacks() {
        let accent = (0x6E, 0x5B, 0xF0);
        assert_eq!(resolve_colors("accent", "auto", accent), (accent, WHITE));
        assert_eq!(
            resolve_colors("#F5D02E", "auto", accent),
            ((0xF5, 0xD0, 0x2E), DARK)
        );
        assert_eq!(
            resolve_colors("#F5D02E", "#112233", accent),
            ((0xF5, 0xD0, 0x2E), (0x11, 0x22, 0x33))
        );
        // Unreadable values fall back to the defaults.
        assert_eq!(
            resolve_colors("bright", "nonsense", accent),
            (accent, WHITE)
        );
    }

    #[test]
    fn default_spot_is_the_middle_of_the_right_edge() {
        for screen in [LAPTOP, VM, Sz::new(3840.0, 2160.0)] {
            let at = Spot::default().to_px(screen);
            assert_eq!(at.x, screen.w - SURFACE);
            let middle = TOP + (screen.h - TOP - SURFACE) / 2.0;
            assert!((at.y - middle).abs() <= 0.5);
        }
    }

    #[test]
    fn spots_round_trip_and_stay_on_screen() {
        let spot = Spot::from_px(Pt::new(300.0, 400.0), VM);
        assert_eq!(spot.to_px(VM), Pt::new(300.0, 400.0));
        // Dragged past the edges or over the bar: pulled back.
        let off = Spot::from_px(Pt::new(-50.0, 5.0), VM).to_px(VM);
        assert_eq!(off, Pt::new(0.0, TOP));
        let far = Spot::from_px(Pt::new(5000.0, 5000.0), VM).to_px(VM);
        assert_eq!(far, Pt::new(VM.w - SURFACE, VM.h - SURFACE));
        // The same spot on a bigger screen keeps its relative place.
        let small = Spot { x: 1.0, y: 0.25 };
        let big = small.to_px(Sz::new(2560.0, 1600.0));
        assert_eq!(big.x, 2560.0 - SURFACE);
    }

    #[test]
    fn the_panel_opens_on_the_side_with_room() {
        let panel = Sz::new(320.0, 200.0);
        // Button on the right edge: panel to its left.
        let right = Spot::default().center(VM);
        let p = panel_origin(right, panel, VM);
        assert!(p.x + panel.w <= right.x - BUTTON / 2.0);
        assert!((p.y + panel.h / 2.0 - right.y).abs() < 1.0);
        // Button on the left: panel to its right.
        let left = Spot { x: 0.0, y: 0.5 }.center(VM);
        let p = panel_origin(left, panel, VM);
        assert!(p.x >= left.x + BUTTON / 2.0);
        // Near the bottom: pulled up to stay on screen.
        let low = Spot { x: 1.0, y: 1.0 }.center(VM);
        let p = panel_origin(low, panel, VM);
        assert!(p.y + panel.h <= VM.h - EDGE);
        let high = Spot { x: 1.0, y: 0.0 }.center(VM);
        assert!(panel_origin(high, panel, VM).y >= TOP + EDGE);
    }

    #[test]
    fn submenus_open_beside_their_row() {
        let row = Pt::new(900.0, 300.0);
        let size = Sz::new(300.0, 34.0);
        let menu = Sz::new(200.0, 120.0);
        assert_eq!(menu_origin(row, size, menu, VM, true).x, 900.0 - 204.0);
        // No room on the left: the right.
        let edge = Pt::new(20.0, 300.0);
        assert_eq!(menu_origin(edge, size, menu, VM, true).x, 20.0 + 304.0);
        // No room below: pulled up.
        let low = Pt::new(900.0, 760.0);
        assert!(menu_origin(low, size, menu, VM, true).y + menu.h <= VM.h - EDGE);
    }

    fn check_fan(button: Pt, n: usize, screen: Sz) {
        let tiles = fan(button, n, screen);
        assert_eq!(tiles.len(), n);
        let half = TILE / 2.0;
        for t in &tiles {
            assert!(
                t.x - half >= EDGE - 0.01 && t.x + half <= screen.w - EDGE + 0.01,
                "{t:?}"
            );
            assert!(
                t.y - half >= TOP + EDGE - 0.01 && t.y + half <= screen.h - EDGE + 0.01,
                "{t:?}"
            );
            // Never on top of the button.
            let d = ((t.x - button.x).powi(2) + (t.y - button.y).powi(2)).sqrt();
            assert!(
                d >= BUTTON / 2.0 + half - 0.01,
                "tile on the button at {button:?}, n={n}"
            );
        }
        for (i, a) in tiles.iter().enumerate() {
            for b in &tiles[i + 1..] {
                let apart = (a.x - b.x).abs().max((a.y - b.y).abs());
                assert!(
                    apart >= TILE,
                    "tiles overlap at {button:?}, n={n}: {a:?} {b:?}"
                );
            }
        }
    }

    #[test]
    fn fanned_tiles_stay_on_screen_and_apart() {
        for spot in [
            Spot::default(),
            Spot { x: 0.0, y: 0.5 },
            Spot { x: 0.5, y: 0.0 },
            Spot { x: 0.5, y: 1.0 },
            Spot { x: 1.0, y: 0.0 },
            Spot { x: 1.0, y: 1.0 },
            Spot { x: 0.0, y: 0.0 },
            Spot { x: 0.0, y: 1.0 },
            Spot { x: 0.5, y: 0.5 },
        ] {
            for screen in [VM, LAPTOP] {
                for n in 1..=12 {
                    check_fan(spot.center(screen), n, screen);
                }
            }
        }
    }

    #[test]
    fn fan_faces_away_from_the_edge() {
        let right = Spot::default().center(VM);
        assert!(fan(right, 5, VM).iter().all(|t| t.x < right.x));
        let left = Spot { x: 0.0, y: 0.5 }.center(VM);
        assert!(fan(left, 5, VM).iter().all(|t| t.x > left.x));
    }

    #[test]
    fn keyboard_moves_through_list_menu_and_desktops() {
        let mut nav = Nav::opened(Some(1), 4);
        assert_eq!(nav.row, 2, "the next window is highlighted");
        assert_eq!(nav.press(Key::Down, 4, 2), Outcome::Nothing);
        assert_eq!(nav.row, 3);
        nav.press(Key::Down, 4, 2);
        assert_eq!(nav.row, 0, "wraps around");
        nav.press(Key::Up, 4, 2);
        assert_eq!(nav.row, 3);
        // Right opens the window's menu; Left goes back.
        nav.press(Key::Forward, 4, 2);
        assert_eq!(nav.level, Level::Menu);
        nav.press(Key::Back, 4, 2);
        assert_eq!(nav.level, Level::List);
        // Menu: Maximize, Close, Move to desktop.
        nav.press(Key::Forward, 4, 2);
        assert_eq!(
            nav.press(Key::Enter, 4, 2),
            Outcome::Action(MenuItem::Maximize, 3)
        );
        nav.press(Key::Down, 4, 2);
        assert_eq!(
            nav.press(Key::Enter, 4, 2),
            Outcome::Action(MenuItem::Close, 3)
        );
        nav.press(Key::Down, 4, 2);
        assert_eq!(nav.press(Key::Forward, 4, 2), Outcome::Nothing);
        assert_eq!(nav.level, Level::Desktops);
        nav.press(Key::Down, 4, 2);
        assert_eq!(nav.press(Key::Enter, 4, 2), Outcome::MoveTo(3, 1));
        // Left from the desktops goes back to the menu, then the list.
        nav.press(Key::Back, 4, 2);
        assert_eq!(nav.level, Level::Menu);
        nav.press(Key::Back, 4, 2);
        assert_eq!(nav.level, Level::List);
        assert_eq!(nav.press(Key::Enter, 4, 2), Outcome::Activate(3));
        assert_eq!(nav.press(Key::Escape, 4, 2), Outcome::Close);
    }

    #[test]
    fn move_to_desktop_is_skipped_with_one_desktop() {
        let mut nav = Nav::opened(None, 2);
        assert_eq!(nav.row, 0);
        nav.press(Key::Forward, 2, 0);
        nav.press(Key::Down, 2, 0);
        nav.press(Key::Down, 2, 0);
        // Only Maximize and Close: wrapped back to Maximize.
        assert_eq!(
            nav.press(Key::Enter, 2, 0),
            Outcome::Action(MenuItem::Maximize, 0)
        );
    }

    #[test]
    fn an_empty_list_only_closes() {
        let mut nav = Nav::opened(None, 0);
        assert_eq!(nav.press(Key::Down, 0, 2), Outcome::Nothing);
        assert_eq!(nav.press(Key::Enter, 0, 2), Outcome::Nothing);
        assert_eq!(nav.press(Key::Escape, 0, 2), Outcome::Close);
        // A window closed while the menu was open: back to the list, on a
        // window that exists.
        let mut nav = Nav::opened(Some(2), 4);
        nav.press(Key::Forward, 4, 1);
        nav.list_changed(2);
        assert_eq!((nav.level, nav.row), (Level::List, 1));
    }

    #[test]
    fn labels() {
        assert_eq!(
            cycle_label("GL detail.xlsx", 3, 6),
            "GL detail.xlsx, 3 of 6"
        );
        assert_eq!(cycle_label("", 1, 1), "Window, 1 of 1");
        let long = "a very long window title that goes on and on and on forever";
        assert!(cycle_label(long, 1, 2).chars().count() <= 40 + ", 1 of 2".len());
        assert_eq!(desktop_label(2, 0), "Desktop 2");
        assert_eq!(desktop_label(2, 1), "Desktop 2 · 1 window");
        assert_eq!(desktop_label(3, 4), "Desktop 3 · 4 windows");
    }
}
