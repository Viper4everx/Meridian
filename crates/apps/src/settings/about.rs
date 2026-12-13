//! The Online and About pages, and the NVIDIA driver rows.

use super::*;
use iced::widget::column;

pub(super) fn online_page(a: &App) -> Vec<El<'_>> {
    let look = a.look;
    vec![
        heading(look, "Cloud drives"),
        card(
            look,
            ["Google Drive", "Box", "Dropbox"]
                .into_iter()
                .map(|name| {
                    line(
                        a,
                        name,
                        Some("Signing in comes in a later update.".into()),
                        Space::new().into(),
                    )
                })
                .collect(),
        ),
    ]
}

pub(super) fn about_page(a: &App) -> Vec<El<'_>> {
    let look = a.look;
    let ab = &a.about;
    let item = |label: &'static str, value: &str| {
        line(
            a,
            label,
            None,
            text(value.to_string()).size(14).color(look.text_2).into(),
        )
    };
    let mut page = vec![
        heading(look, "This computer"),
        card(
            look,
            vec![
                item("System", &ab.system),
                item("Version", &ab.version),
                item("Computer name", &ab.computer),
                item("Processor", &ab.processor),
                item("Memory", &ab.memory),
                item("Disk", &ab.disk),
                item("Graphics", &ab.graphics),
            ],
        ),
    ];
    if let Some(rows) = nvidia_rows(a) {
        page.push(heading(look, "Graphics driver"));
        page.push(card(look, rows));
    }
    page
}

/// NVIDIA's own driver (D68, your answers): offered on computers with an
/// NVIDIA card; every computer starts on the open driver.
pub(super) fn nvidia_rows(a: &App) -> Option<Vec<El<'_>>> {
    let look = a.look;
    let explain = match (a.about.nvidia.as_str(), &a.nvidia_job) {
        (_, NvidiaJob::Working) => {
            return Some(vec![line(
                a,
                "Installing NVIDIA's driver…",
                Some(
                    "This takes a few minutes. Keep the computer on and connected to \
                     the internet."
                        .into(),
                ),
                Space::new().into(),
            )])
        }
        (_, NvidiaJob::Done(code)) => {
            let mut rows = vec![line(
                a,
                "NVIDIA's driver is installed",
                Some("Restart the computer to start using it.".into()),
                Space::new().into(),
            )];
            if !code.is_empty() {
                rows.push(
                    column![
                        text("One more step at the next restart")
                            .size(14)
                            .color(look.text),
                        note_text(
                            look,
                            "Secure Boot checks every driver. At the next restart a blue \
                             screen asks about a new key: choose \"Enroll MOK\", then \
                             \"Continue\", then \"Yes\", type the code below and choose \
                             \"Reboot\". This is needed only once.",
                        ),
                        text(format!(
                            "{} {}",
                            &code[..code.len().min(4)],
                            &code[code.len().min(4)..]
                        ))
                        .size(22)
                        .color(look.text),
                        note_text(
                            look,
                            "Write the code down now; it is not shown again. If you skip \
                             the blue screen, the open driver keeps working.",
                        ),
                    ]
                    .spacing(6)
                    .into(),
                );
                if a.nvidia_chip {
                    // D90: the chip checks the key list, so it will ask
                    // for the disk password once. Said kindly, in advance.
                    rows.push(
                        column![
                            text("Then, one time only: your disk password")
                                .size(14)
                                .color(look.text),
                            note_text(
                                look,
                                "Because a new key was added, your computer will ask for \
                                 your disk password (the long one from when Amana was \
                                 installed) instead of your short PIN, just this once. \
                                 That's normal and keeps your files safe.",
                            ),
                            note_text(
                                look,
                                "After you sign in, a message will offer to turn your PIN \
                                 back on. Click it and follow the steps; it takes about a \
                                 minute.",
                            ),
                        ]
                        .spacing(6)
                        .into(),
                    );
                }
            }
            return Some(rows);
        }
        ("offer", _) => {
            "This computer's NVIDIA card uses the open driver. NVIDIA's own driver is \
             often faster, especially in games. Installing needs the administrator \
             password and the internet."
        }
        ("installed", _) => "NVIDIA's driver is installed.",
        ("managed", _) => "Your organization chooses the graphics driver.",
        ("live", _) => "To use NVIDIA's driver, install the system first.",
        _ => return None,
    };
    let mut rows = vec![line(
        a,
        "NVIDIA's driver",
        Some(explain.into()),
        if a.about.nvidia == "offer" {
            small_button(
                look,
                "Install NVIDIA's driver",
                Some(Message::InstallNvidia),
            )
        } else {
            Space::new().into()
        },
    )];
    if let NvidiaJob::Failed(why) = &a.nvidia_job {
        rows.push(text(why.clone()).size(12).color(look.red).into());
    }
    Some(rows)
}
