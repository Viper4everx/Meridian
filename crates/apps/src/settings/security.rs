//! The Security page: disk encryption, the recovery key, firewall.

use super::*;
use iced::widget::column;

/// Settings → Security → Disk encryption (Milestone 16, D51).
pub(super) fn disk_section(a: &App) -> Vec<El<'_>> {
    let look = a.look;
    let ready = !a.busy;
    let sec = &a.security;
    let status = match (sec.disk.as_str(), sec.chip) {
        ("none", _) => "This disk is not encrypted. Encryption is chosen when Amana is installed.",
        ("passphrase", true) => {
            "Encrypted. At start-up it unlocks with your passphrase. You can unlock it with the \
             security chip and a short PIN instead."
        }
        ("passphrase", false) => {
            "Encrypted. At start-up it unlocks with your passphrase. This computer has no \
             security chip, so a PIN can't be used."
        }
        ("chip", _) => {
            "Encrypted. At start-up it unlocks with the security chip and your PIN. Your \
             passphrase still works if you forget the PIN."
        }
        _ => "Unknown.",
    };
    // D90: after NVIDIA's driver added a key, the PIN is set up again.
    let status = if sec.pin_again {
        "Your computer asked for the disk password at start-up because NVIDIA's driver \
         added a new security key. That's normal, and your files are safe. Set up your PIN \
         below to use it again."
    } else {
        status
    };
    let mut rows: Vec<El<'_>> = vec![note_text(look, status)];
    let can_set_up = sec.chip && matches!(sec.disk.as_str(), "passphrase" | "chip");
    if can_set_up {
        rows.push(
            column![
                text(if sec.pin_again {
                    "Turn your PIN back on"
                } else if sec.disk == "chip" {
                    "Change the PIN"
                } else {
                    "Unlock with the security chip and a PIN"
                })
                .size(14)
                .color(look.text),
                note_text(
                    look,
                    if sec.pin_again {
                        "Type your disk password, then your PIN (the same one as before is \
                         fine). You will also be asked for the administrator password."
                    } else {
                        "At least 4 characters. You will also be asked for the administrator \
                         password."
                    }
                ),
                input(look, "Disk passphrase", &a.disk_pass, Message::DiskPass).secure(true),
                input(look, "New PIN", &a.disk_pin, Message::DiskPin).secure(true),
                input(look, "New PIN again", &a.disk_pin2, Message::DiskPin2)
                    .secure(true)
                    .on_submit(Message::DiskSetUp),
                primary_button(
                    look,
                    if sec.pin_again {
                        "Turn PIN back on"
                    } else if sec.disk == "chip" {
                        "Change PIN"
                    } else {
                        "Set up PIN"
                    },
                    (ready && !a.disk_pass.is_empty() && a.disk_pin.chars().count() >= 4)
                        .then_some(Message::DiskSetUp)
                ),
            ]
            .spacing(6)
            .into(),
        );
    }
    if sec.disk != "none" && !sec.disk.is_empty() {
        rows.push(recovery_rows(a));
    }
    vec![heading(look, "Disk encryption"), card(look, rows)]
}

/// The recovery key part of Disk encryption (D93).
pub(super) fn recovery_rows(a: &App) -> El<'_> {
    let look = a.look;
    let ready = !a.busy;
    let what = "Your recovery key opens the disk if you ever forget your disk password or \
                PIN: at start-up, type it where the password is asked.";
    // On screen: write it down.
    if let Some(key) = &a.recovery_key {
        let mono = iced::Font::MONOSPACE;
        return column![
            text("Your recovery key").size(14).color(look.text),
            note_text(
                look,
                "Write it down exactly, or print it, and keep it somewhere safe, away from \
                 this computer. Anyone who has it can open the disk.",
            ),
            container(text(key.as_str()).font(mono).size(16).color(look.text))
                .padding([10, 12])
                .style(move |_: &Theme| container::Style {
                    background: Some(look.depth()),
                    border: iced::Border {
                        color: look.line,
                        width: 1.0,
                        radius: look.radius.into(),
                    },
                    ..container::Style::default()
                }),
            primary_button(look, "I've written it down", ready.then_some(Message::RecoverySaved)),
        ]
        .spacing(6)
        .into();
    }
    if a.security.recovery == "waiting" {
        return column![
            text("Write down your recovery key").size(14).color(look.text),
            note_text(
                look,
                "A recovery key was made when Amana was installed. You will be asked for \
                 the administrator password to see it.",
            ),
            note_text(look, what),
            primary_button(look, "Show my recovery key", ready.then_some(Message::RecoveryShow)),
        ]
        .spacing(6)
        .into();
    }
    let saved = a.security.recovery == "saved";
    column![
        text(if saved { "Recovery key" } else { "Make a recovery key" })
            .size(14)
            .color(look.text),
        note_text(look, what),
        note_text(
            look,
            if saved {
                "Lost it? Make a new one: the old one stops working. Type your disk \
                 password; you will also be asked for the administrator password."
            } else {
                "Type your disk password; you will also be asked for the administrator \
                 password."
            },
        ),
        input(look, "Disk password", &a.recovery_pass, Message::RecoveryPass)
            .secure(true)
            .on_submit(Message::RecoveryNew),
        primary_button(
            look,
            if saved { "Make a new recovery key" } else { "Make a recovery key" },
            (ready && !a.recovery_pass.is_empty()).then_some(Message::RecoveryNew),
        ),
    ]
    .spacing(6)
    .into()
}

