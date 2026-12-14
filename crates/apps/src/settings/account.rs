//! The Account page: fingerprint, audit log readers, people on this computer.

use super::*;
use iced::widget::column;
use meridian_config::words::{t, tf};

/// Settings → Account → Fingerprint (Milestone 16, D51).
pub(super) fn fingerprint_line(a: &App) -> El<'_> {
    let look = a.look;
    let ready = !a.busy;
    if let Some(step) = &a.finger {
        // Adding one now.
        let (words, more) = match step {
            fprint::Step::Touch(0) => (
                t("Touch the fingerprint reader with your finger.").into(),
                true,
            ),
            fprint::Step::Touch(n) => (
                tf(
                    "Good. Lift your finger and touch the reader again ({n} so far).",
                    &[("n", &n)],
                ),
                true,
            ),
            fprint::Step::Retry(why) => (why.clone(), true),
            fprint::Step::Done => (t("Fingerprint added.").into(), false),
            fprint::Step::Failed(why) => (why.clone(), false),
        };
        return line(
            a,
            t("Fingerprint"),
            Some(words),
            if more {
                Space::new().into()
            } else {
                small_button(look, t("Try again"), ready.then_some(Message::FingerAdd))
            },
        );
    }
    match a.account.fingerprints {
        None => line(
            a,
            t("Fingerprint"),
            Some(t("No fingerprint reader found on this computer.").into()),
            Space::new().into(),
        ),
        Some(0) => line(
            a,
            t("Fingerprint"),
            Some(t("Sign in and unlock by touching the reader.").into()),
            small_button(
                look,
                t("Add fingerprint"),
                ready.then_some(Message::FingerAdd),
            ),
        ),
        Some(n) => line(
            a,
            t("Fingerprint"),
            Some(if n == 1 {
                t("1 finger added. Use it at sign-in and on the lock screen.").into()
            } else {
                tf(
                    "{n} fingers added. Use them at sign-in and on the lock screen.",
                    &[("n", &n)],
                )
            }),
            row![
                small_button(look, t("Add another"), ready.then_some(Message::FingerAdd)),
                small_button(
                    look,
                    t("Remove all"),
                    ready.then_some(Message::FingerRemove)
                ),
            ]
            .spacing(8)
            .into(),
        ),
    }
}

/// Settings → Account → People on this computer (D74).
/// Who may read the audit log (D32), chosen here with the administrator
/// password (D96): each person on this computer, with Allow or Stop.
pub(super) fn auditor_section(a: &App) -> Vec<El<'_>> {
    let look = a.look;
    let ready = !a.busy;
    let acc = &a.account;
    let mut rows: Vec<El<'_>> = vec![note_text(
        look,
        if acc.auditors.is_empty() {
            t(
                "Nobody can read the audit log yet. Choose who can; the administrator \
             password is needed, and each change is recorded in the log.",
            )
        } else {
            t(
                "The people below marked \u{201c}Can read the audit log\u{201d} can open \
             the Audit Log app with their own password. Each change is recorded.",
            )
        },
    )];
    // Everyone on this computer, then any auditor who isn't listed there.
    let mut people: Vec<(&str, &str)> = acc
        .people
        .iter()
        .map(|(user, name, _)| (user.as_str(), name.as_str()))
        .collect();
    for user in &acc.auditors {
        if !people.iter().any(|(u, _)| u == user) {
            people.push((user, user));
        }
    }
    for (user, name) in people {
        let auditor = acc.auditors.iter().any(|u| u == user);
        rows.push(line(
            a,
            name,
            Some(if auditor {
                t("Can read the audit log").into()
            } else {
                t("Can\u{2019}t read the audit log").into()
            }),
            small_button(
                look,
                if auditor { t("Stop") } else { t("Allow") },
                ready.then_some(Message::SetAuditor(user.to_string(), !auditor)),
            ),
        ));
    }
    vec![heading(look, t("Audit log readers")), card(look, rows)]
}

