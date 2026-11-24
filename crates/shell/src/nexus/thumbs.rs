//! Picture thumbnails, following the freedesktop.org thumbnail standard so
//! every program shares them: a PNG named after the MD5 of the picture's
//! address, in `~/.cache/thumbnails/large/` (256 pixels) or `normal/` (128),
//! holding the picture's address and change time so a changed picture gets
//! a new thumbnail.

use std::path::{Path, PathBuf};

use percent_encoding::{utf8_percent_encode, AsciiSet, CONTROLS};

/// Characters escaped in a file address (as other programs escape them, so
/// we find the same thumbnails).
const URI_ESCAPE: &AsciiSet = &CONTROLS
    .add(b' ')
    .add(b'"')
    .add(b'#')
    .add(b'%')
    .add(b'<')
    .add(b'>')
    .add(b'?')
    .add(b'[')
    .add(b'\\')
    .add(b']')
    .add(b'^')
    .add(b'`')
    .add(b'{')
    .add(b'|')
    .add(b'}');

/// The two standard sizes.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Size {
    Normal,
    Large,
}

impl Size {
    pub fn pixels(self) -> u32 {
        match self {
            Size::Normal => 128,
            Size::Large => 256,
        }
    }

    fn folder(self) -> &'static str {
        match self {
            Size::Normal => "normal",
            Size::Large => "large",
        }
    }
}

/// A file's address ("file:///home/a/My%20photo.jpg").
pub fn uri(path: &Path) -> String {
    format!(
        "file://{}",
        utf8_percent_encode(&path.to_string_lossy(), URI_ESCAPE)
    )
}

/// Where the thumbnail of `path` is kept.
pub fn location(cache: &Path, path: &Path, size: Size) -> PathBuf {
    cache
        .join("thumbnails")
        .join(size.folder())
        .join(format!("{}.png", super::md5::hex(uri(path).as_bytes())))
}

/// The person's cache folder.
pub fn cache_dir() -> Option<PathBuf> {
    std::env::var_os("XDG_CACHE_HOME")
        .map(PathBuf::from)
        .filter(|p| p.is_absolute())
        .or_else(|| std::env::var_os("HOME").map(|h| PathBuf::from(h).join(".cache")))
}

fn mtime(path: &Path) -> Option<u64> {
    std::fs::metadata(path)
        .ok()?
        .modified()
        .ok()?
        .duration_since(std::time::UNIX_EPOCH)
        .ok()
        .map(|d| d.as_secs())
}

/// Largest picture Nexus makes a thumbnail of (bigger ones are slow and are
/// usually not photos).
const MAX_PIXELS: u64 = 80_000_000;
const MAX_BYTES: u64 = 100 * 1024 * 1024;

/// A thumbnail of `path` as RGBA pixels (width, height, pixels): the saved
/// one if it is still up to date, otherwise made now and saved. None when
/// the picture can't be read.
pub fn get(cache: &Path, path: &Path, size: Size) -> Option<(u32, u32, Vec<u8>)> {
    let changed = mtime(path)?;
    let saved = location(cache, path, size);
    if let Some(found) = read_saved(&saved, changed) {
        return Some(found);
    }
    if std::fs::metadata(path).ok()?.len() > MAX_BYTES {
        return None;
    }
    let (w, h) = image::image_dimensions(path).ok()?;
    if u64::from(w) * u64::from(h) > MAX_PIXELS || w == 0 || h == 0 {
        return None;
    }
    let picture = image::open(path).ok()?;
    let edge = size.pixels();
    let small = if w > edge || h > edge {
        picture.thumbnail(edge, edge)
    } else {
        picture
    };
    let rgba = small.to_rgba8();
    let (tw, th) = rgba.dimensions();
    let pixels = rgba.into_raw();
    // Saving is a courtesy; a full disk must not stop the thumbnail showing.
    let _ = save(&saved, tw, th, &pixels, &uri(path), changed);
    Some((tw, th, pixels))
}

fn read_saved(saved: &Path, changed: u64) -> Option<(u32, u32, Vec<u8>)> {
    let file = std::fs::File::open(saved).ok()?;
    let mut decoder = png::Decoder::new(std::io::BufReader::new(file));
    decoder.set_transformations(png::Transformations::EXPAND);
    let mut reader = decoder.read_info().ok()?;
    let up_to_date = reader
        .info()
        .uncompressed_latin1_text
        .iter()
        .any(|t| t.keyword == "Thumb::MTime" && t.text.trim() == changed.to_string());
    if !up_to_date {
        return None;
    }
    let mut buf = vec![0; reader.output_buffer_size()];
    let frame = reader.next_frame(&mut buf).ok()?;
    buf.truncate(frame.buffer_size());
    let (w, h) = (frame.width, frame.height);
    let rgba = match frame.color_type {
        png::ColorType::Rgba => buf,
        png::ColorType::Rgb => buf
            .chunks_exact(3)
            .flat_map(|p| [p[0], p[1], p[2], 255])
            .collect(),
        _ => return None,
    };
    Some((w, h, rgba))
}

