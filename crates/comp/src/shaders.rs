//! Small GPU programs ("shaders") that draw window frames and the wallpaper.
//!
//! A pixel shader is a tiny program the graphics chip runs once for every
//! pixel of a rectangle, deciding its color. Drawing frames this way gives
//! exact 6 px rounded corners, a 1 px border, a 1 px accent ring and a soft
//! shadow at any screen scale, with no picture files.
//!
//! The shader text is GLSL ES 1.00 (the language OpenGL ES uses), not Rust;
//! it is data handed to the graphics driver.
//!
//! Lesson learned in testing: "medium precision" numbers on GPUs top out at
//! 65504, so squaring a distance of more than 255 pixels overflows. Both
//! programs ask for high precision and keep their arithmetic small.

use smithay::backend::renderer::gles::{
    GlesPixelProgram, GlesRenderer, GlesTexProgram, Uniform, UniformName, UniformType,
};

/// Draws one window frame: shadow, body, border and focus ring.
///
/// Colors are "premultiplied" (red, green and blue already multiplied by the
/// opacity), which is what the renderer expects.
const FRAME: &str = r#"
#ifdef GL_FRAGMENT_PRECISION_HIGH
precision highp float;
#else
precision mediump float;
#endif
varying vec2 v_coords;
uniform vec2 size;
uniform float alpha;
#if defined(DEBUG_FLAGS)
uniform float tint;
#endif

uniform vec4 u_rect;     // the frame inside this element: x, y, width, height
uniform float u_radius;  // corner radius
uniform vec4 u_fill;     // body color
uniform vec4 u_border;   // 1 px border just inside the edge
uniform vec4 u_ring;     // 1 px ring just outside the edge (focus outline)
uniform float u_shadow;  // shadow opacity, 0 for none
uniform vec4 u_shape;    // the theme's shape (D88): kind (0 round, 1 cut
                         // corners, 2 hand-drawn, 3 top corners only),
                         // cut size, border width,
                         // and 1 for a hard offset "ink" shadow
uniform vec4 u_ink;      // the ink shadow's colour
uniform float u_fill_h;  // the body is filled only this far down (blur
                         // themes fill just the title bar, D88)
uniform vec4 u_glow;     // a soft coloured glow around the window (D88)
uniform vec4 u_glow2;    // a second, tighter glow (Cyberpunk's cyan)
uniform float u_sheen;   // a 1 px light line inside the top edge (glass)
uniform vec4 u_title_fx; // the title bar's touch (D88): kind (1 a colour
                         // fading from the left, 2 diagonal stripes) and
                         // the title bar's height
uniform vec4 u_title_color; // its colour (premultiplied)

// Signed distance from p to a rounded box centred on 0 with half-size b:
// negative inside, positive outside, in pixels.
float rounded_box(vec2 p, vec2 b, float r) {
    vec2 q = abs(p) - b + vec2(r);
    return min(max(q.x, q.y), 0.0) + length(max(q, 0.0)) - r;
}

SHAPE_FUNCTION

// Paints `top` over `bottom`.
vec4 over(vec4 top, vec4 bottom) {
    return top + bottom * (1.0 - top.a);
}

