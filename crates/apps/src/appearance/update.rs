//! What each message does, and saving a choice.

use super::*;
use meridian_config::words::t;

impl App {
    /// The window switcher's button and border colours now.
    pub(super) fn switcher_colors(&self) -> ((u8, u8, u8), (u8, u8, u8)) {
        let accent = self.appearance.colors.accent;
        let or = |key: &str, default: &str| {
            let v = self.value(key);
            if v.is_empty() {
                default.to_string()
            } else {
                v
            }
        };
        meridian_shell::switcher_colors::resolve_colors(
            &or("button_color", "accent"),
            &or("border_and_icon_color", "auto"),
            (accent.r, accent.g, accent.b),
        )
    }

    pub(super) fn reload(&mut self) {
        self.look = Look::load();
        self.appearance = Appearance::load(true);
        let (purpose, _) =
            meridian_config::read_purpose(std::path::Path::new(meridian_config::PURPOSE_FILE));
        self.organization = purpose.is_organization();
        self.layers = Layers::load(&SettingsDirs::installed(true), purpose);
        self.transparency = ((1.0 - self.appearance.panel_opacity) * 100.0) as f32;
        self.bar_transparency = f32::from(self.appearance.top_bar_transparency);
        self.title_bar_height = self.appearance.title_bar_height as f32;
        self.previews.clear();
    }

    pub(super) fn value(&self, key: &str) -> String {
        self.layers
            .get(section_of(key), key)
            .map(|e| match e.value {
                toml::Value::String(s) => s,
                other => other.to_string(),
            })
            .unwrap_or_default()
    }

    /// IT fixed this setting.
    pub(super) fn managed(&self, key: &str) -> bool {
        self.layers
            .get(section_of(key), key)
            .is_some_and(|e| e.locked)
    }

    /// Changes are possible now.
    pub(super) fn can_change(&self) -> bool {
        matches!(self.access, Access::Open | Access::Unlocked)
    }

    /// The wallpaper: everyone in an organization chooses their own (your
    /// answer), so a User can change it too.
    pub(super) fn can_change_wallpaper(&self) -> bool {
        self.can_change() || self.access == Access::ViewOnly
    }

    pub(super) fn preview(&mut self, pack: &str) -> Vec<image::Handle> {
        if let Some(p) = self.previews.get(pack) {
            return p.clone();
        }
        let tiles: Vec<image::Handle> = self
            .apps
            .iter()
            .take(6)
            .map(|a| image::Handle::from_rgba(28, 28, icon_packs::tile_rgba(pack, a, 28)))
            .collect();
        self.previews.insert(pack.to_string(), tiles.clone());
        tiles
    }
}

pub(super) fn save(key: &'static str, value: String) -> Task<Message> {
    // Settings take TOML values: text is quoted.
    let toml = format!("\"{}\"", value.replace(['\\', '"'], ""));
    let section = section_of(key);
    Task::perform(
        async move { settings_call("Set", (section, key, toml.as_str())).await },
        Message::Saved,
    )
}

