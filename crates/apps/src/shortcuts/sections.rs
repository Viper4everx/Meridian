//! The sections: system shortcuts, your own, fixed ones, IT's, and the
//! reference list.

use super::*;
use iced::widget::column;
use meridian_config::words::t;

pub(super) fn system_section(m: &App) -> Option<Element<'_, Message>> {
    let look = m.look;
    let mut col = Column::new();
    let mut any = false;
    for c in CATALOGUE.iter().filter(|c| c.changeable && c.shown()) {
        let keys = m.keys_text(c.id);
        if !m.matches(&[t(c.name), &keys]) {
            continue;
        }
        any = true;
        let target = Target::System(c.id);
        let recording = m.recording.as_ref().is_some_and(|(t, _)| *t == target);
        let locked = m.locked(c.id);
        let mut rest = vec![chip(
            look,
            keys,
            recording,
            (!locked).then(|| Message::Record(target.clone())),
        )];
        if locked {
            rest.push(
                container(text(t("Managed")).size(12).color(look.text_2))
                    .width(70)
                    .into(),
            );
        } else {
            rest.push(
                container(small_button(
                    look,
                    t("Reset"),
                    (!m.is_default(c.id)).then_some(Message::ResetOne(c.id)),
                ))
                .width(70)
                .into(),
            );
        }
        col = col.push(line(text(t(c.name)).size(14).into(), rest));
        if let Some(n) = note_line(look, m.notes.get(&target).map(|(n, _)| n)) {
            col = col.push(n);
        }
    }
    any.then(|| column![heading(look, t("Your shortcuts")), card(look, col.into())].into())
}

pub(super) fn custom_section(m: &App) -> Element<'_, Message> {
    let look = m.look;
    let mut col = Column::new();
    for (i, s) in m.custom.iter().enumerate() {
        if !m.matches(&[&s.name, &s.keys, &s.target]) {
            continue;
        }
        let target = Target::Custom(i);
        let recording = m.recording.as_ref().is_some_and(|(t, _)| *t == target);
        let keys = s
            .keys
            .parse::<KeyCombo>()
            .map(|k| k.to_string())
            .unwrap_or_else(|_| s.keys.clone());
        let mut name_row = row![].spacing(10).align_y(Alignment::Center);
        if s.opens == "app" {
            if let Some(h) = m.tiles.get(&s.target) {
                name_row = name_row.push(image(h.clone()).width(TILE as f32).height(TILE as f32));
            }
        }
        name_row = name_row.push(text(s.name.clone()).size(14));
        col = col.push(line(
            name_row.into(),
            vec![
                chip(look, keys, recording, Some(Message::Record(target.clone()))),
                container(small_button(look, t("Delete"), Some(Message::Delete(i))))
                    .width(70)
                    .into(),
            ],
        ));
        if let Some(n) = note_line(look, m.notes.get(&target).map(|(n, _)| n)) {
            col = col.push(n);
        }
    }
    let has_rows = !m.custom.is_empty();
    if m.form.is_none() {
        // The whole row is the button.
        col = col.push(
            button(text("+  Add a shortcut").size(13))
                .width(Length::Fill)
                .padding(iced::Padding::from([10, 12]))
                .style(move |_, status| button::Style {
                    background: (status == button::Status::Hovered).then_some(Background::Color(
                        Color {
                            a: 0.06,
                            ..look.ink
                        },
                    )),
                    text_color: look.text,
                    border: Border {
                        radius: 6.0.into(),
                        ..Border::default()
                    },
                    ..button::Style::default()
                })
                .on_press(Message::AddShortcut),
        );
    }
    let mut out = column![heading(look, t("Custom shortcuts"))];
    // No empty box while the form is open and nothing is saved yet.
    if has_rows || m.form.is_none() {
        out = out.push(card(look, col.into()));
    }
    if let Some(form) = &m.form {
        out = out.push(Space::new().height(8)).push(form_view(m, form));
    }
    out.into()
}

pub(super) fn fixed_section(m: &App) -> Option<Element<'_, Message>> {
    let look = m.look;
    let mut col = Column::new();
    let mut any = false;
    for c in CATALOGUE.iter().filter(|c| !c.changeable && c.shown()) {
        if !m.matches(&[t(c.name), c.default]) {
            continue;
        }
        any = true;
        col = col.push(line(
            text(t(c.name)).size(14).into(),
            vec![container(text(c.default).size(13).color(look.text_2))
                .width(CHIP_W + 80.0)
                .into()],
        ));
    }
    any.then(|| column![heading(look, t("Fixed")), card(look, col.into())].into())
}

pub(super) fn it_section(m: &App) -> Option<Element<'_, Message>> {
    if !m.organization || m.it.is_empty() {
        return None;
    }
    let look = m.look;
    let mut col = Column::new();
    let mut any = false;
    for s in &m.it {
        if !m.matches(&[&s.name, &s.keys]) {
            continue;
        }
        any = true;
        let keys = s
            .keys
            .parse::<KeyCombo>()
            .map(|k| k.to_string())
            .unwrap_or_else(|_| s.keys.clone());
        col = col.push(line(
            text(s.name.clone()).size(14).into(),
            vec![
                container(text(keys).size(13).color(look.text_2))
                    .width(CHIP_W)
                    .into(),
                container(text(t("Managed")).size(12).color(look.text_2))
                    .width(70)
                    .into(),
            ],
        ));
    }
    any.then(|| column![heading(look, t("Set by IT")), card(look, col.into())].into())
}

pub(super) fn reference_section(m: &App) -> Option<Element<'_, Message>> {
    let look = m.look;
    let mut col = Column::new();
    let mut any = false;
    for (what, keys) in IN_EVERY_APP {
        if !m.matches(&[t(what), t(keys)]) {
            continue;
        }
        any = true;
        col = col.push(line(
            text(t(what)).size(14).into(),
            vec![container(text(t(keys)).size(13).color(look.text_2))
                .width(CHIP_W + 80.0)
                .into()],
        ));
    }
    any.then(|| column![heading(look, t("In every app")), card(look, col.into())].into())
}
