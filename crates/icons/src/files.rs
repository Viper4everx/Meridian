//! File icons (blueprint section 3, "Icons and folders"): a white page
//! (#F7F8FA) with a light grey folded corner (#D5D9E0), soft grey text lines,
//! and a coloured badge for the type: XLSX #1E8A5A, DOCX #2F6FD6, PPTX
//! #E0782B, PDF #D9443B, images #8E44AD; other types their own colours,
//! never a blank page. The badge's type label (text) comes with Nexus
//! (Milestone 11); until then the colour alone shows the type.

use tiny_skia::{
    Color, FillRule, GradientStop, LinearGradient, Paint, PathBuilder, Pixmap, Point, Shader,
    SpreadMode, Transform,
};

use crate::symbols::rounded;

/// What kind of file, by its name's ending.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum FileKind {
    Sheet,
    Document,
    Slides,
    Pdf,
    Image,
    Audio,
    Video,
    Archive,
    Text,
    Other,
}

impl FileKind {
    pub fn from_name(name: &str) -> Self {
        let ext = name
            .rsplit_once('.')
            .map(|(_, e)| e.to_ascii_lowercase())
            .unwrap_or_default();
        match ext.as_str() {
            "xlsx" | "xls" | "ods" | "csv" => FileKind::Sheet,
            "docx" | "doc" | "odt" | "rtf" => FileKind::Document,
            "pptx" | "ppt" | "odp" => FileKind::Slides,
            "pdf" => FileKind::Pdf,
            "png" | "jpg" | "jpeg" | "gif" | "webp" | "svg" | "bmp" | "tif" | "tiff" | "heic" => {
                FileKind::Image
            }
            "mp3" | "flac" | "ogg" | "opus" | "wav" | "m4a" => FileKind::Audio,
            "mp4" | "mkv" | "webm" | "mov" | "avi" => FileKind::Video,
            "zip" | "tar" | "gz" | "xz" | "zst" | "7z" | "bz2" => FileKind::Archive,
            "txt" | "md" | "log" | "toml" | "json" | "yaml" | "yml" => FileKind::Text,
            _ => FileKind::Other,
        }
    }

    /// The badge colour.
    pub fn color(self) -> (u8, u8, u8) {
        match self {
            FileKind::Sheet => (0x1E, 0x8A, 0x5A),
            FileKind::Document => (0x2F, 0x6F, 0xD6),
            FileKind::Slides => (0xE0, 0x78, 0x2B),
            FileKind::Pdf => (0xD9, 0x44, 0x3B),
            FileKind::Image => (0x8E, 0x44, 0xAD),
            FileKind::Audio => (0xC0, 0x26, 0x6D),
            FileKind::Video => (0x0F, 0x76, 0x6E),
            FileKind::Archive => (0x6B, 0x55, 0x3F),
            FileKind::Text => (0x47, 0x55, 0x69),
            FileKind::Other => (0x5B, 0x63, 0x70),
        }
    }

    pub fn all() -> [FileKind; 10] {
        [
            FileKind::Sheet,
            FileKind::Document,
            FileKind::Slides,
            FileKind::Pdf,
            FileKind::Image,
            FileKind::Audio,
            FileKind::Video,
            FileKind::Archive,
            FileKind::Text,
            FileKind::Other,
        ]
    }
}

fn fill(
    pixmap: &mut Pixmap,
    build: impl FnOnce(&mut PathBuilder),
    rgb: (u8, u8, u8),
    t: Transform,
) {
    let mut pb = PathBuilder::new();
    build(&mut pb);
    if let Some(path) = pb.finish() {
        let mut paint = Paint {
            anti_alias: true,
            ..Paint::default()
        };
        paint.set_color_rgba8(rgb.0, rgb.1, rgb.2, 255);
        pixmap.fill_path(&path, &paint, FillRule::Winding, t, None);
    }
}

