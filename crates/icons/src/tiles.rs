//! App tiles: a solid rounded square in the app's own colour, with a white
//! symbol (a dark one on yellow), and a very faint light line just inside
//! the edge (blueprint, "App tiles").
//!
//! The symbols are drawn for Meridian by hand until the prototype's arrive.
//! They deliberately do not copy the apps' own logos.

use tiny_skia::{BlendMode, Color, PathBuilder, Pixmap, Stroke, Transform};

use crate::symbols::{circle, rounded, Canvas, STROKE};

/// The symbol on a tile.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum AppSymbol {
    /// PDF Reader: a page with a folded corner and lines of text.
    Document,
    /// Mail: an envelope.
    Envelope,
    /// Waterfox (web browser): a globe.
    Globe,
    /// VLC (media player): a play triangle.
    Play,
    /// Task Manager: an activity line.
    Activity,
    /// Terminal: a prompt `>_`.
    Prompt,
    /// Shortcuts: a keyboard.
    Keyboard,
    /// Audit Log: a shield with a tick.
    Shield,
    /// Appearance Studio: a paint palette.
    Palette,
    /// Image Viewer: a picture with a hill and the sun (Milestone 11).
    Picture,
    /// Calculator: a calculator with a display and keys (Milestone 14).
    Calculator,
    /// Calendar: a calendar page with rings and a few days.
    Calendar,
    /// Settings: three sliders.
    Sliders,
    /// App Center: a shopping bag (Milestone 15).
    Bag,
    /// Contacts: an address card with a person on it (Milestone 17).
    Person,
    /// Any app Meridian has no symbol for: a window.
    Fallback,
}

impl AppSymbol {
    pub fn all() -> [AppSymbol; 16] {
        [
            AppSymbol::Document,
            AppSymbol::Envelope,
            AppSymbol::Globe,
            AppSymbol::Play,
            AppSymbol::Activity,
            AppSymbol::Prompt,
            AppSymbol::Keyboard,
            AppSymbol::Shield,
            AppSymbol::Palette,
            AppSymbol::Picture,
            AppSymbol::Calculator,
            AppSymbol::Calendar,
            AppSymbol::Sliders,
            AppSymbol::Bag,
            AppSymbol::Person,
            AppSymbol::Fallback,
        ]
    }
}

/// Would a white symbol be hard to see on this colour? Used to choose
/// colours for apps Meridian does not know (only colours where white reads
/// well are picked). Meridian's own catalogue says explicitly which tiles
/// have a dark symbol: only Notes, as the blueprint says.
pub fn wants_dark_symbol(rgb: (u8, u8, u8)) -> bool {
    let lin = |c: u8| {
        let c = f32::from(c) / 255.0;
        if c <= 0.04045 {
            c / 12.92
        } else {
            ((c + 0.055) / 1.055).powf(2.4)
        }
    };
    let l = 0.2126 * lin(rgb.0) + 0.7152 * lin(rgb.1) + 0.0722 * lin(rgb.2);
    // White on this colour would have contrast below 2.4:1.
    1.05 / (l + 0.05) < 2.4
}

const DARK: (u8, u8, u8) = (0x1C, 0x1D, 0x20);

