//! Generated images: the wallpaper and the few flat images the boot menu and
//! installer need. Generating them from the design tokens means no image can
//! drift away from the token file.

use std::fs::File;
use std::io::BufWriter;
use std::path::Path;

use anyhow::{Context, Result};
use meridian_config::Color;

/// A picture in memory: `width * height` pixels, 4 bytes each (red, green,
/// blue, opacity).
pub struct Image {
    width: u32,
    height: u32,
    pixels: Vec<u8>,
}

impl Image {
    /// The wallpaper: lighter in the middle, gently darker toward the corners.
    pub fn radial(width: u32, height: u32, center: Color, edge: Color) -> Self {
        let (cx, cy) = (f64::from(width) / 2.0, f64::from(height) / 2.0);
        let corner_distance = (cx * cx + cy * cy).sqrt();
        let mut pixels = Vec::with_capacity(width as usize * height as usize * 4);
        for y in 0..height {
            for x in 0..width {
                let (dx, dy) = (f64::from(x) + 0.5 - cx, f64::from(y) + 0.5 - cy);
                let t = (dx * dx + dy * dy).sqrt() / corner_distance;
                // "Smoothstep" eases in and out so there is no visible ring.
                let eased = t * t * (3.0 - 2.0 * t);
                let rgb = center.mix(edge, eased);
                // The two greys are only about 20 steps apart, which would show
                // as stripes. Adding less than one step of noise before
                // rounding ("dithering") hides them.
                let noise = noise(x, y) - 0.5;
                pixels.extend(rgb.map(|channel| (channel + noise).round().clamp(0.0, 255.0) as u8));
                pixels.push(255);
            }
        }
        Self {
            width,
            height,
            pixels,
        }
    }

    /// A single flat color, with an opacity from 0 (clear) to 255 (solid).
    pub fn solid(width: u32, height: u32, color: Color, opacity: u8) -> Self {
        let pixel = [color.r, color.g, color.b, opacity];
        Self {
            width,
            height,
            pixels: pixel.repeat(width as usize * height as usize),
        }
    }

    /// A filled square with rounded corners on a clear background.
    pub fn rounded_square(size: u32, radius: f64, color: Color) -> Self {
        let mut pixels = Vec::with_capacity(size as usize * size as usize * 4);
        let side = f64::from(size);
        for y in 0..size {
            for x in 0..size {
                let (px, py) = (f64::from(x) + 0.5, f64::from(y) + 0.5);
                // Distance from the pixel to the rounded shape's edge.
                let qx = (px - side / 2.0).abs() - (side / 2.0 - radius);
                let qy = (py - side / 2.0).abs() - (side / 2.0 - radius);
                let outside = (qx.max(0.0).powi(2) + qy.max(0.0).powi(2)).sqrt() - radius;
                // Half a pixel of fade gives a smooth, not jagged, edge.
                let coverage = (0.5 - outside).clamp(0.0, 1.0);
                pixels.extend([color.r, color.g, color.b, (coverage * 255.0).round() as u8]);
            }
        }
        Self {
            width: size,
            height: size,
            pixels,
        }
    }

    /// The Amana logo (your design, after Milestone 14) from its white
    /// mask (`theme/logo/*.png`, opacity only), coloured with a diagonal
    /// gradient through `colors` (top left to bottom right). With `block`
    /// above 1 it is drawn in square pixels of that size, solid or clear, for
    /// the pixel-style boot screen.
    pub fn logo(mask: &Path, colors: [Color; 3], block: u32) -> Result<Self> {
        let m = image::open(mask)
            .with_context(|| format!("reading {}", mask.display()))?
            .to_luma_alpha8();
        let (width, height) = m.dimensions();
        let block = block.max(1);
        let (w, h) = (f64::from(width), f64::from(height));
        let mut pixels = vec![0u8; width as usize * height as usize * 4];
        for by in (0..height).step_by(block as usize) {
            for bx in (0..width).step_by(block as usize) {
                let (x1, y1) = ((bx + block).min(width), (by + block).min(height));
                // How much of this block the logo covers.
                let mut sum = 0u32;
                for y in by..y1 {
                    for x in bx..x1 {
                        sum += u32::from(m.get_pixel(x, y)[1]);
                    }
                }
                let cover = f64::from(sum) / f64::from((x1 - bx) * (y1 - by)) / 255.0;
                let t = ((f64::from(bx) / w) + (f64::from(by) / h)) / 2.0;
                let rgb = if t < 0.5 {
                    colors[0].mix(colors[1], t * 2.0)
                } else {
                    colors[1].mix(colors[2], (t - 0.5) * 2.0)
                };
                for y in by..y1 {
                    for x in bx..x1 {
                        let alpha = if block > 1 {
                            // Pixel style: each block is on or off.
                            if cover >= 0.45 { 255 } else { 0 }
                        } else {
                            m.get_pixel(x, y)[1]
                        };
                        let i = (y as usize * width as usize + x as usize) * 4;
                        let c = rgb.map(|v| v.round().clamp(0.0, 255.0) as u8);
                        pixels[i..i + 4].copy_from_slice(&[c[0], c[1], c[2], alpha]);
                    }
                }
            }
        }
        Ok(Self {
            width,
            height,
            pixels,
        })
    }