pub(super) fn update(a: &mut App, message: Message) -> Task<Message> {
    match message {
        Message::Access(answer) => {
            a.access = match answer.as_str() {
                "locked" => Access::Locked(None),
                "unlocked" => Access::Unlocked,
                "hidden" => Access::Hidden,
                "view-only" => Access::ViewOnly,
                _ => Access::Open,
            };
        }
        Message::Unlock => {
            return Task::perform(
                async {
                    system_call("AuthorizeApp", ("appearance_studio",))
                        .await
                        .map(|_| ())
                },
                Message::Unlocked,
            );
        }
        Message::Unlocked(Ok(())) => return Task::perform(check_access(), Message::Access),
        Message::Unlocked(Err(e)) => {
            a.access = Access::Locked(Some(if e.contains("turned") {
                e
            } else {
                t("The administrator password was not given.").into()
            }));
        }
        Message::Lock => {
            a.editing = None;
            return Task::perform(
                async {
                    let _ = system_call("LockAppearance", ()).await;
                    check_access().await
                },
                Message::Access,
            );
        }
        Message::Fonts(fonts) => a.fonts = fonts,
        Message::Page(page) => {
            a.page = page;
            a.editing = None;
        }
        Message::Font(shown) => {
            // The four built-in fonts keep their short setting names.
            let value = FONTS
                .iter()
                .find(|(_, name, family)| *name == shown || *family == shown)
                .map_or(shown, |(key, _, _)| (*key).to_string());
            return update(a, Message::Set("font", value));
        }
        Message::Set(key, value) => {
            if a.can_change() || (key == "wallpaper" && a.can_change_wallpaper()) {
                return save(key, value);
            }
        }
        Message::SetBar(design, shape) => {
            if a.can_change() {
                let mut tasks = vec![save("top_bar", design.to_string())];
                if !shape.is_empty() {
                    tasks.push(save("island_shape", shape.to_string()));
                }
                return Task::batch(tasks);
            }
        }
        Message::Reset(key) => {
            if a.can_change() {
                return Task::perform(
                    async move { settings_call("Reset", (section_of(key), key)).await },
                    Message::Saved,
                );
            }
        }
        Message::ResetWindows => {
            if a.can_change() {
                let tasks: Vec<Task<Message>> = [
                    "title_bar_height",
                    "window_buttons_side",
                    "window_buttons_shape",
                    "send_to_pos",
                    "window_title_pos",
                    "window_corners",
                    "switcher_shape",
                ]
                .into_iter()
                .map(|key| {
                    Task::perform(
                        async move { settings_call("Reset", (section_of(key), key)).await },
                        Message::Saved,
                    )
                })
                .collect();
                return Task::batch(tasks);
            }
        }
        Message::Saved(Ok(())) => {
            a.note = None;
            a.reload();
            let look = a.appearance.clone();
            let apps = a.apps.clone();
            // Other apps' colour files, in the background.
            return Task::perform(
                async move {
                    let _ = tokio::task::spawn_blocking(move || {
                        meridian_shell::app_themes::apply(&look, &apps)
                    })
                    .await;
                },
                |()| Message::Nothing,
            );
        }
        Message::Saved(Err(e)) => {
            a.note = Some((e, false));
            if a.organization {
                return Task::perform(check_access(), Message::Access);
            }
        }
        Message::Changed => a.reload(),
        Message::Focus(f) => a.focused = f,
        Message::Edit(key) => {
            let (button, border) = a.switcher_colors();
            let current = match key {
                "accent" => a.appearance.colors.accent,
                "title_bar" => a.appearance.colors.title_bar,
                "window_highlight" => a.appearance.colors.highlight,
                "text_color" => a.appearance.colors.text,
                "island_outline_color" => a
                    .appearance
                    .island_outline_color
                    .unwrap_or(a.appearance.colors.accent),
                _ => a.appearance.colors.surface,
            };
            let rgb = match key {
                "button_color" => button,
                "border_and_icon_color" => border,
                _ => (current.r, current.g, current.b),
            };
            a.editing = Some(Editor::new(key, rgb));
        }
        Message::Theme(key) => {
            if !a.can_change() {
                return Task::none();
            }
            // The card is the theme, all day (Light, Dark and Auto are
            // gone from here, your request).
            let mut tasks = vec![save("theme", key.to_string())];
            tasks.extend(manual_mode(a));
            // A theme brings its own font, top bar and see-through (D88):
            // earlier choices of these go back to the theme's.
            for setting in ["font", "top_bar", "top_bar_transparency", "transparency"] {
                if !a.managed(setting) && a.value(setting) != "auto" {
                    tasks.push(save(setting, "auto".to_string()));
                }
            }
            // Your themes come with their own wallpaper (D53): switch to it,
            // unless the person chose a picture of their own.
            let current = a.value("wallpaper");
            let built_in = current.is_empty()
                || current == "grey"
                || appearance::WALLPAPERS.iter().any(|(k, _)| *k == current);
            if built_in
                && !a.managed("wallpaper")
                && appearance::WALLPAPERS.iter().any(|(k, _)| *k == key)
            {
                tasks.push(save("wallpaper", key.to_string()));
            }
            return Task::batch(tasks);
        }
        Message::WheelAt(p) => {
            if let Some(e) = a.editing.as_mut() {
                e.pointer = p;
                if e.dragging {
                    e.pick();
                }
            }
        }
        Message::WheelDown => {
            if let Some(e) = a.editing.as_mut() {
                e.dragging = true;
                e.pick();
            }
        }
        Message::WheelUp => {
            if let Some(e) = a.editing.as_mut() {
                e.dragging = false;
            }
        }
        Message::Brightness(v) => {
            if let Some(e) = a.editing.as_mut() {
                e.v = v;
                e.hex = hex(e.rgb());
                e.wheel = image::Handle::from_rgba(WHEEL_PX, WHEEL_PX, wheel_pixels(WHEEL_PX, v));
            }
        }
        Message::Hex(t) => {
            if let Some(e) = a.editing.as_mut() {
                if let Some(rgb) = parse_hex(&t) {
                    let (h, s, v) = rgb_to_hsv(rgb);
                    if (v - e.v).abs() > f32::EPSILON {
                        e.wheel =
                            image::Handle::from_rgba(WHEEL_PX, WHEEL_PX, wheel_pixels(WHEEL_PX, v));
                    }
                    (e.h, e.s, e.v) = (h, s, v);
                }
                e.hex = t;
            }
        }
        Message::UseColor => {
            if let Some(e) = a.editing.take() {
                let value = hex(e.rgb());
                if e.key == "custom_background" {
                    let mut tasks = vec![
                        save("custom_background", value),
                        save("theme", "custom".into()),
                    ];
                    tasks.extend(manual_mode(a));
                    return Task::batch(tasks);
                }
                return save(e.key, value);
            }
        }
        Message::CancelEdit => a.editing = None,
        Message::Transparency(v) => a.transparency = v,
        Message::TransparencyDone => {
            return save("transparency", format!("{}", a.transparency.round() as u8));
        }
        Message::BarTransparency(v) => a.bar_transparency = v,
        Message::BarTransparencyDone => {
            return save(
                "top_bar_transparency",
                format!("{}", a.bar_transparency.round() as u8),
            );
        }
        Message::TitleBarHeight(v) => a.title_bar_height = v,
        Message::TitleBarHeightDone => {
            return save(
                "title_bar_height",
                format!("{}", a.title_bar_height.round() as i32),
            );
        }
        Message::PackFolder(t) => a.pack_folder = t,
        Message::PackName(t) => a.pack_name = t,
        Message::MakePack => {
            if !a.can_change() {
                return Task::none();
            }
            let folder = std::path::PathBuf::from(a.pack_folder.trim());
            let name = a.pack_name.trim().to_string();
            let apps = a.apps.clone();
            return Task::perform(
                async move {
                    tokio::task::spawn_blocking(move || icon_packs::import(&folder, &name, &apps))
                        .await
                        .unwrap_or_else(|e| Err(e.to_string()))
                },
                Message::PackMade,
            );
        }
        Message::PackMade(result) => {
            let use_it = result.is_ok().then(|| a.pack_name.trim().to_string());
            a.report = Some(result);
            a.previews.clear();
            if let Some(name) = use_it {
                return save("icon_pack", format!("custom:{name}"));
            }
        }
        Message::DeletePack(name) => {
            if !a.can_change() {
                return Task::none();
            }
            let in_use = a.appearance.icon_pack == format!("custom:{name}");
            if let Err(e) = icon_packs::delete(&name) {
                a.note = Some((e, false));
            }
            a.previews.clear();
            if in_use {
                return save("icon_pack", "standard".into());
            }
        }
        Message::OwnPicture(t) => a.own_picture = t,
        Message::Browse(picture) => {
            let mut args = vec!["--choose".to_string(), "open".to_string()];
            if picture {
                args.extend(["--title".into(), t("Choose a picture").into()]);
            } else {
                args.extend([
                    "--folders".into(),
                    "--title".into(),
                    t("Choose the folder of icons").into(),
                ]);
            }
            return Task::perform(
                async move {
                    let out = tokio::process::Command::new("meridian-nexus")
                        .args(args)
                        .output()
                        .await
                        .ok()?;
                    out.status.success().then(|| {
                        String::from_utf8_lossy(&out.stdout)
                            .lines()
                            .next()
                            .unwrap_or_default()
                            .to_string()
                    })
                },
                move |chosen| Message::Browsed(picture, chosen),
            );
        }
        Message::Browsed(picture, chosen) => {
            if let Some(path) = chosen.filter(|p| p.starts_with('/')) {
                if picture {
                    a.own_picture = path;
                    return update(a, Message::UseOwnPicture);
                }
                a.pack_folder = path;
            }
        }
        Message::UseOwnPicture => {
            let path = a.own_picture.trim().to_string();
            match check_picture(&path) {
                Ok(()) => return save("wallpaper", path),
                Err(e) => a.note = Some((e, false)),
            }
        }
        Message::Nothing => {}
    }
    Task::none()
}

/// A person's own wallpaper: a PNG or JPEG file, given by its full path,
/// that can be read.
pub(super) fn check_picture(path: &str) -> Result<(), String> {
    use meridian_config::appearance::Wallpaper;
    if !matches!(Wallpaper::parse(path), Wallpaper::Own(_)) {
        return Err(t("Give the full path of a PNG or JPEG picture.").into());
    }
    ::image::image_dimensions(path)
        .map(|_| ())
        .map_err(|_| t("That picture could not be read.").to_string())
}

/// A small preview of a picture file, as an image the window can show.
pub(super) fn preview_of(path: &std::path::Path) -> Option<image::Handle> {
    let picture = ::image::open(path).ok()?;
    let small = picture.resize_to_fill(160, 90, ::image::imageops::FilterType::Triangle);
    let rgba = small.to_rgba8();
    Some(image::Handle::from_rgba(160, 90, rgba.into_raw()))
}
