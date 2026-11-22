//! The bar's symbols as images iced can show. The drawing itself lives in
//! the `meridian-icons` crate, shared with the image build.

pub use meridian_icons::Symbol;

/// A symbol drawn `px` pixels square in one colour.
pub fn handle(symbol: Symbol, px: u32, rgb: (u8, u8, u8)) -> iced::widget::image::Handle {
    let pixels = meridian_icons::render_rgba(symbol, px, rgb)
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

/// Remembers which icon pack to draw app tiles in.
pub fn set_pack(pack: &str) {
    if let Ok(mut p) = PACK.write() {
        *p = pack.to_string();
    }
}

/// An app's tile in the icon pack in use.
pub fn app_tile(app: &crate::apps::App, px: u32) -> iced::widget::image::Handle {
    let pack = PACK.read().map(|p| p.clone()).unwrap_or_default();
    let pixels = crate::icon_packs::tile_rgba(&pack, app, px);
    iced::widget::image::Handle::from_rgba(px, px, pixels)
}
