//! The service's own work: starting, adding records, sending them to the
//! log server, pruning old ones, watching for protection changes.

use super::*;

impl Audit {
    /// Reads the purpose and opens the log if needed.
    pub fn start(paths: Paths) -> Self {
        let (purpose, note) = read_purpose(&paths.purpose_file);
        match note {
            PurposeNote::Read => info!(%purpose, "computer purpose"),
            PurposeNote::NoFile => info!("no purpose file: personal computer"),
            PurposeNote::Unreadable(why) => {
                warn!("purpose file unreadable ({why}); treating as personal")
            }
        }
        let settings = AuditSettings::load(&paths, purpose);
        // Organization computers always open the log. A personal computer opens
        // an existing one (from when it was an organization computer) so any
        // records the server has not confirmed are still sent; it never
        // creates one or adds to it.
        let store = if purpose.is_organization() || paths.audit_dir.exists() {
            open_store(&paths)
        } else {
            None
        };
        Self {
            state: Arc::new(Mutex::new(State {
                purpose,
                store,
                settings,
            })),
            paths,
            added: Arc::new(Notify::new()),
            news: Arc::new(tokio::sync::watch::channel(()).0),
            viewers: Arc::new(Mutex::new(std::collections::HashSet::new())),
            appearance_unlocked: Arc::new(Mutex::new(std::collections::HashMap::new())),
        }
    }

    /// Is this connection an unlocked Audit Log window?
    pub(super) async fn is_viewer(&self, bus_name: &str) -> bool {
        self.viewers.lock().await.contains(bus_name)
    }

    /// Forgets unlocked windows once they close (their connection goes).
    pub async fn forget_closed_viewers(self, conn: zbus::Connection) {
        use futures_util::StreamExt;
        let Ok(dbus) = zbus::fdo::DBusProxy::new(&conn).await else {
            return;
        };
        let Ok(mut changes) = dbus.receive_name_owner_changed().await else {
            return;
        };
        while let Some(change) = changes.next().await {
            if let Ok(args) = change.args() {
                if args.new_owner().is_none() {
                    self.viewers.lock().await.remove(args.name().as_str());
                }
            }
        }
    }

    /// Adds an event (organization computers only). Returns the record, or
    /// `None` if nothing was stored because the computer is personal.
    pub(crate) async fn add(
        &self,
        sender: &Sender,
        event: Event,
    ) -> zbus::fdo::Result<Option<Record>> {
        let event = event.redacted();
        event
            .validate()
            .map_err(|e| zbus::fdo::Error::InvalidArgs(e.to_string()))?;
        let mut state = self.state.lock().await;
        if !state.purpose.is_organization() {
            return Ok(None);
        }
        let store = state
            .store
            .as_mut()
            .ok_or_else(|| failed("the audit log could not be opened; see the system journal"))?;
        let record = store
            .append(sender, event, meridian_audit::time::now_secs())
            .map_err(failed)?;
        drop(state);
        self.added.notify_one();
        self.news.send_replace(());
        Ok(Some(record))
    }

    /// Whether this computer belongs to an organization (remote help
    /// exists only then).
    pub(crate) async fn is_organization(&self) -> bool {
        self.state.lock().await.purpose.is_organization()
    }

    /// Sends records to the central server, forever. Started once.
    pub async fn forward_forever(self) {
        loop {
            let (server, ca_file, unsent) = {
                let state = self.state.lock().await;
                (
                    state.settings.server.clone(),
                    state.settings.ca_file.clone(),
                    state.has_unsent(),
                )
            };
            // Keep sending while there are records the server has not
            // confirmed, also after the computer became personal (the
            // record saying so must reach the server too).
            if !unsent {
                // Wait until something changes (a purpose change notifies).
                self.added.notified().await;
                continue;
            }
            match self.forward_once(&server, &ca_file).await {
                Ok(()) => {}
                Err(err) => {
                    warn!(%server, "central log server: {err}; retrying in {}s", RETRY.as_secs());
                    tokio::time::sleep(RETRY).await;
                }
            }
        }
    }

