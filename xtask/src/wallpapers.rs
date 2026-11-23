//! Meridian's wallpapers (decision D34): Tide, Ridges, Aurora and Bloom,
//! drawn here when the image is built, at 1920×1080 and 3840×2160, plus a
//! small preview of each for Appearance Studio.
//!
//! Every picture is a formula of the position on the screen (`u` across,
//! `v` down, both 0 to 1), so both sizes are the same picture, just sharper.
//! A touch of noise ("dither") stops smooth gradients from showing bands.
//! These are original drawings: no photos, nothing downloaded.

use std::path::Path;

use anyhow::{Context, Result};

/// The wallpapers: file name and the name people see.
pub const WALLPAPERS: [(&str, &str); 4] = [
    ("tide", "Tide"),
    ("ridges", "Ridges"),
    ("aurora", "Aurora"),
    ("bloom", "Bloom"),
];

/// The sizes written, and the preview.
pub const SIZES: [(u32, u32); 2] = [(1920, 1080), (3840, 2160)];
pub const THUMB: (u32, u32) = (320, 180);

type Rgb = [f32; 3];

fn hex(h: u32) -> Rgb {
    [
        ((h >> 16) & 0xFF) as f32,
        ((h >> 8) & 0xFF) as f32,
        (h & 0xFF) as f32,
    ]
}

fn mix(a: Rgb, b: Rgb, t: f32) -> Rgb {
    let t = t.clamp(0.0, 1.0);
    [
        a[0] + (b[0] - a[0]) * t,
        a[1] + (b[1] - a[1]) * t,
        a[2] + (b[2] - a[2]) * t,
    ]
}

fn add(a: Rgb, b: Rgb, k: f32) -> Rgb {
    [a[0] + b[0] * k, a[1] + b[1] * k, a[2] + b[2] * k]
}

fn smoothstep(e0: f32, e1: f32, x: f32) -> f32 {
    let t = ((x - e0) / (e1 - e0)).clamp(0.0, 1.0);
    t * t * (3.0 - 2.0 * t)
}

/// A repeatable "random" number from 0 to 1 for a grid cell.
fn hash(x: u32, y: u32, seed: u32) -> f32 {
    let mut h = x
        .wrapping_mul(374_761_393)
        .wrapping_add(y.wrapping_mul(668_265_263))
        .wrapping_add(seed.wrapping_mul(2_147_483_647));
    h = (h ^ (h >> 13)).wrapping_mul(1_274_126_177);
    h ^= h >> 16;
    (h & 0x00FF_FFFF) as f32 / 16_777_216.0
}

const TAU: f32 = std::f32::consts::TAU;

/// A wavy line across the picture: the sum of a few sine waves.
fn wave(u: f32, parts: &[(f32, f32, f32)]) -> f32 {
    parts
        .iter()
        .map(|(amp, freq, phase)| amp * (TAU * (freq * u + phase)).sin())
        .sum()
}

/// One pixel of a wallpaper. `aa`: the width of one pixel in `v` units,
/// for smooth edges at any size.
fn paint(name: &str, u: f32, v: f32, aa: f32) -> Rgb {
    match name {
        "tide" => tide(u, v, aa),
        "ridges" => ridges(u, v, aa),
        "aurora" => aurora(u, v, aa),
        _ => bloom(u, v),
    }
}

/// Navy water: a deep sky and layered waves with soft glowing crests.
fn tide(u: f32, v: f32, aa: f32) -> Rgb {
    let mut c = mix(hex(0x07_11_24), hex(0x16_2D_57), v.powf(0.8));
    // A faint light from the top right.
    let glow = (-((u - 0.78).powi(2) * 3.0 + (v - 0.05).powi(2) * 6.0)).exp();
    c = add(c, hex(0x2A_4E_8A), glow * 0.35);
    let layers = [
        (0.50, 0x15_2E_59, [(0.030, 0.9, 0.10), (0.012, 2.3, 0.40)]),
        (0.61, 0x11_27_4D, [(0.034, 0.7, 0.55), (0.014, 2.0, 0.15)]),
        (0.72, 0x0D_20_42, [(0.036, 0.8, 0.30), (0.016, 1.7, 0.70)]),
        (0.84, 0x0A_19_36, [(0.032, 0.6, 0.85), (0.013, 2.6, 0.05)]),
    ];
    for (base, col, parts) in layers {
        let edge = base + wave(u, &parts);
        let inside = smoothstep(edge - aa, edge + aa, v);
        if inside > 0.0 {
            // Lighter just below the crest, deeper further down.
            let depth = ((v - edge) / 0.18).clamp(0.0, 1.0);
            let fill = mix(add(hex(col), hex(0x2A_4E_8A), 0.25), hex(col), depth);
            c = mix(c, fill, inside);
        }
        // The crest: a thin soft line of light.
        let d = (v - edge) / (aa * 3.0 + 0.002);
        // Brighter in places, as light catches the water.
        let shine = 0.12 + 0.16 * (0.5 + 0.5 * (TAU * (1.3 * u + base * 3.0)).sin());
        c = add(c, hex(0x6F_A3_FF), (-(d * d)).exp() * shine);
    }
    c
}

