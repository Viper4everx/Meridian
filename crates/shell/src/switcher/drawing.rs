//! Drawing the button (the orb) and finding each window's app.

use super::*;

pub(super) fn rgb_of(c: Color) -> Rgb {
    let to = |v: f32| (v * 255.0).round().clamp(0.0, 255.0) as u8;
    (to(c.r), to(c.g), to(c.b))
}

/// The button's outline (D88): a circle, or the theme's own shape,
/// centred on (cx, cy) and `r` from the centre to its edge.
pub(super) fn orb_path(
    pb: &mut tiny_skia::PathBuilder,
    cx: f32,
    cy: f32,
    r: f32,
    shape: crate::style::OrbShape,
) {
    use crate::style::OrbShape;
    let polygon = |pb: &mut tiny_skia::PathBuilder, sides: u32, turn: f32, radius: f32| {
        for i in 0..sides {
            let a = turn + i as f32 * std::f32::consts::TAU / sides as f32;
            let (x, y) = (cx + radius * a.cos(), cy + radius * a.sin());
            if i == 0 {
                pb.move_to(x, y);
            } else {
                pb.line_to(x, y);
            }
        }
        pb.close();
    };
    match shape {
        OrbShape::Circle => pb.push_circle(cx, cy, r),
        OrbShape::Square(radius) => {
            // A box with rounded corners, the circle's size.
            let s = r * 0.9;
            let k = radius.min(s);
            pb.move_to(cx - s + k, cy - s);
            pb.line_to(cx + s - k, cy - s);
            pb.quad_to(cx + s, cy - s, cx + s, cy - s + k);
            pb.line_to(cx + s, cy + s - k);
            pb.quad_to(cx + s, cy + s, cx + s - k, cy + s);
            pb.line_to(cx - s + k, cy + s);
            pb.quad_to(cx - s, cy + s, cx - s, cy + s - k);
            pb.line_to(cx - s, cy - s + k);
            pb.quad_to(cx - s, cy - s, cx - s + k, cy - s);
            pb.close();
        }
        // Pointy top, like a hexagonal badge (Futuristic).
        OrbShape::Hexagon => polygon(pb, 6, -std::f32::consts::FRAC_PI_2, r),
        // Flat top, a stop-sign shape (Army Green).
        OrbShape::Octagon => polygon(pb, 8, std::f32::consts::PI / 8.0, r),
        // A square on its point (Mecha Cockpit's targeting badge).
        OrbShape::Diamond => polygon(pb, 4, -std::f32::consts::FRAC_PI_2, r * 1.08),
    }
}

/// The button as a picture: soft shadow and glow, the face (round, or
/// the theme's shape), a thin rim and the two-windows symbol (D95, as in
/// your theme pictures), `SURFACE` pixels square.
pub(super) fn button_picture(
    face: Rgb,
    icon: Rgb,
    ring: Rgb,
    shape: crate::style::OrbShape,
) -> image::Handle {
    use tiny_skia::{FillRule, Paint, PathBuilder, Pixmap, PixmapPaint, Stroke, Transform};
    let size = SURFACE as u32;
    let Some(mut pixmap) = Pixmap::new(size, size) else {
        return image::Handle::from_rgba(1, 1, vec![0; 4]);
    };
    let c = SURFACE / 2.0;
    let r = BUTTON / 2.0;
    let disc = |pixmap: &mut Pixmap, cx: f32, cy: f32, radius: f32, rgb: Rgb, alpha: f32| {
        let mut pb = PathBuilder::new();
        orb_path(&mut pb, cx, cy, radius, shape);
        if let Some(path) = pb.finish() {
            let mut paint = Paint::default();
            paint.set_color_rgba8(rgb.0, rgb.1, rgb.2, (alpha * 255.0).round() as u8);
            paint.anti_alias = true;
            pixmap.fill_path(
                &path,
                &paint,
                FillRule::Winding,
                Transform::identity(),
                None,
            );
        }
    };
    // Shadow (a little below) and glow (the face's own colour), built from
    // faint rings that fade outwards.
    for i in 0..10 {
        let grow = 10.0 - i as f32;
        disc(&mut pixmap, c, c + 2.5, r + grow, (0, 0, 0), 0.035);
        disc(&mut pixmap, c, c, r + grow * 0.8, ring, 0.025);
    }
    disc(&mut pixmap, c, c, r, face, 1.0);
    // The rim.
    let mut pb = PathBuilder::new();
    orb_path(&mut pb, c, c, r - 0.75, shape);
    if let Some(path) = pb.finish() {
        let mut paint = Paint::default();
        paint.set_color_rgba8(ring.0, ring.1, ring.2, 230);
        paint.anti_alias = true;
        let stroke = Stroke {
            width: 1.5,
            ..Stroke::default()
        };
        pixmap.stroke_path(&path, &paint, &stroke, Transform::identity(), None);
    }
    if let Some(symbol) = meridian_icons::render_pixmap(Symbol::Copy, 20, icon) {
        let at = (c - 10.0).round() as i32;
        pixmap.draw_pixmap(
            at,
            at,
            symbol.as_ref(),
            &PixmapPaint::default(),
            Transform::identity(),
            None,
        );
    }
    let pixels: Vec<u8> = pixmap
        .pixels()
        .iter()
        .flat_map(|p| {
            let c = p.demultiply();
            [c.red(), c.green(), c.blue(), c.alpha()]
        })
        .collect();
    image::Handle::from_rgba(size, size, pixels)
}

