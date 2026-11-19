//! Writes every app tile symbol at 24, 32 and 48 px to a PNG, for checking
//! by eye: `cargo run -p meridian-icons --example tile_sheet -- FILE`.

use meridian_icons::AppSymbol;

fn main() {
    let Some(out) = std::env::args().nth(1) else {
        eprintln!("usage: tile_sheet FILE");
        std::process::exit(2);
    };
    let sizes = [24u32, 32, 48];
    let symbols = AppSymbol::all();
    let cell = 64u32;
    let (w, h) = (cell * symbols.len() as u32, cell * sizes.len() as u32);
    let Some(mut sheet) = tiny_skia::Pixmap::new(w, h) else {
        return;
    };
    sheet.fill(tiny_skia::Color::from_rgba8(0x2C, 0x2E, 0x33, 255));
    for (i, symbol) in symbols.iter().enumerate() {
        for (j, px) in sizes.iter().enumerate() {
            let Some(rgba) = meridian_icons::tile_rgba(*symbol, (0x9B, 0x4D, 0xCA), false, *px)
            else {
                continue;
            };
            let Some(tile) = tiny_skia::IntSize::from_wh(*px, *px)
                .and_then(|s| tiny_skia::Pixmap::from_vec(rgba, s))
            else {
                continue;
            };
            sheet.draw_pixmap(
                (i as u32 * cell + (cell - px) / 2) as i32,
                (j as u32 * cell + (cell - px) / 2) as i32,
                tile.as_ref(),
                &tiny_skia::PixmapPaint::default(),
                tiny_skia::Transform::identity(),
                None,
            );
        }
    }
    if let Err(err) = sheet.save_png(&out) {
        eprintln!("{err}");
    }
}
