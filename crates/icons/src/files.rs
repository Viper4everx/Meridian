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

/// Folders (blueprint section 3): a flat, filled folder with a soft purple
/// gradient from the tokens' `[folder] top` (`#9A94FF`) to `bottom`
/// (`#6C63FF`), on a 48 × 40 grid; no outline, no 3D, no paper sticking
/// out. The prototype's exact shape will replace this (known gaps).
/// A folder `px` pixels wide (and `px` high, the 48 × 40 shape centred),
/// as straight RGBA pixels.
pub fn folder_rgba(px: u32, top: (u8, u8, u8), bottom: (u8, u8, u8)) -> Vec<u8> {
    let Some(mut pm) = Pixmap::new(px, px) else {
        return vec![0; (px * px * 4) as usize];
    };
    let s = px as f32 / 48.0;
    // The 40-unit-high shape sits in the middle of the square.
    let t = Transform::from_scale(s, s).pre_translate(0.0, 4.0);
    let mut pb = PathBuilder::new();
    // One flat shape: a tab at the top left, then the body.
    pb.move_to(4.0, 6.0);
    pb.quad_to(4.0, 2.0, 8.0, 2.0);
    pb.line_to(17.5, 2.0);
    pb.quad_to(19.5, 2.0, 20.8, 3.5);
    pb.line_to(23.5, 6.5);
    pb.line_to(40.0, 6.5);
    pb.quad_to(44.0, 6.5, 44.0, 10.5);
    pb.line_to(44.0, 34.0);
    pb.quad_to(44.0, 38.0, 40.0, 38.0);
    pb.line_to(8.0, 38.0);
    pb.quad_to(4.0, 38.0, 4.0, 34.0);
    pb.close();
    let Some(path) = pb.finish() else {
        return vec![0; (px * px * 4) as usize];
    };
    let shader = LinearGradient::new(
        Point::from_xy(0.0, 2.0),
        Point::from_xy(0.0, 38.0),
        vec![
            GradientStop::new(0.0, Color::from_rgba8(top.0, top.1, top.2, 255)),
            GradientStop::new(1.0, Color::from_rgba8(bottom.0, bottom.1, bottom.2, 255)),
        ],
        SpreadMode::Pad,
        Transform::identity(),
    )
    .unwrap_or(Shader::SolidColor(Color::from_rgba8(
        bottom.0, bottom.1, bottom.2, 255,
    )));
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
    fn the_folder_is_a_purple_gradient_without_outline() {
        let px = 48;
        let f = folder_rgba(px, (0x9A, 0x94, 0xFF), (0x6C, 0x63, 0xFF));
        assert_eq!(f.len(), (px * px * 4) as usize);
        let at = |x: u32, y: u32| {
            let i = ((y * px + x) * 4) as usize;
            [f[i], f[i + 1], f[i + 2], f[i + 3]]
        };
        // Transparent outside, solid inside.
        assert_eq!(at(0, 0)[3], 0);
        let high = at(24, 13);
        let low = at(24, 40);
        assert_eq!((high[3], low[3]), (255, 255));
        // Lighter at the top, darker at the bottom; no darker rim at the
        // edge (no outline).
        assert!(high[0] > low[0]);
        let edge = at(5, 30);
        let inside = at(12, 30);
        assert!((i32::from(edge[0]) - i32::from(inside[0])).abs() < 6);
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
