//! The Desktops page.

use super::*;
use meridian_config::words::t;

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
        heading(look, t("Desktops")),
        card(
            look,
            vec![
                setting_line(
                    a,
                    "desktops",
                    "count",
                    t("Number of desktops"),
                    Some(t("Windows on a removed desktop move to the last one.").into()),
                    segments(look, counts),
                ),
                setting_line(
                    a,
                    "desktops",
                    "snapping",
                    t("Snapping"),
                    Some(t("Drag a window to a screen edge to fill that half.").into()),
                    switch(look, a.flag("desktops", "snapping"), "desktops", "snapping"),
                ),
            ],
        ),
    ]
}
