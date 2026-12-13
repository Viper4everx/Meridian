//! The Desktops page.

use super::*;

pub(super) fn desktops_page(a: &App) -> Vec<El<'_>> {
    let look = a.look;
    let count = a.number("desktops", "count");
    let counts = (1..=9)
        .map(|n| {
            (
                n.to_string(),
                count == n,
                Some(Message::Set("desktops", "count", n.to_string())),
            )
        })
        .collect();
    vec![
        heading(look, "Desktops"),
        card(
            look,
            vec![
                setting_line(
                    a,
                    "desktops",
                    "count",
                    "Number of desktops",
                    Some("Windows on a removed desktop move to the last one.".into()),
                    segments(look, counts),
                ),
                setting_line(
                    a,
                    "desktops",
                    "snapping",
                    "Snapping",
                    Some("Drag a window to a screen edge to fill that half.".into()),
                    switch(look, a.flag("desktops", "snapping"), "desktops", "snapping"),
                ),
            ],
        ),
    ]
}