impl Switcher {
    pub(super) fn symbol(&self, symbol: Symbol, enabled: bool) -> Element<'_, Message> {
        let look = self.look;
        let handle = self
            .symbols
            .borrow_mut()
            .entry((symbol, enabled))
            .or_insert_with(|| {
                let c = if enabled { look.text } else { look.text_2 };
                symbols::handle(symbol, 18, rgb_of(c))
            })
            .clone();
        image(handle).width(18).height(18).into()
    }

    /// A window's app tile: the app's own tile if Meridian knows the app,
    /// else a grey fallback tile.
    pub(super) fn tile(&self, app: &str, px: u32) -> image::Handle {
        self.tiles
            .borrow_mut()
            .entry((app.to_string(), px))
            .or_insert_with(|| match app_for(&self.apps, app) {
                Some(a) => symbols::app_tile(a, px),
                None => symbols::tile(
                    meridian_icons::AppSymbol::Fallback,
                    (0x6B, 0x72, 0x80),
                    false,
                    px,
                ),
            })
            .clone()
    }

    pub(super) fn button_center(&self) -> Pt {
        match self.pointer {
            Pointer::Dragging { grab } if self.shape == Shape::Full => {
                let half = SURFACE / 2.0;
                Pt::new(
                    (self.cursor.x - grab.x).clamp(half, self.screen.w - half),
                    (self.cursor.y - grab.y).clamp(logic::TOP + half, self.screen.h - half),
                )
            }
            _ => self.spot.center(self.screen),
        }
    }

    pub(super) fn focused_row(&self) -> Option<usize> {
        self.windows.iter().position(|w| w.3)
    }

    pub(super) fn other_desktops(&self) -> Vec<u8> {
        let count = u8::try_from(self.counts.len()).unwrap_or(1).max(1);
        (1..=count).filter(|d| *d != self.current_desktop).collect()
    }

    pub(super) fn panel_size(&self) -> Sz {
        let rows = self.windows.len().max(1) as f32;
        Sz::new(PANEL_W, TITLE_H + rows * ROW_H + 10.0)
    }

    pub(super) fn menu_items(&self) -> Vec<MenuItem> {
        logic::MENU
            .iter()
            .copied()
            .filter(|i| *i != MenuItem::MoveTo || !self.other_desktops().is_empty())
            .collect()
    }

    pub(super) fn label_width(text: &str) -> f32 {
        (text.chars().count() as f32 * 7.2 + 28.0).clamp(80.0, 380.0)
    }

    /// Where the label goes: left of the button when it sits on the right
    /// half of the screen.
    pub(super) fn label_on_left(&self) -> bool {
        self.spot.center(self.screen).x > self.screen.w / 2.0
    }
}

/// The app a window belongs to, by the window's app id (Wayland) or class
/// (X11): the desktop entry's name, or the program's name.
pub(super) fn app_for<'a>(apps: &'a [App], app: &str) -> Option<&'a App> {
    let app = app.to_lowercase();
    if app.is_empty() {
        return None;
    }
    // Qt apps often use a reverse-domain id ("local.qpdfview"): its last
    // part is the program's name.
    let last = app.rsplit('.').next().unwrap_or(&app).to_string();
    let matches = |name: &str| {
        let name = name.to_lowercase();
        name == app || name == last
    };
    apps.iter()
        .find(|a| {
            a.id.trim_end_matches(".desktop").to_lowercase() == app
                || a.aliases.iter().any(|alias| alias.to_lowercase() == app)
                || a.name.to_lowercase() == app
        })
        .or_else(|| {
            apps.iter().find(|a| {
                matches(a.id.trim_end_matches(".desktop")) || a.aliases.iter().any(|x| matches(x))
            })
        })
}
