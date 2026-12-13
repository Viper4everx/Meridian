//! Small questions and steps about the window's state: where it is, what is
//! selected, how wide the tiles are, going to another place.

use super::*;

impl Nexus {
    pub(super) fn index_of(&self, path: &Path) -> Option<usize> {
        self.entries.iter().position(|e| e.path == path)
    }

    pub(super) fn current_dir(&self) -> Option<&Path> {
        match &self.location {
            Location::Folder(p) => Some(p),
            _ => None,
        }
    }

    pub(super) fn save_colors(&self) {
        if let Some(dir) = saved_drives::config_dir() {
            if let Err(e) = self.colors.save(&dir) {
                tracing::warn!("folder colours: {e}");
            }
        }
    }

    pub(super) fn save_starred(&self) {
        if let Some(dir) = saved_drives::config_dir() {
            if let Err(e) = self.starred.save(&dir) {
                tracing::warn!("starred: {e}");
            }
        }
    }

    /// The colour a folder is drawn in: the one chosen for it, or the
    /// theme's folder colour.
    pub(super) fn folder_colour(&self, folder: &Path) -> (u8, u8, u8) {
        self.colors
            .get(folder)
            .unwrap_or_else(|| rgb(self.look.folder_bottom))
    }

    /// Shows the listed items whose names contain the Search text (any
    /// capitals); everything when it is empty.
    pub(super) fn narrow(&mut self) {
        let q = self.query.trim().to_lowercase();
        self.entries = if q.is_empty() {
            self.listed.clone()
        } else {
            self.listed
                .iter()
                .filter(|e| e.name.to_lowercase().contains(&q))
                .cloned()
                .collect()
        };
        files::sort_by(&mut self.entries, self.sort.0, self.sort.1);
        let shown = &self.entries;
        self.selected.retain(|p| shown.iter().any(|e| &e.path == p));
        self.anchor = None;
    }

    /// Moves to `to` from Back or Forward (the history lists change, the
    /// Search text is cleared).
    pub(super) fn step(&mut self, to: Location) -> Task<Message> {
        self.location = to.clone();
        self.query.clear();
        self.selected.clear();
        self.anchor = None;
        self.menu = None;
        self.renaming = None;
        self.listed.clear();
        self.entries.clear();
        load(to)
    }

    pub(super) fn go(&mut self, to: Location) -> Task<Message> {
        if to != self.location {
            self.back
                .push(std::mem::replace(&mut self.location, to.clone()));
            self.forward.clear();
            self.query.clear();
        }
        self.selected.clear();
        self.anchor = None;
        self.menu = None;
        self.renaming = None;
        self.sidebar_open = false;
        self.listed.clear();
        self.entries.clear();
        load(to)
    }

    /// Thumbnails still to make for pictures in view (a few hundred at most).
    pub(super) fn thumb_tasks(&mut self) -> Task<Message> {
        let Some(cache) = thumbs::cache_dir() else {
            return Task::none();
        };
        let wanted: Vec<PathBuf> = self
            .entries
            .iter()
            .filter(|e| e.kind.has_thumbnail() && !self.thumbs.contains_key(&e.path))
            .take(300)
            .map(|e| e.path.clone())
            .collect();
        let tasks = wanted.into_iter().map(|path| {
            self.thumbs.insert(path.clone(), None);
            let cache = cache.clone();
            Task::perform(
                async move {
                    let p = path.clone();
                    let found = tokio::task::spawn_blocking(move || {
                        thumbs::get(&cache, &p, thumbs::Size::Large)
                    })
                    .await
                    .ok()
                    .flatten();
                    (path, found)
                },
                |(path, found)| Message::Thumb(path, found),
            )
        });
        Task::batch(tasks)
    }

    pub(super) fn targets(&self) -> Vec<PathBuf> {
        self.selected.iter().cloned().collect()
    }

    pub(super) fn hold(&mut self, mode: clipboard::Mode) {
        let paths = self.targets();
        if paths.is_empty() || !matches!(self.location, Location::Folder(_)) {
            return;
        }
        if let Some(file) = clipboard::location() {
            let _ = clipboard::save(&file, &clipboard::Held { mode, paths });
        }
    }

    /// The view on screen: the list by default (D94), but the Gallery keeps
    /// its photo grid until the person picks a view themselves.
    pub(super) fn shown_view(&self) -> View {
        if !self.view_chosen && self.in_gallery() {
            View::Icons
        } else {
            self.view
        }
    }

    /// Inside the Gallery folder, pictures show as a photo grid.
    pub(super) fn in_gallery(&self) -> bool {
        let gallery = self.folders.iter().find(|(l, _)| *l == "Gallery");
        matches!((&self.location, gallery), (Location::Folder(p), Some((_, g))) if p.starts_with(g))
    }

    pub(super) fn tile_width(&self) -> f32 {
        if self.in_gallery() {
            PHOTO_W
        } else {
            TILE_W
        }
    }

    pub(super) fn columns(&self) -> usize {
        let content = self.size.width
            - if self.size.width < NARROW {
                0.0
            } else {
                SIDEBAR_W
            }
            - 32.0;
        ((content + TILE_GAP) / (self.tile_width() + TILE_GAP))
            .floor()
            .max(1.0) as usize
    }
}