pub(super) fn people_section(a: &App) -> Vec<El<'_>> {
    let look = a.look;
    let ready = !a.busy;
    let mut rows: Vec<El<'_>> = Vec::new();
    if a.organization() {
        rows.push(note_text(
            look,
            t("Your organization manages the accounts on this computer."),
        ));
        return vec![
            heading(look, t("People on this computer")),
            card(look, rows),
        ];
    }
    for (user, name, admin) in &a.account.people {
        let me = *user == a.account.user;
        let mut about = if *admin {
            t("Administrator").to_string()
        } else {
            t("Standard account").to_string()
        };
        if me {
            about.push_str(" · You");
        }
        rows.push(line(
            a,
            name,
            Some(about),
            text(user.clone()).size(13).color(look.text_2).into(),
        ));
    }
    match &a.person {
        None => rows.push(line(
            a,
            t("Add a person"),
            Some(t("They get their own account, files and settings.").into()),
            small_button(
                look,
                t("Add a person"),
                ready.then_some(Message::PersonForm(true)),
            ),
        )),
        Some(p) => {
            let ok =
                ready && !p.name.trim().is_empty() && !p.user.is_empty() && !p.password.is_empty();
            rows.push(
                column![
                    text(t("Add a person")).size(14).color(look.text),
                    input(look, t("Their name"), &p.name, Message::PersonName),
                    input(
                        look,
                        t("Account name (to sign in)"),
                        &p.user,
                        Message::PersonUser
                    ),
                    note_text(
                        look,
                        t("Small letters and numbers. It can't be changed later.")
                    ),
                    input(
                        look,
                        t("Password (at least 8 characters)"),
                        &p.password,
                        Message::PersonPassword
                    )
                    .secure(true),
                    input(look, t("Password again"), &p.again, Message::PersonAgain)
                        .secure(true)
                        .on_submit(Message::PersonAdd),
                    iced::widget::checkbox(p.admin)
                        .label(t(
                            "Administrator: can install apps and change settings for everyone"
                        ))
                        .size(16)
                        .text_size(13)
                        .on_toggle(Message::PersonAdmin),
                    note_text(
                        look,
                        t("The administrator password is needed to add a person.")
                    ),
                    row![
                        small_button(
                            look,
                            t("Cancel"),
                            ready.then_some(Message::PersonForm(false))
                        ),
                        primary_button(look, t("Add person"), ok.then_some(Message::PersonAdd)),
                    ]
                    .spacing(8),
                ]
                .spacing(6)
                .into(),
            );
        }
    }
    vec![
        heading(look, t("People on this computer")),
        card(look, rows),
    ]
}

pub(super) fn account_page(a: &App) -> Vec<El<'_>> {
    let look = a.look;
    let acc = &a.account;
    let ready = !a.busy;
    // No "You" heading above the first card (your request).
    let mut out = vec![
        card(
            look,
            vec![
                line(
                    a,
                    t("Account name"),
                    Some(t("Used to sign in. It cannot be changed.").into()),
                    text(acc.user.clone()).size(14).color(look.text_2).into(),
                ),
                column![
                    text(t("Your name")).size(14).color(look.text),
                    row![
                        input(look, t("Your name"), &a.name_edit, Message::NameEdit)
                            .on_submit(Message::SaveName),
                        small_button(
                            look,
                            t("Save"),
                            (ready && a.name_edit.trim() != acc.name).then_some(Message::SaveName)
                        ),
                    ]
                    .spacing(8)
                    .align_y(Alignment::Center),
                ]
                .spacing(6)
                .into(),
                column![
                    text(t("Change password")).size(14).color(look.text),
                    note_text(
                        look,
                        t("At least 8 characters. You will be asked for your current password.")
                    ),
                    input(look, t("New password"), &a.password, Message::Password).secure(true),
                    input(
                        look,
                        t("New password again"),
                        &a.password_again,
                        Message::PasswordAgain
                    )
                    .secure(true)
                    .on_submit(Message::SavePassword),
                    primary_button(
                        look,
                        t("Change password"),
                        (ready && !a.password.is_empty()).then_some(Message::SavePassword)
                    ),
                ]
                .spacing(6)
                .into(),
                fingerprint_line(a),
            ],
        ),
    ];
    out.extend(people_section(a));
    out.push(heading(look, t("Work or school")));
    if a.organization() {
        let rows = vec![line(
            a,
            t("Connected to an organization"),
            Some(if acc.organization_address.is_empty() {
                t("This computer is managed by your organization.").into()
            } else {
                tf("Managed by {v1}.", &[("v1", &acc.organization_address)])
            }),
            small_button(look, t("Disconnect"), ready.then_some(Message::Disconnect)),
        )];
        out.push(card(look, rows));
        out.extend(auditor_section(a));
    } else {
        out.push(card(
            look,
            vec![column![
                text(t("Connect to an organization")).size(14).color(look.text),
                note_text(
                    look,
                    t(
                        "For a computer from your work or school. Type the address IT gave you; \
                     an administrator password is needed. Your organization can then manage \
                     security settings and see an activity log."
                    )
                ),
                row![
                    input(look, "organization.example", &a.address, Message::Address)
                        .on_submit(Message::Connect),
                    primary_button(
                        look,
                        t("Connect"),
                        (ready && !a.address.trim().is_empty()).then_some(Message::Connect)
                    ),
                ]
                .spacing(8)
                .align_y(Alignment::Center),
            ]
            .spacing(6)
            .into()],
        ));
    }
    out
}