    /// One encrypted connection (Syslog over TLS, D72): sends everything
    /// not sent yet, then each new record as it comes. A record counts as
    /// sent once the encrypted connection took it (the standard has no
    /// receipts). Returns on any error.
    pub(super) async fn forward_once(&self, server: &str, ca_file: &str) -> anyhow::Result<()> {
        let tcp =
            tokio::time::timeout(ANSWER_WAIT, tokio::net::TcpStream::connect(server)).await??;
        let connector = crate::tls::connector(ca_file)?;
        let name = crate::tls::server_name(server)?;
        let mut stream = tokio::time::timeout(ANSWER_WAIT, connector.connect(name, tcp)).await??;
        let hostname = crate::tls::hostname();
        info!(%server, "connected to the central log server (encrypted)");
        loop {
            let pending = {
                let state = self.state.lock().await;
                let Some(store) = state.store.as_ref() else {
                    return Ok(());
                };
                store.records_after(store.forwarded()?)?
            };
            for record in pending {
                let message = meridian_audit::syslog::message(&record, &hostname);
                let framed = meridian_audit::syslog::frame(&message);
                tokio::time::timeout(ANSWER_WAIT, async {
                    stream.write_all(framed.as_bytes()).await?;
                    stream.flush().await
                })
                .await??;
                let state = self.state.lock().await;
                if let Some(store) = state.store.as_ref() {
                    store.set_forwarded(record.seq)?;
                }
            }
            // Wait for the next record (or check again now and then, so a
            // dropped connection is noticed: an empty write fails then).
            let _ = tokio::time::timeout(RETRY, self.added.notified()).await;
            stream.flush().await?;
            let state = self.state.lock().await;
            if !state.purpose.is_organization() && !state.has_unsent() {
                let _ = stream.shutdown().await;
                return Ok(());
            }
        }
    }

    /// Notices IT changing the protection of Terminal or Appearance Studio
    /// (policy files are edited by IT, not through this service) and
    /// records each change. Checks at start and every 30 seconds.
    pub async fn watch_protection(self) {
        let file = self.paths.state_dir.join("protected-apps.toml");
        loop {
            let purpose = self.state.lock().await.purpose;
            let layers = Layers::load(&self.paths.settings, purpose);
            let now = meridian_config::protected::snapshot(&layers, purpose);
            let before = std::fs::read_to_string(&file)
                .map(|t| meridian_config::protected::parse_snapshot(&t))
                .unwrap_or_default();
            for (app, from, to) in meridian_config::protected::changes(&before, &now) {
                let sender = Sender {
                    user: "root".into(),
                    uid: 0,
                    source: "meridian-daemon".into(),
                };
                let event = Event::SettingChanged {
                    section: "protected_apps".into(),
                    key: app,
                    from,
                    to,
                };
                if let Err(err) = self.add(&sender, event).await {
                    warn!("protection change not recorded: {err}");
                }
            }
            if now != before {
                let text = meridian_config::protected::snapshot_text(&now);
                if let Err(err) = std::fs::write(&file, text) {
                    warn!("cannot keep the protection settings: {err}");
                }
            }
            tokio::time::sleep(Duration::from_secs(30)).await;
        }
    }

    /// Removes records older than the retention time, once a day.
    pub async fn prune_daily(self) {
        loop {
            {
                let state = self.state.lock().await;
                if let Some(store) = state.store.as_ref() {
                    match store.prune(
                        state.settings.retention_days,
                        meridian_audit::time::now_secs(),
                    ) {
                        Ok(removed) if !removed.is_empty() => {
                            info!(
                                files = removed.len(),
                                "removed audit records past the retention time"
                            )
                        }
                        Ok(_) => {}
                        Err(err) => warn!("retention: {err}"),
                    }
                }
            }
            tokio::time::sleep(Duration::from_secs(24 * 3600)).await;
        }
    }
}

impl Audit {
    /// Changes the purpose (the caller was already authorized).
    pub(super) async fn apply_purpose(
        &self,
        caller: &crate::caller::Caller,
        to: Purpose,
        emitter: &SignalEmitter<'_>,
    ) -> zbus::fdo::Result<()> {
        let from = self.state.lock().await.purpose;
        if from == to {
            return Ok(());
        }
        let sender = daemon_sender(&caller.user, caller.uid);
        let event = Event::PurposeChanged { from, to };
        if to == Purpose::Personal {
            // The last record, written while still an organization computer.
            self.add(&sender, event.clone()).await?;
        }
        write_purpose(&self.paths.purpose_file, to).map_err(failed)?;
        if to.is_organization() {
            start_organization_services();
        }
        {
            let mut state = self.state.lock().await;
            state.purpose = to;
            state.settings = AuditSettings::load(&self.paths, to);
            if to.is_organization() && state.store.is_none() {
                state.store = open_store(&self.paths);
            }
        }
        if to == Purpose::Organization {
            // The first record of the newly connected computer.
            self.add(&sender, event).await?;
        }
        info!(%from, %to, by = %caller.user, "computer purpose changed");
        self.added.notify_one();
        self.purpose_changed(emitter).await?;
        Ok(())
    }
}
