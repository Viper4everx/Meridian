//! Writes the icon check sheets: `cargo run -p meridian-icons --example sheets DIR`.
use meridian_icons::AppSymbol;

fn main() -> anyhow::Result<()> {
    let dir = std::path::PathBuf::from(std::env::args().nth(1).unwrap_or_else(|| ".".into()));
    meridian_icons::write_sheet(&dir.join("symbols.png"))?;
    let tiles = [
        (AppSymbol::Document, (0xB4, 0x23, 0x5A), false),
        (AppSymbol::Envelope, (0x0E, 0x8F, 0xB8), false),
        (AppSymbol::Globe, (0xFB, 0x54, 0x2B), false),
        (AppSymbol::Play, (0xF5, 0x9E, 0x0B), false),
        (AppSymbol::Activity, (0x4D, 0x7C, 0x0F), false),
        (AppSymbol::Prompt, (0x33, 0x41, 0x55), false),
        (AppSymbol::Keyboard, (0x5A, 0x7C, 0xA0), false),
        (AppSymbol::Fallback, (0x8B, 0x5C, 0xF6), false),
        (AppSymbol::Document, (0xD9, 0xAE, 0x2C), true),
    ];
    meridian_icons::write_tile_sheet(&dir.join("tiles.png"), &tiles)?;
    Ok(())
}