fn draw_symbol(c: &mut Canvas, symbol: AppSymbol) {
    match symbol {
        AppSymbol::Document => c.stroke_path(
            |pb| {
                pb.move_to(6.0, 3.0);
                pb.line_to(14.0, 3.0);
                pb.line_to(19.0, 8.0);
                pb.line_to(19.0, 21.0);
                pb.line_to(6.0, 21.0);
                pb.close();
                pb.move_to(14.0, 3.0);
                pb.line_to(14.0, 8.0);
                pb.line_to(19.0, 8.0);
                for y in [12.5, 15.5, 18.5] {
                    pb.move_to(9.0, y);
                    pb.line_to(16.0, y);
                }
            },
            1.0,
        ),
        AppSymbol::Envelope => c.stroke_path(
            |pb| {
                rounded(pb, 3.0, 5.5, 18.0, 13.0, 2.0);
                pb.move_to(3.8, 6.8);
                pb.line_to(12.0, 13.0);
                pb.line_to(20.2, 6.8);
            },
            1.0,
        ),
        AppSymbol::Globe => c.stroke_path(
            |pb| {
                circle(pb, 12.0, 12.0, 9.0);
                // The meridian through the middle, as a narrow ellipse.
                if let Some(rect) = tiny_skia::Rect::from_xywh(8.0, 3.0, 8.0, 18.0) {
                    pb.push_oval(rect);
                }
                pb.move_to(3.0, 12.0);
                pb.line_to(21.0, 12.0);
                pb.move_to(4.6, 7.5);
                pb.line_to(19.4, 7.5);
                pb.move_to(4.6, 16.5);
                pb.line_to(19.4, 16.5);
            },
            1.0,
        ),
        AppSymbol::Play => {
            let triangle = |pb: &mut PathBuilder| {
                pb.move_to(8.0, 5.0);
                pb.line_to(19.0, 12.0);
                pb.line_to(8.0, 19.0);
                pb.close();
            };
            c.fill_path(triangle, 1.0, BlendMode::SourceOver);
            c.stroke_path(triangle, 1.0);
        }
        AppSymbol::Activity => c.stroke_path(
            |pb| {
                pb.move_to(3.0, 12.5);
                pb.line_to(7.0, 12.5);
                pb.line_to(10.0, 5.0);
                pb.line_to(14.0, 19.5);
                pb.line_to(17.0, 12.5);
                pb.line_to(21.0, 12.5);
            },
            1.0,
        ),
        AppSymbol::Prompt => c.stroke_path(
            |pb| {
                pb.move_to(5.0, 7.0);
                pb.line_to(10.5, 12.0);
                pb.line_to(5.0, 17.0);
                pb.move_to(13.0, 17.5);
                pb.line_to(19.5, 17.5);
            },
            1.0,
        ),
        AppSymbol::Keyboard => c.stroke_path(
            |pb| {
                // A keyboard: the outline, two rows of keys, a space bar.
                rounded(pb, 2.5, 6.0, 19.0, 12.0, 2.0);
                for x in [6.0, 9.33, 12.67, 16.0] {
                    pb.move_to(x - 0.5, 9.5);
                    pb.line_to(x + 0.5, 9.5);
                    pb.move_to(x - 0.5, 12.0);
                    pb.line_to(x + 0.5, 12.0);
                }
                pb.move_to(8.0, 15.0);
                pb.line_to(16.0, 15.0);
            },
            1.0,
        ),
        AppSymbol::Shield => c.stroke_path(
            |pb| {
                pb.move_to(12.0, 3.0);
                pb.line_to(19.0, 5.8);
                pb.line_to(19.0, 11.0);
                pb.quad_to(19.0, 17.6, 12.0, 21.0);
                pb.quad_to(5.0, 17.6, 5.0, 11.0);
                pb.line_to(5.0, 5.8);
                pb.close();
                pb.move_to(8.8, 12.0);
                pb.line_to(11.1, 14.3);
                pb.line_to(15.4, 9.8);
            },
            1.0,
        ),
        AppSymbol::Palette => c.stroke_path(
            |pb| {
                // The board, with a notch for the thumb at the bottom right.
                pb.move_to(12.0, 3.0);
                pb.quad_to(21.0, 3.0, 21.0, 11.0);
                pb.quad_to(21.0, 15.0, 17.5, 15.0);
                pb.line_to(15.5, 15.0);
                pb.quad_to(13.5, 15.0, 13.5, 17.0);
                pb.quad_to(13.5, 21.0, 11.0, 21.0);
                pb.quad_to(3.0, 21.0, 3.0, 12.0);
                pb.quad_to(3.0, 3.0, 12.0, 3.0);
                pb.close();
                // Paint.
                circle(pb, 8.0, 10.0, 1.3);
                circle(pb, 11.5, 7.0, 1.3);
                circle(pb, 15.5, 8.5, 1.3);
                circle(pb, 8.0, 14.5, 1.3);
            },
            1.0,
        ),
        AppSymbol::Picture => c.stroke_path(
            |pb| {
                rounded(pb, 3.0, 4.5, 18.0, 15.0, 2.5);
                pb.move_to(3.5, 17.0);
                pb.line_to(9.0, 11.5);
                pb.line_to(13.0, 15.5);
                pb.line_to(15.5, 13.0);
                pb.line_to(20.5, 18.0);
                circle(pb, 15.5, 8.8, 1.6);
            },
            1.0,
        ),
        AppSymbol::Calculator => c.stroke_path(
            |pb| {
                rounded(pb, 5.0, 3.0, 14.0, 18.0, 2.5);
                // The display.
                rounded(pb, 7.5, 5.5, 9.0, 3.5, 0.8);
                // Keys: three rows of dots drawn as short strokes.
                for (x, y) in [
                    (8.5, 12.5),
                    (12.0, 12.5),
                    (15.5, 12.5),
                    (8.5, 15.5),
                    (12.0, 15.5),
                    (15.5, 15.5),
                    (8.5, 18.3),
                    (12.0, 18.3),
                    (15.5, 18.3),
                ] {
                    pb.move_to(x - 0.2, y);
                    pb.line_to(x + 0.2, y);
                }
            },
            1.0,
        ),
        AppSymbol::Calendar => c.stroke_path(
            |pb| {
                rounded(pb, 3.5, 5.0, 17.0, 15.5, 2.5);
                pb.move_to(3.5, 9.5);
                pb.line_to(20.5, 9.5);
                // The rings.
                pb.move_to(8.0, 3.0);
                pb.line_to(8.0, 6.5);
                pb.move_to(16.0, 3.0);
                pb.line_to(16.0, 6.5);
                // Two days marked.
                for (x, y) in [
                    (8.0, 13.5),
                    (12.0, 13.5),
                    (16.0, 13.5),
                    (8.0, 17.0),
                    (12.0, 17.0),
                ] {
                    pb.move_to(x - 0.2, y);
                    pb.line_to(x + 0.2, y);
                }
            },
            1.0,
        ),
        AppSymbol::Sliders => c.stroke_path(
            |pb| {
                for (y, knob) in [(6.5, 15.0), (12.0, 8.5), (17.5, 13.0)] {
                    pb.move_to(4.0, y);
                    pb.line_to(knob - 2.0, y);
                    pb.move_to(knob + 2.0, y);
                    pb.line_to(20.0, y);
                    circle(pb, knob, y, 2.0);
                }
            },
            1.0,
        ),
        AppSymbol::Bag => c.stroke_path(
            |pb| {
                // The bag, slightly wider at the bottom, and its handle.
                pb.move_to(5.5, 8.0);
                pb.line_to(18.5, 8.0);
                pb.line_to(19.5, 20.0);
                pb.line_to(4.5, 20.0);
                pb.close();
                pb.move_to(9.0, 10.5);
                pb.line_to(9.0, 7.0);
                pb.cubic_to(9.0, 3.0, 15.0, 3.0, 15.0, 7.0);
                pb.line_to(15.0, 10.5);
            },
            1.0,
        ),
        AppSymbol::Person => c.stroke_path(
            |pb| {
                // The card, a head and shoulders, and two lines of text.
                rounded(pb, 3.0, 5.0, 18.0, 14.0, 2.5);
                circle(pb, 9.0, 10.5, 2.2);
                pb.move_to(5.5, 16.5);
                pb.cubic_to(6.0, 13.8, 12.0, 13.8, 12.5, 16.5);
                pb.move_to(14.5, 10.0);
                pb.line_to(18.0, 10.0);
                pb.move_to(14.5, 13.5);
                pb.line_to(17.0, 13.5);
            },
            1.0,
        ),
        AppSymbol::Fallback => c.stroke_path(
            |pb| {
                rounded(pb, 3.0, 4.5, 18.0, 15.0, 2.5);
                pb.move_to(3.0, 9.0);
                pb.line_to(21.0, 9.0);
            },
            1.0,
        ),
    }
}