void main() {
    vec2 pos = v_coords * size;
    vec2 half_size = u_rect.zw * 0.5;
    vec2 centre = u_rect.xy + half_size;
    float d = shape(pos - centre, half_size, u_radius, u_shape);

    vec4 color;
    if (u_shape.w > 1.5) {
        // Paper: two sheets peeking out below the window, each a little
        // narrower, with a thin edge, over the soft shadow.
        float ds = shape(pos - centre - vec2(0.0, 4.0), half_size, u_radius, u_shape);
        color = vec4(0.0, 0.0, 0.0, u_shadow * (1.0 - smoothstep(-6.0, 18.0, ds)));
        for (int k = 2; k >= 1; k--) {
            float fk = float(k);
            float dk = shape(pos - centre - vec2(0.0, 4.0 * fk), half_size - vec2(fk, 0.0), u_radius, u_shape);
            float sheet = clamp(0.5 - dk, 0.0, 1.0);
            float edge = sheet * clamp(dk + 1.5, 0.0, 1.0);
            color = over(vec4(u_fill.rgb / max(u_fill.a, 0.001), 1.0) * sheet, color);
            color = over(u_ink * edge, color);
        }
    } else if (u_shape.w > 0.5) {
        // Swiss Ink: a hard ink shadow, down and to the right.
        float di = shape(pos - centre - vec2(5.0, 6.0), half_size, u_radius, u_shape);
        color = u_ink * clamp(0.5 - di, 0.0, 1.0);
    } else {
        // Two-layer elevation: a tight contact shadow + a wide soft ambient shadow.
        float contact = u_shadow * 0.45 * (1.0 - smoothstep(-1.0, 5.0, d));
        float ds = shape(pos - centre - vec2(0.0, 6.0), half_size, u_radius, u_shape);
        float ambient = u_shadow * 0.85 * (1.0 - smoothstep(-4.0, 22.0, ds));
        color = vec4(0.0, 0.0, 0.0, clamp(contact + ambient, 0.0, 1.0));
    }
    // A coloured glow fading out from the edge (in front windows' only).
    float outside = clamp(d, 0.0, 1.0);
    color = over(u_glow * (1.0 - smoothstep(0.0, 22.0, d)) * outside, color);
    color = over(u_glow2 * (1.0 - smoothstep(0.0, 10.0, d)) * outside, color);
    // No shadow under the window itself (it would darken see-through apps).
    color *= outside;

    float inside = clamp(0.5 - d, 0.0, 1.0);
    float border_band = inside * clamp(d + max(u_shape.z, 1.0) + 0.5, 0.0, 1.0);
    float ring_band = clamp(d + 0.5, 0.0, 1.0) * clamp(1.5 - d, 0.0, 1.0);

    float filled = step(pos.y - u_rect.y, u_fill_h);
    color = over(u_fill * inside * filled, color);
    if (u_title_fx.x > 0.5) {
        float in_title = inside * step(pos.y - u_rect.y, u_title_fx.y);
        float amount;
        if (u_title_fx.x > 1.5) {
            // Milled metal: diagonal stripes 8 px wide.
            amount = step(8.0, mod(pos.x + pos.y, 16.0));
        } else {
            // A colour fading out from the left edge.
            amount = clamp(1.0 - (pos.x - u_rect.x) / (u_rect.z * 0.6), 0.0, 1.0);
        }
        color = over(u_title_color * amount * in_title, color);
    }
    color = over(u_border * border_band, color);
    color = over(u_ring * ring_band, color);
    // Glass: a crisp light line inside the top edge and a subtle inner rim.
    float bw = max(u_shape.z, 1.0);
    float top = pos.y - u_rect.y - bw;
    float sheen_band = inside * step(0.0, top) * step(top, 1.0);
    float inner_rim = inside * step(-(bw + 1.0), d) * step(d, -bw);
    color = over(vec4(u_sheen) * max(sheen_band, inner_rim * 0.35), color);

#if defined(DEBUG_FLAGS)
    if (tint == 1.0)
        color = vec4(0.0, 0.3, 0.0, 0.2) + color * 0.8;
#endif
    gl_FragColor = color * alpha;
}
"#;

/// The window shapes (D88), shared by the frame and the clip programs.
/// `p` is relative to the window's centre, `b` its half size.
const SHAPE: &str = r#"
float shape(vec2 p, vec2 b, float r, vec4 s) {
    if (s.x > 2.5) {
        // Only the top corners round (a title bar island).
        return rounded_box(p, b, p.y < 0.0 ? r : 0.0);
    }
    if (s.x > 1.5) {
        // Hand-drawn: each corner a different roundness, and edges that
        // wander by a fraction of a pixel, like a pen line.
        float rr = p.x < 0.0 ? (p.y < 0.0 ? 14.0 : 6.0) : (p.y < 0.0 ? 4.0 : 12.0);
        float wobble = 0.6 * sin(p.x * 0.045 + p.y * 0.031) + 0.4 * sin(p.y * 0.09);
        return rounded_box(p, b, rr) + wobble;
    }
    if (s.x > 0.5) {
        // Cut corners: a box with its four corners sliced off at 45 degrees.
        vec2 q = abs(p) - b;
        float box = min(max(q.x, q.y), 0.0) + length(max(q, 0.0));
        float cut = (q.x + q.y + s.y) * 0.70710678;
        return max(box, cut);
    }
    return rounded_box(p, b, r);
}
"#;