/// A file icon `px` pixels square (drawn on a 24-unit grid).
pub fn file_icon(kind: FileKind, px: u32) -> Option<Pixmap> {
    let mut pixmap = Pixmap::new(px, px)?;
    let s = px as f32 / 24.0;
    let t = Transform::from_scale(s, s);
    // The page with its top-right corner cut for the fold.
    fill(
        &mut pixmap,
        |pb| {
            pb.move_to(5.5, 2.0);
            pb.line_to(14.5, 2.0);
            pb.line_to(19.5, 7.0);
            pb.line_to(19.5, 20.5);
            pb.quad_to(19.5, 22.0, 18.0, 22.0);
            pb.line_to(6.0, 22.0);
            pb.quad_to(4.5, 22.0, 4.5, 20.5);
            pb.line_to(4.5, 3.5);
            pb.quad_to(4.5, 2.0, 5.5, 2.0);
            pb.close();
        },
        (0xF7, 0xF8, 0xFA),
        t,
    );
    // A thin edge, so the page stays visible on light backgrounds.
    {
        let mut pb = PathBuilder::new();
        pb.move_to(5.5, 2.0);
        pb.line_to(14.5, 2.0);
        pb.line_to(19.5, 7.0);
        pb.line_to(19.5, 20.5);
        pb.quad_to(19.5, 22.0, 18.0, 22.0);
        pb.line_to(6.0, 22.0);
        pb.quad_to(4.5, 22.0, 4.5, 20.5);
        pb.line_to(4.5, 3.5);
        pb.quad_to(4.5, 2.0, 5.5, 2.0);
        pb.close();
        if let Some(path) = pb.finish() {
            let mut paint = Paint {
                anti_alias: true,
                ..Paint::default()
            };
            paint.set_color_rgba8(0xB8, 0xBE, 0xC8, 255);
            let stroke = tiny_skia::Stroke {
                width: 0.8,
                ..tiny_skia::Stroke::default()
            };
            pixmap.stroke_path(&path, &paint, &stroke, t, None);
        }
    }
    // The fold.
    fill(
        &mut pixmap,
        |pb| {
            pb.move_to(14.5, 2.0);
            pb.line_to(14.5, 6.0);
            pb.quad_to(14.5, 7.0, 15.5, 7.0);
            pb.line_to(19.5, 7.0);
            pb.close();
        },
        (0xD5, 0xD9, 0xE0),
        t,
    );
    // Soft text lines (left out at the smallest sizes, where they blur).
    if px >= 24 {
        for (y, w) in [(9.0, 8.0), (11.5, 11.0), (14.0, 9.0)] {
            fill(
                &mut pixmap,
                |pb| rounded(pb, 7.0, y, w, 1.2, 0.6),
                (0xC9, 0xCE, 0xD6),
                t,
            );
        }
    }
    // The type badge across the bottom left.
    fill(
        &mut pixmap,
        |pb| rounded(pb, BADGE.0, BADGE.1, BADGE.2, BADGE.3, 1.5),
        kind.color(),
        t,
    );
    Some(pixmap)
}

/// Where the badge is, on the file icon's 24-unit grid: (x, y, width,
/// height). Nexus writes the type there (Milestone 11).
pub const BADGE: (f32, f32, f32, f32) = (2.5, 15.5, 13.0, 5.5);