/// The built-in icon packs (blueprint 7.2, Milestone 10).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Pack {
    /// Solid coloured tiles with white symbols (the default).
    Standard,
    /// A coloured outline and coloured symbol on a see-through tile.
    Outline,
    /// Grey tiles with white symbols.
    Monochrome,
}

impl Pack {
    pub fn parse(name: &str) -> Self {
        match name {
            "outline" => Pack::Outline,
            "monochrome" => Pack::Monochrome,
            _ => Pack::Standard,
        }
    }
}

/// Draws a tile `px` pixels square. `dark_symbol`: a dark symbol instead of
/// a white one (Notes' yellow tile).
pub fn tile(symbol: AppSymbol, rgb: (u8, u8, u8), dark_symbol: bool, px: u32) -> Option<Pixmap> {
    tile_in(Pack::Standard, symbol, rgb, dark_symbol, px)
}

/// A tile in one of the built-in packs.
pub fn tile_in(
    pack: Pack,
    symbol: AppSymbol,
    rgb: (u8, u8, u8),
    dark_symbol: bool,
    px: u32,
) -> Option<Pixmap> {
    // Monochrome: every app the same grey; the symbol says which it is.
    let (rgb, dark_symbol) = match pack {
        Pack::Monochrome => ((0x5F, 0x64, 0x6E), false),
        _ => (rgb, dark_symbol),
    };
    let mut pixmap = Pixmap::new(px, px)?;
    let size = px as f32;
    let radius = size * 0.22;

    // The coloured square.
    let mut paint = tiny_skia::Paint {
        anti_alias: true,
        ..tiny_skia::Paint::default()
    };
    paint.set_color_rgba8(rgb.0, rgb.1, rgb.2, 255);
    let mut pb = PathBuilder::new();
    rounded(&mut pb, 0.0, 0.0, size, size, radius);
    let square = pb.finish()?;
    if pack == Pack::Outline {
        // A see-through tile: a faint wash and a coloured outline.
        paint.set_color_rgba8(rgb.0, rgb.1, rgb.2, 36);
        pixmap.fill_path(
            &square,
            &paint,
            tiny_skia::FillRule::Winding,
            Transform::identity(),
            None,
        );
        let inset = (size / 24.0).max(1.0);
        let mut pb = PathBuilder::new();
        rounded(
            &mut pb,
            inset / 2.0,
            inset / 2.0,
            size - inset,
            size - inset,
            radius - inset / 2.0,
        );
        if let Some(edge) = pb.finish() {
            paint.set_color_rgba8(rgb.0, rgb.1, rgb.2, 255);
            pixmap.stroke_path(
                &edge,
                &paint,
                &Stroke {
                    width: inset,
                    ..Stroke::default()
                },
                Transform::identity(),
                None,
            );
        }
    } else {
        pixmap.fill_path(
            &square,
            &paint,
            tiny_skia::FillRule::Winding,
            Transform::identity(),
            None,
        );
    }

    // The faint light edge, just inside.
    if px >= 24 && pack != Pack::Outline {
        let inset = 0.75;
        let mut pb = PathBuilder::new();
        rounded(
            &mut pb,
            inset,
            inset,
            size - 2.0 * inset,
            size - 2.0 * inset,
            radius - inset,
        );
        if let Some(edge) = pb.finish() {
            paint.set_color_rgba8(255, 255, 255, 34);
            pixmap.stroke_path(
                &edge,
                &paint,
                &Stroke {
                    width: 1.0,
                    ..Stroke::default()
                },
                Transform::identity(),
                None,
            );
        }
    }

    // The symbol: the 24-unit grid fills 60 % of the tile, centred.
    let scale = size * 0.6 / 24.0;
    let offset = size * 0.2;
    let ink = match pack {
        // The outline pack's symbol takes the app's colour, lightened a
        // little so it reads on dark and light backgrounds alike.
        Pack::Outline => {
            let up = |c: u8| (u16::from(c) + (255 - u16::from(c)) / 4) as u8;
            (up(rgb.0), up(rgb.1), up(rgb.2))
        }
        _ if dark_symbol => DARK,
        _ => (255, 255, 255),
    };
    let mut canvas = Canvas {
        pixmap,
        transform: Transform::from_row(scale, 0.0, 0.0, scale, offset, offset),
        color: Color::from_rgba8(ink.0, ink.1, ink.2, 255),
        // At least 1.2 pixels wide, so small tiles stay readable.
        stroke: STROKE.max(1.2 / scale),
    };
    draw_symbol(&mut canvas, symbol);
    Some(canvas.pixmap)
}

