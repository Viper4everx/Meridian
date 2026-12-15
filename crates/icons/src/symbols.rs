//! Meridian's interface symbols for the top bar.
//!
//! Drawn by hand to the blueprint's rules: outline style on a 24 × 24 grid,
//! 1.7 px stroke, rounded ends and corners, one color that follows the text.
//! The prototype's symbols will replace these when it arrives (see
//! docs/known-gaps.md). No stock icon set is used.
//!
//! Each symbol is described in grid units (0 to 24) and drawn with
//! tiny-skia at the exact pixel size needed, so it is sharp at every size.

use tiny_skia::{
    BlendMode, Color, FillRule, LineCap, LineJoin, Paint, PathBuilder, Pixmap, Rect, Stroke,
    Transform,
};

/// Stroke width on the 24-unit grid.
pub const STROKE: f32 = 1.7;

/// Strength of the parts of a signal symbol that are "off".
const DIM: f32 = 0.35;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Symbol {
    Messages,
    Search,
    Camera,
    /// Connected by Wi-Fi; 0 to 3 arcs lit.
    Wifi(u8),
    /// Not connected.
    WifiOff,
    /// Connected by cable.
    Wired,
    /// Volume, 0 to 3 waves.
    Speaker(u8),
    SpeakerMuted,
    /// The microphone (Sound panel), and muted with a slash.
    Mic,
    MicMuted,
    /// Wi-Fi panel tiles and secured networks.
    Bluetooth,
    Airplane,
    Padlock,
    Battery {
        percent: u8,
        charging: bool,
    },
    /// Mains power, on computers without a battery.
    Plug,
    /// Desktop menu: Cut, Copy, Paste.
    Cut,
    Copy,
    Paste,
    /// Desktop menu items: Applications (a grid of four squares), Nexus (a
    /// folder), Show desktop (a screen), Arrange windows (a screen split
    /// into tiles) and Clipboard history (a clock with a turning arrow).
    Apps,
    Folder,
    /// The window switcher's button: three stacked sheets.
    Layers,
    Screen,
    Arrange,
    History,
    /// A submenu opens here: points right, toward the end of the line.
    Chevron,
    /// The same for right-to-left languages: points left.
    ChevronLeft,
    Close,
    /// Nexus (Milestone 11): a waste bin (Trash, Delete), a pencil (Rename),
    /// share (an arrow leaving a box), information (Properties), the two
    /// view buttons, the Home folders (a page, a picture, a note, a down
    /// arrow), Shared Drives (a cloud, a network drive), Storage Devices
    /// (a USB plug), Eject, Back, Up and Add.
    Trash,
    /// Nexus's Trash (D99): Restore (an arrow turning back) and Delete
    /// Forever (a bin with an ✕).
    Restore,
    TrashForever,
    Pencil,
    Share,
    Info,
    Grid,
    List,
    Document,
    Picture,
    Music,
    Download,
    Cloud,
    Server,
    Usb,
    Eject,
    Back,
    Up,
    Plus,
    /// Nexus's toolbar (decision D36): a folder with a plus (New folder).
    FolderPlus,
    /// Starred in Nexus (decision D38): a five-pointed star.
    Star,
    /// Battery panel actions (D66): sign out (a door with an arrow going
    /// out), restart (a circling arrow) and shut down (the power sign).
    SignOut,
    Restart,
    Power,
    /// The status panel (D102): screen brightness (a sun) and Do not
    /// disturb (a crescent moon).
    Sun,
    Moon,
    /// Settings in the status panel (D85): three sliders, like the
    /// Settings app's tile.
    Sliders,
    /// Power Mode in the status panel (D86): a gauge with its needle.
    Gauge,
    /// The chosen choice in a list (D86): a check mark.
    Check,
    /// The media pill and shelf (D104): play (a solid triangle), pause
    /// (two solid bars), previous and next (a triangle against a bar), and
    /// small arrows pointing down and up (the shelf is shut, or open).
    Play,
    Pause,
    Previous,
    Next,
    ChevronDown,
    ChevronUp,
    /// The media player (D105): open the big panel (four outward
    /// corners) or go back to the small shelf (four inward corners),
    /// shuffle (two crossing arrows), repeat all (a loop) and repeat one
    /// (a loop with a small 1).
    Expand,
    Collapse,
    Shuffle,
    Repeat,
    RepeatOne,
    /// Saved albums (D105): a heart, outlined (not saved) or filled.
    Heart,
    HeartFilled,
    /// Where the sound comes out (the media player, D105): headphones.
    Headphones,
}

impl Symbol {
    /// Every symbol, for the icon test sheet and tests.
    pub fn all() -> Vec<Symbol> {
        let mut all = vec![Symbol::Messages, Symbol::Search, Symbol::Camera];
        all.extend((0..=3).map(Symbol::Wifi));
        all.extend([Symbol::WifiOff, Symbol::Wired]);
        all.extend((0..=3).map(Symbol::Speaker));
        all.push(Symbol::SpeakerMuted);
        all.extend([
            Symbol::Mic,
            Symbol::MicMuted,
            Symbol::Bluetooth,
            Symbol::Airplane,
            Symbol::Padlock,
        ]);
        all.extend([
            Symbol::Battery {
                percent: 15,
                charging: false,
            },
            Symbol::Battery {
                percent: 80,
                charging: true,
            },
            Symbol::Plug,
            Symbol::Cut,
            Symbol::Copy,
            Symbol::Paste,
            Symbol::Apps,
            Symbol::Folder,
            Symbol::Layers,
            Symbol::Screen,
            Symbol::Arrange,
            Symbol::History,
            Symbol::Chevron,
            Symbol::ChevronLeft,
            Symbol::Close,
            Symbol::Trash,
            Symbol::Restore,
            Symbol::TrashForever,
            Symbol::Pencil,
            Symbol::Share,
            Symbol::Info,
            Symbol::Grid,
            Symbol::List,
            Symbol::Document,
            Symbol::Picture,
            Symbol::Music,
            Symbol::Download,
            Symbol::Cloud,
            Symbol::Server,
            Symbol::Usb,
            Symbol::Eject,
            Symbol::Back,
            Symbol::Up,
            Symbol::Plus,
            Symbol::FolderPlus,
            Symbol::Star,
            Symbol::SignOut,
            Symbol::Restart,
            Symbol::Power,
            Symbol::Sun,
            Symbol::Moon,
            Symbol::Sliders,
            Symbol::Gauge,
            Symbol::Check,
            Symbol::Play,
            Symbol::Pause,
            Symbol::Previous,
            Symbol::Next,
            Symbol::ChevronDown,
            Symbol::ChevronUp,
            Symbol::Expand,
            Symbol::Collapse,
            Symbol::Shuffle,
            Symbol::Repeat,
            Symbol::RepeatOne,
            Symbol::Heart,
            Symbol::HeartFilled,
            Symbol::Headphones,
        ]);
        all
    }
}

