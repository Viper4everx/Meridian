//! The window switcher's colours (blueprint 4.7): shared by the switcher
//! and Appearance Studio, where they are chosen (Milestone 14, D42).

pub type Rgb = (u8, u8, u8);

// ------------------------------------------------------------------ colours

/// `"#8F86FF"` (or `"8F86FF"`) as red, green, blue.
pub fn parse_hex(text: &str) -> Option<Rgb> {
    let hex = text.trim().trim_start_matches('#');
    if hex.len() != 6 || !hex.chars().all(|c| c.is_ascii_hexdigit()) {
        return None;
    }
    let byte = |i: usize| u8::from_str_radix(&hex[i..i + 2], 16).ok();
    Some((byte(0)?, byte(2)?, byte(4)?))
}

/// How bright a colour looks (WCAG relative luminance, 0 = black, 1 = white).
pub fn luminance((r, g, b): Rgb) -> f32 {
    let channel = |c: u8| {
        let c = f32::from(c) / 255.0;
        if c <= 0.039_28 {
            c / 12.92
        } else {
            ((c + 0.055) / 1.055).powf(2.4)
        }
    };
    0.2126 * channel(r) + 0.7152 * channel(g) + 0.0722 * channel(b)
}

pub const WHITE: Rgb = (0xFF, 0xFF, 0xFF);
/// The dark used on light buttons (near-black, slightly blue like the theme).
pub const DARK: Rgb = (0x1B, 0x1C, 0x22);

/// "Automatic" border and icon colour. The blueprint's button has a white
/// symbol, so white is kept unless the button is genuinely light (yellow,
/// mint, white), where it would be hard to see; then a near-black.
pub fn auto_icon_color(button: Rgb) -> Rgb {
    if luminance(button) > LIGHT_BUTTON {
        DARK
    } else {
        WHITE
    }
}

/// Above this brightness a button counts as light. The default accent
/// (#8F86FF, about 0.30) stays below it.
const LIGHT_BUTTON: f32 = 0.5;

/// The colours from the settings: `button_color` ("accent" or "#RRGGBB")
/// and `border_and_icon_color` ("auto" or "#RRGGBB"). Anything unreadable
/// falls back to the default.
pub fn resolve_colors(button: &str, border: &str, accent: Rgb) -> (Rgb, Rgb) {
    let button = if button.trim().eq_ignore_ascii_case("accent") {
        accent
    } else {
        parse_hex(button).unwrap_or(accent)
    };
    let border = if border.trim().eq_ignore_ascii_case("auto") {
        auto_icon_color(button)
    } else {
        parse_hex(border).unwrap_or_else(|| auto_icon_color(button))
    };
    (button, border)
}