/// Cuts an app's picture to its window's shape (D88): pixels outside the
/// frame's corners are not drawn, so the bottom corners match the theme.
/// Smithay's own texture program, plus a mask.
const CLIP: &str = r#"
#version 100

//_DEFINES_

#if defined(EXTERNAL)
#extension GL_OES_EGL_image_external : require
#endif

#ifdef GL_FRAGMENT_PRECISION_HIGH
precision highp float;
#else
precision mediump float;
#endif
#if defined(EXTERNAL)
uniform samplerExternalOES tex;
#else
uniform sampler2D tex;
#endif

uniform float alpha;
varying vec2 v_coords;

#if defined(DEBUG_FLAGS)
uniform float tint;
#endif

uniform vec4 u_map;      // texture position to screen pixels: scale x, y, offset x, y
uniform vec4 u_rect;     // the window frame on screen: x, y, width, height
uniform float u_radius;
uniform vec4 u_shape;

float rounded_box(vec2 p, vec2 b, float r) {
    vec2 q = abs(p) - b + vec2(r);
    return min(max(q.x, q.y), 0.0) + length(max(q, 0.0)) - r;
}

SHAPE_FUNCTION

void main() {
    vec4 color = texture2D(tex, v_coords);

#if defined(NO_ALPHA)
    color = vec4(color.rgb, 1.0) * alpha;
#else
    color = color * alpha;
#endif

    vec2 pos = v_coords * u_map.xy + u_map.zw;
    vec2 half_size = u_rect.zw * 0.5;
    float d = shape(pos - u_rect.xy - half_size, half_size, u_radius, u_shape);
    // Inside the border only.
    color *= clamp(0.5 - (d + max(u_shape.z, 1.0)), 0.0, 1.0);

#if defined(DEBUG_FLAGS)
    if (tint == 1.0)
        color = vec4(0.0, 0.2, 0.0, 0.2) + color * 0.8;
#endif

    gl_FragColor = color;
}
"#;

/// Draws the wallpaper: plain soft grey, lighter in the middle (blueprint
/// section 3, "Wallpaper"), with a little noise ("dithering") so the gentle
/// gradient shows no stripes.
const WALLPAPER: &str = r#"
#ifdef GL_FRAGMENT_PRECISION_HIGH
precision highp float;
#else
precision mediump float;
#endif
varying vec2 v_coords;
uniform vec2 size;
uniform float alpha;
#if defined(DEBUG_FLAGS)
uniform float tint;
#endif

uniform vec3 u_center;
uniform vec3 u_edge;

float noise(vec2 p) {
    return fract(sin(dot(p, vec2(12.9898, 78.233))) * 43758.5453);
}

void main() {
    vec2 pos = v_coords * size;
    // Work in small units (the longer side is 1.0) so no value can overflow,
    // even on GPUs that only offer medium precision (largest value 65504).
    vec2 aspect = size / max(size.x, size.y);
    float t = length((v_coords - 0.5) * aspect) / length(0.5 * aspect);
    float eased = t * t * (3.0 - 2.0 * t);
    vec3 rgb = mix(u_center, u_edge, eased);
    rgb += (noise(pos) - 0.5) / 255.0;
    vec4 color = vec4(rgb, 1.0);
#if defined(DEBUG_FLAGS)
    if (tint == 1.0)
        color = vec4(0.0, 0.3, 0.0, 0.2) + color * 0.8;
#endif
    gl_FragColor = color * alpha;
}
"#;

/// The compiled programs. Compiled once per graphics device at start-up.
#[derive(Debug, Clone)]
pub struct Shaders {
    pub frame: GlesPixelProgram,
    pub wallpaper: GlesPixelProgram,
    /// Cuts apps' pictures to their window's shape (D88).
    pub clip: GlesTexProgram,
}

