//! Drawing a title bar's contents: the title text and the three buttons.
//!
//! The frame shader paints the title bar's background; this file paints what
//! sits on it into a transparent picture the size of the title bar. The
//! picture is redrawn only when something visible changes (title, width,
//! focus, hover), and reused otherwise.
//!
//! Text uses cosmic-text, which handles right-to-left scripts and long titles
//! ending in "…" (blueprint section 3, rule 3).

use cosmic_text::{
    Attrs, Buffer, Color as TextColor, Family, FontSystem, Metrics, Shaping, SwashCache, Weight,
    Wrap,
};
use tiny_skia::{FillRule, LineCap, LineJoin, Paint, PathBuilder, Pixmap, Rect, Stroke, Transform};

use crate::deco::{
    buttons_span, effective_buttons_left, send_to_x, Button, WindowLayout, BORDER, BUTTON_END,
    BUTTON_W, MINIMIZE_BUTTON,
};
use meridian_config::{appearance::TitlePos, Color, Tokens};

/// Everything that decides what a title bar looks like. If none of this
/// changed, the old picture is reused.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TitleKey {
    pub title: String,
    pub width: i32,
    pub focused: bool,
    pub maximized: bool,
    pub hover: Option<Button>,
    pub pressed: Option<Button>,
    pub rtl: bool,
    pub scale: i32,
    /// The Send to desktop button in the middle.
    pub send_to: bool,
    /// Only a minimize button (the expanded Messages window, D40).
    pub minimize_only: bool,
    /// How far the buttons and title sit in from the ends (the theme's
    /// corners, D88).
    pub inset: i32,
    /// User-chosen title bar height, button side, Send-to-desktop & title alignment.
    pub layout: WindowLayout,
}

/// Keeps the loaded fonts, which are slow to load, for the whole session.
pub struct TitleRenderer {
    fonts: FontSystem,
    glyphs: SwashCache,
}

impl std::fmt::Debug for TitleRenderer {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("TitleRenderer")
    }
}

/// Font size of window titles, in points.
const TITLE_FONT: f32 = 13.0;
/// The title bar's button symbols: small and thin, as in your theme
/// pictures (D95).
const ICON_STROKE: f32 = 1.3;
const ICON_SIZE: f32 = 9.0;
/// Space between the window edge and the title text.
const TITLE_PAD: f32 = 14.0;

impl TitleRenderer {
    pub fn new() -> Self {
        Self {
            fonts: FontSystem::new(),
            glyphs: SwashCache::new(),
        }
    }

