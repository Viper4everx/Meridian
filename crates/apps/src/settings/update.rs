//! What each message does (a click, a choice, a finished job).

use super::*;
use meridian_config::words::{t};

pub(super) fn update(a: &mut App, message: Message) -> Task<Message> {
    match message {
        Message::Open(page) => {
            a.page = page;
            a.list_open = false;
            a.note = None;
            return load_page(page);
        }
        Message::ShowList => a.list_open = true,
        Message::Query(q) => {
            a.query = q;
            // Typing in the search box opens the first page that matches.
            if let Some(page) = Page::ALL.into_iter().find(|p| p.matches(&a.query)) {
                if page != a.page && !a.query.trim().is_empty() {
                    a.page = page;
                    a.note = None;
                    return load_page(page);
                }
            }
        }
        Message::Loaded(l) => {
            a.busy = false;
            match l {
                Loaded::Account(acc) => {
                    a.name_edit.clone_from(&acc.name);
                    a.account = acc;
                }
                Loaded::Network(n, home) => {
                    a.network = n;
                    a.homenet = home;
                }
                Loaded::Sound(d) => a.devices = d,
                Loaded::Power(m) => a.modes = m,
                Loaded::Clock(c) => a.clock = c,
                Loaded::Language(l) => a.language = l,
                Loaded::Security(s) => a.security = s,
                Loaded::About(ab) => a.about = ab,
            }
        }
        Message::InstallNvidia => {
            a.nvidia_job = NvidiaJob::Working;
            return Task::perform(settings_sys::install_nvidia(), Message::NvidiaDone);
        }
        Message::NvidiaDone(result) => {
            let added_key = matches!(&result, Ok(code) if !code.is_empty());
            a.nvidia_job = match result {
                Ok(code) => NvidiaJob::Done(code),
                Err(why) => NvidiaJob::Failed(why),
            };
            if added_key {
                return Task::perform(disk_state(), |(disk, _, _, _)| {
                    Message::NvidiaChip(disk == "chip")
                });
            }
        }
        Message::NvidiaChip(chip) => a.nvidia_chip = chip,
        Message::Set(section, key, value) => return save(section, key, value),
        Message::Saved(result) => {
            a.reload_layers();
            a.note = result.err().map(|e| (e, false));
        }
        Message::Done(result, good) => {
            a.busy = false;
            a.reload_layers();
            a.note = Some(match result {
                Ok(()) => (good.to_string(), true),
                Err(e) if e.contains("Not authorized") || e.contains("dismissed") => (
                    t("Nothing was changed: the password was not given.").into(),
                    false,
                ),
                Err(e) => (e, false),
            });
            return load_page(a.page);
        }
        Message::SettingsChanged => a.reload_layers(),
        Message::Resized(w) => a.width = w,
        Message::Focus(f) => a.focused = f,
        Message::NameEdit(n) => a.name_edit = n,
        Message::SaveName => {
            let name = a.name_edit.clone();
            a.busy = true;
            return Task::perform(
                async move { system_unit(AUDIT, "SetRealName", (name,)).await },
                |r| Message::Done(r, t("Your name was changed.")),
            );
        }
        Message::PersonForm(open) => {
            a.person = open.then(NewPerson::default);
        }
        Message::PersonName(n) => {
            if let Some(p) = a.person.as_mut() {
                if !p.user_typed {
                    p.user = suggest_account(&n);
                }
                p.name = n;
            }
        }
        Message::PersonUser(u) => {
            if let Some(p) = a.person.as_mut() {
                p.user_typed = !u.is_empty();
                p.user = u;
            }
        }
        Message::PersonPassword(pw) => {
            if let Some(p) = a.person.as_mut() {
                p.password = pw;
            }
        }
        Message::PersonAgain(pw) => {
            if let Some(p) = a.person.as_mut() {
                p.again = pw;
            }
        }
        Message::PersonAdmin(on) => {
            if let Some(p) = a.person.as_mut() {
                p.admin = on;
            }
        }
        Message::PersonAdd => {
            let Some(p) = a.person.as_mut() else {
                return Task::none();
            };
            if p.name.trim().is_empty() || p.user.is_empty() {
                a.note = Some((t("Type the person's name and account name.").into(), false));
                return Task::none();
            }
            if p.password != p.again {
                a.note = Some((t("The two passwords are not the same.").into(), false));
                return Task::none();
            }
            if p.password.chars().count() < 8 {
                a.note = Some((t("Use at least 8 characters.").into(), false));
                return Task::none();
            }
            let body = (
                p.name.trim().to_string(),
                p.user.clone(),
                std::mem::take(&mut p.password),
                p.admin,
            );
            p.again.clear();
            a.busy = true;
            return Task::perform(
                async move { system_unit(AUDIT, "AddPerson", body).await },
                Message::PersonAdded,
            );
        }
        Message::PersonAdded(result) => {
            if result.is_ok() {
                a.person = None;
            }
            return update(
                a,
                Message::Done(result, t("The person was added. They can sign in now.")),
            );
        }
        Message::Password(p) => a.password = p,
        Message::PasswordAgain(p) => a.password_again = p,
        Message::SavePassword => {
            if a.password != a.password_again {
                a.note = Some((t("The two passwords are not the same.").into(), false));
                return Task::none();
            }
            if a.password.chars().count() < 8 {
                a.note = Some((t("Use at least 8 characters.").into(), false));
                return Task::none();
            }
            let pw = std::mem::take(&mut a.password);
            a.password_again.clear();
            a.busy = true;
            return Task::perform(
                async move { system_unit(AUDIT, "SetPassword", (pw,)).await },
                |r| Message::Done(r, t("Your password was changed.")),
            );
        }
        Message::Address(t) => a.address = t,
        Message::Connect => {
            if let Err(e) = meridian_config::organization::check_address(&a.address) {
                a.note = Some((e.to_string(), false));
                return Task::none();
            }
            let address = a.address.trim().to_string();
            a.busy = true;
            return Task::perform(
                async move { system_unit(AUDIT, "ConnectOrganization", (address,)).await },
                |r| Message::Done(r, t("Connected. This is now an organization computer.")),
            );
        }
        Message::SetAuditor(user, on) => {
            a.busy = true;
            return Task::perform(
                async move { system_unit(AUDIT, "SetAuditor", (user, on)).await },
                move |r| {
                    Message::Done(
                        r,
                        if on {
                            t("Saved. They can read the audit log from their next sign-in.")
                        } else {
                            t("Saved. They can no longer read the audit log.")
                        },
                    )
                },
            );
        }
        Message::Disconnect => {
            a.busy = true;
            return Task::perform(
                async move { system_unit(AUDIT, "DisconnectOrganization", ()).await },
                |r| Message::Done(r, t("Disconnected. This is now a personal computer.")),
            );
        }
        Message::ForgetWifi(name) => {
            return command(
                "nmcli",
                vec!["connection".into(), "delete".into(), "id".into(), name],
                t("The network was forgotten."),
            )
        }
        Message::VpnUp(name) => {
            return command(
                "nmcli",
                vec!["connection".into(), "up".into(), "id".into(), name],
                t("The VPN is connected."),
            )
        }
        Message::VpnDown(name) => {
            return command(
                "nmcli",
                vec!["connection".into(), "down".into(), "id".into(), name],
                t("The VPN is disconnected."),
            )
        }
        Message::ForgetBluetooth(address) => {
            return command(
                "bluetoothctl",
                vec!["remove".into(), address],
                t("The device was forgotten."),
            )
        }
        Message::OutputDevice(id) | Message::InputDevice(id) => {
            return Task::perform(
                sound::wpctl(vec!["set-default".into(), id.to_string()]),
                |()| Message::Open(Page::Sound),
            );
        }
        Message::PowerMode(mode) => {
            a.modes.active.clone_from(&mode);
            return Task::perform(
                async move {
                    let conn = zbus::Connection::system()
                        .await
                        .map_err(|e| e.to_string())?;
                    battery::set_mode(&conn, mode).await
                },
                |r| Message::Done(r, t("The power mode was changed.")),
            );
        }
        Message::ZoneQuery(q) => a.zone_query = q,
        Message::Zone(zone) => {
            a.zone_query.clear();
            return Task::perform(
                async move { system_unit(TIMEDATE, "SetTimezone", (zone, true)).await },
                |r| Message::Done(r, t("The time zone was changed.")),
            );
        }
        Message::Automatic(on) => {
            return Task::perform(
                async move { system_unit(TIMEDATE, "SetNTP", (on, true)).await },
                |r| Message::Done(r, t("Saved.")),
            );
        }
        Message::LanguagePick(locale) => {
            let formats = if a.language.formats.is_empty() {
                a.language.language.clone()
            } else {
                a.language.formats.clone()
            };
            return set_locale(
                locale,
                formats,
                t("Language changed. Apps already open switch when you open them again."),
            );
        }
        Message::FormatsPick(formats) => {
            let lang = a.language.language.clone();
            return set_locale(
                lang,
                formats,
                t("Formats changed. Apps already open switch when you open them again."),
            );
        }
        Message::LayoutQuery(q) => a.layout_query = q,
        Message::Layout(layout) => {
            let layouts = settings_sys::toggle_layout(&a.language.layouts, &layout);
            a.layout_query.clear();
            return Task::perform(
                async move { system_unit(LANGUAGE, "SetKeyboardLayouts", (layouts,)).await },
                |r| Message::Done(r, t("Keyboard layouts changed.")),
            );
        }
        Message::Report(when) => {
            a.reported.insert(when);
            let text = settings_sys::when(u64::try_from(when).unwrap_or(0));
            return Task::perform(
                async move { system_unit(AUDIT, "ReportSignIn", (text,)).await },
                |r| Message::Done(r, t("Reported. Your IT department will see it.")),
            );
        }
        Message::Firewall(on) => {
            a.busy = true;
            return Task::perform(
                async move { system_unit(FIREWALL, "SetEnabled", (on,)).await },
                move |r| {
                    Message::Done(
                        r,
                        if on {
                            t("The firewall is on.")
                        } else {
                            t("The firewall is off. Turn it back on soon.")
                        },
                    )
                },
            );
        }
        Message::FingerAdd => {
            a.finger = Some(fprint::Step::Touch(0));
            return Task::run(fprint::enroll(a.account.user.clone()), Message::FingerStep);
        }
        Message::FingerStep(step) => {
            let done = step == fprint::Step::Done;
            a.finger = Some(step);
            if done {
                a.finger = None;
                a.note = Some((t("Fingerprint added.").into(), true));
                return load_page(a.page);
            }
        }
        Message::FingerRemove => {
            a.busy = true;
            a.finger = None;
            let user = a.account.user.clone();
            return Task::perform(fprint::remove_all(user), |r| {
                Message::Done(r, t("Fingerprints removed."))
            });
        }
        Message::DiskPass(t) => a.disk_pass = t,
        Message::DiskPin(t) => a.disk_pin = t,
        Message::DiskPin2(t) => a.disk_pin2 = t,
        Message::DiskSetUp => {
            if a.disk_pin != a.disk_pin2 {
                a.note = Some((t("The two PINs are not the same.").into(), false));
                return Task::none();
            }
            a.busy = true;
            let pass = std::mem::take(&mut a.disk_pass);
            let pin = std::mem::take(&mut a.disk_pin);
            a.disk_pin2.clear();
            return Task::perform(
                async move { system_unit(DISK, "SetUpChipPin", (pass, pin)).await },
                |r| Message::Done(r, t("Done. At start-up, type your PIN to unlock the disk.")),
            );
        }
        Message::RecoveryShow => {
            a.busy = true;
            return Task::perform(recovery_key("ShowRecoveryKey", None), Message::RecoveryShown);
        }
        Message::RecoveryPass(t) => a.recovery_pass = t,
        Message::RecoveryNew => {
            a.busy = true;
            let pass = std::mem::take(&mut a.recovery_pass);
            return Task::perform(
                recovery_key("NewRecoveryKey", Some(pass)),
                Message::RecoveryShown,
            );
        }
        Message::RecoveryShown(result) => {
            a.busy = false;
            match result {
                Ok(key) => {
                    a.recovery_key = Some(key);
                    a.note = None;
                }
                Err(e) if e.contains("Not authorized") || e.contains("dismissed") => {
                    a.note = Some((t("Nothing was shown: the password was not given.").into(), false));
                }
                Err(e) => a.note = Some((e, false)),
            }
        }
        Message::RecoverySaved => {
            a.busy = true;
            a.recovery_key = None;
            return Task::perform(
                async move { system_unit(DISK, "RecoveryKeySaved", ()).await },
                |r| {
                    Message::Done(
                        r,
                        t("Keep your recovery key somewhere safe. This computer no longer keeps a copy."),
                    )
                },
            );
        }
        Message::HomeName(t) => a.hn_name = t,
        Message::HomeCode(t) => a.hn_code = t,
        Message::HomeCreate | Message::HomeJoin | Message::HomeShowCode | Message::HomeLeave => {
            let (method, arg, good) = match message {
                Message::HomeCreate => (
                    t("Create"),
                    a.hn_name.trim().to_string(),
                    t("Your home network is ready."),
                ),
                Message::HomeJoin => (
                    t("Join"),
                    a.hn_code.clone(),
                    t("This computer joined the home network."),
                ),
                Message::HomeShowCode => (
                    "ShowCode",
                    String::new(),
                    t("Type the code on the other computer."),
                ),
                _ => (
                    t("Leave"),
                    String::new(),
                    t("This computer left the home network."),
                ),
            };
            a.busy = true;
            if method == "Join" {
                a.note = Some((t("Looking for the computer showing the code…").into(), true));
            }
            return Task::perform(
                async move {
                    tokio::task::spawn_blocking(move || {
                        meridian_shell::home_source::call(method, (arg, Vec::new())).map(|_| ())
                    })
                    .await
                    .unwrap_or_else(|e| Err(e.to_string()))
                },
                move |r| Message::Done(r, good),
            );
        }
        Message::CopyLost => {
            a.note = Some((t("Copied.").into(), true));
            return iced::clipboard::write(a.security.lost.clone());
        }
        Message::OpenShortcuts => spawn("meridian-shortcuts", &[]),
        Message::PlaySound(name) => meridian_shell::sounds::play(&name),
        Message::Speed(v) => a.speed = v,
        Message::SpeedDone => {
            return save(
                "touchpad",
                "pointer_speed",
                (a.speed.round() as i64).clamp(-100, 100).to_string(),
            )
        }
        Message::OpenAppearance => spawn("meridian-appearance", &[]),
    }
    Task::none()
}

/// The language (LANG) and the formats (LC_TIME, LC_NUMERIC,
/// LC_MONETARY, LC_PAPER, LC_MEASUREMENT).
pub(super) fn set_locale(lang: String, formats: String, good: &'static str) -> Task<Message> {
    let mut list = vec![format!("LANG={lang}")];
    if !formats.is_empty() && formats != lang {
        for part in [
            "LC_TIME",
            "LC_NUMERIC",
            "LC_MONETARY",
            "LC_PAPER",
            "LC_MEASUREMENT",
        ] {
            list.push(format!("{part}={formats}"));
        }
    }
    Task::perform(
        async move { system_unit(LANGUAGE, "SetLanguage", (list,)).await },
        move |r| Message::Done(r, good),
    )
}