/// Folders, drawn from your reference picture (decision D37): a darker
/// back panel with a tab at the top left, and in front of it the folder's
/// face, a gradient from `top` to `bottom` with a light strip along its top
/// edge. No outline. The back and the strip are worked out from the two
/// colours, so a folder of any colour looks the same way.
/// A folder `px` pixels wide (and `px` high, the 40 × 32 shape centred),
/// as straight RGBA pixels.
pub fn folder_rgba(px: u32, top: (u8, u8, u8), bottom: (u8, u8, u8)) -> Vec<u8> {
    let Some(mut pm) = Pixmap::new(px, px) else {
        return vec![0; (px * px * 4) as usize];
    };
    // Drawn on an 80 × 64 grid (the reference's size), scaled to 40 × 32
    // units of the 48-unit square and centred in it.
    let s = px as f32 / 48.0 * 0.5;
    let t = Transform::from_scale(s, s).pre_translate(8.0, 16.0);
    let back = folder_back(bottom);
    let shine = mix(top, (255, 255, 255), 0.25);

    // The back panel and its tab.
    fill(
        &mut pm,
        |pb| {
            pb.move_to(0.0, 6.0);
            pb.quad_to(0.0, 1.0, 5.0, 1.0);
            pb.line_to(26.0, 1.0);
            pb.quad_to(29.0, 1.0, 31.0, 3.5);
            pb.line_to(34.5, 8.0);
            pb.line_to(75.0, 8.0);
            pb.quad_to(80.0, 8.0, 80.0, 13.0);
            pb.line_to(80.0, 58.0);
            pb.line_to(0.0, 58.0);
            pb.close();
        },
        back,
        t,
    );

    // The face.
    let mut pb = PathBuilder::new();
    pb.move_to(0.0, 15.0);
    pb.quad_to(0.0, 13.0, 2.0, 13.0);
    pb.line_to(78.0, 13.0);
    pb.quad_to(80.0, 13.0, 80.0, 15.0);
    pb.line_to(80.0, 58.0);
    pb.quad_to(80.0, 64.0, 74.0, 64.0);
    pb.line_to(6.0, 64.0);
    pb.quad_to(0.0, 64.0, 0.0, 58.0);
    pb.close();
    let Some(path) = pb.finish() else {
        return vec![0; (px * px * 4) as usize];
    };
    let rgba = |c: (u8, u8, u8)| Color::from_rgba8(c.0, c.1, c.2, 255);
    let shader = LinearGradient::new(
        Point::from_xy(0.0, 13.0),
        Point::from_xy(0.0, 64.0),
        vec![
            GradientStop::new(0.0, rgba(shine)),
            GradientStop::new(0.13, rgba(shine)),
            GradientStop::new(0.2, rgba(top)),
            GradientStop::new(1.0, rgba(bottom)),
        ],
        SpreadMode::Pad,
        Transform::identity(),
    )
    .unwrap_or(Shader::SolidColor(rgba(bottom)));
    let paint = Paint {
        shader,
        anti_alias: true,
        ..Paint::default()
    };
    pm.fill_path(&path, &paint, FillRule::Winding, t, None);
    pm.pixels()
        .iter()
        .flat_map(|p| {
            let c = p.demultiply();
            [c.red(), c.green(), c.blue(), c.alpha()]
        })
        .collect()
}

/// The folder shapes themes can choose (D88, from your theme file).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum FolderShape {
    /// The standard rounded folder ([`folder_rgba`]).
    Standard,
    /// A tech folder: an outline, a corner cut at 45 degrees and a small
    /// coloured bar (Mecha Cockpit, Industrial, Futuristic, Army Green,
    /// Cyberpunk).
    Tech,
    /// Square blocks with an outline (CRT Terminal).
    Block,
    /// Ink outlines with an offset black shadow and a red dot (Swiss Ink).
    Sketch,
}

impl FolderShape {
    pub fn parse(name: Option<&str>) -> Self {
        match name {
            Some("tech") => FolderShape::Tech,
            Some("block") => FolderShape::Block,
            Some("sketch") => FolderShape::Sketch,
            _ => FolderShape::Standard,
        }
    }
}