/// A drawing in progress: grid units in, pixels out.
pub(crate) struct Canvas {
    pub(crate) pixmap: Pixmap,
    pub(crate) transform: Transform,
    pub(crate) color: Color,
    /// Line width in grid units (normally [`STROKE`]; thicker on very small
    /// tiles so lines stay visible).
    pub(crate) stroke: f32,
}

impl Canvas {
    fn paint(&self, alpha: f32) -> Paint<'static> {
        let mut paint = Paint::default();
        let mut color = self.color;
        color.set_alpha(color.alpha() * alpha);
        paint.set_color(color);
        paint.anti_alias = true;
        paint
    }

    pub(crate) fn stroke_path(&mut self, build: impl FnOnce(&mut PathBuilder), alpha: f32) {
        let mut pb = PathBuilder::new();
        build(&mut pb);
        let Some(path) = pb.finish() else { return };
        let stroke = Stroke {
            width: self.stroke,
            line_cap: LineCap::Round,
            line_join: LineJoin::Round,
            ..Stroke::default()
        };
        let paint = self.paint(alpha);
        self.pixmap
            .stroke_path(&path, &paint, &stroke, self.transform, None);
    }

    pub(crate) fn fill_path(
        &mut self,
        build: impl FnOnce(&mut PathBuilder),
        alpha: f32,
        mode: BlendMode,
    ) {
        let mut pb = PathBuilder::new();
        build(&mut pb);
        let Some(path) = pb.finish() else { return };
        let mut paint = self.paint(alpha);
        paint.blend_mode = mode;
        self.pixmap
            .fill_path(&path, &paint, FillRule::Winding, self.transform, None);
    }
}

/// Adds a rectangle with rounded corners.
pub(crate) fn rounded(pb: &mut PathBuilder, x: f32, y: f32, w: f32, h: f32, r: f32) {
    // A circle's quarter as a cubic curve: control points at 0.5523 r.
    let k = 0.5523 * r;
    pb.move_to(x + r, y);
    pb.line_to(x + w - r, y);
    pb.cubic_to(x + w - r + k, y, x + w, y + r - k, x + w, y + r);
    pb.line_to(x + w, y + h - r);
    pb.cubic_to(x + w, y + h - r + k, x + w - r + k, y + h, x + w - r, y + h);
    pb.line_to(x + r, y + h);
    pb.cubic_to(x + r - k, y + h, x, y + h - r + k, x, y + h - r);
    pb.line_to(x, y + r);
    pb.cubic_to(x, y + r - k, x + r - k, y, x + r, y);
    pb.close();
}

/// Adds an arc of a circle around (cx, cy), angles in degrees, 0 = right,
/// counting clockwise (screen coordinates), drawn as short cubic pieces.
pub(crate) fn arc(pb: &mut PathBuilder, cx: f32, cy: f32, r: f32, from: f32, to: f32) {
    let steps = (((to - from).abs() / 45.0).ceil() as usize).max(1);
    let step = (to - from) / steps as f32;
    let point = |a: f32| {
        let a = a.to_radians();
        (cx + r * a.cos(), cy + r * a.sin())
    };
    let (sx, sy) = point(from);
    pb.move_to(sx, sy);
    for i in 0..steps {
        let a0 = (from + step * i as f32).to_radians();
        let a1 = (from + step * (i + 1) as f32).to_radians();
        let k = 4.0 / 3.0 * ((a1 - a0) / 4.0).tan() * r;
        let (x0, y0) = (cx + r * a0.cos(), cy + r * a0.sin());
        let (x1, y1) = (cx + r * a1.cos(), cy + r * a1.sin());
        pb.cubic_to(
            x0 - k * a0.sin(),
            y0 + k * a0.cos(),
            x1 + k * a1.sin(),
            y1 - k * a1.cos(),
            x1,
            y1,
        );
    }
}

pub(crate) fn circle(pb: &mut PathBuilder, cx: f32, cy: f32, r: f32) {
    if let Some(rect) = Rect::from_xywh(cx - r, cy - r, 2.0 * r, 2.0 * r) {
        pb.push_oval(rect);
    }
}

