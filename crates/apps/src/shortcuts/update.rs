//! What each message does.

use super::*;
use meridian_config::words::tf;

impl App {
    pub(super) fn reload(&mut self) {
        let (layers, organization) = load_layers();
        self.custom = shortcut_settings::custom(&layers);
        self.it = if organization {
            shortcut_settings::it(&layers)
        } else {
            Vec::new()
        };
        self.table = Shortcuts::build(
            |id| shortcut_settings::system_keys(&layers, id),
            &openers(&self.custom),
            &openers(&self.it),
        );
        self.layers = layers;
        self.organization = organization;
    }

    pub(super) fn now_ms(&self) -> u64 {
        u64::try_from(self.started.elapsed().as_millis()).unwrap_or(u64::MAX)
    }

    pub(super) fn locked(&self, id: &str) -> bool {
        self.layers.get("shortcuts", id).is_some_and(|e| e.locked)
    }

    pub(super) fn keys_text(&self, id: &str) -> String {
        self.table
            .keys_of(id)
            .map(ToString::to_string)
            .or_else(|| meridian_wm::shortcuts::system(id).map(|c| c.default.to_string()))
            .unwrap_or_default()
    }

    pub(super) fn is_default(&self, id: &str) -> bool {
        let default =
            meridian_wm::shortcuts::system(id).and_then(|c| c.default.parse::<KeyCombo>().ok());
        self.table.keys_of(id) == default.as_ref()
    }

    pub(super) fn matches(&self, words: &[&str]) -> bool {
        let q = self.query.trim().to_lowercase();
        q.is_empty() || words.iter().any(|w| w.to_lowercase().contains(&q))
    }

    pub(super) fn app_name(&self, id: &str) -> Option<String> {
        self.catalogue
            .iter()
            .find(|a| a.id == id)
            .map(|a| a.name.clone())
    }

    pub(super) fn tile(&mut self, id: &str) -> Option<image::Handle> {
        if let Some(h) = self.tiles.get(id) {
            return Some(h.clone());
        }
        let app = self.catalogue.iter().find(|a| a.id == id)?;
        let h = meridian_shell::symbols::app_tile(app, TILE);
        self.tiles.insert(id.to_string(), h.clone());
        Some(h)
    }

    pub(super) fn stop_recording(&mut self) -> Task<Message> {
        if self.recording.take().is_some() {
            return Task::perform(pause(false), |()| Message::Nothing);
        }
        Task::none()
    }

    pub(super) fn note(&mut self, target: Target, note: Note) {
        self.notes.insert(target, (note, Instant::now()));
    }

    /// The recorder has a combination: check it and save it.
    pub(super) fn pressed(&mut self, target: Target, combo: KeyCombo) -> Task<Message> {
        let stop = self.stop_recording();
        if let Err(refusal) = self.table.check(&combo, &target.slot()) {
            self.note(target, Note::Refused(refusal.to_string()));
            return stop;
        }
        let save = match &target {
            Target::System(id) => {
                let id: &'static str = id;
                let is_default = meridian_wm::shortcuts::system(id)
                    .and_then(|c| c.default.parse::<KeyCombo>().ok())
                    .as_ref()
                    == Some(&combo);
                if is_default {
                    Task::perform(settings_call("Reset", ("shortcuts", id)), move |r| {
                        Message::Saved(r, Target::System(id))
                    })
                } else {
                    let value = format!("\"{combo}\"");
                    Task::perform(settings_call("Set", ("shortcuts", id, value)), move |r| {
                        Message::Saved(r, Target::System(id))
                    })
                }
            }
            Target::Custom(i) => {
                let i = *i;
                let mut list = self.custom.clone();
                if let Some(item) = list.get_mut(i) {
                    item.keys = combo.to_string();
                }
                self.save_custom(list, Target::Custom(i))
            }
            Target::New => {
                if let Some(form) = self.form.as_mut() {
                    form.keys = Some(combo);
                }
                Task::none()
            }
        };
        Task::batch([stop, save])
    }

    pub(super) fn save_custom(&self, list: Vec<StoredShortcut>, target: Target) -> Task<Message> {
        let text = shortcut_settings::list_text(&list);
        Task::perform(
            settings_call("Set", ("custom_shortcuts", "list", text)),
            move |r| Message::Saved(r, target.clone()),
        )
    }
}