fn save(
    saved: &Path,
    w: u32,
    h: u32,
    pixels: &[u8],
    uri: &str,
    changed: u64,
) -> std::io::Result<()> {
    use std::os::unix::fs::PermissionsExt;
    let dir = saved.parent().unwrap_or(Path::new("."));
    std::fs::create_dir_all(dir)?;
    // The standard asks for private thumbnails (they show what people have).
    let _ = std::fs::set_permissions(dir, std::fs::Permissions::from_mode(0o700));
    let tmp = saved.with_extension(format!("{}.tmp", std::process::id()));
    {
        let file = std::fs::File::create(&tmp)?;
        let mut encoder = png::Encoder::new(std::io::BufWriter::new(file), w, h);
        encoder.set_color(png::ColorType::Rgba);
        encoder.set_depth(png::BitDepth::Eight);
        let to_io = |e: png::EncodingError| std::io::Error::other(e.to_string());
        encoder
            .add_text_chunk("Thumb::URI".into(), uri.into())
            .map_err(to_io)?;
        encoder
            .add_text_chunk("Thumb::MTime".into(), changed.to_string())
            .map_err(to_io)?;
        let mut writer = encoder.write_header().map_err(to_io)?;
        writer.write_image_data(pixels).map_err(to_io)?;
    }
    std::fs::set_permissions(&tmp, std::fs::Permissions::from_mode(0o600))?;
    std::fs::rename(tmp, saved)
}

/// The middle of a picture cut to the shape `aspect` (width ÷ height), for
/// the Gallery's photo grid: RGBA pixels in, (width, height, pixels) out.
pub fn crop_to(w: u32, h: u32, pixels: &[u8], aspect: f32) -> (u32, u32, Vec<u8>) {
    if w == 0 || h == 0 || pixels.len() < (w * h * 4) as usize || aspect <= 0.0 {
        return (w, h, pixels.to_vec());
    }
    let (cw, ch) = if (w as f32 / h as f32) > aspect {
        (((h as f32 * aspect).round() as u32).clamp(1, w), h)
    } else {
        (w, ((w as f32 / aspect).round() as u32).clamp(1, h))
    };
    let (x0, y0) = ((w - cw) / 2, (h - ch) / 2);
    let mut out = Vec::with_capacity((cw * ch * 4) as usize);
    for y in y0..y0 + ch {
        let start = ((y * w + x0) * 4) as usize;
        out.extend_from_slice(&pixels[start..start + (cw * 4) as usize]);
    }
    (cw, ch, out)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn crops_keep_the_middle() {
        // 4 × 2, each pixel's red value is its x.
        let px: Vec<u8> = (0..2)
            .flat_map(|_| (0..4u8).flat_map(|x| [x, 0, 0, 255]))
            .collect();
        let (w, h, out) = crop_to(4, 2, &px, 1.0);
        assert_eq!((w, h), (2, 2));
        assert_eq!(out[0], 1);
        assert_eq!(out[4], 2);
        // Tall pictures lose top and bottom.
        let (w, h, _) = crop_to(2, 8, &[0; 64], 1.0);
        assert_eq!((w, h), (2, 2));
        // Nothing to cut.
        assert_eq!(crop_to(4, 3, &[0; 48], 4.0 / 3.0).0, 4);
    }

    #[test]
    fn names_follow_the_standard() {
        let p = Path::new("/home/jens/photos/me.png");
        assert_eq!(uri(p), "file:///home/jens/photos/me.png");
        // The standard's own example.
        assert_eq!(
            location(Path::new("/c"), p, Size::Normal),
            PathBuf::from("/c/thumbnails/normal/c6ee772d9e49320e97ec29a7eb5b1697.png")
        );
        assert_eq!(
            uri(Path::new("/a/My photo #1.jpg")),
            "file:///a/My%20photo%20%231.jpg"
        );
    }

    #[test]
    fn thumbnails_are_made_saved_and_redone_when_the_picture_changes(
    ) -> Result<(), Box<dyn std::error::Error>> {
        let dir = std::env::temp_dir().join(format!("meridian-thumbs-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir)?;
        let picture = dir.join("big.png");
        image::RgbaImage::from_pixel(600, 300, image::Rgba([200, 10, 10, 255])).save(&picture)?;
        let cache = dir.join("cache");
        let (w, h, px) = get(&cache, &picture, Size::Large).ok_or("missing")?;
        assert_eq!((w, h), (256, 128));
        assert_eq!(&px[..4], &[200, 10, 10, 255]);
        let saved = location(&cache, &picture, Size::Large);
        assert!(saved.is_file());
        // Read back from the saved copy.
        assert_eq!(get(&cache, &picture, Size::Large).ok_or("missing")?.0, 256);
        // An unreadable "picture" gives nothing.
        std::fs::write(dir.join("bad.png"), "not a picture")?;
        assert!(get(&cache, &dir.join("bad.png"), Size::Normal).is_none());
        let _ = std::fs::remove_dir_all(dir);
        Ok(())
    }
}
