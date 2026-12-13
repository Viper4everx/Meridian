//! The D-Bus interface (org.meridian.Audit1) other programs call, and the
//! signal that tells Audit Log windows about new records.

use super::*;

#[derive(serde::Serialize)]
pub(super) struct Status {
    purpose: Purpose,
    records: u64,
    server: String,
    waiting_for_server: u64,
    retention_days: u32,
}

#[derive(serde::Serialize)]
pub(super) struct RecentRecord<'a> {
    #[serde(flatten)]
    record: &'a Record,
    category: meridian_audit::Category,
    description: String,
}

/// Sends `RecordAdded` after records are added (a burst gives one).
pub(super) async fn announce_records(conn: zbus::Connection, mut news: tokio::sync::watch::Receiver<()>) {
    while news.changed().await.is_ok() {
        if let Ok(iface) = conn
            .object_server()
            .interface::<_, Audit>(meridian_audit::client::AUDIT_PATH)
            .await
        {
            let _ = Audit::record_added(iface.signal_emitter()).await;
        }
    }
}

#[zbus::interface(name = "org.meridian.Audit1")]
impl Audit {
    /// A record was added: open Audit Log windows ask for the new count.
    /// It says nothing about the record itself.
    #[zbus(signal)]
    async fn record_added(emitter: &SignalEmitter<'_>) -> zbus::Result<()>;

    /// Records one event (JSON, see `meridian_audit::Event`).
    async fn record(
        &self,
        #[zbus(header)] header: Header<'_>,
        #[zbus(connection)] conn: &zbus::Connection,
        event: String,
    ) -> zbus::fdo::Result<()> {
        let event =
            Event::from_json(&event).map_err(|e| zbus::fdo::Error::InvalidArgs(e.to_string()))?;
        // Changing the purpose and reading the log are recorded by the
        // daemon itself; nobody may send those events.
        if matches!(
            event,
            Event::PurposeChanged { .. }
                | Event::LogViewed
                | Event::IntegrityChecked { .. }
                | Event::SignInReported { .. }
        ) {
            return Err(zbus::fdo::Error::AccessDenied(
                "only the audit service records this kind of event".into(),
            ));
        }
        let caller = identify(conn, &header).await?;
        if matches!(event, Event::SignedIn) {
            keep_sign_in(&self.paths.state_dir.join(SIGN_INS_FILE), &caller.user);
        }
        let sender = Sender {
            user: caller.user,
            uid: caller.uid,
            source: caller.program,
        };
        self.add(&sender, event).await.map(|_| ())
    }

    /// "personal" or "organization".
    #[zbus(property)]
    async fn purpose(&self) -> String {
        self.state.lock().await.purpose.to_string()
    }

    /// Changes the computer's purpose (administrator password).
    async fn set_purpose(
        &self,
        #[zbus(header)] header: Header<'_>,
        #[zbus(connection)] conn: &zbus::Connection,
        #[zbus(signal_emitter)] emitter: SignalEmitter<'_>,
        purpose: String,
    ) -> zbus::fdo::Result<()> {
        let to: Purpose = purpose.parse().map_err(|e: meridian_config::BadPurpose| {
            zbus::fdo::Error::InvalidArgs(e.to_string())
        })?;
        let caller = identify(conn, &header).await?;
        authorize(conn, &caller, ACTION_CHANGE_PURPOSE).await?;
        self.apply_purpose(&caller, to, &emitter).await
    }

    /// Settings → Account → Work or school → Connect (Milestone 14):
    /// the organization's address and the administrator password; the
    /// computer becomes an organization computer (made-up organization
    /// until a real management system exists, D42).
    async fn connect_organization(
        &self,
        #[zbus(header)] header: Header<'_>,
        #[zbus(connection)] conn: &zbus::Connection,
        #[zbus(signal_emitter)] emitter: SignalEmitter<'_>,
        address: String,
    ) -> zbus::fdo::Result<()> {
        let address = meridian_config::organization::check_address(&address)
            .map_err(|e| zbus::fdo::Error::InvalidArgs(e.to_string()))?;
        let caller = identify(conn, &header).await?;
        authorize(conn, &caller, ACTION_CHANGE_PURPOSE).await?;
        meridian_config::organization::write(
            std::path::Path::new(meridian_config::organization::ORGANIZATION_FILE),
            &address,
        )
        .map_err(failed)?;
        info!(%address, by = %caller.user, "connected to an organization");
        self.apply_purpose(&caller, Purpose::Organization, &emitter)
            .await
    }

    /// Work or school → Disconnect (administrator password).
    async fn disconnect_organization(
        &self,
        #[zbus(header)] header: Header<'_>,
        #[zbus(connection)] conn: &zbus::Connection,
        #[zbus(signal_emitter)] emitter: SignalEmitter<'_>,
    ) -> zbus::fdo::Result<()> {
        let caller = identify(conn, &header).await?;
        authorize(conn, &caller, ACTION_CHANGE_PURPOSE).await?;
        self.apply_purpose(&caller, Purpose::Personal, &emitter)
            .await?;
        meridian_config::organization::forget(std::path::Path::new(
            meridian_config::organization::ORGANIZATION_FILE,
        ))
        .map_err(failed)
    }

    /// Settings → Security: your own recent sign-ins, newest first, as
    /// seconds since 1970 (kept on every computer, the last 100 in all).
    async fn sign_ins(
        &self,
        #[zbus(header)] header: Header<'_>,
        #[zbus(connection)] conn: &zbus::Connection,
    ) -> zbus::fdo::Result<Vec<i64>> {
        let caller = identify(conn, &header).await?;
        let text =
            std::fs::read_to_string(self.paths.state_dir.join(SIGN_INS_FILE)).unwrap_or_default();
        Ok(own_sign_ins(&text, &caller.user, 10))
    }

    /// Settings → Security → Report to IT (organization computers): the
    /// person says a sign-in was not them. Recorded for IT.
    async fn report_sign_in(
        &self,
        #[zbus(header)] header: Header<'_>,
        #[zbus(connection)] conn: &zbus::Connection,
        when: String,
    ) -> zbus::fdo::Result<()> {
        let caller = identify(conn, &header).await?;
        if !self.is_organization().await {
            return Err(zbus::fdo::Error::AccessDenied(
                "only organization computers report to IT".into(),
            ));
        }
        self.add(
            &daemon_sender(&caller.user, caller.uid),
            Event::SignInReported { when },
        )
        .await?;
        Ok(())
    }

    /// The connected organization's address ("" on personal computers).
    async fn organization(&self) -> String {
        if !self.state.lock().await.purpose.is_organization() {
            return String::new();
        }
        meridian_config::organization::read(std::path::Path::new(
            meridian_config::organization::ORGANIZATION_FILE,
        ))
        .unwrap_or_default()
    }

    /// Settings → Account: your name as others see it. Your own password
    /// is asked (polkit `auth_self`).
    async fn set_real_name(
        &self,
        #[zbus(header)] header: Header<'_>,
        #[zbus(connection)] conn: &zbus::Connection,
        name: String,
    ) -> zbus::fdo::Result<()> {
        let name = check_real_name(&name).map_err(zbus::fdo::Error::InvalidArgs)?;
        let caller = identify(conn, &header).await?;
        authorize(conn, &caller, ACTION_ACCOUNT_CHANGE).await?;
        let ok = outside_sandbox(&["usermod", "-c", &name, &caller.user])
            .await
            .map_err(failed)?;
        if !ok {
            return Err(failed("your name could not be changed"));
        }
        self.add(
            &daemon_sender(&caller.user, caller.uid),
            Event::SettingChanged {
                section: "account".into(),
                key: "name".into(),
                from: String::new(),
                to: name,
            },
        )
        .await?;
        Ok(())
    }

    /// Settings → Account → People on this computer (D74): everyone's
    /// account name, name, and whether they are an administrator.
    async fn people(&self) -> Vec<(String, String, bool)> {
        let read = |p| std::fs::read_to_string(p).unwrap_or_default();
        crate::people::people_in(&read("/etc/passwd"), &read("/etc/group"))
    }

    /// Adds a person (D74): personal computers only, with the
    /// administrator password; recorded. The password is never logged.
    async fn add_person(
        &self,
        #[zbus(header)] header: Header<'_>,
        #[zbus(connection)] conn: &zbus::Connection,
        name: String,
        user: String,
        password: String,
        admin: bool,
    ) -> zbus::fdo::Result<()> {
        let caller = identify(conn, &header).await?;
        if self.is_organization().await {
            return Err(zbus::fdo::Error::AccessDenied(
                "Your organization manages the accounts on this computer.".into(),
            ));
        }
        if std::fs::read_to_string("/proc/cmdline")
            .is_ok_and(|c| c.split_whitespace().any(|w| w == "boot=live"))
        {
            return Err(zbus::fdo::Error::AccessDenied(
                "Install Amana first: nothing is kept in Try Amana.".into(),
            ));
        }
        let name = check_real_name(&name).map_err(zbus::fdo::Error::InvalidArgs)?;
        check_password(&password).map_err(zbus::fdo::Error::InvalidArgs)?;
        let read = |p| std::fs::read_to_string(p).unwrap_or_default();
        let (passwd, group) = (read("/etc/passwd"), read("/etc/group"));
        crate::people::check_account_name(&user, &passwd, &group)
            .map_err(zbus::fdo::Error::InvalidArgs)?;
        authorize(conn, &caller, ACTION_ACCOUNTS).await?;
        let groups = crate::people::groups_for(admin, &group).join(",");
        let mut add = vec!["useradd", "-m", "-U", "-s", "/bin/bash", "-c", &name];
        if !groups.is_empty() {
            add.extend(["-G", &groups]);
        }
        add.push(&user);
        if !outside_sandbox(&add).await.map_err(failed)? {
            return Err(failed("the account could not be made"));
        }
        if !change_password(&user, &password).await.map_err(failed)? {
            let _ = outside_sandbox(&["userdel", "-r", &user]).await;
            return Err(failed("the password could not be set"));
        }
        info!(by = %caller.user, %user, admin, "person added");
        self.add(
            &daemon_sender(&caller.user, caller.uid),
            Event::SettingChanged {
                section: "accounts".into(),
                key: "added".into(),
                from: String::new(),
                to: if admin {
                    format!("{user} (administrator)")
                } else {
                    user.clone()
                },
            },
        )
        .await?;
        Ok(())
    }

    /// Settings → Account: a new password. The current one is asked first
    /// (polkit `auth_self`); the new one is never logged.
    async fn set_password(
        &self,
        #[zbus(header)] header: Header<'_>,
        #[zbus(connection)] conn: &zbus::Connection,
        password: String,
    ) -> zbus::fdo::Result<()> {
        check_password(&password).map_err(zbus::fdo::Error::InvalidArgs)?;
        let caller = identify(conn, &header).await?;
        authorize(conn, &caller, ACTION_ACCOUNT_CHANGE).await?;
        if !change_password(&caller.user, &password)
            .await
            .map_err(failed)?
        {
            return Err(failed("the password could not be changed"));
        }
        self.add(
            &daemon_sender(&caller.user, caller.uid),
            Event::SettingChanged {
                section: "account".into(),
                key: "password".into(),
                from: String::new(),
                to: "changed".into(),
            },
        )
        .await?;
        Ok(())
    }

    /// The newest records as JSON, newest first (administrator password).
    async fn recent(
        &self,
        #[zbus(header)] header: Header<'_>,
        #[zbus(connection)] conn: &zbus::Connection,
        count: u32,
    ) -> zbus::fdo::Result<String> {
        let caller = identify(conn, &header).await?;
        authorize(conn, &caller, ACTION_READ_LOG).await?;
        // Viewing the log is itself recorded, before the records are read,
        // so it is part of what the viewer sees.
        self.add(&daemon_sender(&caller.user, caller.uid), Event::LogViewed)
            .await?;
        let state = self.state.lock().await;
        let Some(store) = state.store.as_ref() else {
            return Ok("[]".to_string());
        };
        let records = store
            .recent(count.min(MAX_RECENT) as usize)
            .map_err(failed)?;
        let shown: Vec<RecentRecord<'_>> = records
            .iter()
            .map(|record| RecentRecord {
                record,
                category: record.event.category(),
                description: record.event.describe(),
            })
            .collect();
        serde_json::to_string(&shown).map_err(failed)
    }

    /// Checks the chain (administrator password). Returns the result as
    /// JSON and records that the check was made.
    async fn verify(
        &self,
        #[zbus(header)] header: Header<'_>,
        #[zbus(connection)] conn: &zbus::Connection,
    ) -> zbus::fdo::Result<String> {
        let caller = identify(conn, &header).await?;
        // An unlocked Audit Log window does not ask again.
        if !self.is_viewer(&caller.bus_name).await {
            authorize(conn, &caller, ACTION_READ_LOG).await?;
        }
        let integrity = {
            let state = self.state.lock().await;
            match state.store.as_ref() {
                Some(store) => store.verify().map_err(failed)?,
                None => Integrity::Intact { records: 0 },
            }
        };
        self.add(
            &daemon_sender(&caller.user, caller.uid),
            Event::IntegrityChecked {
                result: integrity.describe(),
            },
        )
        .await?;
        serde_json::to_string(&integrity).map_err(failed)
    }

    /// The Audit Log app opens: an auditor's password (polkit asks for one
    /// of the auditors, decision D32). Opening is recorded before anything
    /// is shown. The window stays unlocked until it closes.
    async fn open(
        &self,
        #[zbus(header)] header: Header<'_>,
        #[zbus(connection)] conn: &zbus::Connection,
    ) -> zbus::fdo::Result<()> {
        let caller = identify(conn, &header).await?;
        authorize(conn, &caller, ACTION_READ_LOG).await?;
        self.add(&daemon_sender(&caller.user, caller.uid), Event::LogViewed)
            .await?;
        self.viewers.lock().await.insert(caller.bus_name);
        Ok(())
    }

    /// Records for an unlocked window, newest first, as JSON: the newest
    /// `max` when `after` is 0, otherwise those after record `after`.
    async fn records(
        &self,
        #[zbus(header)] header: Header<'_>,
        #[zbus(connection)] conn: &zbus::Connection,
        after: u64,
        max: u32,
    ) -> zbus::fdo::Result<String> {
        let caller = identify(conn, &header).await?;
        if !self.is_viewer(&caller.bus_name).await {
            return Err(zbus::fdo::Error::AccessDenied(
                "unlock the audit log first".into(),
            ));
        }
        let state = self.state.lock().await;
        let Some(store) = state.store.as_ref() else {
            return Ok("[]".to_string());
        };
        let mut records = if after == 0 {
            store.recent(max.min(MAX_RECENT) as usize).map_err(failed)?
        } else {
            let mut newer = store.records_after(after).map_err(failed)?;
            newer.reverse();
            newer.truncate(max.min(MAX_RECENT) as usize);
            newer
        };
        records.sort_by_key(|r| std::cmp::Reverse(r.seq));
        serde_json::to_string(&records).map_err(failed)
    }

    /// The whole log as CSV for an unlocked window, which saves it as
    /// `file` in Downloads. The export is recorded.
    async fn export_csv(
        &self,
        #[zbus(header)] header: Header<'_>,
        #[zbus(connection)] conn: &zbus::Connection,
        file: String,
    ) -> zbus::fdo::Result<String> {
        let caller = identify(conn, &header).await?;
        if !self.is_viewer(&caller.bus_name).await {
            return Err(zbus::fdo::Error::AccessDenied(
                "unlock the audit log first".into(),
            ));
        }
        self.add(
            &daemon_sender(&caller.user, caller.uid),
            Event::LogExported { file },
        )
        .await?;
        let state = self.state.lock().await;
        let Some(store) = state.store.as_ref() else {
            return Ok(meridian_audit::table::to_csv(&[]));
        };
        let all = store.records_after(0).map_err(failed)?;
        Ok(meridian_audit::table::to_csv(&all))
    }

    /// A protected app is about to open (Terminal, Appearance Studio,
    /// decision D32 / blueprint 7.2-7.3). Refused when IT hides the app;
    /// asks for the administrator password when IT protects it. Answers
    /// whether a password was asked. Terminal sessions are recorded either
    /// way, with that answer.
    async fn authorize_app(
        &self,
        #[zbus(header)] header: Header<'_>,
        #[zbus(connection)] conn: &zbus::Connection,
        app: String,
    ) -> zbus::fdo::Result<bool> {
        use meridian_config::protected::{access, Access, ProtectedApp};
        let which = ProtectedApp::parse(&app)
            .ok_or_else(|| zbus::fdo::Error::InvalidArgs(format!("not a protected app: {app}")))?;
        let caller = identify(conn, &header).await?;
        let purpose = self.state.lock().await.purpose;
        let layers = Layers::load(&self.paths.settings, purpose);
        let password = match access(&layers, purpose, which) {
            Access::Hidden => {
                return Err(zbus::fdo::Error::AccessDenied(
                    "your organization has turned this app off".into(),
                ))
            }
            Access::Password => {
                authorize(conn, &caller, which.polkit_action()).await?;
                if which == ProtectedApp::AppearanceStudio {
                    self.appearance_unlocked
                        .lock()
                        .await
                        .insert(caller.uid, std::time::Instant::now());
                }
                true
            }
            Access::Open => false,
        };
        if which == ProtectedApp::Terminal {
            let sender = Sender {
                user: caller.user.clone(),
                uid: caller.uid,
                source: caller.program.clone(),
            };
            self.add(
                &sender,
                Event::TerminalOpened {
                    password_required: password,
                },
            )
            .await?;
        }
        Ok(password)
    }

    /// May the caller change the look now? "open", "unlocked" (password
    /// given in the last 30 minutes), "locked" or "hidden". The settings
    /// service asks before saving an appearance change.
    async fn appearance_access(
        &self,
        #[zbus(header)] header: Header<'_>,
        #[zbus(connection)] conn: &zbus::Connection,
    ) -> zbus::fdo::Result<String> {
        use meridian_config::protected::{access, Access, ProtectedApp};
        let caller = identify(conn, &header).await?;
        let purpose = self.state.lock().await.purpose;
        let layers = Layers::load(&self.paths.settings, purpose);
        Ok(
            match access(&layers, purpose, ProtectedApp::AppearanceStudio) {
                Access::Open => "open",
                Access::Hidden => "hidden",
                Access::Password => {
                    let unlocked = self
                        .appearance_unlocked
                        .lock()
                        .await
                        .get(&caller.uid)
                        .is_some_and(|t| t.elapsed() < APPEARANCE_UNLOCK);
                    if unlocked {
                        "unlocked"
                    } else {
                        "locked"
                    }
                }
            }
            .to_string(),
        )
    }

    /// Appearance Studio's Lock button.
    async fn lock_appearance(
        &self,
        #[zbus(header)] header: Header<'_>,
        #[zbus(connection)] conn: &zbus::Connection,
    ) -> zbus::fdo::Result<()> {
        let caller = identify(conn, &header).await?;
        self.appearance_unlocked.lock().await.remove(&caller.uid);
        Ok(())
    }

    /// How each protected app may open now: {"terminal": "password", ...}.
    /// Anyone may ask (the drawer hides hidden apps).
    async fn protected_apps(&self) -> std::collections::BTreeMap<String, String> {
        let purpose = self.state.lock().await.purpose;
        let layers = Layers::load(&self.paths.settings, purpose);
        meridian_config::protected::snapshot(&layers, purpose)
    }

    /// Connects a network drive for the caller (Nexus's Shared Drives,
    /// decision D35) and answers where it is. Only the person signed in at
    /// the computer may (polkit). The password is handed to the mount in a
    /// private file that is deleted at once, and is never logged.
    async fn connect_drive(
        &self,
        #[zbus(header)] header: Header<'_>,
        #[zbus(connection)] conn: &zbus::Connection,
        address: String,
        user: String,
        password: String,
    ) -> zbus::fdo::Result<String> {
        use meridian_config::drives;
        let share = drives::parse(&address)
            .map_err(|why| zbus::fdo::Error::InvalidArgs(why.to_string()))?;
        if !drives::user_ok(&user) || password.contains(['\n', '\r', '\0']) || password.len() > 256
        {
            return Err(zbus::fdo::Error::InvalidArgs(
                "That user name or password can't be used.".into(),
            ));
        }
        let caller = identify(conn, &header).await?;
        authorize(conn, &caller, ACTION_CONNECT_DRIVE).await?;
        let dir = drive_dir(caller.uid, &drives::folder_name(&share.label()))?;
        if is_mounted(&dir) {
            return Ok(dir.to_string_lossy().into_owned());
        }
        let owner = format!(
            "uid={uid},gid={gid}",
            uid = caller.uid,
            gid = primary_gid(caller.uid)
        );
        let safe = "nosuid,nodev,noexec";
        let result = match share.protocol {
            drives::Protocol::Smb => {
                let creds = if user.is_empty() {
                    None
                } else {
                    Some(write_secret(&format!(
                        "username={user}\npassword={password}\n"
                    ))?)
                };
                let auth = match &creds {
                    Some(f) => format!("credentials={}", f.display()),
                    None => "guest".to_string(),
                };
                let options = format!(
                    "{auth},{owner},forceuid,forcegid,file_mode=0600,dir_mode=0700,{safe},iocharset=utf8"
                );
                let r = mount_job(&[
                    "mount",
                    "-t",
                    "cifs",
                    &share.source(),
                    &dir.to_string_lossy(),
                    "-o",
                    &options,
                ])
                .await;
                if let Some(f) = creds {
                    let _ = std::fs::remove_file(f);
                }
                r
            }
            drives::Protocol::Nfs => {
                let options = format!("{safe},soft,timeo=100,retrans=2");
                mount_job(&[
                    "mount",
                    "-t",
                    "nfs",
                    &share.source(),
                    &dir.to_string_lossy(),
                    "-o",
                    &options,
                ])
                .await
            }
        };
        match result {
            Ok(true) if is_mounted(&dir) => {
                info!(uid = caller.uid, drive = %share.address(), "network drive connected");
                Ok(dir.to_string_lossy().into_owned())
            }
            _ => {
                let _ = std::fs::remove_dir(&dir);
                Err(zbus::fdo::Error::Failed(
                    "Could not connect. Check the address, user name and password, and that the drive is switched on.".into(),
                ))
            }
        }
    }

    /// Disconnects one of the caller's network drives.
    async fn disconnect_drive(
        &self,
        #[zbus(header)] header: Header<'_>,
        #[zbus(connection)] conn: &zbus::Connection,
        name: String,
    ) -> zbus::fdo::Result<()> {
        if name != meridian_config::drives::folder_name(&name) {
            return Err(zbus::fdo::Error::InvalidArgs("no such drive".into()));
        }
        let caller = identify(conn, &header).await?;
        let dir = std::path::Path::new(meridian_config::drives::MOUNT_ROOT)
            .join(caller.uid.to_string())
            .join(&name);
        if is_mounted(&dir) {
            let ok = mount_job(&["umount", &dir.to_string_lossy()])
                .await
                .unwrap_or(false);
            if !ok {
                return Err(zbus::fdo::Error::Failed(
                    "The drive is in use. Close what is open on it and try again.".into(),
                ));
            }
        }
        let _ = std::fs::remove_dir(&dir);
        Ok(())
    }

    /// A person's wallpaper choice, for the sign-in and lock screens (see
    /// meridian_config::login_wallpaper). `picture`: for "own", the
    /// person's picture as a JPEG; empty otherwise. Only for the caller.
    async fn set_login_wallpaper(
        &self,
        #[zbus(header)] header: Header<'_>,
        #[zbus(connection)] conn: &zbus::Connection,
        choice: String,
        picture: Vec<u8>,
    ) -> zbus::fdo::Result<()> {
        use std::os::unix::fs::PermissionsExt;
        meridian_config::login_wallpaper::check(&choice, &picture)
            .map_err(zbus::fdo::Error::InvalidArgs)?;
        let caller = identify(conn, &header).await?;
        let dir = self.paths.state_dir.join("login");
        std::fs::create_dir_all(&dir).map_err(failed)?;
        // Everyone may read these (the sign-in screen); only this service
        // writes them. The parent folder only lets people pass through.
        let _ = std::fs::set_permissions(&dir, std::fs::Permissions::from_mode(0o755));
        let _ = std::fs::set_permissions(
            &self.paths.state_dir,
            std::fs::Permissions::from_mode(0o711),
        );
        let (choice_file, picture_file) = meridian_config::login_wallpaper::files(&dir, caller.uid);
        let write = |path: &std::path::Path, bytes: &[u8]| -> std::io::Result<()> {
            // Each file has its own temporary name ("1000.jpg.new"): the
            // colours are often written at the same moment (found in VM
            // testing, when both shared "1000.new").
            let tmp = new_name(path);
            std::fs::write(&tmp, bytes)?;
            std::fs::set_permissions(&tmp, std::fs::Permissions::from_mode(0o644))?;
            std::fs::rename(tmp, path)
        };
        if choice == "own" {
            write(&picture_file, &picture).map_err(failed)?;
        } else {
            let _ = std::fs::remove_file(&picture_file);
        }
        write(&choice_file, choice.as_bytes()).map_err(failed)?;
        Ok(())
    }

    /// A person's theme colours, for the sign-in, lock and password screens
    /// (meridian_config::login_wallpaper::LoginColors). Only for the caller.
    async fn set_login_colors(
        &self,
        #[zbus(header)] header: Header<'_>,
        #[zbus(connection)] conn: &zbus::Connection,
        colors: String,
    ) -> zbus::fdo::Result<()> {
        use meridian_config::login_wallpaper::{colors_file, LoginColors};
        use std::os::unix::fs::PermissionsExt;
        let colors = LoginColors::parse(&colors)
            .ok_or_else(|| zbus::fdo::Error::InvalidArgs("not a list of colours".into()))?;
        let caller = identify(conn, &header).await?;
        let dir = self.paths.state_dir.join("login");
        std::fs::create_dir_all(&dir).map_err(failed)?;
        let _ = std::fs::set_permissions(&dir, std::fs::Permissions::from_mode(0o755));
        let _ = std::fs::set_permissions(
            &self.paths.state_dir,
            std::fs::Permissions::from_mode(0o711),
        );
        let path = colors_file(&dir, caller.uid);
        let tmp = new_name(&path);
        // Written from the checked colours, never the caller's own text.
        std::fs::write(&tmp, colors.to_line() + "\n").map_err(failed)?;
        std::fs::set_permissions(&tmp, std::fs::Permissions::from_mode(0o644)).map_err(failed)?;
        std::fs::rename(tmp, path).map_err(failed)?;
        Ok(())
    }

    /// IT's administrator accounts. Group membership is public anyway.
    async fn it_admins(&self) -> Vec<String> {
        group_members(IT_GROUP)
    }

    /// Makes an account one of IT's administrators, or stops it being one
    /// (administrator password). Also adds it to (or removes it from) the
    /// `sudo` group, which the computer's own tools check. Recorded.
    async fn set_it_admin(
        &self,
        #[zbus(header)] header: Header<'_>,
        #[zbus(connection)] conn: &zbus::Connection,
        user: String,
        admin: bool,
    ) -> zbus::fdo::Result<()> {
        if !is_account_name(&user) {
            return Err(zbus::fdo::Error::InvalidArgs(format!(
                "not an account name: {user}"
            )));
        }
        let caller = identify(conn, &header).await?;
        authorize(conn, &caller, ACTION_MANAGE_IT).await?;
        let _ = outside_sandbox(&["groupadd", "--system", "--force", IT_GROUP]).await;
        let flag = if admin { "--add" } else { "--delete" };
        let changed = outside_sandbox(&["gpasswd", flag, &user, IT_GROUP])
            .await
            .map_err(failed)?;
        if !changed {
            return Err(failed(format!(
                "could not change {user} (is it an account on this computer?)"
            )));
        }
        let _ = outside_sandbox(&["gpasswd", flag, &user, "sudo"]).await;
        self.add(
            &daemon_sender(&caller.user, caller.uid),
            Event::ItAdminChanged { user, added: admin },
        )
        .await?;
        Ok(())
    }

    /// The auditors (account names). Group membership is public anyway.
    async fn auditors(&self) -> Vec<String> {
        group_members(AUDITORS_GROUP)
    }

    /// IT makes an account an auditor, or stops it being one
    /// (administrator password). Recorded.
    async fn set_auditor(
        &self,
        #[zbus(header)] header: Header<'_>,
        #[zbus(connection)] conn: &zbus::Connection,
        user: String,
        auditor: bool,
    ) -> zbus::fdo::Result<()> {
        if !is_account_name(&user) {
            return Err(zbus::fdo::Error::InvalidArgs(format!(
                "not an account name: {user}"
            )));
        }
        let caller = identify(conn, &header).await?;
        authorize(conn, &caller, ACTION_MANAGE_AUDITORS).await?;
        // This service is sandboxed (it may not write /etc/group), so the
        // group change runs as its own short systemd job.
        let _ = outside_sandbox(&["groupadd", "--system", "--force", AUDITORS_GROUP]).await;
        let changed = outside_sandbox(&[
            "gpasswd",
            if auditor { "--add" } else { "--delete" },
            &user,
            AUDITORS_GROUP,
        ])
        .await
        .map_err(failed)?;
        if !changed {
            return Err(failed(format!(
                "could not change {user} (is it an account on this computer?)"
            )));
        }
        self.add(
            &daemon_sender(&caller.user, caller.uid),
            Event::AuditorChanged {
                user,
                added: auditor,
            },
        )
        .await?;
        Ok(())
    }

    /// Purpose, record count, server and backlog. No record contents, so
    /// anyone may ask.
    async fn status(&self) -> zbus::fdo::Result<String> {
        let state = self.state.lock().await;
        let (records, forwarded) = match state.store.as_ref() {
            Some(store) => (store.last_seq(), store.forwarded().map_err(failed)?),
            None => (0, 0),
        };
        let status = Status {
            purpose: state.purpose,
            records,
            server: state.settings.server.clone(),
            waiting_for_server: records.saturating_sub(forwarded),
            retention_days: state.settings.retention_days,
        };
        serde_json::to_string(&status).map_err(failed)
    }
}
