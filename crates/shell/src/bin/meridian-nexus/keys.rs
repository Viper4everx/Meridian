//! Keyboard shortcuts.

use super::*;

pub(super) fn keys(h: &mut Nexus, key: Key, mods: Modifiers) -> Task<Message> {
    if h.share.is_some() || h.connect.is_some() {
        if key == Key::Named(Named::Escape) {
            h.share = None;
            h.connect = None;
        }
        return Task::none();
    }
    if h.renaming.is_some() {
        if key == Key::Named(Named::Escape) {
            h.renaming = None;
        }
        return Task::none();
    }
    if h.dialog.is_some() {
        return match key {
            Key::Named(Named::Escape) => update(h, Message::Cancel),
            Key::Named(Named::Enter) => update(h, Message::Confirm),
            _ => Task::none(),
        };
    }
    if h.menu.is_some() && key == Key::Named(Named::Escape) {
        h.menu = None;
        return Task::none();
    }
    if (h.searching || !h.query.is_empty()) && key == Key::Named(Named::Escape) {
        h.searching = false;
        return update(h, Message::Search(String::new()));
    }
    let ctrl = mods.control();
    // Ctrl+F, or simply typing, shows the search box (D95).
    if let Key::Character(c) = key.as_ref() {
        let typed = !ctrl && !mods.alt() && !mods.logo() && c.chars().any(|ch| !ch.is_control());
        if (ctrl && c.eq_ignore_ascii_case("f")) || typed {
            let start = h.searching;
            h.searching = true;
            let focus = iced::widget::operation::focus(SEARCH_FIELD);
            if typed && !start {
                return Task::batch([update(h, Message::Search(c.to_string())), focus]);
            }
            return focus;
        }
    }
    match key.as_ref() {
        Key::Character("c") if ctrl => return update(h, Message::Copy),
        Key::Character("x") if ctrl => return update(h, Message::Cut),
        Key::Character("v") if ctrl => return update(h, Message::Paste),
        Key::Character("a") if ctrl => {
            h.selected = h.entries.iter().map(|e| e.path.clone()).collect();
        }
        Key::Character("n") if ctrl && mods.shift() => return update(h, Message::NewFolder),
        Key::Named(Named::Delete) => return update(h, Message::Delete),
        Key::Named(Named::F2) => {
            if let Some(p) = h.selected.iter().next().cloned() {
                if h.location != Location::Trash {
                    return update(h, Message::StartRename(p));
                }
            }
        }
        Key::Named(Named::Enter) => {
            if let Some(p) = h.selected.iter().next().cloned() {
                return update(h, Message::Activate(p));
            }
        }
        Key::Named(Named::Backspace) => return update(h, Message::Back),
        Key::Named(Named::ArrowUp) if mods.alt() => return update(h, Message::Up),
        Key::Named(Named::ArrowLeft) if mods.alt() => {
            return update(
                h,
                if h.rtl {
                    Message::Forward
                } else {
                    Message::Back
                },
            )
        }
        Key::Named(Named::ArrowRight) if mods.alt() => {
            return update(
                h,
                if h.rtl {
                    Message::Back
                } else {
                    Message::Forward
                },
            )
        }
        Key::Named(Named::Escape) => h.selected.clear(),
        Key::Named(
            n @ (Named::ArrowLeft | Named::ArrowRight | Named::ArrowUp | Named::ArrowDown),
        ) => {
            if h.entries.is_empty() {
                return Task::none();
            }
            let cols = if h.shown_view() == View::Icons {
                h.columns()
            } else {
                1
            };
            let current = h.selected.iter().next_back().and_then(|p| h.index_of(p));
            let last = h.entries.len() - 1;
            // Left and right swap in right-to-left languages.
            let (left, right) = if h.rtl { (1i64, -1i64) } else { (-1, 1) };
            let step = match n {
                Named::ArrowLeft if h.shown_view() == View::Icons => left,
                Named::ArrowRight if h.shown_view() == View::Icons => right,
                Named::ArrowUp => -(cols as i64),
                Named::ArrowDown => cols as i64,
                _ => 0,
            };
            let next = match current {
                None => 0,
                Some(i) => (i as i64 + step).clamp(0, last as i64) as usize,
            };
            let path = h.entries[next].path.clone();
            if mods.shift() {
                let start = h.anchor.unwrap_or(next);
                let (a, b) = if start <= next {
                    (start, next)
                } else {
                    (next, start)
                };
                h.selected = h.entries[a..=b].iter().map(|e| e.path.clone()).collect();
            } else {
                h.selected.clear();
                h.selected.insert(path);
                h.anchor = Some(next);
            }
        }
        _ => {}
    }
    Task::none()
}