pub(super) fn update(m: &mut App, message: Message) -> Task<Message> {
    // Recording ends cleanly when anything else is clicked (blueprint).
    let clicks = !matches!(
        message,
        Message::Key(..)
            | Message::Tick
            | Message::Saved(..)
            | Message::ResetDone(_)
            | Message::Nothing
    );
    let mut first = Task::none();
    if clicks && m.recording.is_some() {
        if let Message::Record(t) = &message {
            if m.recording.as_ref().is_some_and(|(r, _)| r == t) {
                // Clicking the same chip again cancels.
                return m.stop_recording();
            }
        }
        first = m.stop_recording();
    }
    let rest = match message {
        Message::Query(q) => {
            m.query = q;
            Task::none()
        }
        Message::Record(target) => {
            m.notes.remove(&target);
            m.recording = Some((target, Recorder::start(m.now_ms())));
            Task::perform(pause(true), |()| Message::Nothing)
        }
        Message::Key(key, mods) => {
            let Some((target, mut recorder)) = m.recording.clone() else {
                return Task::none();
            };
            let Some(event) = record_event(&key, mods) else {
                return Task::none();
            };
            if event == RecordEvent::Key(None) {
                recorder.activity(m.now_ms());
            }
            let state = recorder.feed(event).clone();
            m.recording = Some((target.clone(), recorder));
            match state {
                Recording::Waiting => Task::none(),
                Recording::Cancelled => m.stop_recording(),
                Recording::Pressed(combo) => m.pressed(target, combo),
            }
        }
        Message::Tick => {
            if let Some((target, mut recorder)) = m.recording.clone() {
                let state = recorder.feed(RecordEvent::Tick(m.now_ms())).clone();
                m.recording = Some((target, recorder));
                if state == Recording::Cancelled {
                    return m.stop_recording();
                }
            }
            let now = Instant::now();
            m.notes.retain(|_, (note, at)| {
                let keep = match note {
                    Note::Saved => NOTE_TIME,
                    Note::Refused(_) => REFUSAL_TIME,
                };
                now.duration_since(*at) < keep
            });
            if m.reset_note
                .is_some_and(|at| now.duration_since(at) >= NOTE_TIME)
            {
                m.reset_note = None;
            }
            Task::none()
        }
        Message::Unfocused | Message::Background => Task::none(),
        Message::CloseRequested => {
            // Shortcuts back on before the window goes.
            Task::batch([
                Task::perform(pause(false), |()| Message::Nothing),
                iced::exit(),
            ])
        }
        Message::ResetOne(id) => {
            Task::perform(settings_call("Reset", ("shortcuts", id)), move |r| {
                Message::Saved(r, Target::System(id))
            })
        }
        Message::ResetAll => {
            let ids: Vec<&'static str> = CATALOGUE
                .iter()
                .filter(|c| c.changeable && !m.locked(c.id))
                .map(|c| c.id)
                .collect();
            Task::perform(
                async move {
                    for id in ids {
                        settings_call("Reset", ("shortcuts", id)).await?;
                    }
                    Ok(())
                },
                Message::ResetDone,
            )
        }
        Message::Delete(i) => {
            let mut list = m.custom.clone();
            if i < list.len() {
                list.remove(i);
            }
            m.notes.remove(&Target::Custom(i));
            m.save_custom(list, Target::New)
        }
        Message::AddShortcut => {
            if m.files.is_empty() {
                m.files = home_files();
            }
            m.form = Some(Form::new());
            Task::none()
        }
        Message::FormOpens(opens) => {
            if let Some(f) = m.form.as_mut() {
                f.opens = opens;
                f.filter.clear();
            }
            Task::none()
        }
        Message::FormApp(id) => {
            if let Some(f) = m.form.as_mut() {
                f.app = Some(id);
            }
            Task::none()
        }
        Message::FormFile(p) => {
            if let Some(f) = m.form.as_mut() {
                f.file = Some(p);
            }
            Task::none()
        }
        Message::FormWeb(w) => {
            if let Some(f) = m.form.as_mut() {
                f.web = w;
            }
            Task::none()
        }
        Message::FormFilter(q) => {
            if let Some(f) = m.form.as_mut() {
                f.filter = q;
            }
            Task::none()
        }
        Message::FormCancel => {
            m.form = None;
            m.notes.remove(&Target::New);
            Task::none()
        }
        Message::FormSave => {
            let Some(form) = m.form.clone() else {
                return Task::none();
            };
            let (Some(target), Some(keys)) = (form.target(), form.keys.clone()) else {
                return Task::none();
            };
            if let Err(refusal) = m.table.check(&keys, &Target::New.slot()) {
                m.note(Target::New, Note::Refused(refusal.to_string()));
                return Task::none();
            }
            let app_name = (form.opens == Opens::App)
                .then(|| m.app_name(&target))
                .flatten();
            let mut list = m.custom.clone();
            list.push(StoredShortcut {
                name: auto_name(form.opens, &target, app_name.as_deref()),
                opens: form.opens.as_str().to_string(),
                target,
                keys: keys.to_string(),
            });
            let index = list.len() - 1;
            m.form = None;
            m.save_custom(list, Target::Custom(index))
        }
        Message::Saved(result, target) => {
            m.reload();
            match result {
                Ok(()) => m.note(target, Note::Saved),
                Err(why) => m.note(
                    target,
                    Note::Refused(tf("Not saved: {why}", &[("why", &why)])),
                ),
            }
            Task::none()
        }
        Message::ResetDone(result) => {
            m.reload();
            m.notes.clear();
            if result.is_ok() {
                m.reset_note = Some(Instant::now());
            }
            Task::none()
        }
        Message::Nothing => Task::none(),
    };
    Task::batch([first, rest])
}
