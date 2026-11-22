//! What every top bar panel shares (Milestone 9): it slides down directly
//! under the icon that opened it, in the menu style (8 px radius, a border
//! tinted toward the accent), and closes on Escape or a click elsewhere.
//!
//! A panel is a short-lived `meridian-shell panel KIND X` program: X is
//! where the icon was clicked. It covers the screen with a see-through
//! layer, so any click outside the panel reaches it and closes it.

use iced::widget::{container, mouse_area, pin, stack, Space};
use iced::{Background, Border, Color, Element, Length, Point, Theme};
use iced_layershell::reexport::{Anchor, KeyboardInteractivity, Layer};
use iced_layershell::settings::{LayerShellSettings, Settings, StartMode};

use crate::style::Look;

/// Gap between the bar and the panel.
pub const GAP: f32 = 6.0;
/// Space kept from the screen edges.
pub const EDGE: f32 = 8.0;

/// The panel's left edge: centred under the click, kept on screen.
pub fn left(click_x: f32, width: f32, screen_w: f32) -> f32 {
    (click_x - width / 2.0).clamp(EDGE, (screen_w - width - EDGE).max(EDGE))
}

/// The panel box in the shared menu style.
pub fn frame<'a, M: 'a>(look: Look, content: Element<'a, M>, width: f32) -> Element<'a, M> {
    container(content)
        .width(width)
        .padding(12)
        .style(move |_: &Theme| container::Style {
            background: Some(Background::Color(look.surface)),
            border: Border {
                color: Color {
                    a: 0.45,
                    ..look.accent
                },
                width: 1.0,
                radius: look.radius.into(),
            },
            text_color: Some(look.text),
            ..container::Style::default()
        })
        .into()
}

/// The whole layer: a see-through background that closes the panel when
/// clicked, and the panel under the bar at `x`. Clicks on the panel itself
/// are kept from reaching the background.
pub fn layer<'a, M: Clone + 'a>(
    look: Look,
    panel: Element<'a, M>,
    x: f32,
    close: M,
    nothing: M,
) -> Element<'a, M> {
    let background = mouse_area(
        container(Space::new())
            .width(Length::Fill)
            .height(Length::Fill),
    )
    .on_press(close);
    let y = look.bar_bottom + GAP;
    stack![
        background,
        pin(mouse_area(panel).on_press(nothing)).position(Point::new(x, y))
    ]
    .into()
}

/// The layer-shell settings every panel uses: the whole screen, above
/// everything, with the keyboard (Escape, typing a password).
pub fn settings() -> Settings {
    Settings {
        layer_settings: LayerShellSettings {
            anchor: Anchor::Top | Anchor::Bottom | Anchor::Left | Anchor::Right,
            layer: Layer::Overlay,
            exclusive_zone: -1,
            size: None,
            keyboard_interactivity: KeyboardInteractivity::Exclusive,
            start_mode: StartMode::Active,
            ..LayerShellSettings::default()
        },
        default_font: crate::style::font(),
        ..Settings::default()
    }
}

/// A small heading inside a panel ("Notifications").
pub fn heading<'a, M: 'a>(look: Look, label: &'a str) -> Element<'a, M> {
    let bold = iced::Font {
        weight: iced::font::Weight::Bold,
        ..iced::Font::DEFAULT
    };
    iced::widget::text(label)
        .size(12)
        .font(bold)
        .color(look.text_2)
        .into()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn panels_sit_under_the_click_and_stay_on_screen() {
        assert_eq!(left(640.0, 300.0, 1280.0), 490.0);
        // The clock at the far right: pulled in.
        assert_eq!(left(1250.0, 300.0, 1280.0), 1280.0 - 300.0 - EDGE);
        assert_eq!(left(5.0, 300.0, 1280.0), EDGE);
        // A panel wider than the screen keeps its left edge visible.
        assert_eq!(left(100.0, 2000.0, 1280.0), EDGE);
    }
}