    /// Writes the picture as a PNG file, creating folders as needed.
    pub fn save(&self, path: &Path) -> Result<()> {
        if let Some(parent) = path.parent() {
            std::fs::create_dir_all(parent)
                .with_context(|| format!("creating {}", parent.display()))?;
        }
        let file = File::create(path).with_context(|| format!("creating {}", path.display()))?;
        let mut encoder = png::Encoder::new(BufWriter::new(file), self.width, self.height);
        encoder.set_color(png::ColorType::Rgba);
        encoder.set_depth(png::BitDepth::Eight);
        let mut writer = encoder.write_header()?;
        writer.write_image_data(&self.pixels)?;
        writer.finish()?;
        Ok(())
    }

    #[cfg(test)]
    fn pixel(&self, x: u32, y: u32) -> [u8; 4] {
        let start = (y as usize * self.width as usize + x as usize) * 4;
        [
            self.pixels[start],
            self.pixels[start + 1],
            self.pixels[start + 2],
            self.pixels[start + 3],
        ]
    }
}

/// A repeatable pseudo-random number from 0.0 to 1.0 for a pixel position.
/// Repeatable matters: the same source must always build the same wallpaper.
fn noise(x: u32, y: u32) -> f64 {
    let mut h = x.wrapping_mul(0x9E37_79B1) ^ y.wrapping_mul(0x85EB_CA77);
    h ^= h >> 15;
    h = h.wrapping_mul(0x2C1B_3C6D);
    h ^= h >> 12;
    h = h.wrapping_mul(0x297A_2D39);
    h ^= h >> 15;
    f64::from(h) / f64::from(u32::MAX)
}

#[cfg(test)]
mod tests {

    #[test]
    fn the_logo_is_coloured_and_the_pixel_style_is_solid_or_clear() -> Result<()> {
        let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("..");
        let colors = [
            Color::new(0xB5, 0xD3, 0xFF),
            Color::new(0x5B, 0x9B, 0xFF),
            Color::new(0x8F, 0x86, 0xFF),
        ];
        let smooth = Image::logo(&root.join("theme/logo/amana-mark.png"), colors, 1)?;
        let pixel = Image::logo(&root.join("theme/logo/amana-logo.png"), colors, 3)?;
        assert!(smooth.pixels.chunks(4).any(|p| p[3] == 255));
        assert!(pixel.pixels.chunks(4).all(|p| p[3] == 0 || p[3] == 255));
        // Previews, when asked for.
        if let Ok(dir) = std::env::var("LOGO_PREVIEW") {
            smooth.save(&Path::new(&dir).join("mark.png"))?;
            pixel.save(&Path::new(&dir).join("splash.png"))?;
        }
        Ok(())
    }

    use super::*;

    const CENTER: Color = Color::new(0x62, 0x66, 0x6D);
    const EDGE: Color = Color::new(0x4E, 0x52, 0x58);

    fn close(pixel: [u8; 4], color: Color) -> bool {
        pixel[0].abs_diff(color.r) <= 1
            && pixel[1].abs_diff(color.g) <= 1
            && pixel[2].abs_diff(color.b) <= 1
    }

    #[test]
    fn wallpaper_is_lighter_in_the_middle() {
        let image = Image::radial(320, 180, CENTER, EDGE);
        assert!(close(image.pixel(160, 90), CENTER));
        assert!(close(image.pixel(0, 0), EDGE));
        assert!(close(image.pixel(319, 179), EDGE));
        assert_eq!(image.pixels.len(), 320 * 180 * 4);
    }

    #[test]
    fn wallpaper_never_leaves_its_two_greys() {
        let image = Image::radial(200, 120, CENTER, EDGE);
        for pixel in image.pixels.chunks_exact(4) {
            assert!(pixel[0] >= EDGE.r - 1 && pixel[0] <= CENTER.r + 1);
            assert_eq!(pixel[3], 255);
        }
    }

    #[test]
    fn wallpaper_is_repeatable() {
        let a = Image::radial(64, 64, CENTER, EDGE);
        let b = Image::radial(64, 64, CENTER, EDGE);
        assert_eq!(a.pixels, b.pixels);
    }

    #[test]
    fn rounded_square_has_clear_corners_and_solid_middle() {
        let image = Image::rounded_square(64, 14.0, CENTER);
        assert_eq!(image.pixel(0, 0)[3], 0);
        assert_eq!(image.pixel(63, 63)[3], 0);
        assert_eq!(image.pixel(32, 32)[3], 255);
        assert_eq!(image.pixel(32, 0)[3], 255);
    }
}
