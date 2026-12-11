//! The wallpaper picture (decision D34): the chosen picture, sized to fill
//! each screen, loaded on a background thread so the screen never waits.
//! While it loads, or if it cannot be read, the plain grey is drawn.

use std::collections::{HashMap, HashSet};
use std::path::{Path, PathBuf};

use meridian_config::appearance::Wallpaper;
use smithay::backend::allocator::Fourcc;
use smithay::backend::renderer::element::memory::MemoryRenderBuffer;
use smithay::reexports::calloop::{channel, LoopHandle};
use smithay::utils::Transform;
use tracing::warn;

use crate::state::Meridian;

/// Largest picture file read (a person's own picture).
const MAX_FILE: u64 = 64 * 1024 * 1024;
/// Largest picture side accepted.
const MAX_SIDE: u32 = 16_384;

/// A picture for one screen size.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct WallKey {
    pub file: PathBuf,
    pub width: i32,
    pub height: i32,
}

/// A loaded picture and its small blurred copy (pixels, width, height).
type Loaded = (Vec<u8>, (Vec<u8>, i32, i32));

/// The blurred copy is this many times smaller than the screen: blurring
/// a small picture is quick, and the GPU smooths it when stretching.
pub const BLUR_SHRINK: u32 = 8;
/// Blur passes at the small size; three box blurs look like a soft
/// Gaussian blur (about 24 screen pixels).
const BLUR_RADIUS: u32 = 2;
const BLUR_PASSES: u32 = 3;

/// A small blurred copy of an RGBA picture `w` × `h`: shrunk by
/// [`BLUR_SHRINK`] (each small pixel the average of its block), then
/// softened. Returns the pixels and the small size.
pub fn blurred(px: &[u8], w: u32, h: u32) -> (Vec<u8>, u32, u32) {
    let (sw, sh) = ((w / BLUR_SHRINK).max(1), (h / BLUR_SHRINK).max(1));
    let mut small = vec![0f32; (sw * sh * 4) as usize];
    for sy in 0..sh {
        for sx in 0..sw {
            let mut sum = [0f32; 4];
            let mut n = 0f32;
            for y in sy * BLUR_SHRINK..((sy + 1) * BLUR_SHRINK).min(h) {
                for x in sx * BLUR_SHRINK..((sx + 1) * BLUR_SHRINK).min(w) {
                    let i = ((y * w + x) * 4) as usize;
                    if let Some(p) = px.get(i..i + 4) {
                        for c in 0..4 {
                            sum[c] += f32::from(p[c]);
                        }
                        n += 1.0;
                    }
                }
            }
            let o = ((sy * sw + sx) * 4) as usize;
            for c in 0..4 {
                small[o + c] = sum[c] / n.max(1.0);
            }
        }
    }
    // Box blur across, then down, a few times. Edges repeat their pixel.
    let mut tmp = small.clone();
    for _ in 0..BLUR_PASSES {
        for (horizontal, from_tmp) in [(true, false), (false, true)] {
            let (src, dst) = if from_tmp {
                (&tmp, &mut small)
            } else {
                (&small, &mut tmp)
            };
            for y in 0..sh as i64 {
                for x in 0..sw as i64 {
                    let mut sum = [0f32; 4];
                    let r = i64::from(BLUR_RADIUS);
                    for k in -r..=r {
                        let (xx, yy) = if horizontal {
                            ((x + k).clamp(0, sw as i64 - 1), y)
                        } else {
                            (x, (y + k).clamp(0, sh as i64 - 1))
                        };
                        let i = ((yy * sw as i64 + xx) * 4) as usize;
                        for c in 0..4 {
                            sum[c] += src[i + c];
                        }
                    }
                    let o = ((y * sw as i64 + x) * 4) as usize;
                    for c in 0..4 {
                        dst[o + c] = sum[c] / (2 * r + 1) as f32;
                    }
                }
            }
        }
    }
    let out = small.iter().map(|v| v.round().clamp(0.0, 255.0) as u8).collect();
    (out, sw, sh)
}

#[derive(Debug, Default)]
pub struct Wallpapers {
    pub choice: Option<Wallpaper>,
    pub ready: HashMap<WallKey, MemoryRenderBuffer>,
    /// A small blurred copy of each picture, drawn behind see-through
    /// windows (stage 3 of D88), with its size in pixels.
    pub blurred: HashMap<WallKey, (MemoryRenderBuffer, (i32, i32))>,
    /// Asked for while drawing; loaded after the frame.
    pub wanted: Vec<WallKey>,
    loading: HashSet<WallKey>,
    failed: HashSet<WallKey>,
    sender: Option<channel::Sender<(WallKey, Option<Loaded>)>>,
}

impl Wallpapers {
    /// The picture for a screen of this many pixels, if one is chosen.
    pub fn key_for(&self, width: i32, height: i32) -> Option<WallKey> {
        let file = self.choice.as_ref()?.file_for(width, height)?;
        Some(WallKey {
            file,
            width,
            height,
        })
    }

    /// A new choice: forget pictures of the old one.
    pub fn choose(&mut self, choice: Wallpaper) {
        if self.choice.as_ref() != Some(&choice) {
            self.choice = Some(choice);
            self.ready.clear();
            self.blurred.clear();
            self.failed.clear();
        }
    }
}

