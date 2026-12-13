//! Friend codes as QR codes (D96), without a webcam:
//!
//! - **Show my QR code:** Contacts draws your friend code as a QR code
//!   (black on white, so it reads on any theme).
//! - **Save as a picture:** the same QR code as a PNG in Pictures, to send
//!   by email or any chat app.
//! - **From a picture:** reads a friend's QR code from a picture file.
//! - **Read QR code on screen:** looks at the screen once (the compositor's
//!   screen picture, kept only in memory) and finds a friend's QR code
//!   there, for example in an open email or on a video call.
//!
//! The QR code holds the same 136 letters and digits as the text code, in
//! capitals (QR codes store capitals and digits more compactly). Reading
//! checks the code the same way typing it does, so a wrong or damaged
//! picture is refused.

use std::path::{Path, PathBuf};

use meridian_config::words::{t, tf};
use meridian_homenet::friend::FriendCode;

/// White squares around the code, as the QR standard asks.
const BORDER: usize = 4;
/// The saved picture's size of one square, in pixels.
const SAVED_SCALE: usize = 8;

/// The code as the QR code holds it: letters and digits only, capitals.
fn qr_text(code: &str) -> String {
    code.chars()
        .filter(char::is_ascii_alphanumeric)
        .map(|c| c.to_ascii_uppercase())
        .collect()
}

/// The QR code's squares: (squares per side, dark or not, row by row).
fn squares(code: &str) -> Option<(usize, Vec<bool>)> {
    let qr = qrcode::QrCode::with_error_correction_level(qr_text(code), qrcode::EcLevel::M).ok()?;
    let dark = qr
        .to_colors()
        .into_iter()
        .map(|c| c == qrcode::Color::Dark)
        .collect();
    Some((qr.width(), dark))
}

/// The QR code as a picture: `scale` pixels per square, with the white
/// border. Answers the side in pixels and the RGBA pixels.
pub fn picture(code: &str, scale: usize) -> Option<(u32, Vec<u8>)> {
    let (n, dark) = squares(code)?;
    let side = (n + 2 * BORDER) * scale;
    let mut pixels = vec![255u8; side * side * 4];
    for y in 0..n {
        for x in 0..n {
            if !dark[y * n + x] {
                continue;
            }
            for dy in 0..scale {
                for dx in 0..scale {
                    let px = (x + BORDER) * scale + dx;
                    let py = (y + BORDER) * scale + dy;
                    let at = (py * side + px) * 4;
                    pixels[at..at + 3].fill(0);
                }
            }
        }
    }
    Some((u32::try_from(side).ok()?, pixels))
}

/// Saves my QR code in Pictures; answers where.
pub fn save(code: &str, home: &Path) -> Result<PathBuf, String> {
    let (side, pixels) = picture(code, SAVED_SCALE).ok_or(t("Your QR code isn't ready yet."))?;
    let folder = home.join("Pictures");
    std::fs::create_dir_all(&folder).map_err(|e| e.to_string())?;
    let path = folder.join("My Amana QR code.png");
    image::save_buffer(&path, &pixels, side, side, image::ExtendedColorType::Rgba8)
        .map_err(|e| tf("The picture could not be saved: {e}", &[("e", &e)]))?;
    Ok(path)
}

/// Finds a friend code in a picture (RGBA pixels), skipping `mine` (my own
/// QR code may be on the screen too). Answers the code as text.
pub fn find(width: u32, height: u32, rgba: &[u8], mine: &str) -> Option<String> {
    let (w, h) = (width as usize, height as usize);
    if rgba.len() < w * h * 4 {
        return None;
    }
    let mut prepared = rqrr::PreparedImage::prepare_from_greyscale(w, h, |x, y| {
        let at = (y * w + x) * 4;
        let (r, g, b) = (
            u32::from(rgba[at]),
            u32::from(rgba[at + 1]),
            u32::from(rgba[at + 2]),
        );
        u8::try_from((r * 299 + g * 587 + b * 114) / 1000).unwrap_or(255)
    });
    let mine = qr_text(mine);
    prepared
        .detect_grids()
        .into_iter()
        .filter_map(|grid| grid.decode().ok().map(|(_, text)| text))
        .find(|text| FriendCode::parse(text).is_some() && qr_text(text) != mine)
}

