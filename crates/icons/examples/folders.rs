//! Writes a check sheet of folders in every colour Nexus offers:
//! `cargo run -p meridian-icons --example folders DIR`.
fn main() -> anyhow::Result<()> {
    let dir = std::path::PathBuf::from(std::env::args().nth(1).unwrap_or_else(|| ".".into()));
    let colours: [(u8, u8, u8); 9] = [
        (0x6C, 0x63, 0xFF),
        (0x3B, 0x82, 0xF6),
        (0x14, 0xB8, 0xA6),
        (0x22, 0xC5, 0x5E),
        (0xEA, 0xB3, 0x08),
        (0xF9, 0x73, 0x16),
        (0xEF, 0x44, 0x44),
        (0xEC, 0x48, 0x99),
        (0x6B, 0x72, 0x80),
    ];
    let px = 96;
    let mut sheet = tiny_skia::Pixmap::new(px * colours.len() as u32, px)
        .ok_or_else(|| anyhow::anyhow!("no sheet"))?;
    sheet.fill(tiny_skia::Color::from_rgba8(0x30, 0x32, 0x36, 255));
    for (i, c) in colours.iter().enumerate() {
        let rgba = meridian_icons::folder_rgba(px, meridian_icons::folder_top(*c), *c);
        let mut premul = Vec::with_capacity(rgba.len());
        for p in rgba.chunks(4) {
            let a = u16::from(p[3]);
            let m = |v: u8| ((u16::from(v) * a + 127) / 255) as u8;
            premul.extend_from_slice(&[m(p[0]), m(p[1]), m(p[2]), p[3]]);
        }
        let one = tiny_skia::Pixmap::from_vec(
            premul,
            tiny_skia::IntSize::from_wh(px, px).ok_or_else(|| anyhow::anyhow!("size"))?,
        )
        .ok_or_else(|| anyhow::anyhow!("pixmap"))?;
        sheet.draw_pixmap(
            (i as u32 * px) as i32,
            0,
            one.as_ref(),
            &tiny_skia::PixmapPaint::default(),
            tiny_skia::Transform::identity(),
            None,
        );
    }
    sheet.save_png(dir.join("folders.png"))?;
    Ok(())
}
