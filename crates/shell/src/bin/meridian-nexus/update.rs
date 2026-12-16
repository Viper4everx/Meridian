//! What each message does (a click, a key, a finished job).

use super::*;
use meridian_config::words::{t, tf};

pub(super) fn update(h: &mut Nexus, message: Message) -> Task<Message> {
    match message {
        Message::Go(to) => return h.go(to),
        Message::Back => {
            if let Some(prev) = h.back.pop() {
                h.forward.push(h.location.clone());
                return h.step(prev);
            }
        }
        Message::Forward => {
            if let Some(next) = h.forward.pop() {
                h.back.push(h.location.clone());
                return h.step(next);
            }
        }
        Message::Search(q) => {
            h.query = q;
            h.narrow();
        }
        Message::Sort(by) => {
            // The same column again turns the order round.
            h.sort = if h.sort.0 == by {
                (by, !h.sort.1)
            } else {
                (by, true)
            };
            h.narrow();
        }
        Message::Up => {
            if let Some(parent) = h.current_dir().and_then(Path::parent) {
                let parent = parent.to_path_buf();
                return h.go(Location::Folder(parent));
            }
        }
        Message::Refresh => {
            // Not while someone is typing a name or looking at a menu.
            if h.renaming.is_none() && h.menu.is_none() {
                // Colours and stars chosen in another Nexus window.
                if let Some(dir) = saved_drives::config_dir() {
                    h.colors = FolderColors::load(&dir);
                    h.starred = Starred::load(&dir);
                }
                return Task::batch([
                    load(h.location.clone()),
                    Task::perform(devices::list(), Message::Devices),
                ]);
            }
        }
        Message::Listed(at, result) => {
            if at != h.location {
                return Task::none();
            }
            match result {
                Ok((entries, items)) => {
                    h.unreadable = None;
                    h.trashed = items.into_iter().map(|t| (t.path.clone(), t)).collect();
                    // Forget selections of things that are gone (or
                    // hidden by Search).
                    h.listed = entries;
                    h.narrow();
                    // A new folder's name field appears with this listing:
                    // put the typing cursor in it.
                    if h.renaming.is_some() {
                        return Task::batch([
                            h.thumb_tasks(),
                            iced::widget::operation::focus(RENAME_FIELD),
                            iced::widget::operation::select_all(RENAME_FIELD),
                        ]);
                    }
                    return h.thumb_tasks();
                }
                Err(why) => {
                    h.entries.clear();
                    h.unreadable = Some(why);
                }
            }
        }
        Message::Thumb(path, found) => {
            if let Some((w, hh, px)) = &found {
                let (cw, ch, cut) = thumbs::crop_to(*w, *hh, px, (PHOTO_W - 12.0) / PHOTO_H);
                h.covers
                    .insert(path.clone(), image::Handle::from_rgba(cw, ch, cut));
            }
            let handle = found.map(|(w, hh, px)| image::Handle::from_rgba(w, hh, px));
            h.thumbs.insert(path, handle);
        }
        Message::Click(path) => {
            h.menu = None;
            h.selected.clear();
            h.selected.insert(path.clone());
            h.anchor = h.index_of(&path);
            h.press = (h.location != Location::Trash).then_some((path, h.pointer));
        }
        Message::Activate(path) => {
            if h.location == Location::Trash {
                return update(h, Message::Properties(path));
            }
            if path.is_dir() {
                return h.go(Location::Folder(path));
            }
            match &h.choose {
                // In an Open window, double-clicking a file chooses it.
                Some(chooser::Request {
                    mode: chooser::Mode::Open { folders: false, .. },
                    ..
                }) => return finish_choice(vec![path]),
                Some(chooser::Request {
                    mode: chooser::Mode::Save { .. },
                    ..
                }) => {
                    h.save_name = path
                        .file_name()
                        .map(|n| n.to_string_lossy().into_owned())
                        .unwrap_or_default();
                    return Task::none();
                }
                _ => {}
            }
            return open_file(path, 0);
        }
        Message::BackgroundClick => {
            h.menu = None;
            h.selected.clear();
            h.press = None;
        }
        Message::RightClick(target) => {
            if let Some(t) = &target {
                if !h.selected.contains(t) {
                    h.selected.clear();
                    h.selected.insert(t.clone());
                }
            } else {
                h.selected.clear();
            }
            h.menu = Some(Menu {
                at: h.pointer,
                target,
                desktops_open: false,
            });
            return Task::perform(window_counts(), Message::Counts);
        }
        Message::Pointer(p) => {
            h.pointer = p;
            // Pressed on a file and moved away: drag it (once per press).
            let moved = h
                .press
                .as_ref()
                .is_some_and(|(_, at)| drag::starts_drag((at.x, at.y), (p.x, p.y)));
            if moved {
                if let Some((path, _)) = h.press.take() {
                    let mut paths: Vec<PathBuf> = h.selected.iter().cloned().collect();
                    if !paths.contains(&path) {
                        paths = vec![path];
                    }
                    return Task::perform(drag::drag_out(paths), |()| Message::Recorded);
                }
            }
        }
        Message::Released => h.press = None,
        Message::Counts(c) => h.window_counts = c,
        Message::Star(on) => {
            h.menu = None;
            let items: Vec<PathBuf> = h.selected.iter().cloned().collect();
            for p in &items {
                h.starred.set(p, on);
            }
            h.save_starred();
            // Unstarred items leave the Starred list at once.
            if h.location == Location::Starred {
                return load(Location::Starred);
            }
        }
        Message::FolderColor(name) => {
            h.menu = None;
            let folders: Vec<PathBuf> = h.selected.iter().filter(|p| p.is_dir()).cloned().collect();
            for f in &folders {
                h.colors.set(f, name);
            }
            h.save_colors();
        }
        Message::CloseMenu => {
            h.menu = None;
        }
        Message::ToggleDesktops => {
            if let Some(m) = &mut h.menu {
                m.desktops_open = !m.desktops_open;
            }
        }
        Message::OpenWith(path) => {
            h.menu = None;
            return Task::perform(
                async move {
                    tokio::task::spawn_blocking(move || open_with(path))
                        .await
                        .unwrap_or_else(|e| Err(e.to_string()))
                },
                Message::OpenWithPicked,
            );
        }
        Message::OpenWithPicked(picked) => match picked {
            Ok(Some((path, argv, app))) => {
                return Task::batch([
                    Task::perform(launch(argv, 0), Message::Done),
                    Task::perform(record_opened(path, app), |()| Message::Recorded),
                ]);
            }
            Ok(None) => {}
            Err(why) => h.dialog = Some(Dialog::Problem(why)),
        },
        Message::OpenOnDesktop(path, desktop) => {
            h.menu = None;
            return open_file(path, desktop);
        }
        Message::Cut => {
            h.menu = None;
            // Media's folders can be copied but not moved away (D109).
            if h.location != Location::Media {
                h.hold(clipboard::Mode::Cut);
            }
        }
        Message::Copy => {
            h.menu = None;
            h.hold(clipboard::Mode::Copy);
        }
        Message::Paste => {
            h.menu = None;
            let (Some(dir), Some(file)) = (
                h.current_dir().map(Path::to_path_buf),
                clipboard::location(),
            ) else {
                return Task::none();
            };
            let Some(held) = clipboard::load(&file) else {
                return Task::none();
            };
            return Task::perform(
                async move {
                    tokio::task::spawn_blocking(move || {
                        let mut problems = Vec::new();
                        let mut events = Vec::new();
                        for p in &held.paths {
                            let result = match held.mode {
                                clipboard::Mode::Copy => files::copy_into(p, &dir),
                                clipboard::Mode::Cut => files::move_into(p, &dir),
                            };
                            match result {
                                Ok(target) => events.push(match held.mode {
                                    clipboard::Mode::Copy => Event::FileCreated {
                                        path: shown(&target),
                                    },
                                    // A move is recorded as a rename of the path.
                                    clipboard::Mode::Cut => Event::FileRenamed {
                                        from: shown(p),
                                        to: shown(&target),
                                    },
                                }),
                                Err(e) => problems.push(format!(
                                    "{}: {}",
                                    p.file_name()
                                        .map(|n| n.to_string_lossy())
                                        .unwrap_or_default(),
                                    reason(&e)
                                )),
                            }
                        }
                        // Something cut can only be pasted once.
                        if held.mode == clipboard::Mode::Cut {
                            clipboard::clear(&file);
                        }
                        let result = if problems.is_empty() {
                            Ok(())
                        } else {
                            Err(tf("Some items could not be pasted.\n{v1}", &[("v1", &(problems.join("\n")))]))
                        };
                        (result, events)
                    })
                    .await
                    .unwrap_or_else(|e| (Err(e.to_string()), Vec::new()))
                },
                |(result, events)| Message::Pasted(result, events),
            );
        }
        Message::StartRename(path) => {
            h.menu = None;
            // Media's Music and Videos folders keep their names (D109).
            if h.location == Location::Media {
                return Task::none();
            }
            let name = path
                .file_name()
                .map(|n| n.to_string_lossy().into_owned())
                .unwrap_or_default();
            h.renaming = Some((path, name, None));
            return Task::batch([
                iced::widget::operation::focus(RENAME_FIELD),
                iced::widget::operation::select_all(RENAME_FIELD),
            ]);
        }
        Message::RenameText(t) => {
            if let Some((_, name, problem)) = &mut h.renaming {
                *problem = files::check_name(&t).err();
                *name = t;
            }
        }
        Message::RenameDone => {
            if let Some((path, name, _)) = h.renaming.take() {
                match files::rename(&path, name.trim()) {
                    Ok(new) => {
                        h.selected.clear();
                        h.selected.insert(new.clone());
                        if h.colors.moved(&path, &new) {
                            h.save_colors();
                        }
                        if h.starred.moved(&path, &new) {
                            h.save_starred();
                        }
                        if new != path {
                            return Task::batch([
                                load(h.location.clone()),
                                record(vec![Event::FileRenamed {
                                    from: shown(&path),
                                    to: shown(&new),
                                }]),
                            ]);
                        }
                    }
                    Err(e) => {
                        h.dialog =
                            Some(Dialog::Problem(tf("Could not rename: {v1}", &[("v1", &(reason(&e)))])))
                    }
                }
                return load(h.location.clone());
            }
        }
        Message::NewFolder => {
            h.menu = None;
            if let Some(dir) = h.current_dir() {
                let target = files::free_name(dir, t("New folder"));
                match std::fs::create_dir(&target) {
                    Ok(()) => {
                        let name = target
                            .file_name()
                            .map(|n| n.to_string_lossy().into_owned())
                            .unwrap_or_default();
                        h.selected.clear();
                        h.selected.insert(target.clone());
                        h.renaming = Some((target.clone(), name, None));
                        return Task::batch([
                            record(vec![Event::FileCreated {
                                path: shown(&target),
                            }]),
                            load(h.location.clone()),
                            iced::widget::operation::focus(RENAME_FIELD),
                            iced::widget::operation::select_all(RENAME_FIELD),
                        ]);
                    }
                    Err(e) => {
                        h.dialog = Some(Dialog::Problem(tf("Could not make a folder: {v1}", &[("v1", &(reason(&e)))])))
                    }
                }
            }
        }
        Message::Delete => {
            h.menu = None;
            // Media's Music and Videos folders can't be deleted from there
            // (D109): only the songs and films inside them.
            if h.location == Location::Media {
                return Task::none();
            }
            let paths = h.targets();
            if paths.is_empty() {
                return Task::none();
            }
            if h.location == Location::Trash {
                h.dialog = Some(Dialog::Delete(paths, true));
            } else {
                // Moving to the Trash can be undone, so no question; items
                // that can't go there are asked about afterwards.
                return delete(paths, false, h.location.clone());
            }
        }
        Message::Deleted(elsewhere, events) => {
            if !elsewhere.is_empty() {
                h.dialog = Some(Dialog::Delete(elsewhere, true));
            }
            return Task::batch([record(events), load(h.location.clone())]);
        }
        Message::Pasted(result, events) => {
            // Folders that were moved keep their colours.
            let (mut coloured, mut stars) = (false, false);
            for e in &events {
                if let Event::FileRenamed { from, to } = e {
                    coloured |= h.colors.moved(Path::new(from), Path::new(to));
                    stars |= h.starred.moved(Path::new(from), Path::new(to));
                }
            }
            if coloured {
                h.save_colors();
            }
            if stars {
                h.save_starred();
            }
            if let Err(why) = result {
                h.dialog = Some(Dialog::Problem(why));
            }
            return Task::batch([record(events), load(h.location.clone())]);
        }
        Message::Confirm => match h.dialog.take() {
            Some(Dialog::Replace(target)) => return finish_choice(vec![target]),
            Some(Dialog::Delete(paths, permanent)) => {
                return delete(paths, permanent, h.location.clone())
            }
            Some(Dialog::EmptyTrash) => {
                return Task::perform(
                    async {
                        tokio::task::spawn_blocking(|| {
                            Trash::home()
                                .ok_or_else(|| t("No Trash").to_string())?
                                .empty()
                                .map(|_| ())
                                .map_err(|e| reason(&e))
                        })
                        .await
                        .unwrap_or_else(|e| Err(e.to_string()))
                    },
                    Message::Done,
                );
            }
            _ => {}
        },
        Message::Cancel => {
            if h.dialog.is_none() {
                h.connect = None;
            }
            h.dialog = None;
            h.menu = None;
            h.renaming = None;
        }
        Message::Properties(path) => {
            h.menu = None;
            if let Ok(e) = Entry::of(&path) {
                let t = h.trashed.get(&path).cloned();
                h.dialog = Some(Dialog::Properties(Box::new(e), t));
            }
        }
        Message::Restore(path) => {
            h.menu = None;
            let name = h.trashed.get(&path).map(|t| t.name.clone());
            if let (Some(trash), Some(name)) = (Trash::home(), name) {
                if let Err(e) = trash.restore(&name) {
                    h.dialog = Some(Dialog::Problem(tf("Could not put it back: {v1}", &[("v1", &(reason(&e)))])));
                }
            }
            return load(h.location.clone());
        }
        Message::RestoreSelected => {
            h.menu = None;
            let names: Vec<String> = h
                .selected
                .iter()
                .filter_map(|p| h.trashed.get(p).map(|t| t.name.clone()))
                .collect();
            if let Some(trash) = Trash::home() {
                let failed: Vec<String> = names
                    .iter()
                    .filter_map(|n| trash.restore(n).err().map(|e| reason(&e)))
                    .collect();
                if let Some(why) = failed.first() {
                    h.dialog = Some(Dialog::Problem(tf("Could not put it back: {why}", &[("why", &why)])));
                }
            }
            h.selected.clear();
            return load(h.location.clone());
        }
        Message::EmptyTrash => {
            h.menu = None;
            h.dialog = Some(Dialog::EmptyTrash);
        }
        Message::Hover(p) => h.hovered = p,
        Message::SetView(v) => {
            h.view = v;
            h.view_chosen = true;
        }
        Message::ToggleSidebar => h.sidebar_open = !h.sidebar_open,
        Message::Share(path) => {
            h.menu = None;
            let Some(dir) = &h.directory else {
                return Task::none();
            };
            let name = path
                .file_name()
                .map(|n| n.to_string_lossy().into_owned())
                .unwrap_or_default();
            let info = dir.file_info(&name);
            let mut chosen = BTreeMap::new();
            // The current conversation, preselected when it may receive it.
            if let Some(c) = dir.conversation(&dir.current) {
                if meridian_access::for_conversation(&info, c, dir).allowed() {
                    chosen.insert(c.id.clone(), None);
                }
            }
            h.share = Some(ShareSheet {
                path,
                name,
                info,
                query: String::new(),
                chosen,
                asked: BTreeSet::new(),
                sent: None,
            });
        }
        Message::ShareQuery(q) => {
            if let Some(sh) = &mut h.share {
                sh.query = q;
            }
        }
        Message::ShareToggle(id) => {
            if let (Some(sh), Some(dir)) = (&mut h.share, &h.directory) {
                if sh.chosen.remove(&id).is_none() {
                    let decision = dir
                        .conversation(&id)
                        .map(|c| meridian_access::for_conversation(&sh.info, c, dir));
                    match decision {
                        Some(Decision::Allowed) => {
                            sh.chosen.insert(id, None);
                        }
                        // Someone without access: View only unless changed.
                        Some(Decision::NeedsGrant) => {
                            sh.chosen.insert(id, Some(Grant::ViewOnly));
                        }
                        _ => {}
                    }
                }
            }
        }
        Message::ShareGrant(id, grant) => {
            if let Some(sh) = &mut h.share {
                if let Some(slot) = sh.chosen.get_mut(&id) {
                    *slot = Some(grant);
                }
            }
        }
        Message::ShareAsk(id) => {
            if let (Some(sh), Some(dir)) = (&mut h.share, &h.directory) {
                let reason = dir
                    .conversation(&id)
                    .map(|c| meridian_access::for_conversation(&sh.info, c, dir))
                    .and_then(|d| match d {
                        Decision::Denied { reason, .. } => Some(reason),
                        _ => None,
                    })
                    .unwrap_or_default();
                let request = meridian_shell::nexus::share::ExceptionRequest {
                    conversation: id.clone(),
                    path: sh.path.clone(),
                    owner: sh.info.owner.clone(),
                    reason,
                    asked: meridian_shell::dates::now_secs(),
                };
                if let Some(store) = meridian_shell::nexus::share::store_dir() {
                    if let Err(e) = meridian_shell::nexus::share::ask_exception(&store, &request) {
                        tracing::warn!("exception request not saved: {e}");
                    }
                }
                sh.asked.insert(id);
            }
        }
        Message::ShareSend => {
            let (Some(sh), Some(dir)) = (&mut h.share, &h.directory) else {
                return Task::none();
            };
            let Some(store) = meridian_shell::nexus::share::store_dir() else {
                return Task::none();
            };
            let now = meridian_shell::dates::now_secs();
            let mut names = Vec::new();
            let mut events = Vec::new();
            for (id, grant) in &sh.chosen {
                let Some(c) = dir.conversation(id) else {
                    continue;
                };
                // Checked again at sending: the rules decide, not the sheet.
                if !meridian_access::for_conversation(&sh.info, c, dir).allowed() {
                    continue;
                }
                let card = meridian_shell::nexus::share::Card {
                    conversation: id.clone(),
                    path: sh.path.clone(),
                    name: sh.name.clone(),
                    label: sh.info.label,
                    department: sh.info.department.clone(),
                    grant: *grant,
                    sent: now,
                };
                if let Err(e) = meridian_shell::nexus::share::send(&store, &card) {
                    h.dialog = Some(Dialog::Problem(tf("Could not share: {e}", &[("e", &e)])));
                    return Task::none();
                }
                names.push(c.name.clone());
                events.push(Event::FileShared {
                    path: shown(&sh.path),
                    recipient: c.name.clone(),
                    label: sh.info.label.name().to_string(),
                    access: grant.map(|g| g.name()).unwrap_or(t("Has access")).to_string(),
                });
            }
            sh.sent = Some(names.join(", "));
            return record(events);
        }
        Message::ShareClose => h.share = None,
        Message::Recorded => {}
        Message::OpenDrive(i) => {
            let Some(d) = h.drives.get(i).cloned() else {
                return Task::none();
            };
            let at = saved_drives::mount_point(h.uid, &d);
            if saved_drives::is_connected(&at) {
                return h.go(Location::Folder(at));
            }
            // Connect with the remembered password (from the keyring), or
            // ask for it.
            let address = d.address.clone();
            return Task::perform(
                async move {
                    match saved_drives::config_dir() {
                        Some(dir) => saved_drives::password(&dir, &address).await,
                        None => None,
                    }
                },
                move |remembered| Message::DrivePassword(i, remembered),
            );
        }
        Message::DrivePassword(i, remembered) => {
            let Some(d) = h.drives.get(i).cloned() else {
                return Task::none();
            };
            h.connect = Some(ConnectForm {
                address: d.address.clone(),
                user: d.user.clone(),
                remember: remembered.is_some(),
                password: remembered.clone().unwrap_or_default(),
                ..ConnectForm::default()
            });
            if remembered.is_some() || d.user.is_empty() {
                return update(h, Message::ConnectGo);
            }
        }
        Message::ConnectOpen => h.connect = Some(ConnectForm::default()),
        Message::ConnectAddress(t) => {
            if let Some(f) = &mut h.connect {
                f.address = t;
                f.problem = None;
            }
        }
        Message::ConnectUser(t) => {
            if let Some(f) = &mut h.connect {
                f.user = t;
            }
        }
        Message::ConnectPassword(t) => {
            if let Some(f) = &mut h.connect {
                f.password = t;
            }
        }
        Message::ConnectRemember => {
            if let Some(f) = &mut h.connect {
                f.remember = !f.remember;
            }
        }
        Message::ConnectGo => {
            let Some(f) = &mut h.connect else {
                return Task::none();
            };
            if let Err(why) = meridian_config::drives::parse(&f.address) {
                f.problem = Some(why.to_string());
                return Task::none();
            }
            f.busy = true;
            f.problem = None;
            let (address, user, password) = (f.address.clone(), f.user.clone(), f.password.clone());
            return Task::perform(
                async move { saved_drives::connect(&address, &user, &password).await },
                Message::Connected,
            );
        }
        Message::Connected(result) => {
            let Some(f) = h.connect.as_mut() else {
                return Task::none();
            };
            f.busy = false;
            match result {
                Ok(path) => {
                    let form = h.connect.take().unwrap_or_default();
                    if let (Some(dir), Ok(share)) = (
                        saved_drives::config_dir(),
                        meridian_config::drives::parse(&form.address),
                    ) {
                        let saved = Saved {
                            label: share.label(),
                            address: share.address(),
                            user: form.user.clone(),
                        };
                        let _ = saved_drives::add(&dir, saved);
                        let keep = form.remember.then(|| form.password.clone());
                        let address = share.address();
                        let remember = Task::perform(
                            async move {
                                if let Err(e) =
                                    saved_drives::set_password(&dir, &address, keep.as_deref())
                                        .await
                                {
                                    tracing::warn!("drive password not remembered: {e}");
                                }
                            },
                            |()| Message::Recorded,
                        );
                        h.drives = saved_drives::config_dir()
                            .map(|d| saved_drives::load(&d))
                            .unwrap_or_default();
                        return Task::batch([remember, h.go(Location::Folder(path))]);
                    }
                    return h.go(Location::Folder(path));
                }
                Err(why) => f.problem = Some(why),
            }
        }
        Message::DisconnectDrive(at) => {
            let folder = at
                .file_name()
                .map(|n| n.to_string_lossy().into_owned())
                .unwrap_or_default();
            let home = h
                .folders
                .first()
                .map(|(_, p)| p.clone())
                .unwrap_or_else(|| h.home.clone());
            h.location = Location::Folder(home.clone());
            h.listed.clear();
            h.entries.clear();
            return Task::batch([
                Task::perform(
                    async move { saved_drives::disconnect(&folder).await },
                    Message::Done,
                ),
                load(Location::Folder(home)),
            ]);
        }
        Message::ForgetDrive(at) => {
            let d = h
                .drives
                .iter()
                .find(|d| saved_drives::mount_point(h.uid, d) == at)
                .cloned();
            let mut forgetting = Task::none();
            if let (Some(d), Some(dir)) = (d, saved_drives::config_dir()) {
                let mut list = saved_drives::load(&dir);
                list.retain(|x| x.address != d.address);
                h.drives = list;
                forgetting = Task::perform(
                    async move {
                        let _ = saved_drives::forget(&dir, &d.address).await;
                    },
                    |()| Message::Recorded,
                );
            }
            return Task::batch([forgetting, update(h, Message::DisconnectDrive(at))]);
        }
        Message::Devices(list) => h.devices = list,
        Message::OpenDevice(i) => {
            let Some(d) = h.devices.get(i).cloned() else {
                return Task::none();
            };
            if h.usb_rule == Rule::Block {
                h.dialog = Some(Dialog::Problem(
                    t("IT has blocked storage devices on this computer.").into(),
                ));
                return Task::none();
            }
            if let Some(at) = &d.mounted {
                return h.go(Location::Folder(at.clone()));
            }
            let read_only = h.usb_rule == Rule::ReadOnly;
            return Task::perform(
                async move { devices::mount(&d, read_only).await },
                Message::Opened,
            );
        }
        Message::Opened(result) => match result {
            Ok(at) => {
                return Task::batch([
                    h.go(Location::Folder(at)),
                    Task::perform(devices::list(), Message::Devices),
                ]);
            }
            Err(why) => h.dialog = Some(Dialog::Problem(tf("Could not open it: {why}", &[("why", &why)]))),
        },
        Message::Eject(i) => {
            let Some(d) = h.devices.get(i).cloned() else {
                return Task::none();
            };
            // Leave it first if Nexus is showing it.
            if let (Location::Folder(p), Some(m)) = (&h.location, &d.mounted) {
                if p.starts_with(m) {
                    let home = h
                        .folders
                        .first()
                        .map(|(_, p)| p.clone())
                        .unwrap_or_else(|| h.home.clone());
                    h.location = Location::Folder(home);
                }
            }
            return Task::perform(async move { devices::eject(&d).await }, Message::Done);
        }
        Message::SaveName(t) => h.save_name = t,
        Message::ChooseCancel => return finish_choice(Vec::new()),
        Message::ChooseDone => {
            let Some(req) = &h.choose else {
                return Task::none();
            };
            let dir = h.current_dir().map(Path::to_path_buf);
            match &req.mode {
                chooser::Mode::Open { folders, .. } => {
                    let mut chosen: Vec<PathBuf> = h
                        .selected
                        .iter()
                        .filter(|p| p.is_dir() == *folders)
                        .cloned()
                        .collect();
                    // Choosing a folder: the open folder itself if none is
                    // selected.
                    if chosen.is_empty() && *folders {
                        chosen.extend(dir);
                    }
                    if !chosen.is_empty() {
                        return finish_choice(chosen);
                    }
                }
                chooser::Mode::Save { .. } => {
                    let Some(dir) = dir else { return Task::none() };
                    match chooser::save_target(&dir, &h.save_name) {
                        Ok(target) if target.exists() => h.dialog = Some(Dialog::Replace(target)),
                        Ok(target) => return finish_choice(vec![target]),
                        Err(why) => h.dialog = Some(Dialog::Problem(why.to_string())),
                    }
                }
            }
        }
        Message::Key(key, mods) => return keys(h, key, mods),
        Message::Resized(s) => h.size = s,
        Message::Focus(f) => h.focused = f,
        Message::LookChanged => {
            h.look = Look::load();
            h.pictures.borrow_mut().clear();
        }
        Message::Done(result) => {
            if let Err(why) = result {
                h.dialog = Some(Dialog::Problem(why));
            }
            return Task::batch([
                load(h.location.clone()),
                Task::perform(devices::list(), Message::Devices),
            ]);
        }
    }
    Task::none()
}
