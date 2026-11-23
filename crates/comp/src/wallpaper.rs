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

#[derive(Debug, Default)]
pub struct Wallpapers {
    pub choice: Option<Wallpaper>,
    pub ready: HashMap<WallKey, MemoryRenderBuffer>,
    /// Asked for while drawing; loaded after the frame.
    pub wanted: Vec<WallKey>,
    loading: HashSet<WallKey>,
    failed: HashSet<WallKey>,
    sender: Option<channel::Sender<(WallKey, Option<Vec<u8>>)>>,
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
    let (sender, receiver) = channel::channel::<(WallKey, Option<Vec<u8>>)>();
    let inserted = handle.insert_source(receiver, |event, _, state| {
        if let channel::Event::Msg((key, pixels)) = event {
            let w = &mut state.wallpaper;
            w.loading.remove(&key);
            match pixels {
                Some(px) => {
                    let buffer = MemoryRenderBuffer::from_slice(
                        &px,
                        Fourcc::Abgr8888,
                        (key.width, key.height),
                        1,
                        Transform::Normal,
                        None,
                    );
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
                let pixels = load(&key.file, key.width, key.height);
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