/// A folder in a theme's shape, `px` pixels square, straight RGBA. `top`
/// and `bottom` are the face's colours, `stroke` the outline and `mark`
/// the small bar or dot. Drawn on a 36-unit grid like your theme file.
pub fn folder_shaped_rgba(
    px: u32,
    shape: FolderShape,
    top: (u8, u8, u8),
    bottom: (u8, u8, u8),
    stroke: (u8, u8, u8),
    mark: (u8, u8, u8),
) -> Vec<u8> {
    if shape == FolderShape::Standard {
        return folder_rgba(px, top, bottom);
    }
    let Some(mut pm) = Pixmap::new(px, px) else {
        return vec![0; (px * px * 4) as usize];
    };
    let t = Transform::from_scale(px as f32 / 36.0, px as f32 / 36.0);
    let rgba = |c: (u8, u8, u8), a: u8| Color::from_rgba8(c.0, c.1, c.2, a);
    let paint_of = |c: Color| Paint {
        shader: Shader::SolidColor(c),
        anti_alias: true,
        ..Paint::default()
    };
    // Fills and outlines one shape.
    let mut draw = |build: &dyn Fn(&mut PathBuilder), face: Option<Shader<'static>>, line: Option<(Color, f32)>| {
        let mut pb = PathBuilder::new();
        build(&mut pb);
        let Some(path) = pb.finish() else {
            return;
        };
        if let Some(shader) = face {
            let paint = Paint {
                shader,
                anti_alias: true,
                ..Paint::default()
            };
            pm.fill_path(&path, &paint, FillRule::Winding, t, None);
        }
        if let Some((c, w)) = line {
            let stroke = tiny_skia::Stroke {
                width: w,
                line_join: tiny_skia::LineJoin::Round,
                ..tiny_skia::Stroke::default()
            };
            pm.stroke_path(&path, &paint_of(c), &stroke, t, None);
        }
    };
    let gradient = |from: (u8, u8, u8), to: (u8, u8, u8), y0: f32, y1: f32| {
        LinearGradient::new(
            Point::from_xy(0.0, y0),
            Point::from_xy(0.0, y1),
            vec![
                GradientStop::new(0.0, rgba(from, 255)),
                GradientStop::new(1.0, rgba(to, 255)),
            ],
            SpreadMode::Pad,
            Transform::identity(),
        )
        .unwrap_or(Shader::SolidColor(rgba(to, 255)))
    };
    let solid = |c: (u8, u8, u8)| Shader::SolidColor(rgba(c, 255));
    match shape {
        FolderShape::Tech => {
            let back = folder_back(bottom);
            draw(
                &|pb| {
                    pb.move_to(4.0, 9.5);
                    pb.quad_to(4.0, 7.5, 6.0, 7.5);
                    pb.line_to(13.5, 7.5);
                    pb.line_to(16.0, 10.5);
                    pb.line_to(30.0, 10.5);
                    pb.quad_to(32.0, 10.5, 32.0, 12.5);
                    pb.line_to(32.0, 25.5);
                    pb.line_to(28.5, 29.0);
                    pb.line_to(6.0, 29.0);
                    pb.quad_to(4.0, 29.0, 4.0, 27.0);
                    pb.close();
                },
                Some(solid(back)),
                Some((rgba(stroke, 255), 1.4)),
            );
            draw(
                &|pb| {
                    pb.move_to(4.0, 13.5);
                    pb.line_to(32.0, 13.5);
                    pb.line_to(32.0, 25.5);
                    pb.line_to(28.5, 29.0);
                    pb.line_to(6.0, 29.0);
                    pb.quad_to(4.0, 29.0, 4.0, 27.0);
                    pb.close();
                },
                Some(gradient(top, bottom, 13.5, 29.0)),
                Some((rgba(stroke, 255), 1.4)),
            );
            draw(
                &|pb| {
                    pb.move_to(5.0, 14.5);
                    pb.line_to(31.0, 14.5);
                },
                None,
                Some((rgba((255, 255, 255), 46), 1.0)),
            );
            draw(
                &|pb| {
                    if let Some(r) = tiny_skia::Rect::from_xywh(8.0, 23.5, 7.0, 2.0) {
                        pb.push_rect(r);
                    }
                },
                Some(solid(mark)),
                None,
            );
        }
        FolderShape::Block => {
            draw(
                &|pb| {
                    pb.move_to(4.0, 8.0);
                    pb.line_to(14.0, 8.0);
                    pb.line_to(17.0, 11.0);
                    pb.line_to(32.0, 11.0);
                    pb.line_to(32.0, 28.0);
                    pb.line_to(4.0, 28.0);
                    pb.close();
                },
                Some(solid(top)),
                Some((rgba(stroke, 255), 1.6)),
            );
            draw(
                &|pb| {
                    if let Some(r) = tiny_skia::Rect::from_xywh(4.0, 13.0, 28.0, 15.0) {
                        pb.push_rect(r);
                    }
                },
                Some(solid(bottom)),
                Some((rgba(stroke, 255), 1.6)),
            );
            draw(
                &|pb| {
                    if let Some(r) = tiny_skia::Rect::from_xywh(8.0, 23.0, 8.0, 2.0) {
                        pb.push_rect(r);
                    }
                },
                Some(solid(mark)),
                None,
            );
        }
        FolderShape::Sketch => {
            // The ink shadow, then the back and the face over it.
            draw(
                &|pb| {
                    pb.move_to(5.0, 10.0);
                    pb.line_to(14.0, 10.0);
                    pb.line_to(16.5, 13.0);
                    pb.line_to(31.0, 13.0);
                    pb.line_to(31.0, 29.0);
                    pb.line_to(5.0, 29.0);
                    pb.close();
                },
                Some(solid(stroke)),
                None,
            );
            draw(
                &|pb| {
                    pb.move_to(4.0, 9.0);
                    pb.line_to(13.5, 9.0);
                    pb.line_to(16.0, 12.0);
                    pb.line_to(30.0, 12.0);
                    pb.line_to(30.0, 28.0);
                    pb.line_to(4.0, 28.0);
                    pb.close();
                },
                Some(solid(top)),
                Some((rgba(stroke, 255), 1.8)),
            );
            draw(
                &|pb| {
                    if let Some(r) = tiny_skia::Rect::from_xywh(4.0, 13.5, 26.0, 14.5) {
                        pb.push_rect(r);
                    }
                },
                Some(solid(bottom)),
                Some((rgba(stroke, 255), 1.8)),
            );
            draw(
                &|pb| pb.push_circle(9.5, 20.5, 2.2),
                Some(solid(mark)),
                None,
            );
        }
        FolderShape::Standard => {}
    }
    pm.pixels()
        .iter()
        .flat_map(|p| {
            let c = p.demultiply();
            [c.red(), c.green(), c.blue(), c.alpha()]
        })
        .collect()
}