/// Why nothing was found: only my own code, or no code at all.
fn not_found(width: u32, height: u32, rgba: &[u8], mine: &str, nothing: &str) -> String {
    match find(width, height, rgba, "") {
        Some(own) if !mine.is_empty() && qr_text(&own) == qr_text(mine) => {
            t("That\u{2019}s your own QR code. Use the one your friend sent you.").into()
        }
        _ => nothing.into(),
    }
}

/// Finds a friend code in a picture file.
pub fn find_in_file(path: &Path, mine: &str) -> Result<String, String> {
    let picture = image::open(path)
        .map_err(|_| t("That file isn't a picture Amana can open.").to_string())?
        .to_rgba8();
    let (w, h, pixels) = (picture.width(), picture.height(), picture.as_raw());
    find(w, h, pixels, mine).ok_or_else(|| {
        not_found(
            w,
            h,
            pixels,
            mine,
            t("No Amana QR code was found in that picture."),
        )
    })
}

/// Looks at the screen once and finds a friend code there.
pub async fn find_on_screen(mine: String) -> Result<String, String> {
    let fail = |_| t("Amana couldn't look at the screen.").to_string();
    let conn = zbus::Connection::session().await.map_err(fail)?;
    let reply = conn
        .call_method(
            Some("org.meridian.Compositor"),
            "/org/meridian/Desktops",
            Some("org.meridian.Desktops1"),
            t("Capture"),
            &(),
        )
        .await
        .map_err(fail)?;
    type Answer = (String, u32, u32, f64, Vec<(i32, i32, i32, i32)>);
    let (file, width, height, _, _): Answer = reply
        .body()
        .deserialize()
        .map_err(|_| t("Amana couldn't look at the screen.").to_string())?;
    let pixels =
        std::fs::read(&file).map_err(|_| t("Amana couldn't look at the screen.").to_string());
    // Kept only in memory: the screen picture is removed at once.
    let _ = std::fs::remove_file(&file);
    let pixels = pixels?;
    tokio::task::spawn_blocking(move || {
        find(width, height, &pixels, &mine).ok_or_else(|| {
            not_found(
                width,
                height,
                &pixels,
                &mine,
                t(
                    "No Amana QR code was found on the screen. Open the picture so \
                 it\u{2019}s clearly visible, then try again.",
                ),
            )
        })
    })
    .await
    .unwrap_or_else(|_| Err(t("Amana couldn't look at the screen.").to_string()))
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A real-looking code: made from parts, like the service does.
    fn a_code() -> String {
        let onion = "a".repeat(55) + "d";
        FriendCode {
            onion,
            key: "11".repeat(32),
            id: "22".repeat(16),
        }
        .encode()
        .unwrap_or_default()
    }

    #[test]
    fn a_code_survives_the_qr_code() {
        let code = a_code();
        let Some((side, pixels)) = picture(&code, 4) else {
            panic!("no picture");
        };
        // Read back, case and spacing aside, and accepted as a code.
        let found = find(side, side, &pixels, "");
        assert_eq!(found.map(|f| qr_text(&f)), Some(qr_text(&code)));
    }

    #[test]
    fn my_own_code_is_skipped() {
        let code = a_code();
        let Some((side, pixels)) = picture(&code, 4) else {
            panic!("no picture");
        };
        assert_eq!(find(side, side, &pixels, &code), None);
        assert!(not_found(side, side, &pixels, &code, "none").starts_with("That\u{2019}s your own"));
    }

    #[test]
    fn a_picture_without_a_code_finds_nothing() {
        let blank = vec![255u8; 64 * 64 * 4];
        assert_eq!(find(64, 64, &blank, ""), None);
    }
}
