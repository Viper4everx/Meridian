//! The bar's symbols as images iced can show. The drawing itself lives in
//! the `meridian-icons` crate, shared with the image build.

pub use meridian_icons::Symbol;

/// A symbol drawn `px` pixels square in one colour.
pub fn handle(symbol: Symbol, px: u32, rgb: (u8, u8, u8)) -> iced::widget::image::Handle {
    let pixels = meridian_icons::render_rgba(symbol, px, rgb)
        .unwrap_or_else(|| vec![0; (px * px * 4) as usize]);
    iced::widget::image::Handle::from_rgba(px, px, pixels)
}

/// A symbol whose lines are `line` pixels wide whatever its size (D94):
/// drawn `px` pixels square for `shown` pixels on screen.
pub fn handle_with_line(
    symbol: Symbol,
    px: u32,
    shown: u32,
    line: f32,
    rgb: (u8, u8, u8),
) -> iced::widget::image::Handle {
    let stroke = line * 24.0 / shown.max(1) as f32;
    let pixels = meridian_icons::render_rgba_stroke(symbol, px, rgb, stroke)
        .unwrap_or_else(|| vec![0; (px * px * 4) as usize]);
    iced::widget::image::Handle::from_rgba(px, px, pixels)
}

/// An app tile as an image iced can show.
pub fn tile(
    symbol: meridian_icons::AppSymbol,
    rgb: (u8, u8, u8),
    dark_symbol: bool,
    px: u32,
) -> iced::widget::image::Handle {
    let pixels = meridian_icons::tile_rgba(symbol, rgb, dark_symbol, px)
        .unwrap_or_else(|| vec![0; (px * px * 4) as usize]);
    iced::widget::image::Handle::from_rgba(px, px, pixels)
}

/// The icon pack in use (Appearance Studio); set when the look loads.
static PACK: std::sync::RwLock<String> = std::sync::RwLock::new(String::new());

/// Apps from Flathub show their own icons (Appearance Studio).
static OWN_ICONS: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);

/// Remembers which icon pack to draw app tiles in, and whether Flathub
/// apps show their own icons.
pub fn set_pack(pack: &str, own_icons: bool) {
    if let Ok(mut p) = PACK.write() {
        *p = pack.to_string();
    }
    OWN_ICONS.store(own_icons, std::sync::atomic::Ordering::Relaxed);
}

/// An app's tile in the icon pack in use.
pub fn app_tile(app: &crate::apps::App, px: u32) -> iced::widget::image::Handle {
    let pack = PACK.read().map(|p| p.clone()).unwrap_or_default();
    let own = OWN_ICONS.load(std::sync::atomic::Ordering::Relaxed);
    let pixels = crate::icon_packs::app_rgba(&pack, own, app, px);
    iced::widget::image::Handle::from_rgba(px, px, pixels)
}