/// The face's top colour for a folder colour (its bottom): a quarter of the
/// way to white, as in the reference (#6C63FF at the bottom, #8F89FF above).
pub fn folder_top(bottom: (u8, u8, u8)) -> (u8, u8, u8) {
    mix(bottom, (255, 255, 255), 0.24)
}

/// The back panel: the folder's colour, darker and less vivid (the
/// reference's #4B44C8 behind #6C63FF): three quarters of the lightness,
/// half the saturation, the same hue.
fn folder_back(c: (u8, u8, u8)) -> (u8, u8, u8) {
    let (h, s, l) = to_hsl(c);
    from_hsl(h, s * 0.5, l * 0.757)
}

fn to_hsl(c: (u8, u8, u8)) -> (f32, f32, f32) {
    let (r, g, b) = (
        f32::from(c.0) / 255.0,
        f32::from(c.1) / 255.0,
        f32::from(c.2) / 255.0,
    );
    let max = r.max(g).max(b);
    let min = r.min(g).min(b);
    let l = (max + min) / 2.0;
    let d = max - min;
    if d == 0.0 {
        return (0.0, 0.0, l);
    }
    let s = d / (1.0 - (2.0 * l - 1.0).abs());
    let h = if max == r {
        ((g - b) / d).rem_euclid(6.0)
    } else if max == g {
        (b - r) / d + 2.0
    } else {
        (r - g) / d + 4.0
    };
    (h * 60.0, s, l)
}

fn from_hsl(h: f32, s: f32, l: f32) -> (u8, u8, u8) {
    let c = (1.0 - (2.0 * l - 1.0).abs()) * s;
    let x = c * (1.0 - ((h / 60.0).rem_euclid(2.0) - 1.0).abs());
    let m = l - c / 2.0;
    let (r, g, b) = match (h / 60.0) as u32 {
        0 => (c, x, 0.0),
        1 => (x, c, 0.0),
        2 => (0.0, c, x),
        3 => (0.0, x, c),
        4 => (x, 0.0, c),
        _ => (c, 0.0, x),
    };
    let v = |x: f32| ((x + m) * 255.0).round().clamp(0.0, 255.0) as u8;
    (v(r), v(g), v(b))
}

/// `a` moved the fraction `by` of the way to `b`.
fn mix(a: (u8, u8, u8), b: (u8, u8, u8), by: f32) -> (u8, u8, u8) {
    let m = |x: u8, y: u8| (f32::from(x) + (f32::from(y) - f32::from(x)) * by).round() as u8;
    (m(a.0, b.0), m(a.1, b.1), m(a.2, b.2))
}