impl Shaders {
    pub fn compile(renderer: &mut GlesRenderer) -> anyhow::Result<Self> {
        let frame = renderer.compile_custom_pixel_shader(
            FRAME.replace("SHAPE_FUNCTION", SHAPE),
            &[
                UniformName::new("u_shape", UniformType::_4f),
                UniformName::new("u_ink", UniformType::_4f),
                UniformName::new("u_fill_h", UniformType::_1f),
                UniformName::new("u_glow", UniformType::_4f),
                UniformName::new("u_glow2", UniformType::_4f),
                UniformName::new("u_sheen", UniformType::_1f),
                UniformName::new("u_title_fx", UniformType::_4f),
                UniformName::new("u_title_color", UniformType::_4f),
                UniformName::new("u_rect", UniformType::_4f),
                UniformName::new("u_radius", UniformType::_1f),
                UniformName::new("u_fill", UniformType::_4f),
                UniformName::new("u_border", UniformType::_4f),
                UniformName::new("u_ring", UniformType::_4f),
                UniformName::new("u_shadow", UniformType::_1f),
            ],
        )?;
        let wallpaper = renderer.compile_custom_pixel_shader(
            WALLPAPER,
            &[
                UniformName::new("u_center", UniformType::_3f),
                UniformName::new("u_edge", UniformType::_3f),
            ],
        )?;
        let clip = renderer.compile_custom_texture_shader(
            CLIP.replace("SHAPE_FUNCTION", SHAPE),
            &[
                UniformName::new("u_map", UniformType::_4f),
                UniformName::new("u_rect", UniformType::_4f),
                UniformName::new("u_radius", UniformType::_1f),
                UniformName::new("u_shape", UniformType::_4f),
            ],
        )?;
        Ok(Self {
            frame,
            wallpaper,
            clip,
        })
    }
}

/// A color ready for a shader: premultiplied red, green, blue, opacity.
pub fn premultiplied(color: meridian_config::Color, opacity: f32) -> [f32; 4] {
    let c = |v: u8| f32::from(v) / 255.0 * opacity;
    [c(color.r), c(color.g), c(color.b), opacity]
}

/// The values the frame shader needs for one window.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct FrameLook {
    /// Frame position inside the shader element, and size.
    pub rect: [f32; 4],
    pub radius: f32,
    pub fill: [f32; 4],
    pub border: [f32; 4],
    pub ring: [f32; 4],
    pub shadow: f32,
    /// The theme's shape (D88): kind, cut size, border width, ink shadow.
    pub shape: [f32; 4],
    /// The ink shadow's colour (premultiplied).
    pub ink: [f32; 4],
    /// How far down the body is filled ([`FILL_ALL`]: all of it).
    pub fill_h: f32,
    /// Soft coloured glows around the window (premultiplied), and the
    /// strength of the light line inside the top edge (D88).
    pub glow: [f32; 4],
    pub glow2: [f32; 4],
    pub sheen: f32,
    /// The title bar's touch (kind, title height) and colour (D88).
    pub title_fx: [f32; 4],
    pub title_color: [f32; 4],
}

/// Fill the whole frame.
pub const FILL_ALL: f32 = 1.0e6;

/// A plain shape: rounded corners, 1 px border, soft shadow.
pub const PLAIN: [f32; 4] = [0.0, 0.0, 1.0, 0.0];

impl FrameLook {
    pub fn uniforms(&self) -> Vec<Uniform<'static>> {
        vec![
            Uniform::new("u_rect", self.rect),
            Uniform::new("u_radius", self.radius),
            Uniform::new("u_fill", self.fill),
            Uniform::new("u_border", self.border),
            Uniform::new("u_ring", self.ring),
            Uniform::new("u_shadow", self.shadow),
            Uniform::new("u_shape", self.shape),
            Uniform::new("u_ink", self.ink),
            Uniform::new("u_fill_h", self.fill_h),
            Uniform::new("u_glow", self.glow),
            Uniform::new("u_glow2", self.glow2),
            Uniform::new("u_sheen", self.sheen),
            Uniform::new("u_title_fx", self.title_fx),
            Uniform::new("u_title_color", self.title_color),
        ]
    }
}

pub fn wallpaper_uniforms(tokens: &meridian_config::Tokens) -> Vec<Uniform<'static>> {
    let rgb = |c: meridian_config::Color| {
        [
            f32::from(c.r) / 255.0,
            f32::from(c.g) / 255.0,
            f32::from(c.b) / 255.0,
        ]
    };
    vec![
        Uniform::new("u_center", rgb(tokens.wallpaper.center)),
        Uniform::new("u_edge", rgb(tokens.wallpaper.edge)),
    ]
}