    /// Draws a title bar's contents. Returns premultiplied RGBA pixels of
    /// size `key.width * scale` by `key.layout.title_h * scale`.
    pub fn draw(&mut self, key: &TitleKey, tokens: &Tokens) -> Option<(Vec<u8>, i32, i32)> {
        let scale = key.scale.max(1);
        let title_h = key.layout.title_h.max(1);
        let w = key.width.max(1) * scale;
        let h = title_h * scale;
        let mut pixmap = Pixmap::new(u32::try_from(w).ok()?, u32::try_from(h).ok()?)?;
        let s = scale as f32;
        let palette = &tokens.dark;
        let border = if key.maximized { 0 } else { BORDER };

        // Unfocused windows have a dimmed title (blueprint section 3).
        let text_color = if key.focused {
            palette.text_2
        } else {
            palette.text_3
        };
        // The buttons in the softer text colour, as in your theme pictures
        // (D95); the Send to desktop symbol in the theme's accent.
        let icon_color = if key.focused {
            palette.text_2
        } else {
            palette.text_3
        };
        let send_color = if key.focused {
            palette.accent_2.unwrap_or(palette.text_2)
        } else {
            palette.text_3
        };

        // --- buttons, at the end of the bar
        let order: &[Button] = if key.minimize_only {
            &[Button::Minimize]
        } else if MINIMIZE_BUTTON {
            &[Button::Close, Button::Maximize, Button::Minimize]
        } else {
            &[Button::Close, Button::Maximize]
        };
        let bar_w = key.width as f32;
        let btns_left = effective_buttons_left(key.layout.buttons_left, key.rtl);
        for (i, button) in order.iter().enumerate() {
            let offset = border as f32
                + key.inset as f32
                + BUTTON_END as f32
                + (i as f32) * BUTTON_W as f32;
            let x = if btns_left {
                offset
            } else {
                bar_w - offset - BUTTON_W as f32
            };
            let area = Rect::from_xywh(x * s, 0.0, BUTTON_W as f32 * s, title_h as f32 * s)?;

            let size = 21.0 * s;
            let (cx, cy) = (area.x() + area.width() / 2.0, area.y() + area.height() / 2.0);

            // Hover and press feedback: a soft highlight; red for close.
            let active = key.hover == Some(*button) || key.pressed == Some(*button);
            let line = palette
                .line
                .unwrap_or(meridian_config::Color::new(255, 255, 255));
            let box_style = palette.style.button_boxes.as_deref();
            let draw_circle = box_style == Some("circle");
            let round_box = box_style == Some("box")
                && tokens.window.radius_px > 0
                && palette.style.corners.as_deref() != Some("cut");
            let slant = match box_style {
                Some("box") => Some(0.0),
                Some("slant") => Some(0.21),
                _ => None,
            };

            let button_fill = |btn: Button, pressed: bool| -> (meridian_config::Color, f32) {
                match (btn, pressed) {
                    (Button::Close, _) => (palette.red, 1.0),
                    (_, true) => (palette.text, 0.24),
                    (_, false) => (palette.text, 0.14),
                }
            };
            if draw_circle {
                if let Some(circle) = PathBuilder::from_circle(cx, cy, size / 2.0) {
                    let (color, opacity) = if active {
                        button_fill(*button, key.pressed == Some(*button))
                    } else {
                        (line, 0.08)
                    };
                    pixmap.fill_path(
                        &circle,
                        &paint(color, opacity),
                        FillRule::Winding,
                        Transform::identity(),
                        None,
                    );
                    let stroke = Stroke {
                        width: s.max(1.0),
                        line_join: LineJoin::Round,
                        ..Stroke::default()
                    };
                    pixmap.stroke_path(
                        &circle,
                        &paint(line, (palette.line_strong_opacity as f32).max(0.28)),
                        &stroke,
                        Transform::identity(),
                        None,
                    );
                }
            } else if round_box {
                let (l, r, top, bot) = (
                    cx - size / 2.0,
                    cx + size / 2.0,
                    cy - size / 2.0,
                    cy + size / 2.0,
                );
                let rad = 5.0 * s;
                let mut pb = PathBuilder::new();
                pb.move_to(l + rad, top);
                pb.line_to(r - rad, top);
                pb.quad_to(r, top, r, top + rad);
                pb.line_to(r, bot - rad);
                pb.quad_to(r, bot, r - rad, bot);
                pb.line_to(l + rad, bot);
                pb.quad_to(l, bot, l, bot - rad);
                pb.line_to(l, top + rad);
                pb.quad_to(l, top, l + rad, top);
                pb.close();
                if let Some(path) = pb.finish() {
                    if active {
                        let (color, opacity) = button_fill(*button, key.pressed == Some(*button));
                        pixmap.fill_path(
                            &path,
                            &paint(color, opacity),
                            FillRule::Winding,
                            Transform::identity(),
                            None,
                        );
                    }
                    let stroke = Stroke {
                        width: s.max(1.0),
                        line_join: LineJoin::Round,
                        ..Stroke::default()
                    };
                    pixmap.stroke_path(
                        &path,
                        &paint(line, palette.line_strong_opacity as f32),
                        &stroke,
                        Transform::identity(),
                        None,
                    );
                }
            } else {
                if active {
                    let (color, opacity) = match (button, key.pressed == Some(*button)) {
                        (Button::Close, _) => (palette.red, 1.0),
                        (_, true) => (palette.text, 0.16),
                        (_, false) => (palette.text, 0.09),
                    };
                    pixmap.fill_rect(area, &paint(color, opacity), Transform::identity(), None);
                }
                if let Some(slant) = slant {
                    let lean = size * slant / 2.0;
                    let mut pb = PathBuilder::new();
                    let (l, r, top, bot) = (
                        cx - size / 2.0,
                        cx + size / 2.0,
                        cy - size / 2.0,
                        cy + size / 2.0,
                    );
                    pb.move_to(l + lean, top);
                    pb.line_to(r + lean, top);
                    pb.line_to(r - lean, bot);
                    pb.line_to(l - lean, bot);
                    pb.close();
                    if let Some(path) = pb.finish() {
                        let stroke = Stroke {
                            width: s.max(1.0),
                            line_join: LineJoin::Round,
                            ..Stroke::default()
                        };
                        pixmap.stroke_path(
                            &path,
                            &paint(line, palette.line_strong_opacity as f32),
                            &stroke,
                            Transform::identity(),
                            None,
                        );
                    }
                }
            }
            let color = if active && *button == Button::Close {
                palette.text
            } else {
                icon_color
            };
            draw_icon(&mut pixmap, *button, key.maximized, area, s, color);
        }

        // --- a line between the title bar and the window's contents (your
        // request after Milestone 10), in the window outline's colour (your
        // request, 2026-12-08): the accent when focused, the outline's
        // own colour when not. The same when maximized (your request), so
        // it matches the lines inside apps such as Nexus.
        {
            let (color, opacity) = if key.focused {
                (palette.accent, 1.0)
            } else {
                (
                    palette
                        .line
                        .unwrap_or(meridian_config::Color::new(255, 255, 255)),
                    palette.line_strong_opacity as f32,
                )
            };
            // One pixel, as in your theme pictures (D95).
            let line = s.round().max(1.0);
            let left = border as f32 * s;
            if let Some(area) = Rect::from_xywh(left, h as f32 - line, w as f32 - 2.0 * left, line)
            {
                pixmap.fill_rect(area, &paint(color, opacity), Transform::identity(), None);
            }
        }

        // --- Send to desktop
        let sx = send_to_x(
            key.width,
            border,
            key.inset,
            key.minimize_only,
            key.rtl,
            key.layout,
        ) as f32;
        if key.send_to {
            let area = Rect::from_xywh(sx * s, 0.0, BUTTON_W as f32 * s, title_h as f32 * s)?;
            let button = Button::SendTo;
            let active = key.hover == Some(button) || key.pressed == Some(button);
            if active {
                let opacity = if key.pressed == Some(button) {
                    0.16
                } else {
                    0.09
                };
                pixmap.fill_rect(
                    area,
                    &paint(palette.text, opacity),
                    Transform::identity(),
                    None,
                );
            }
            draw_icon(&mut pixmap, button, key.maximized, area, s, send_color);
        }

        // --- title text: strictly clamped away from window buttons and Send to desktop.
        let pad = TITLE_PAD + key.inset as f32;
        let btns_span = buttons_span(border, key.inset, key.minimize_only) as f32;
        let mut left_limit = border as f32 + pad;
        let mut right_limit = bar_w - border as f32 - pad;
        if btns_left {
            left_limit = left_limit.max(btns_span + 8.0);
        } else {
            right_limit = right_limit.min(bar_w - btns_span - 8.0);
        }
        if key.send_to {
            match key.layout.send_to_pos {
                TitlePos::Left => left_limit = left_limit.max(sx + BUTTON_W as f32 + 8.0),
                TitlePos::Right => right_limit = right_limit.min(sx - 8.0),
                TitlePos::Center => {}
            }
        }
        let effective_pos = if key.rtl {
            match key.layout.title_pos {
                TitlePos::Left => TitlePos::Right,
                TitlePos::Right => TitlePos::Left,
                TitlePos::Center => TitlePos::Center,
            }
        } else {
            key.layout.title_pos
        };
        let (zone_start, zone_end, align) =
            if key.send_to && key.layout.send_to_pos == TitlePos::Center {
                let c_left = (sx - 8.0).min(right_limit);
                let c_right = (sx + BUTTON_W as f32 + 8.0).max(left_limit);
                match effective_pos {
                    TitlePos::Left => (left_limit, c_left, TitlePos::Left),
                    TitlePos::Right => (c_right, right_limit, TitlePos::Right),
                    TitlePos::Center => {
                        if (c_left - left_limit) >= (right_limit - c_right) {
                            (left_limit, c_left, TitlePos::Right)
                        } else {
                            (c_right, right_limit, TitlePos::Left)
                        }
                    }
                }
            } else {
                (left_limit, right_limit, effective_pos)
            };
        let text_w = (zone_end - zone_start).max(0.0);
        if text_w > 8.0 && !key.title.is_empty() {
            let metrics = Metrics::new(TITLE_FONT * s, TITLE_FONT * 1.4 * s);
            // The theme's own font (D88), or the standard one.
            let family = match tokens
                .dark
                .style
                .title_font
                .as_deref()
                .or(tokens.dark.style.font.as_deref())
            {
                Some(name) => Family::Name(name),
                None => Family::SansSerif,
            };
            // The theme's letter spacing and weight (D95: Army Green,
            // Industrial and Mecha Cockpit spaced out, Mecha Cockpit and
            // Strawberry Ribbon bold).
            let style = &tokens.dark.style;
            let weight = match style.title_weight.as_deref() {
                Some("bold") => Weight::BOLD,
                Some("semibold") => Weight::SEMIBOLD,
                _ if key.focused => Weight::MEDIUM,
                _ => Weight::NORMAL,
            };
            let attrs = Attrs::new()
                .family(family)
                .weight(weight)
                .letter_spacing(style.title_spacing.unwrap_or(0.0) as f32);
            let shown = fit_text(&mut self.fonts, metrics, &attrs, &key.title, text_w * s);
            let mut buffer = Buffer::new(&mut self.fonts, metrics);
            buffer.set_wrap(&mut self.fonts, Wrap::None);
            buffer.set_size(&mut self.fonts, None, Some(title_h as f32 * s));
            buffer.set_text(&mut self.fonts, &shown, &attrs, Shaping::Advanced, None);
            buffer.shape_until_scroll(&mut self.fonts, false);

            // Measure the line to align it (start of the bar in either
            // direction) and centre it vertically. The capital letters are
            // centred, not the whole line: the line also has room below
            // for letters like g and y, which made titles without them
            // (and all-capitals themes) sit high.
            let fonts = &mut self.fonts;
            let (line_w, baseline, cap_h) = buffer
                .layout_runs()
                .next()
                .map(|run| {
                    let cap = run
                        .glyphs
                        .first()
                        .and_then(|g| fonts.get_font(g.font_id, g.font_weight))
                        .map(|f| {
                            let m = f.as_swash().metrics(&[]);
                            m.cap_height / f32::from(m.units_per_em.max(1)) * TITLE_FONT * s
                        })
                        .filter(|c| *c > 0.0)
                        .unwrap_or(TITLE_FONT * 0.7 * s);
                    (run.line_w, run.line_y, cap)
                })
                .unwrap_or((0.0, TITLE_FONT * s, TITLE_FONT * 0.7 * s));
            let x0 = match align {
                TitlePos::Left => zone_start * s,
                TitlePos::Right => zone_end * s - line_w,
                TitlePos::Center => ((bar_w * s - line_w) / 2.0)
                    .clamp(zone_start * s, (zone_end * s - line_w).max(zone_start * s)),
            };
            // The baseline goes half a capital's height below the bar's
            // middle.
            let y0 = ((title_h as f32 * s + cap_h) / 2.0 - baseline).round();
            let base = text_color;
            let width = pixmap.width() as i32;
            let height = pixmap.height() as i32;
            let data = pixmap.data_mut();
            buffer.draw(
                &mut self.fonts,
                &mut self.glyphs,
                TextColor::rgb(base.r, base.g, base.b),
                |gx, gy, gw, gh, color| {
                    // Each call paints a small rectangle of one coverage
                    // value (most often a single pixel).
                    let a = u32::from(color.a());
                    if a == 0 {
                        return;
                    }
                    for yy in 0..gh as i32 {
                        for xx in 0..gw as i32 {
                            let px = x0 as i32 + gx + xx;
                            let py = y0 as i32 + gy + yy;
                            if px < 0 || py < 0 || px >= width || py >= height {
                                continue;
                            }
                            blend(data, (py * width + px) as usize, color, a);
                        }
                    }
                },
            );
        }

        Some((pixmap.take(), w, h))
    }
}