fn draw(c: &mut Canvas, symbol: Symbol) {
    match symbol {
        Symbol::Messages => c.stroke_path(
            |pb| {
                // A speech bubble with a small tail at the bottom left.
                let (x, y, w, h, r) = (3.0, 4.0, 18.0, 13.0, 3.5);
                let k = 0.5523 * r;
                pb.move_to(x + r, y);
                pb.line_to(x + w - r, y);
                pb.cubic_to(x + w - r + k, y, x + w, y + r - k, x + w, y + r);
                pb.line_to(x + w, y + h - r);
                pb.cubic_to(x + w, y + h - r + k, x + w - r + k, y + h, x + w - r, y + h);
                pb.line_to(12.0, y + h);
                pb.line_to(7.5, 21.0);
                pb.line_to(8.0, y + h);
                pb.line_to(x + r, y + h);
                pb.cubic_to(x + r - k, y + h, x, y + h - r + k, x, y + h - r);
                pb.line_to(x, y + r);
                pb.cubic_to(x, y + r - k, x + r - k, y, x + r, y);
                pb.close();
            },
            1.0,
        ),
        Symbol::Search => c.stroke_path(
            |pb| {
                circle(pb, 10.5, 10.5, 6.5);
                pb.move_to(15.5, 15.5);
                pb.line_to(20.5, 20.5);
            },
            1.0,
        ),
        Symbol::Camera => c.stroke_path(
            |pb| {
                rounded(pb, 3.0, 7.0, 18.0, 13.0, 3.0);
                pb.move_to(8.5, 7.0);
                pb.line_to(10.0, 4.5);
                pb.line_to(14.0, 4.5);
                pb.line_to(15.5, 7.0);
                circle(pb, 12.0, 13.5, 3.5);
            },
            1.0,
        ),
        Symbol::Wifi(_) | Symbol::WifiOff => {
            let lit = if let Symbol::Wifi(l) = symbol {
                l.min(3)
            } else {
                0
            };
            let off = matches!(symbol, Symbol::WifiOff);
            // Three arcs around the dot at the bottom.
            for (i, r) in [5.5_f32, 10.0, 14.5].into_iter().enumerate() {
                let alpha = if !off && (i as u8) < lit { 1.0 } else { DIM };
                c.stroke_path(|pb| arc(pb, 12.0, 19.5, r, 225.0, 315.0), alpha);
            }
            c.fill_path(|pb| circle(pb, 12.0, 19.5, 1.6), 1.0, BlendMode::SourceOver);
            if off {
                c.stroke_path(
                    |pb| {
                        pb.move_to(4.0, 4.0);
                        pb.line_to(20.0, 20.0);
                    },
                    1.0,
                );
            }
        }
        Symbol::Wired => c.stroke_path(
            |pb| {
                // Three connected points: one above, two below.
                rounded(pb, 9.0, 3.0, 6.0, 5.0, 1.2);
                pb.move_to(12.0, 8.0);
                pb.line_to(12.0, 12.0);
                pb.move_to(6.0, 16.0);
                pb.line_to(6.0, 12.0);
                pb.line_to(18.0, 12.0);
                pb.line_to(18.0, 16.0);
                rounded(pb, 3.0, 16.0, 6.0, 5.0, 1.2);
                rounded(pb, 15.0, 16.0, 6.0, 5.0, 1.2);
            },
            1.0,
        ),
        Symbol::Bluetooth => c.stroke_path(
            |pb| {
                // The rune: a bar with two arrows crossing it.
                pb.move_to(7.0, 7.5);
                pb.line_to(16.5, 16.0);
                pb.line_to(12.0, 20.0);
                pb.line_to(12.0, 4.0);
                pb.line_to(16.5, 8.0);
                pb.line_to(7.0, 16.5);
            },
            1.0,
        ),
        Symbol::Airplane => c.stroke_path(
            |pb| {
                // Seen from above, nose up.
                pb.move_to(12.0, 3.0);
                pb.cubic_to(13.1, 3.0, 13.5, 4.2, 13.5, 5.5);
                pb.line_to(13.5, 10.0);
                pb.line_to(20.5, 14.0);
                pb.line_to(20.5, 15.8);
                pb.line_to(13.5, 13.8);
                pb.line_to(13.5, 18.0);
                pb.line_to(16.0, 20.0);
                pb.line_to(16.0, 21.2);
                pb.line_to(12.0, 20.2);
                pb.line_to(8.0, 21.2);
                pb.line_to(8.0, 20.0);
                pb.line_to(10.5, 18.0);
                pb.line_to(10.5, 13.8);
                pb.line_to(3.5, 15.8);
                pb.line_to(3.5, 14.0);
                pb.line_to(10.5, 10.0);
                pb.line_to(10.5, 5.5);
                pb.cubic_to(10.5, 4.2, 10.9, 3.0, 12.0, 3.0);
                pb.close();
            },
            1.0,
        ),
        Symbol::Padlock => c.stroke_path(
            |pb| {
                rounded(pb, 5.5, 10.5, 13.0, 10.0, 2.0);
                pb.move_to(8.5, 10.5);
                pb.line_to(8.5, 7.5);
                pb.cubic_to(8.5, 5.3, 10.0, 3.5, 12.0, 3.5);
                pb.cubic_to(14.0, 3.5, 15.5, 5.3, 15.5, 7.5);
                pb.line_to(15.5, 10.5);
            },
            1.0,
        ),
        Symbol::Mic | Symbol::MicMuted => {
            c.stroke_path(
                |pb| {
                    // The capsule, its stand and base.
                    rounded(pb, 9.0, 3.5, 6.0, 10.5, 3.0);
                    pb.move_to(5.5, 11.0);
                    pb.cubic_to(5.5, 14.8, 8.4, 17.5, 12.0, 17.5);
                    pb.cubic_to(15.6, 17.5, 18.5, 14.8, 18.5, 11.0);
                    pb.move_to(12.0, 17.5);
                    pb.line_to(12.0, 20.5);
                    pb.move_to(9.0, 20.5);
                    pb.line_to(15.0, 20.5);
                },
                1.0,
            );
            if symbol == Symbol::MicMuted {
                c.stroke_path(
                    |pb| {
                        pb.move_to(4.0, 4.0);
                        pb.line_to(20.0, 20.0);
                    },
                    1.0,
                );
            }
        }
        Symbol::Speaker(_) | Symbol::SpeakerMuted => {
            c.stroke_path(
                |pb| {
                    pb.move_to(3.5, 9.5);
                    pb.line_to(7.0, 9.5);
                    pb.line_to(11.5, 5.5);
                    pb.line_to(11.5, 18.5);
                    pb.line_to(7.0, 14.5);
                    pb.line_to(3.5, 14.5);
                    pb.close();
                },
                1.0,
            );
            match symbol {
                Symbol::Speaker(level) => {
                    for (i, r) in [3.5_f32, 6.5, 9.5].into_iter().enumerate() {
                        if (i as u8) < level.min(3) {
                            c.stroke_path(|pb| arc(pb, 11.5, 12.0, r, -45.0, 45.0), 1.0);
                        }
                    }
                }
                _ => c.stroke_path(
                    |pb| {
                        pb.move_to(15.5, 9.5);
                        pb.line_to(20.5, 14.5);
                        pb.move_to(20.5, 9.5);
                        pb.line_to(15.5, 14.5);
                    },
                    1.0,
                ),
            }
        }
        Symbol::Battery { percent, charging } => {
            c.stroke_path(
                |pb| {
                    rounded(pb, 2.0, 7.0, 18.0, 10.0, 2.5);
                    pb.move_to(22.0, 10.5);
                    pb.line_to(22.0, 13.5);
                },
                1.0,
            );
            let fill = 13.0 * f32::from(percent.min(100)) / 100.0;
            if fill > 0.3 {
                c.fill_path(
                    |pb| rounded(pb, 4.5, 9.5, fill, 5.0, 1.0),
                    1.0,
                    BlendMode::SourceOver,
                );
            }
            if charging {
                // A lightning bolt inside the battery, with a clear gap
                // around it so it reads over the filled part.
                let bolt = |pb: &mut PathBuilder| {
                    pb.move_to(12.8, 7.6);
                    pb.line_to(8.9, 12.6);
                    pb.line_to(11.6, 12.6);
                    pb.line_to(10.6, 16.4);
                    pb.line_to(14.5, 11.4);
                    pb.line_to(11.8, 11.4);
                    pb.close();
                };
                let gap = Stroke {
                    width: 2.6,
                    line_cap: LineCap::Round,
                    line_join: LineJoin::Round,
                    ..Stroke::default()
                };
                let mut pb = PathBuilder::new();
                bolt(&mut pb);
                if let Some(path) = pb.finish() {
                    let mut clear = c.paint(1.0);
                    clear.blend_mode = BlendMode::Clear;
                    c.pixmap.stroke_path(&path, &clear, &gap, c.transform, None);
                }
                c.fill_path(bolt, 1.0, BlendMode::SourceOver);
            }
        }
        Symbol::Plug => c.stroke_path(
            |pb| {
                // A plug seen from the side: two prongs, body, cable.
                pb.move_to(9.0, 3.5);
                pb.line_to(9.0, 7.5);
                pb.move_to(15.0, 3.5);
                pb.line_to(15.0, 7.5);
                pb.move_to(6.0, 7.5);
                pb.line_to(18.0, 7.5);
                pb.line_to(18.0, 11.5);
                pb.cubic_to(18.0, 14.8, 15.3, 17.5, 12.0, 17.5);
                pb.cubic_to(8.7, 17.5, 6.0, 14.8, 6.0, 11.5);
                pb.close();
                pb.move_to(12.0, 17.5);
                pb.line_to(12.0, 21.0);
            },
            1.0,
        ),
        Symbol::Cut => c.stroke_path(
            |pb| {
                // Scissors: two rings and crossed blades.
                circle(pb, 6.5, 17.5, 3.0);
                circle(pb, 17.5, 17.5, 3.0);
                pb.move_to(8.7, 15.4);
                pb.line_to(17.0, 3.5);
                pb.move_to(15.3, 15.4);
                pb.line_to(7.0, 3.5);
            },
            1.0,
        ),
        Symbol::Copy => c.stroke_path(
            |pb| {
                // Two overlapping pages.
                rounded(pb, 8.5, 8.5, 12.0, 12.0, 2.0);
                pb.move_to(15.5, 5.0);
                pb.line_to(15.5, 4.5);
                pb.cubic_to(15.5, 3.7, 14.8, 3.5, 14.0, 3.5);
                pb.line_to(5.0, 3.5);
                pb.cubic_to(4.2, 3.5, 3.5, 4.2, 3.5, 5.0);
                pb.line_to(3.5, 14.0);
                pb.cubic_to(3.5, 14.8, 4.2, 15.5, 5.0, 15.5);
                pb.line_to(5.5, 15.5);
            },
            1.0,
        ),
        Symbol::Paste => c.stroke_path(
            |pb| {
                // A clipboard: board with a clip at the top.
                rounded(pb, 4.5, 5.0, 15.0, 16.5, 2.0);
                rounded(pb, 8.5, 3.0, 7.0, 4.0, 1.2);
                pb.move_to(8.5, 12.0);
                pb.line_to(15.5, 12.0);
                pb.move_to(8.5, 16.0);
                pb.line_to(13.0, 16.0);
            },
            1.0,
        ),
        Symbol::Apps => c.stroke_path(
            |pb| {
                rounded(pb, 4.0, 4.0, 6.5, 6.5, 1.8);
                rounded(pb, 13.5, 4.0, 6.5, 6.5, 1.8);
                rounded(pb, 4.0, 13.5, 6.5, 6.5, 1.8);
                rounded(pb, 13.5, 13.5, 6.5, 6.5, 1.8);
            },
            1.0,
        ),
        Symbol::Layers => c.stroke_path(
            |pb| {
                // The top sheet, seen at an angle, and the edges of two more
                // sheets below it.
                pb.move_to(12.0, 3.5);
                pb.line_to(21.0, 8.0);
                pb.line_to(12.0, 12.5);
                pb.line_to(3.0, 8.0);
                pb.close();
                pb.move_to(3.0, 12.0);
                pb.line_to(12.0, 16.5);
                pb.line_to(21.0, 12.0);
                pb.move_to(3.0, 16.0);
                pb.line_to(12.0, 20.5);
                pb.line_to(21.0, 16.0);
            },
            1.0,
        ),
        Symbol::Folder => c.stroke_path(
            |pb| {
                // A folder with a tab at the top left.
                pb.move_to(3.5, 7.0);
                pb.cubic_to(3.5, 5.9, 4.4, 5.0, 5.5, 5.0);
                pb.line_to(9.2, 5.0);
                pb.line_to(11.2, 7.5);
                pb.line_to(18.5, 7.5);
                pb.cubic_to(19.6, 7.5, 20.5, 8.4, 20.5, 9.5);
                pb.line_to(20.5, 17.5);
                pb.cubic_to(20.5, 18.6, 19.6, 19.5, 18.5, 19.5);
                pb.line_to(5.5, 19.5);
                pb.cubic_to(4.4, 19.5, 3.5, 18.6, 3.5, 17.5);
                pb.close();
            },
            1.0,
        ),
        Symbol::Screen => c.stroke_path(
            |pb| {
                // A screen on a small stand.
                rounded(pb, 3.0, 4.0, 18.0, 12.5, 2.0);
                pb.move_to(12.0, 16.5);
                pb.line_to(12.0, 20.0);
                pb.move_to(8.5, 20.0);
                pb.line_to(15.5, 20.0);
            },
            1.0,
        ),
        Symbol::Arrange => c.stroke_path(
            |pb| {
                // A screen split into one tall tile and two stacked ones.
                rounded(pb, 3.0, 4.0, 18.0, 16.0, 2.0);
                pb.move_to(11.0, 4.0);
                pb.line_to(11.0, 20.0);
                pb.move_to(11.0, 12.0);
                pb.line_to(21.0, 12.0);
            },
            1.0,
        ),
        Symbol::History => c.stroke_path(
            |pb| {
                // A clock face, open at the top left, with an arrowhead:
                // "going back in time".
                arc(pb, 12.0, 12.0, 8.0, 210.0, 510.0);
                pb.move_to(5.1, 8.0);
                pb.line_to(4.6, 4.6);
                pb.move_to(5.1, 8.0);
                pb.line_to(8.5, 7.6);
                pb.move_to(12.0, 8.0);
                pb.line_to(12.0, 12.0);
                pb.line_to(15.0, 14.0);
            },
            1.0,
        ),
        Symbol::Chevron => c.stroke_path(
            |pb| {
                pb.move_to(9.5, 6.0);
                pb.line_to(15.5, 12.0);
                pb.line_to(9.5, 18.0);
            },
            1.0,
        ),
        Symbol::ChevronLeft => c.stroke_path(
            |pb| {
                pb.move_to(14.5, 6.0);
                pb.line_to(8.5, 12.0);
                pb.line_to(14.5, 18.0);
            },
            1.0,
        ),
        Symbol::Close => c.stroke_path(
            |pb| {
                pb.move_to(6.0, 6.0);
                pb.line_to(18.0, 18.0);
                pb.move_to(18.0, 6.0);
                pb.line_to(6.0, 18.0);
            },
            1.0,
        ),
        Symbol::Trash => c.stroke_path(
            |pb| {
                // A bin with a lid and a handle.
                pb.move_to(4.0, 6.5);
                pb.line_to(20.0, 6.5);
                pb.move_to(9.5, 6.5);
                pb.line_to(9.5, 4.5);
                pb.line_to(14.5, 4.5);
                pb.line_to(14.5, 6.5);
                pb.move_to(6.0, 6.5);
                pb.line_to(7.0, 19.0);
                pb.cubic_to(7.1, 19.8, 7.7, 20.5, 8.5, 20.5);
                pb.line_to(15.5, 20.5);
                pb.cubic_to(16.3, 20.5, 16.9, 19.8, 17.0, 19.0);
                pb.line_to(18.0, 6.5);
                pb.move_to(10.2, 10.0);
                pb.line_to(10.5, 17.0);
                pb.move_to(13.8, 10.0);
                pb.line_to(13.5, 17.0);
            },
            1.0,
        ),
        Symbol::Restore => c.stroke_path(
            |pb| {
                // Most of a circle, turning back to the left, with its
                // arrowhead at the top left: "put it back".
                arc(pb, 12.5, 13.0, 7.0, 200.0, 495.0);
                pb.move_to(5.9, 10.6);
                pb.line_to(5.2, 6.4);
                pb.move_to(5.9, 10.6);
                pb.line_to(10.0, 9.6);
            },
            1.0,
        ),
        Symbol::TrashForever => c.stroke_path(
            |pb| {
                // The bin, with an ✕ inside instead of its lines.
                pb.move_to(4.0, 6.5);
                pb.line_to(20.0, 6.5);
                pb.move_to(9.5, 6.5);
                pb.line_to(9.5, 4.5);
                pb.line_to(14.5, 4.5);
                pb.line_to(14.5, 6.5);
                pb.move_to(6.0, 6.5);
                pb.line_to(7.0, 19.0);
                pb.cubic_to(7.1, 19.8, 7.7, 20.5, 8.5, 20.5);
                pb.line_to(15.5, 20.5);
                pb.cubic_to(16.3, 20.5, 16.9, 19.8, 17.0, 19.0);
                pb.line_to(18.0, 6.5);
                pb.move_to(9.8, 10.5);
                pb.line_to(14.2, 16.0);
                pb.move_to(14.2, 10.5);
                pb.line_to(9.8, 16.0);
            },
            1.0,
        ),
        Symbol::Pencil => c.stroke_path(
            |pb| {
                pb.move_to(4.0, 20.0);
                pb.line_to(5.0, 15.5);
                pb.line_to(15.5, 5.0);
                pb.cubic_to(16.3, 4.2, 17.7, 4.2, 18.5, 5.0);
                pb.line_to(19.0, 5.5);
                pb.cubic_to(19.8, 6.3, 19.8, 7.7, 19.0, 8.5);
                pb.line_to(8.5, 19.0);
                pb.close();
                pb.move_to(13.5, 7.0);
                pb.line_to(17.0, 10.5);
            },
            1.0,
        ),
        Symbol::Share => c.stroke_path(
            |pb| {
                // An arrow leaving an open box.
                pb.move_to(12.0, 14.5);
                pb.line_to(12.0, 3.5);
                pb.move_to(8.0, 7.5);
                pb.line_to(12.0, 3.5);
                pb.line_to(16.0, 7.5);
                pb.move_to(8.5, 10.5);
                pb.line_to(6.5, 10.5);
                pb.cubic_to(5.4, 10.5, 4.5, 11.4, 4.5, 12.5);
                pb.line_to(4.5, 18.5);
                pb.cubic_to(4.5, 19.6, 5.4, 20.5, 6.5, 20.5);
                pb.line_to(17.5, 20.5);
                pb.cubic_to(18.6, 20.5, 19.5, 19.6, 19.5, 18.5);
                pb.line_to(19.5, 12.5);
                pb.cubic_to(19.5, 11.4, 18.6, 10.5, 17.5, 10.5);
                pb.line_to(15.5, 10.5);
            },
            1.0,
        ),
        Symbol::Info => {
            c.stroke_path(
                |pb| {
                    circle(pb, 12.0, 12.0, 8.5);
                    pb.move_to(12.0, 11.0);
                    pb.line_to(12.0, 16.5);
                },
                1.0,
            );
            c.fill_path(|pb| circle(pb, 12.0, 7.8, 1.1), 1.0, BlendMode::SourceOver);
        }
        Symbol::Grid => c.stroke_path(
            |pb| {
                rounded(pb, 4.0, 4.0, 6.5, 6.5, 1.5);
                rounded(pb, 13.5, 4.0, 6.5, 6.5, 1.5);
                rounded(pb, 4.0, 13.5, 6.5, 6.5, 1.5);
                rounded(pb, 13.5, 13.5, 6.5, 6.5, 1.5);
            },
            1.0,
        ),
        Symbol::List => c.stroke_path(
            |pb| {
                for y in [6.0, 12.0, 18.0] {
                    pb.move_to(4.0, y);
                    pb.line_to(5.0, y);
                    pb.move_to(8.5, y);
                    pb.line_to(20.0, y);
                }
            },
            1.0,
        ),
        Symbol::Document => c.stroke_path(
            |pb| {
                // A page with a folded corner and two lines of text.
                pb.move_to(14.0, 3.5);
                pb.line_to(7.0, 3.5);
                pb.cubic_to(5.9, 3.5, 5.0, 4.4, 5.0, 5.5);
                pb.line_to(5.0, 18.5);
                pb.cubic_to(5.0, 19.6, 5.9, 20.5, 7.0, 20.5);
                pb.line_to(17.0, 20.5);
                pb.cubic_to(18.1, 20.5, 19.0, 19.6, 19.0, 18.5);
                pb.line_to(19.0, 8.5);
                pb.close();
                pb.move_to(14.0, 3.5);
                pb.line_to(14.0, 8.5);
                pb.line_to(19.0, 8.5);
                pb.move_to(8.5, 13.0);
                pb.line_to(15.5, 13.0);
                pb.move_to(8.5, 16.5);
                pb.line_to(13.5, 16.5);
            },
            1.0,
        ),
        Symbol::Picture => {
            c.stroke_path(
                |pb| {
                    rounded(pb, 3.5, 4.5, 17.0, 15.0, 2.0);
                    pb.move_to(4.0, 17.0);
                    pb.line_to(9.0, 12.0);
                    pb.line_to(13.0, 16.0);
                    pb.line_to(15.5, 13.5);
                    pb.line_to(20.0, 18.0);
                },
                1.0,
            );
            c.fill_path(|pb| circle(pb, 15.5, 9.0, 1.6), 1.0, BlendMode::SourceOver);
        }
        Symbol::Music => {
            c.stroke_path(
                |pb| {
                    pb.move_to(9.5, 17.5);
                    pb.line_to(9.5, 5.5);
                    pb.line_to(19.0, 3.5);
                    pb.line_to(19.0, 15.5);
                    pb.move_to(9.5, 9.0);
                    pb.line_to(19.0, 7.0);
                },
                1.0,
            );
            c.fill_path(
                |pb| {
                    circle(pb, 7.0, 17.5, 2.6);
                    circle(pb, 16.5, 15.5, 2.6);
                },
                1.0,
                BlendMode::SourceOver,
            );
        }
        Symbol::Download => c.stroke_path(
            |pb| {
                pb.move_to(12.0, 3.5);
                pb.line_to(12.0, 15.0);
                pb.move_to(7.5, 10.5);
                pb.line_to(12.0, 15.0);
                pb.line_to(16.5, 10.5);
                pb.move_to(4.5, 19.5);
                pb.line_to(19.5, 19.5);
            },
            1.0,
        ),
        Symbol::Cloud => c.stroke_path(
            |pb| {
                pb.move_to(7.0, 18.5);
                pb.cubic_to(4.5, 18.5, 3.0, 16.8, 3.0, 14.8);
                pb.cubic_to(3.0, 12.9, 4.4, 11.4, 6.3, 11.2);
                pb.cubic_to(6.8, 8.2, 9.2, 6.0, 12.2, 6.0);
                pb.cubic_to(15.0, 6.0, 17.3, 7.9, 17.9, 10.6);
                pb.cubic_to(19.8, 10.9, 21.2, 12.6, 21.0, 14.6);
                pb.cubic_to(20.9, 16.8, 19.1, 18.5, 16.9, 18.5);
                pb.close();
            },
            1.0,
        ),
        Symbol::Server => {
            c.stroke_path(
                |pb| {
                    // A network drive: two stacked units.
                    rounded(pb, 4.0, 4.0, 16.0, 7.0, 1.8);
                    rounded(pb, 4.0, 13.0, 16.0, 7.0, 1.8);
                    pb.move_to(11.5, 7.5);
                    pb.line_to(16.5, 7.5);
                    pb.move_to(11.5, 16.5);
                    pb.line_to(16.5, 16.5);
                },
                1.0,
            );
            c.fill_path(
                |pb| {
                    circle(pb, 7.5, 7.5, 1.0);
                    circle(pb, 7.5, 16.5, 1.0);
                },
                1.0,
                BlendMode::SourceOver,
            );
        }
        Symbol::Usb => c.stroke_path(
            |pb| {
                // A USB stick: body and plug.
                rounded(pb, 7.0, 9.5, 10.0, 11.0, 2.0);
                pb.move_to(9.0, 9.5);
                pb.line_to(9.0, 3.5);
                pb.line_to(15.0, 3.5);
                pb.line_to(15.0, 9.5);
                pb.move_to(11.0, 6.0);
                pb.line_to(11.0, 6.5);
                pb.move_to(13.0, 6.0);
                pb.line_to(13.0, 6.5);
            },
            1.0,
        ),
        Symbol::Eject => c.stroke_path(
            |pb| {
                pb.move_to(12.0, 4.5);
                pb.line_to(19.0, 13.5);
                pb.line_to(5.0, 13.5);
                pb.close();
                pb.move_to(5.0, 18.5);
                pb.line_to(19.0, 18.5);
            },
            1.0,
        ),
        Symbol::Back => c.stroke_path(
            |pb| {
                pb.move_to(19.5, 12.0);
                pb.line_to(4.5, 12.0);
                pb.move_to(10.5, 6.0);
                pb.line_to(4.5, 12.0);
                pb.line_to(10.5, 18.0);
            },
            1.0,
        ),
        Symbol::Up => c.stroke_path(
            |pb| {
                pb.move_to(12.0, 19.5);
                pb.line_to(12.0, 4.5);
                pb.move_to(6.0, 10.5);
                pb.line_to(12.0, 4.5);
                pb.line_to(18.0, 10.5);
            },
            1.0,
        ),
        Symbol::Plus => c.stroke_path(
            |pb| {
                pb.move_to(12.0, 5.0);
                pb.line_to(12.0, 19.0);
                pb.move_to(5.0, 12.0);
                pb.line_to(19.0, 12.0);
            },
            1.0,
        ),
        Symbol::SignOut => c.stroke_path(
            |pb| {
                // The door frame, open on the right.
                pb.move_to(13.0, 4.5);
                pb.line_to(6.5, 4.5);
                pb.line_to(6.5, 19.5);
                pb.line_to(13.0, 19.5);
                // The arrow going out.
                pb.move_to(10.5, 12.0);
                pb.line_to(19.5, 12.0);
                pb.move_to(16.0, 8.5);
                pb.line_to(19.5, 12.0);
                pb.line_to(16.0, 15.5);
            },
            1.0,
        ),
        Symbol::Restart => c.stroke_path(
            |pb| {
                // A circle open at the top left, with an arrowhead where
                // it ends, pointing on round.
                let (cx, cy, r, end) = (12.0_f32, 12.5_f32, 7.5_f32, 230.0_f32);
                arc(pb, cx, cy, r, -80.0, end);
                let a = end.to_radians();
                let tip = (cx + r * a.cos(), cy + r * a.sin());
                let dir = (-a.sin(), a.cos());
                let side = (dir.1, -dir.0);
                let back = (tip.0 - 3.0 * dir.0, tip.1 - 3.0 * dir.1);
                pb.move_to(back.0 + 2.5 * side.0, back.1 + 2.5 * side.1);
                pb.line_to(tip.0, tip.1);
                pb.line_to(back.0 - 2.5 * side.0, back.1 - 2.5 * side.1);
            },
            1.0,
        ),
        Symbol::Gauge => c.stroke_path(
            |pb| {
                // The dial (open at the bottom) and the needle.
                arc(pb, 12.0, 14.0, 8.5, 150.0, 390.0);
                pb.move_to(12.0, 14.0);
                pb.line_to(15.8, 9.5);
                circle(pb, 12.0, 14.0, 1.3);
            },
            1.0,
        ),
        Symbol::Play => c.fill_path(
            |pb| {
                pb.move_to(8.0, 5.5);
                pb.line_to(19.0, 12.0);
                pb.line_to(8.0, 18.5);
                pb.close();
            },
            1.0,
            BlendMode::SourceOver,
        ),
        Symbol::Pause => c.fill_path(
            |pb| {
                rounded(pb, 6.5, 5.5, 4.0, 13.0, 1.0);
                rounded(pb, 13.5, 5.5, 4.0, 13.0, 1.0);
            },
            1.0,
            BlendMode::SourceOver,
        ),
        Symbol::Previous => c.fill_path(
            |pb| {
                rounded(pb, 5.5, 6.0, 2.5, 12.0, 0.8);
                pb.move_to(18.5, 6.0);
                pb.line_to(9.0, 12.0);
                pb.line_to(18.5, 18.0);
                pb.close();
            },
            1.0,
            BlendMode::SourceOver,
        ),
        Symbol::Next => c.fill_path(
            |pb| {
                rounded(pb, 16.0, 6.0, 2.5, 12.0, 0.8);
                pb.move_to(5.5, 6.0);
                pb.line_to(15.0, 12.0);
                pb.line_to(5.5, 18.0);
                pb.close();
            },
            1.0,
            BlendMode::SourceOver,
        ),
        Symbol::ChevronDown => c.stroke_path(
            |pb| {
                pb.move_to(6.0, 9.5);
                pb.line_to(12.0, 15.5);
                pb.line_to(18.0, 9.5);
            },
            1.0,
        ),
        Symbol::ChevronUp => c.stroke_path(
            |pb| {
                pb.move_to(6.0, 14.5);
                pb.line_to(12.0, 8.5);
                pb.line_to(18.0, 14.5);
            },
            1.0,
        ),
        Symbol::Expand => c.stroke_path(
            |pb| {
                for (x, y, dx, dy) in [
                    (4.5, 9.0, 0.0, -4.5),
                    (19.5, 9.0, 0.0, -4.5),
                    (4.5, 15.0, 0.0, 4.5),
                    (19.5, 15.0, 0.0, 4.5),
                ] {
                    // A corner: up (or down) the side, then along the edge.
                    let along = if x < 12.0 { 4.5 } else { -4.5 };
                    pb.move_to(x, y);
                    pb.line_to(x + dx, y + dy);
                    pb.line_to(x + along, y + dy);
                }
            },
            1.0,
        ),
        Symbol::Collapse => c.stroke_path(
            |pb| {
                for (x, y) in [(9.0, 9.0), (15.0, 9.0), (9.0, 15.0), (15.0, 15.0)] {
                    // An inward corner: the elbow sits near the middle.
                    let out_x = if x < 12.0 { -4.5 } else { 4.5 };
                    let out_y = if y < 12.0 { -4.5 } else { 4.5 };
                    pb.move_to(x + out_x, y);
                    pb.line_to(x, y);
                    pb.line_to(x, y + out_y);
                }
            },
            1.0,
        ),
        Symbol::Shuffle => c.stroke_path(
            |pb| {
                pb.move_to(4.0, 7.0);
                pb.line_to(8.0, 7.0);
                pb.line_to(16.0, 17.0);
                pb.line_to(20.0, 17.0);
                pb.move_to(4.0, 17.0);
                pb.line_to(8.0, 17.0);
                pb.line_to(16.0, 7.0);
                pb.line_to(20.0, 7.0);
                // Arrow heads on the right.
                pb.move_to(17.5, 4.5);
                pb.line_to(20.0, 7.0);
                pb.line_to(17.5, 9.5);
                pb.move_to(17.5, 14.5);
                pb.line_to(20.0, 17.0);
                pb.line_to(17.5, 19.5);
            },
            1.0,
        ),
        Symbol::Repeat | Symbol::RepeatOne => {
            let one = symbol == Symbol::RepeatOne;
            c.stroke_path(
                |pb| {
                    // A loop: right along the top, down, back along the
                    // bottom, with arrow heads at both ends.
                    pb.move_to(5.0, 12.0);
                    pb.line_to(5.0, 10.0);
                    pb.quad_to(5.0, 7.0, 8.0, 7.0);
                    pb.line_to(19.0, 7.0);
                    pb.move_to(16.5, 4.5);
                    pb.line_to(19.0, 7.0);
                    pb.line_to(16.5, 9.5);
                    pb.move_to(19.0, 12.0);
                    pb.line_to(19.0, 14.0);
                    pb.quad_to(19.0, 17.0, 16.0, 17.0);
                    pb.line_to(5.0, 17.0);
                    pb.move_to(7.5, 14.5);
                    pb.line_to(5.0, 17.0);
                    pb.line_to(7.5, 19.5);
                    if one {
                        // A small 1 in the middle.
                        pb.move_to(11.0, 11.0);
                        pb.line_to(12.3, 10.0);
                        pb.line_to(12.3, 14.5);
                    }
                },
                1.0,
            );
        }
        Symbol::Heart | Symbol::HeartFilled => {
            let heart = |pb: &mut PathBuilder| {
                pb.move_to(12.0, 19.5);
                pb.cubic_to(5.0, 14.5, 3.5, 11.0, 3.5, 8.5);
                pb.cubic_to(3.5, 5.8, 5.6, 4.0, 7.9, 4.0);
                pb.cubic_to(9.7, 4.0, 11.1, 5.0, 12.0, 6.6);
                pb.cubic_to(12.9, 5.0, 14.3, 4.0, 16.1, 4.0);
                pb.cubic_to(18.4, 4.0, 20.5, 5.8, 20.5, 8.5);
                pb.cubic_to(20.5, 11.0, 19.0, 14.5, 12.0, 19.5);
                pb.close();
            };
            if symbol == Symbol::HeartFilled {
                c.fill_path(heart, 1.0, BlendMode::SourceOver);
            } else {
                c.stroke_path(heart, 1.0);
            }
        }
        Symbol::Headphones => c.stroke_path(
            |pb| {
                // The band over the head, and two ear cups.
                arc(pb, 12.0, 13.5, 8.0, 180.0, 360.0);
                rounded(pb, 3.5, 13.0, 4.5, 7.0, 1.8);
                rounded(pb, 16.0, 13.0, 4.5, 7.0, 1.8);
            },
            1.0,
        ),
        Symbol::Check => c.stroke_path(
            |pb| {
                pb.move_to(5.0, 12.5);
                pb.line_to(10.0, 17.5);
                pb.line_to(19.0, 7.0);
            },
            1.0,
        ),
        Symbol::Sliders => c.stroke_path(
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
        Symbol::Power => c.stroke_path(
            |pb| {
                // A circle open at the top, and a line through the gap.
                arc(pb, 12.0, 13.0, 7.5, -55.0, 235.0);
                pb.move_to(12.0, 3.5);
                pb.line_to(12.0, 11.5);
            },
            1.0,
        ),
        Symbol::Sun => c.stroke_path(
            |pb| {
                // A small circle and eight short rays.
                circle(pb, 12.0, 12.0, 3.8);
                for i in 0..8 {
                    let a = std::f32::consts::PI * (i as f32) / 4.0;
                    pb.move_to(12.0 + 6.4 * a.cos(), 12.0 + 6.4 * a.sin());
                    pb.line_to(12.0 + 8.6 * a.cos(), 12.0 + 8.6 * a.sin());
                }
            },
            1.0,
        ),
        Symbol::Moon => c.stroke_path(
            |pb| {
                // A crescent: most of one circle, cut by a second circle
                // up and to the right (the two meet at the tips).
                arc(pb, 12.0, 12.5, 8.0, 11.35, 265.39);
                arc(pb, 16.5, 8.5, 6.5, 59.04, 217.69);
            },
            1.0,
        ),
        Symbol::Star => c.stroke_path(
            |pb| {
                // Points alternate between the outer and inner circle,
                // starting straight up.
                for i in 0..10 {
                    let r = if i % 2 == 0 { 8.6 } else { 3.9 };
                    let a = std::f32::consts::PI * (i as f32) / 5.0 - std::f32::consts::FRAC_PI_2;
                    let (x, y) = (12.0 + r * a.cos(), 12.6 + r * a.sin());
                    if i == 0 {
                        pb.move_to(x, y);
                    } else {
                        pb.line_to(x, y);
                    }
                }
                pb.close();
            },
            1.0,
        ),
        Symbol::FolderPlus => c.stroke_path(
            |pb| {
                // The folder, with a plus in its middle.
                pb.move_to(3.5, 7.0);
                pb.cubic_to(3.5, 5.9, 4.4, 5.0, 5.5, 5.0);
                pb.line_to(9.2, 5.0);
                pb.line_to(11.2, 7.5);
                pb.line_to(18.5, 7.5);
                pb.cubic_to(19.6, 7.5, 20.5, 8.4, 20.5, 9.5);
                pb.line_to(20.5, 17.5);
                pb.cubic_to(20.5, 18.6, 19.6, 19.5, 18.5, 19.5);
                pb.line_to(5.5, 19.5);
                pb.cubic_to(4.4, 19.5, 3.5, 18.6, 3.5, 17.5);
                pb.close();
                pb.move_to(12.0, 10.5);
                pb.line_to(12.0, 16.5);
                pb.move_to(9.0, 13.5);
                pb.line_to(15.0, 13.5);
            },
            1.0,
        ),
    }
}

/// Draws a symbol `px` pixels square onto a new transparent picture, for
/// painting into a larger one.
pub fn render_pixmap(symbol: Symbol, px: u32, rgb: (u8, u8, u8)) -> Option<Pixmap> {
    let pixmap = Pixmap::new(px, px)?;
    let scale = px as f32 / 24.0;
    let mut canvas = Canvas {
        pixmap,
        transform: Transform::from_scale(scale, scale),
        color: Color::from_rgba8(rgb.0, rgb.1, rgb.2, 255),
        stroke: STROKE,
    };
    draw(&mut canvas, symbol);
    Some(canvas.pixmap)
}

/// Draws a symbol `px` pixels square. Returns straight (not premultiplied)
/// RGBA pixels, row by row.
pub fn render_rgba(symbol: Symbol, px: u32, rgb: (u8, u8, u8)) -> Option<Vec<u8>> {
    render_rgba_stroke(symbol, px, rgb, STROKE)
}

/// [`render_rgba`] with its own line width, in units of the 24-unit grid
/// (Nexus's fixed-weight lines, D94).
pub fn render_rgba_stroke(
    symbol: Symbol,
    px: u32,
    rgb: (u8, u8, u8),
    stroke: f32,
) -> Option<Vec<u8>> {
    let pixmap = Pixmap::new(px, px)?;
    let scale = px as f32 / 24.0;
    let mut canvas = Canvas {
        pixmap,
        transform: Transform::from_scale(scale, scale),
        color: Color::from_rgba8(rgb.0, rgb.1, rgb.2, 255),
        stroke,
    };
    draw(&mut canvas, symbol);
    Some(
        canvas
            .pixmap
            .pixels()
            .iter()
            .flat_map(|p| {
                let c = p.demultiply();
                [c.red(), c.green(), c.blue(), c.alpha()]
            })
            .collect(),
    )
}

/// The blueprint's icon check: every symbol at 16, 24, 32 and 48 px, on the
/// dark theme (left) and a light background (right).
pub fn write_sheet(path: &std::path::Path) -> anyhow::Result<()> {
    const SIZES: [u32; 4] = [16, 24, 32, 48];
    const CELL: u32 = 64;
    let symbols = Symbol::all();
    let half = CELL * SIZES.len() as u32;
    let width = half * 2;
    let height = CELL * symbols.len() as u32;
    let mut sheet = Pixmap::new(width, height).ok_or_else(|| anyhow::anyhow!("sheet too big"))?;
    sheet.fill_rect(
        Rect::from_xywh(0.0, 0.0, half as f32, height as f32)
            .ok_or_else(|| anyhow::anyhow!("rect"))?,
        &{
            let mut p = Paint::default();
            p.set_color_rgba8(0x1C, 0x1D, 0x20, 255);
            p
        },
        Transform::identity(),
        None,
    );
    sheet.fill_rect(
        Rect::from_xywh(half as f32, 0.0, half as f32, height as f32)
            .ok_or_else(|| anyhow::anyhow!("rect"))?,
        &{
            let mut p = Paint::default();
            p.set_color_rgba8(0xF2, 0xF3, 0xF5, 255);
            p
        },
        Transform::identity(),
        None,
    );
    for (row, symbol) in symbols.iter().enumerate() {
        for (col, px) in SIZES.iter().enumerate() {
            for (side, rgb) in [(0, (255, 255, 255)), (1, (0x1C, 0x1D, 0x20))] {
                let Some(pixels) = render_rgba(*symbol, *px, rgb) else {
                    continue;
                };
                let Some(size) = tiny_skia::IntSize::from_wh(*px, *px) else {
                    continue;
                };
                // Straight → premultiplied for tiny-skia.
                let premultiplied: Vec<u8> = pixels
                    .chunks(4)
                    .flat_map(|p| {
                        let a = u16::from(p[3]);
                        let m = |c: u8| ((u16::from(c) * a + 127) / 255) as u8;
                        [m(p[0]), m(p[1]), m(p[2]), p[3]]
                    })
                    .collect();
                let Some(icon) = Pixmap::from_vec(premultiplied, size) else {
                    continue;
                };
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
    fn every_symbol_draws_at_every_size_in_one_color() {
        for symbol in Symbol::all() {
            for px in [16, 24, 32, 48] {
                let Some(pixels) = render_rgba(symbol, px, (255, 255, 255)) else {
                    panic!("{symbol:?} at {px}px did not draw");
                };
                let ink = pixels.chunks(4).filter(|p| p[3] > 0).count();
                assert!(
                    ink > (px * px / 30) as usize,
                    "{symbol:?} at {px}px is nearly empty"
                );
                // Only the requested color (any transparency).
                assert!(
                    pixels
                        .chunks(4)
                        .filter(|p| p[3] > 40)
                        .all(|p| p[0] > 200 && p[1] > 200 && p[2] > 200),
                    "{symbol:?} at {px}px uses another color"
                );
            }
        }
    }

    #[test]
    fn signal_strength_changes_the_picture() {
        let draw = |s| render_rgba(s, 24, (255, 255, 255)).unwrap_or_default();
        assert_ne!(draw(Symbol::Wifi(1)), draw(Symbol::Wifi(3)));
        assert_ne!(draw(Symbol::Speaker(0)), draw(Symbol::Speaker(2)));
        assert_ne!(
            draw(Symbol::Battery {
                percent: 10,
                charging: false
            }),
            draw(Symbol::Battery {
                percent: 90,
                charging: false
            })
        );
    }

    #[test]
    fn symbols_stay_inside_their_square() {
        // The outermost pixel ring stays nearly empty, so symbols never look
        // cut off next to each other.
        for symbol in Symbol::all() {
            let px = 48;
            let pixels = render_rgba(symbol, px, (255, 255, 255)).unwrap_or_default();
            let edge_ink = (0..px)
                .flat_map(|i| [(i, 0), (i, px - 1), (0, i), (px - 1, i)])
                .filter(|(x, y)| pixels[((y * px + x) * 4 + 3) as usize] > 128)
                .count();
            assert!(edge_ink < 4, "{symbol:?} touches its edge");
        }
    }
}