/// Dusk over layered mountains: a warm horizon, a low sun, hazy ridges.
fn ridges(u: f32, v: f32, aa: f32) -> Rgb {
    let mut c = if v < 0.62 {
        let t = v / 0.62;
        if t < 0.55 {
            mix(hex(0x1D_1A_3A), hex(0x5E_43_86), t / 0.55)
        } else {
            mix(hex(0x5E_43_86), hex(0xF0_9A_5E), (t - 0.55) / 0.45)
        }
    } else {
        hex(0xF0_9A_5E)
    };
    // The sun and its glow.
    let ds = ((u - 0.66) * 16.0 / 9.0).hypot(v - 0.56);
    c = add(c, hex(0xFF_C0_80), (-(ds * ds) * 40.0).exp() * 0.55);
    let disc = 1.0 - smoothstep(0.045 - aa, 0.045 + aa, ds);
    c = mix(c, hex(0xFF_E2_B5), disc);
    let layers = [
        (0.56, 0x8A_64_A6, 0.09, 0.0),
        (0.63, 0x6A_4C_8C, 0.10, 1.7),
        (0.71, 0x4A_37_6C, 0.10, 3.1),
        (0.80, 0x2E_24_4E, 0.09, 4.6),
        (0.90, 0x18_13_2E, 0.07, 5.9),
    ];
    for (i, (base, col, amp, ph)) in layers.into_iter().enumerate() {
        // Peaks: the absolute value of a sine gives sharp tops.
        let shape = 0.55 * (TAU * (1.3 * u + ph)).sin().abs()
            + 0.30 * (TAU * (3.1 * u + ph * 0.7)).sin()
            + 0.15 * (TAU * (7.3 * u + ph * 1.3)).sin();
        let edge = base - amp * shape;
        let inside = smoothstep(edge - aa, edge + aa, v);
        if inside > 0.0 {
            // Haze: the top of each ridge fades toward the sky colour.
            let haze = (1.0 - ((v - edge) / 0.035).clamp(0.0, 1.0)) * (0.22 - i as f32 * 0.04);
            let fill = mix(hex(col), hex(0xF0_9A_5E), haze.max(0.0));
            c = mix(c, fill, inside);
        }
    }
    c
}

/// Northern lights: curtains of colour over a starry sky and dark hills.
fn aurora(u: f32, v: f32, aa: f32) -> Rgb {
    let mut c = mix(hex(0x03_08_14), hex(0x0B_17_2E), v);
    // Stars, on a fixed grid so both sizes show the same sky.
    let (gx, gy) = ((u * 1920.0) as u32, (v * 1080.0) as u32);
    let s = hash(gx, gy, 7);
    if s > 0.9992 && v < 0.8 {
        c = mix(c, hex(0xE8_F0_FF), 0.4 + 0.6 * hash(gx, gy, 9));
    }
    let curtains = [
        (0.42, 0.10, 0.9, 0.0, 0x3B_E3_A8, 0x4F_8D_FF),
        (0.34, 0.08, 0.6, 1.9, 0x2F_D6_C2, 0x8B_5C_FF),
        (0.50, 0.07, 1.3, 3.7, 0x5B_F0_9C, 0x3F_7B_FF),
    ];
    for (yc, amp, freq, ph, low, high) in curtains {
        let centre = yc + amp * (TAU * (freq * u) + ph).sin() + 0.02 * (TAU * 3.0 * u + ph).sin();
        let d = v - centre;
        // A sharp lower edge, a long tail upward.
        let fall = if d > 0.0 {
            (-(d / 0.02).powi(2)).exp()
        } else {
            (-(d / 0.16).powi(2)).exp()
        };
        // Soft, uneven rays (not evenly spaced lines).
        let warp = 2.5 * (TAU * 1.7 * u + ph).sin();
        let streak = 0.80
            + 0.12 * (TAU * (17.0 * u + warp)).sin()
            + 0.08 * (TAU * (41.0 * u + 0.6 * warp + ph)).sin();
        let along = 0.5 + 0.5 * (TAU * (0.7 * u) + ph * 1.3).sin();
        let colour = mix(hex(low), hex(high), (-d / 0.16).clamp(0.0, 1.0));
        c = add(c, colour, fall * streak * (0.25 + 0.55 * along) * 0.55);
    }
    // Dark hills along the bottom.
    let edge = 0.88 + wave(u, &[(0.025, 0.8, 0.2), (0.012, 2.1, 0.6)]);
    c = mix(c, hex(0x02_05_0C), smoothstep(edge - aa, edge + aa, v));
    c
}