impl Default for TitleRenderer {
    fn default() -> Self {
        Self::new()
    }
}

/// The width of `text` on one line, in pixels.
fn measure(fonts: &mut FontSystem, metrics: Metrics, attrs: &Attrs, text: &str) -> f32 {
    let mut buffer = Buffer::new(fonts, metrics);
    buffer.set_wrap(fonts, Wrap::None);
    buffer.set_size(fonts, None, None);
    buffer.set_text(fonts, text, attrs, Shaping::Advanced, None);
    buffer.shape_until_scroll(fonts, false);
    buffer
        .layout_runs()
        .map(|run| run.line_w)
        .fold(0.0, f32::max)
}

/// The title as it fits in `width`: whole, or cut at a character boundary
/// and ended with "…" (blueprint section 3, rule 3: truncate, never wrap
/// letter by letter). Finds the longest fitting start by halving the range.
fn fit_text(
    fonts: &mut FontSystem,
    metrics: Metrics,
    attrs: &Attrs,
    text: &str,
    width: f32,
) -> String {
    if measure(fonts, metrics, attrs, text) <= width {
        return text.to_owned();
    }
    let cuts: Vec<usize> = text.char_indices().map(|(i, _)| i).collect();
    let (mut lo, mut hi) = (0usize, cuts.len());
    while lo < hi {
        let mid = (lo + hi).div_ceil(2);
        let candidate = format!("{}…", text[..cuts[mid.min(cuts.len() - 1)]].trim_end());
        if measure(fonts, metrics, attrs, &candidate) <= width {
            lo = mid;
        } else {
            hi = mid - 1;
        }
    }
    let end = cuts.get(lo).copied().unwrap_or(0);
    format!("{}…", text[..end].trim_end())
}

