//! `meridian-icons`: Meridian's interface symbols and app tiles.
//!
//! Everything is drawn in code with tiny-skia, at the exact size needed, so
//! there are no picture files to keep in step. The shell draws them on
//! screen; the image build turns the tiles into the "Meridian" icon theme
//! that other apps use.

pub mod files;
pub mod symbols;
pub mod tiles;

pub use files::{
    file_icon, file_icon_rgba, folder_rgba, folder_shaped_rgba, folder_top, FileKind, FolderShape,
    BADGE,
};
pub use symbols::{render_pixmap, render_rgba, render_rgba_stroke, write_sheet, Symbol};
pub use tiles::{
    tile, tile_in, tile_rgba, tile_rgba_in, wants_dark_symbol, write_tile_sheet, AppSymbol, Pack,
};