/// Soft glowing colours on navy.
fn bloom(u: f32, v: f32) -> Rgb {
    let mut c = mix(hex(0x0A_14_2A), hex(0x10_1E_3C), v);
    let orbs = [
        (0.22, 0.30, 0.34, 0x3A_6F_D8, 0.80),
        (0.74, 0.66, 0.38, 0x7A_4F_D8, 0.75),
        (0.55, 0.18, 0.24, 0x1F_A3_A3, 0.70),
        (0.88, 0.22, 0.20, 0xD8_5F_9C, 0.35),
        (0.40, 0.82, 0.28, 0x2F_55_B8, 0.55),
    ];
    for (cx, cy, r, col, k) in orbs {
        let d2 = ((u - cx) * 16.0 / 9.0).powi(2) + (v - cy).powi(2);
        let w = (-d2 / (r * r)).exp() * k;
        c = mix(c, hex(col), w);
    }
    // A gentle darkening toward the corners.
    let vig = ((u - 0.5) * 16.0 / 9.0).hypot(v - 0.5);
    mix(c, hex(0x05_0B_18), smoothstep(0.55, 1.2, vig) * 0.6)
}

/// Draws one wallpaper as RGB bytes.
pub fn render(name: &str, width: u32, height: u32) -> Vec<u8> {
    let aa = 1.0 / height as f32;
    let mut out = Vec::with_capacity((width * height * 3) as usize);
    for y in 0..height {
        let v = (y as f32 + 0.5) / height as f32;
        for x in 0..width {
            let u = (x as f32 + 0.5) / width as f32;
            let c = paint(name, u, v, aa);
            for (i, ch) in c.iter().enumerate() {
                // Dither: ±1 level of noise hides banding.
                let n = hash(x, y, i as u32 + 1) + hash(x, y, i as u32 + 11) - 1.0;
                out.push((ch + n).round().clamp(0.0, 255.0) as u8);
            }
        }
    }
    out
}

/// Writes every wallpaper and preview into `dir`:
/// `tide-1920x1080.jpg`, `tide-3840x2160.jpg`, `tide-thumb.jpg`, …
pub fn write_all(dir: &Path) -> Result<()> {
    std::fs::create_dir_all(dir).with_context(|| format!("creating {}", dir.display()))?;
    for (name, _) in WALLPAPERS {
        let mut sizes: Vec<(u32, u32, String)> = SIZES
            .iter()
            .map(|(w, h)| (*w, *h, format!("{name}-{w}x{h}.jpg")))
            .collect();
        sizes.push((THUMB.0, THUMB.1, format!("{name}-thumb.jpg")));
        for (w, h, file) in sizes {
            let pixels = render(name, w, h);
            let path = dir.join(&file);
            let out = std::fs::File::create(&path)
                .with_context(|| format!("writing {}", path.display()))?;
            let mut encoder = image::codecs::jpeg::JpegEncoder::new_with_quality(
                std::io::BufWriter::new(out),
                92,
            );
            encoder
                .encode(&pixels, w, h, image::ExtendedColorType::Rgb8)
                .with_context(|| format!("encoding {file}"))?;
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn both_sizes_are_the_same_picture() {
        // The same spot on a small and a large copy is nearly the same colour.
        for (name, _) in WALLPAPERS {
            let small = render(name, 64, 36);
            let large = render(name, 128, 72);
            let at = |px: &[u8], w: u32, x: u32, y: u32| {
                let i = ((y * w + x) * 3) as usize;
                [px[i], px[i + 1], px[i + 2]]
            };
            // A spot away from edges (centre of a 2×2 block in the large one).
            let a = at(&small, 64, 10, 8);
            let b = at(&large, 128, 21, 17);
            let diff: i32 = a
                .iter()
                .zip(b.iter())
                .map(|(p, q)| (i32::from(*p) - i32::from(*q)).abs())
                .sum();
            assert!(diff < 40, "{name}: {a:?} vs {b:?}");
        }
    }

    #[test]
    fn tide_is_navy() {
        let px = render("tide", 32, 18);
        let (r, g, b) = (px[0], px[1], px[2]);
        assert!(b > r && b > g && b < 120, "{r} {g} {b}");
    }
}