/// Straight (not premultiplied) RGBA bytes, for toolkits and PNG files.
pub fn tile_rgba(
    symbol: AppSymbol,
    rgb: (u8, u8, u8),
    dark_symbol: bool,
    px: u32,
) -> Option<Vec<u8>> {
    tile_rgba_in(Pack::Standard, symbol, rgb, dark_symbol, px)
}

/// [`tile_rgba`] in one of the built-in packs.
pub fn tile_rgba_in(
    pack: Pack,
    symbol: AppSymbol,
    rgb: (u8, u8, u8),
    dark_symbol: bool,
    px: u32,
) -> Option<Vec<u8>> {
    let pixmap = tile_in(pack, symbol, rgb, dark_symbol, px)?;
    Some(
        pixmap
            .pixels()
            .iter()
            .flat_map(|p| {
                let c = p.demultiply();
                [c.red(), c.green(), c.blue(), c.alpha()]
            })
            .collect(),
    )
}

/// The icon check for tiles: each tile at 16, 24, 32, 48 and 64 px, on dark
/// (left) and light (right) backgrounds.
pub fn write_tile_sheet(
    path: &std::path::Path,
    tiles: &[(AppSymbol, (u8, u8, u8), bool)],
) -> anyhow::Result<()> {
    const SIZES: [u32; 5] = [16, 24, 32, 48, 64];
    const CELL: u32 = 80;
    let half = CELL * SIZES.len() as u32;
    let height = CELL * tiles.len().max(1) as u32;
    let mut sheet =
        Pixmap::new(half * 2, height).ok_or_else(|| anyhow::anyhow!("sheet too big"))?;
    for (side, rgb) in [(0u32, (0x1C, 0x1D, 0x20)), (1, (0xF2, 0xF3, 0xF5))] {
        let mut paint = tiny_skia::Paint::default();
        paint.set_color_rgba8(rgb.0, rgb.1, rgb.2, 255);
        if let Some(rect) =
            tiny_skia::Rect::from_xywh((side * half) as f32, 0.0, half as f32, height as f32)
        {
            sheet.fill_rect(rect, &paint, Transform::identity(), None);
        }
    }
    for (row, (symbol, rgb, dark)) in tiles.iter().enumerate() {
        for (col, px) in SIZES.iter().enumerate() {
            let Some(icon) = tile(*symbol, *rgb, *dark, *px) else {
                continue;
            };
            for side in 0..2 {
                let x = side * half + col as u32 * CELL + (CELL - px) / 2;
                let y = row as u32 * CELL + (CELL - px) / 2;
                sheet.draw_pixmap(
                    x as i32,
                    y as i32,
                    icon.as_ref(),
                    &tiny_skia::PixmapPaint::default(),
                    Transform::identity(),
                    None,
                );
            }
        }
    }
    sheet.save_png(path)?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_tile_draws_at_every_size() {
        for symbol in AppSymbol::all() {
            for px in [16, 24, 32, 48, 64, 128, 256] {
                let Some(pixels) = tile_rgba(symbol, (0x0E, 0x8F, 0xB8), false, px) else {
                    panic!("{symbol:?} at {px}px did not draw");
                };
                // Centre region has symbol ink (white) somewhere.
                let white = pixels
                    .chunks(4)
                    .filter(|p| p[0] > 200 && p[3] > 200)
                    .count();
                assert!(white > 0, "{symbol:?} at {px}px has no symbol");
                // Corners are transparent (rounded).
                assert_eq!(pixels[3], 0, "{symbol:?} at {px}px corner not rounded");
            }
        }
    }

    #[test]
    fn dark_symbol_when_asked() {
        let ink = |dark| {
            let p = tile_rgba(AppSymbol::Prompt, (0xD9, 0xAE, 0x2C), dark, 48).unwrap_or_default();
            // The darkest opaque pixel.
            p.chunks(4)
                .filter(|p| p[3] == 255)
                .map(|p| p[0])
                .min()
                .unwrap_or(255)
        };
        assert!(ink(true) < 60);
        assert!(ink(false) > 150);
    }

    #[test]
    fn yellow_tiles_get_dark_symbols() {
        assert!(wants_dark_symbol((0xD9, 0xAE, 0x2C))); // Notes
        assert!(!wants_dark_symbol((0x0E, 0x8F, 0xB8))); // Mail
        assert!(!wants_dark_symbol((0x33, 0x41, 0x55))); // Terminal
        assert!(!wants_dark_symbol((0x2F, 0x6F, 0xDB))); // Waterfox
    }
}