pub(super) fn security_page(a: &App) -> Vec<El<'_>> {
    let look = a.look;
    let org = a.organization();
    let on = || note_text(look, "On");
    let firewall_control: El<'_> = match a.security.firewall {
        None => text("Unknown").size(12).color(look.text_2).into(),
        // Organization computers: always on (D50).
        Some(_) if org => managed_badge(look),
        Some(on) => segments(
            look,
            vec![
                (
                    "On".into(),
                    on,
                    (!on && !a.busy).then_some(Message::Firewall(true)),
                ),
                (
                    "Off".into(),
                    !on,
                    (on && !a.busy).then_some(Message::Firewall(false)),
                ),
            ],
        ),
    };
    let firewall_note = match a.security.firewall {
        Some(false) => "Off: other computers on the network can try to connect to this one.",
        _ if org => {
            "Blocks connections nobody asked for. Always on; managed by your IT department."
        }
        _ => {
            "Blocks connections nobody asked for. Turning it off needs the administrator password."
        }
    };
    let mut out = vec![
        heading(look, "Protection"),
        card(
            look,
            vec![
                line(a, "Firewall", Some(firewall_note.into()), firewall_control),
                // D72: ClamAV checks new downloads and USB sticks; Brave,
                // the web browser, warns about dangerous and fake sites.
                line(
                    a,
                    "Malware protection",
                    Some(
                        "Checks new downloads and USB sticks, and moves harmful files away.".into(),
                    ),
                    if org { managed_badge(look) } else { on() },
                ),
                line(
                    a,
                    "Safe browsing",
                    Some(
                        "Brave, the web browser, warns before dangerous sites and downloads."
                            .into(),
                    ),
                    if org { managed_badge(look) } else { on() },
                ),
                line(
                    a,
                    "Phishing warnings",
                    Some("Brave warns about fake sites that try to steal passwords.".into()),
                    if org { managed_badge(look) } else { on() },
                ),
            ],
        ),
        heading(look, "Recent sign-ins"),
    ];
    let mut sign_ins: Vec<El<'_>> = a
        .security
        .sign_ins
        .iter()
        .map(|t| {
            let when = settings_sys::when(u64::try_from(*t).unwrap_or(0));
            let control: El<'_> = if !org {
                Space::new().into()
            } else if a.reported.contains(t) {
                text("Reported").size(12).color(look.text_2).into()
            } else {
                small_button(look, "Report to IT", Some(Message::Report(*t)))
            };
            line(a, "Signed in", Some(when), control)
        })
        .collect();
    if sign_ins.is_empty() {
        sign_ins.push(note_text(look, "No sign-ins recorded yet."));
    } else if org {
        sign_ins.insert(
            0,
            note_text(
                look,
                "Not you? Report it, and your IT department will look into it.",
            ),
        );
    }
    out.push(card(look, sign_ins));
    out.extend(disk_section(a));
    out.push(heading(look, "Lost device"));
    out.push(card(
        look,
        vec![column![
            note_text(
                look,
                if org {
                    "If this computer is lost or stolen, tell your IT department right away. \
                     These details identify it:"
                } else {
                    "Keep these details somewhere safe: they identify this computer if it is \
                     lost or stolen."
                }
            ),
            text(a.security.lost.clone()).size(13).color(look.text),
            small_button(look, "Copy details", Some(Message::CopyLost)),
        ]
        .spacing(8)
        .into()],
    ));
    if org {
        out.push(heading(look, "Remote help from IT"));
        let mut rows: Vec<El<'_>> = vec![note_text(
            look,
            "Your IT department can ask to see your screen to help you. You are always asked \
             first, you can pause or end it at any time, and your own mouse and keyboard keep \
             working.",
        )];
        if a.security.remote.is_empty() {
            rows.push(note_text(look, "No remote help sessions yet."));
        }
        for s in &a.security.remote {
            let what = match s.outcome {
                Outcome::Declined => "Declined".to_string(),
                Outcome::DeclinedAutomatically => "Not answered".to_string(),
                Outcome::Completed => {
                    let mut t = format!("Viewed {}", meridian_remote::duration(s.viewed));
                    if s.controlled > 0 {
                        t.push_str(&format!(
                            ", controlled {}",
                            meridian_remote::duration(s.controlled)
                        ));
                    }
                    t
                }
            };
            rows.push(line(
                a,
                "Session",
                Some(format!(
                    "{} · {} ({}) · ticket {} · {what}",
                    settings_sys::when(s.asked),
                    s.request.staff,
                    s.request.team,
                    s.request.ticket
                )),
                Space::new().into(),
            ));
        }
        out.push(card(look, rows));
        out.push(heading(look, "Protected apps"));
        let protected = meridian_config::protected::snapshot(&a.layers, a.purpose);
        let rows = meridian_config::protected::ProtectedApp::ALL
            .into_iter()
            .map(|app| {
                let name = match app {
                    meridian_config::protected::ProtectedApp::Terminal => "Terminal",
                    meridian_config::protected::ProtectedApp::AppearanceStudio => {
                        "Appearance Studio"
                    }
                };
                let state = match protected.get(app.key()).map(String::as_str) {
                    Some("password") => "Administrator password needed",
                    Some("hidden") => "Turned off",
                    _ => "Opens normally",
                };
                line(a, name, Some(state.into()), managed_badge(look))
            })
            .collect();
        out.push(card(look, rows));
    }
    out
}