/// Straight (not premultiplied) RGBA pixels, for iced.
pub fn file_icon_rgba(kind: FileKind, px: u32) -> Option<Vec<u8>> {
    let pixmap = file_icon(kind, px)?;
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

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_folder_matches_the_reference() {
        let px = 96;
        let f = folder_rgba(px, (0x8F, 0x89, 0xFF), (0x6C, 0x63, 0xFF));
        assert_eq!(f.len(), (px * px * 4) as usize);
        // From the 80 × 64 drawing grid to pixels.
        let at = |x: f32, y: f32| {
            let s = px as f32 / 96.0;
            let (x, y) = (((x + 8.0) * s) as u32, ((y + 16.0) * s) as u32);
            let i = ((y * px + x) * 4) as usize;
            [f[i], f[i + 1], f[i + 2], f[i + 3]]
        };
        // Transparent around it and beside the tab.
        assert_eq!(at(-6.0, 30.0)[3], 0);
        assert_eq!(at(60.0, 3.0)[3], 0);
        // The tab is the dark back colour.
        let tab = at(12.0, 4.0);
        assert_eq!(tab[3], 255);
        let near = |c: [u8; 4], want: (u8, u8, u8)| {
            (i32::from(c[0]) - i32::from(want.0)).abs() < 10
                && (i32::from(c[1]) - i32::from(want.1)).abs() < 10
                && (i32::from(c[2]) - i32::from(want.2)).abs() < 14
        };
        assert!(near(tab, (0x4B, 0x44, 0xC8)), "{tab:?}");
        // The light strip along the face's top, then lighter to darker.
        let strip = at(40.0, 17.0);
        assert!(near(strip, (0xAA, 0xA5, 0xFF)), "{strip:?}");
        let high = at(40.0, 25.0);
        let low = at(40.0, 61.0);
        assert!(strip[0] > high[0] && high[0] > low[0]);
        // No outline: the edge is the same colour as just inside it.
        let edge = at(0.5, 40.0);
        let inside = at(10.0, 40.0);
        assert!((i32::from(edge[0]) - i32::from(inside[0])).abs() < 6);
    }

    #[test]
    fn folder_colours_follow_the_reference() {
        assert_eq!(folder_top((0x6C, 0x63, 0xFF)), (0x8F, 0x88, 0xFF));
        // Every theme shape draws something, and Standard is the usual folder.
        let (a, b, s, m) = ((0x40, 0x40, 0x40), (0x20, 0x20, 0x20), (255, 0, 0), (0, 255, 0));
        for shape in [FolderShape::Tech, FolderShape::Block, FolderShape::Sketch] {
            let px = folder_shaped_rgba(36, shape, a, b, s, m);
            assert_eq!(px.len(), 36 * 36 * 4);
            assert!(px.chunks(4).filter(|p| p[3] > 0).count() > 200, "{shape:?}");
        }
        assert_eq!(
            folder_shaped_rgba(36, FolderShape::Standard, a, b, s, m),
            folder_rgba(36, a, b)
        );
        assert_eq!(FolderShape::parse(Some("tech")), FolderShape::Tech);
        assert_eq!(FolderShape::parse(None), FolderShape::Standard);
        // Any colour gets its own darker back.
        let orange = folder_rgba(96, folder_top((0xF9, 0x73, 0x16)), (0xF9, 0x73, 0x16));
        let i = ((20 * 96 + 30) * 4) as usize; // on the tab
        assert!(orange[i] > orange[i + 2], "the back stays orange");
        assert!(orange[i] < 0xF9);
    }

    #[test]
    fn kinds_from_names() {
        assert_eq!(FileKind::from_name("Budget 2027.XLSX"), FileKind::Sheet);
        assert_eq!(FileKind::from_name("report.pdf"), FileKind::Pdf);
        assert_eq!(FileKind::from_name("photo.jpeg"), FileKind::Image);
        assert_eq!(FileKind::from_name("notes"), FileKind::Other);
        assert_eq!(FileKind::from_name("archive.tar.gz"), FileKind::Archive);
    }

    #[test]
    fn every_kind_has_its_own_colour_and_draws() {
        let colours: std::collections::HashSet<_> =
            FileKind::all().iter().map(|k| k.color()).collect();
        assert_eq!(colours.len(), FileKind::all().len());
        for k in FileKind::all() {
            for px in [16, 24, 32, 48] {
                assert!(file_icon(k, px).is_some());
            }
        }
    }
}
