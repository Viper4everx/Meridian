//! Fonts.

use super::*;
use iced::widget::column;
use meridian_config::words::{t, tf};

/// The name shown for a font family: the built-in fonts' own names
/// ("Inter", not "Inter Variable").
pub(super) fn shown_font_name(family: &str) -> String {
    FONTS
        .iter()
        .find(|(_, _, f)| *f == family)
        .map_or(family, |(_, name, _)| *name)
        .to_string()
}

/// Every font on the computer people can choose (your request, D80):
/// ordinary text fonts that have Latin letters, not monospaced, emoji or
/// symbol fonts. Sorted by name.
pub(super) fn installed_fonts() -> Vec<String> {
    let mut db = fontdb::Database::new();
    db.load_system_fonts();
    let mut chosen = std::collections::BTreeSet::new();
    let mut refused = std::collections::HashSet::new();
    for face in db.faces() {
        let Some((family, _)) = face.families.first() else {
            continue;
        };
        if face.monospaced || chosen.contains(family) || refused.contains(family) {
            continue;
        }
        // Emoji and symbol fonts, and the Chinese, Japanese and Korean
        // fonts (their Latin letters are another font's).
        let odd = ["Emoji", "Symbol", "Math", "Music", "Icons", "Dingbats", "CJK", "D050000L"]
            .iter()
            .any(|w| family.contains(w));
        let latin = !odd
            && appearance::font_family_name(family).is_some()
            && db
                .with_face_data(face.id, |data, index| {
                    ttf_parser::Face::parse(data, index).ok().map(|f| {
                        "AaBbZz09éß".chars().all(|c| f.glyph_index(c).is_some())
                    })
                })
                .flatten()
                .unwrap_or(false);
        if latin {
            chosen.insert(family.clone());
        } else {
            refused.insert(family.clone());
        }
    }
    let mut names: Vec<String> = chosen.iter().map(|f| shown_font_name(f)).collect();
    names.sort_by_key(|n| n.to_lowercase());
    names.dedup();
    names
}

pub(super) fn fonts_section(a: &App) -> Element<'_, Message> {
    let look = a.look;
    let can = a.can_change() && !a.managed("font");
    let current = shown_font_name(a.appearance.font_family);
    let mut options = a.fonts.clone();
    if !options.contains(&current) {
        options.push(current.clone());
    }
    let chooser: Element<'_, Message> = if can {
        pick_list(options, Some(current.clone()), Message::Font)
            .text_size(14)
            .padding(8)
            .width(300)
            .into()
    } else {
        text(tf("{current} (managed)", &[("current", &current)]))
            .size(14)
            .color(look.text_2)
            .into()
    };
    let family = Font::with_name(a.appearance.font_family);
    card(
        look,
        column![
            row![
                text(t("Used everywhere in Meridian and in other apps"))
                    .size(14)
                    .color(look.text)
                    .width(Length::Fill),
                chooser,
            ]
            .spacing(12)
            .align_y(Alignment::Center),
            text(t("Aa  The quick brown fox jumps over the lazy dog"))
                .size(20)
                .font(family)
                .color(look.text),
            text(t("Fonts you add to the computer appear in this list too."))
                .size(12)
                .color(look.text_2),
        ]
        .spacing(10)
        .into(),
    )
}