/// Reads a picture and scales it to cover `width` × `height` (cropping the
/// overflow, centred). RGBA bytes.
pub fn load(path: &Path, width: i32, height: i32) -> Option<Vec<u8>> {
    let meta = std::fs::metadata(path).ok()?;
    if !meta.is_file() || meta.len() > MAX_FILE {
        return None;
    }
    let reader = image::ImageReader::open(path)
        .ok()?
        .with_guessed_format()
        .ok()?;
    let (w, h) = reader.into_dimensions().ok()?;
    if w == 0 || h == 0 || w > MAX_SIDE || h > MAX_SIDE {
        return None;
    }
    let picture = image::ImageReader::open(path)
        .ok()?
        .with_guessed_format()
        .ok()?
        .decode()
        .ok()?;
    let (tw, th) = (u32::try_from(width).ok()?, u32::try_from(height).ok()?);
    let filled = if (w, h) == (tw, th) {
        picture
    } else {
        picture.resize_to_fill(tw, th, image::imageops::FilterType::Triangle)
    };
    Some(filled.to_rgba8().into_raw())
}

/// Starts the loader: results come back to the main loop.
pub fn start(handle: &LoopHandle<'static, Meridian>, state: &mut Meridian) {
    let (sender, receiver) = channel::channel::<(WallKey, Option<Loaded>)>();
    let inserted = handle.insert_source(receiver, |event, _, state| {
        if let channel::Event::Msg((key, pixels)) = event {
            let w = &mut state.wallpaper;
            w.loading.remove(&key);
            match pixels {
                Some((px, (small, sw, sh))) => {
                    let buffer = MemoryRenderBuffer::from_slice(
                        &px,
                        Fourcc::Abgr8888,
                        (key.width, key.height),
                        1,
                        Transform::Normal,
                        None,
                    );
                    let soft = MemoryRenderBuffer::from_slice(
                        &small,
                        Fourcc::Abgr8888,
                        (sw, sh),
                        1,
                        Transform::Normal,
                        None,
                    );
                    w.blurred.insert(key.clone(), (soft, (sw, sh)));
                    w.ready.insert(key, buffer);
                }
                None => {
                    warn!(file = %key.file.display(), "wallpaper could not be read; showing the grey");
                    w.failed.insert(key);
                }
            }
            state.queue_redraw();
        }
    });
    match inserted {
        Ok(_) => state.wallpaper.sender = Some(sender),
        Err(err) => warn!("wallpaper pictures disabled: {err}"),
    }
    state
        .wallpaper
        .choose(meridian_config::appearance::Appearance::load(true).wallpaper);
}

/// After a frame: starts loading the pictures it asked for.
pub fn load_wanted(state: &mut Meridian) {
    let w = &mut state.wallpaper;
    let wanted = std::mem::take(&mut w.wanted);
    for key in wanted {
        if w.ready.contains_key(&key) || w.loading.contains(&key) || w.failed.contains(&key) {
            continue;
        }
        let Some(sender) = w.sender.clone() else {
            return;
        };
        w.loading.insert(key.clone());
        let started = std::thread::Builder::new()
            .name("wallpaper".into())
            .spawn(move || {
                let pixels = load(&key.file, key.width, key.height).map(|px| {
                    let (w, h) = (key.width.max(1) as u32, key.height.max(1) as u32);
                    let (small, sw, sh) = blurred(&px, w, h);
                    (px, (small, sw as i32, sh as i32))
                });
                let _ = sender.send((key, pixels));
            });
        if let Err(err) = started {
            warn!("wallpaper: {err}");
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_blurred_copy_is_small_and_soft() {
        // Left half black, right half white, 64 × 16.
        let (w, h) = (64u32, 16u32);
        let mut px = Vec::new();
        for _y in 0..h {
            for x in 0..w {
                let v = if x < w / 2 { 0 } else { 255 };
                px.extend_from_slice(&[v, v, v, 255]);
            }
        }
        let (small, sw, sh) = blurred(&px, w, h);
        assert_eq!((sw, sh), (8, 2));
        assert_eq!(small.len(), 8 * 2 * 4);
        // The edges stay dark and light; the middle is in between.
        assert!(small[0] < 40 && small[(7 * 4) as usize] > 215);
        let middle = small[(3 * 4) as usize];
        assert!(middle > 40 && middle < 215, "{middle}");
        // Fully opaque stays opaque.
        assert!(small.chunks(4).all(|p| p[3] == 255));
    }

    #[test]
    fn pictures_are_scaled_to_cover_the_screen() {
        let dir = std::env::temp_dir().join(format!("meridian-wall-{}", std::process::id()));
        let _ = std::fs::create_dir_all(&dir);
        // A 40×10 picture: left half red, right half blue.
        let mut img = image::RgbImage::new(40, 10);
        for (x, _, p) in img.enumerate_pixels_mut() {
            *p = if x < 20 {
                image::Rgb([255, 0, 0])
            } else {
                image::Rgb([0, 0, 255])
            };
        }
        let path = dir.join("wide.png");
        assert!(img.save(&path).is_ok());
        // Onto a 16×16 screen: cropped at the sides, the middle kept.
        let px = load(&path, 16, 16).unwrap_or_default();
        assert_eq!(px.len(), 16 * 16 * 4);
        let at = |x: usize, y: usize| px[(y * 16 + x) * 4..(y * 16 + x) * 4 + 4].to_vec();
        assert_eq!(at(0, 8)[0], 255); // red on the left
        assert_eq!(at(15, 8)[2], 255); // blue on the right
        assert_eq!(at(0, 0)[3], 255); // opaque
                                      // Not a picture: nothing.
        let text = dir.join("x.png");
        assert!(std::fs::write(&text, "hello").is_ok());
        assert!(load(&text, 16, 16).is_none());
        assert!(load(&dir.join("missing.jpg"), 16, 16).is_none());
        let _ = std::fs::remove_dir_all(&dir);
    }
}