/// Paints one text pixel over what is already there (premultiplied "over").
fn blend(data: &mut [u8], index: usize, color: TextColor, a: u32) {
    let i = index * 4;
    if i + 3 >= data.len() {
        return;
    }
    let src = [
        u32::from(color.r()) * a / 255,
        u32::from(color.g()) * a / 255,
        u32::from(color.b()) * a / 255,
        a,
    ];
    for c in 0..4 {
        let dst = u32::from(data[i + c]);
        data[i + c] = (src[c] + dst * (255 - a) / 255).min(255) as u8;
    }
}

fn paint(color: Color, opacity: f32) -> Paint<'static> {
    let mut paint = Paint::default();
    paint.set_color_rgba8(color.r, color.g, color.b, (opacity * 255.0).round() as u8);
    paint.anti_alias = true;
    paint
}

/// The three title bar symbols, drawn as outlines with rounded ends and
/// corners like all Meridian interface symbols (blueprint section 3).
fn draw_icon(
    pixmap: &mut Pixmap,
    button: Button,
    maximized: bool,
    area: Rect,
    s: f32,
    color: Color,
) {
    let size = ICON_SIZE * s;
    let cx = area.x() + area.width() / 2.0;
    let cy = area.y() + area.height() / 2.0;
    let (l, t, r, b) = (
        cx - size / 2.0,
        cy - size / 2.0,
        cx + size / 2.0,
        cy + size / 2.0,
    );
    let mut pb = PathBuilder::new();
    match button {
        Button::Close => {
            pb.move_to(l, t);
            pb.line_to(r, b);
            pb.move_to(r, t);
            pb.line_to(l, b);
        }
        Button::Minimize => {
            pb.move_to(l, cy);
            pb.line_to(r, cy);
        }
        Button::Maximize if maximized => {
            // "Restore size": two overlapping squares.
            let off = 2.5 * s;
            rounded_rect(&mut pb, l, t + off, r - off, b, 1.5 * s);
            pb.move_to(l + off, t + off);
            pb.line_to(l + off, t);
            pb.line_to(r, t);
            pb.line_to(r, b - off);
            pb.line_to(r - off, b - off);
        }
        Button::Maximize => rounded_rect(&mut pb, l, t, r, b, 1.5 * s),
        Button::SendTo => {
            // An arrow going into a bracket on the right, as in your theme
            // pictures (D95).
            let wide = size * 1.35;
            let (l, r) = (cx - wide / 2.0, cx + wide / 2.0);
            let bracket = r - 3.5 * s;
            pb.move_to(bracket, t);
            pb.line_to(r, t);
            pb.line_to(r, b);
            pb.line_to(bracket, b);
            let tip = r - 4.0 * s;
            pb.move_to(l, cy);
            pb.line_to(tip, cy);
            pb.move_to(tip - 3.0 * s, cy - 3.0 * s);
            pb.line_to(tip, cy);
            pb.line_to(tip - 3.0 * s, cy + 3.0 * s);
        }
    }
    let Some(path) = pb.finish() else { return };
    let stroke = Stroke {
        width: ICON_STROKE * s,
        line_cap: LineCap::Round,
        line_join: LineJoin::Round,
        ..Stroke::default()
    };
    pixmap.stroke_path(
        &path,
        &paint(color, 1.0),
        &stroke,
        Transform::identity(),
        None,
    );
}

fn rounded_rect(pb: &mut PathBuilder, l: f32, t: f32, r: f32, b: f32, radius: f32) {
    pb.move_to(l + radius, t);
    pb.line_to(r - radius, t);
    pb.quad_to(r, t, r, t + radius);
    pb.line_to(r, b - radius);
    pb.quad_to(r, b, r - radius, b);
    pb.line_to(l + radius, b);
    pb.quad_to(l, b, l, b - radius);
    pb.line_to(l, t + radius);
    pb.quad_to(l, t, l + radius, t);
    pb.close();
}
