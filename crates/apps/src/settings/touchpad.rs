//! The Touchpad page.

use super::*;

pub(super) fn touchpad_page(a: &App) -> Vec<El<'_>> {
    let look = a.look;
    let speed: El<'_> = row![
        text("Slow").size(12).color(look.text_2),
        iced::widget::slider(-100.0..=100.0, a.speed, Message::Speed)
            .step(5.0_f32)
            .on_release(Message::SpeedDone)
            .width(220),
        text("Fast").size(12).color(look.text_2),
    ]
    .spacing(8)
    .align_y(Alignment::Center)
    .into();
    let gesture = |label: &'static str, what: &'static str| {
        line(
            a,
            label,
            None,
            text(what).size(13).color(look.text_2).into(),
        )
    };
    vec![
        heading(look, "Touchpad"),
        card(
            look,
            vec![
                setting_line(
                    a,
                    "touchpad",
                    "tap_to_click",
                    "Tap to click",
                    Some("Tap the touchpad instead of pressing it.".into()),
                    switch(
                        look,
                        a.flag("touchpad", "tap_to_click"),
                        "touchpad",
                        "tap_to_click",
                    ),
                ),
                setting_line(
                    a,
                    "touchpad",
                    "natural_scrolling",
                    "Natural scrolling",
                    Some("Content moves with your fingers, like on a phone.".into()),
                    switch(
                        look,
                        a.flag("touchpad", "natural_scrolling"),
                        "touchpad",
                        "natural_scrolling",
                    ),
                ),
                setting_line(
                    a,
                    "touchpad",
                    "pointer_speed",
                    "Pointer speed",
                    Some("For the touchpad and mice.".into()),
                    speed,
                ),
            ],
        ),
        heading(look, "Three-finger gestures"),
        card(
            look,
            vec![
                gesture("Swipe left or right", "Next or previous desktop"),
                gesture("Swipe up", "Arrange windows into tiles"),
                gesture("Swipe down", "Minimize all windows"),
            ],
        ),
    ]
}
