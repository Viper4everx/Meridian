//! What each message does.

use super::*;

/// Brings the next (`step` 1) or previous (-1) window forward and shows the
/// "Title, 3 of 6" label: scrolling over the button, or the next/previous
/// window shortcut.
pub(super) fn cycle(m: &mut Switcher, step: i32) -> Task<Message> {
    let len = m.windows.len();
    let next = match m.focused_row() {
        Some(f) => (f as i32 + step).rem_euclid(len as i32) as usize,
        None if step > 0 => 0,
        None => len - 1,
    };
    let title = m.windows.get(next).map_or("", |w| w.1.as_str());
    let label = cycle_label(title, next as u32 + 1, len as u32);
    m.timer += 1;
    Task::batch([
        Task::perform(call("Cycle", (step,)), |()| Message::Nothing),
        reshape(m, Shape::Label(label)),
        fold_later(m),
    ])
}

pub(super) fn update(m: &mut Switcher, message: Message) -> Task<Message> {
    match message {
        Message::Restyle => {
            m.look = Look::load();
            m.accent = rgb_of(m.look.accent);
            let (style, button, icon, ring) = read_settings(m.accent, &m.look);
            m.style = style;
            m.button_rgb = button;
            m.icon_rgb = icon;
            m.button_image = Some(button_picture(button, icon, ring, m.look.orb));
            m.tiles.borrow_mut().clear();
            return Task::none();
        }
        Message::Resized(size) => {
            if m.shape == Shape::Full && size.width > SURFACE * 2.0 {
                m.full_ready = true;
                let first = !m.measured;
                m.screen = Sz::new(size.width, size.height);
                m.measured = true;
                if first && !m.open && m.pointer == Pointer::Idle {
                    // Started full screen only to learn the screen size.
                    return reshape(m, Shape::Closed);
                }
            }
        }
        Message::Desktop(d) => {
            if d != m.current_desktop {
                m.current_desktop = d;
                if m.open {
                    return close(m);
                }
            }
        }
        Message::Windows(windows, counts) => {
            m.windows = windows;
            m.counts = counts;
            if m.open {
                m.nav.list_changed(m.windows.len());
                if m.windows.is_empty() && !m.nothing {
                    // The last window went: say so, then fold away.
                    m.nothing = true;
                    m.timer += 1;
                    return fold_later(m);
                }
            }
        }
        Message::OpenByKeyboard => {
            if m.open {
                return close(m);
            }
            return open(m, true);
        }
        Message::ButtonPressed => {
            let center = m.spot.center(m.screen);
            // In the small surface the pointer is relative to its corner.
            let origin = match &m.shape {
                Shape::Full => Pt::new(0.0, 0.0),
                Shape::Label(_) if m.label_on_left() => {
                    let at = m.spot.to_px(m.screen);
                    let extra = 8.0
                        + Switcher::label_width(match &m.shape {
                            Shape::Label(l) => l,
                            _ => "",
                        });
                    Pt::new(at.x - extra, at.y)
                }
                _ => m.spot.to_px(m.screen),
            };
            let at = Pt::new(origin.x + m.cursor.x, origin.y + m.cursor.y);
            m.press_origin = origin;
            m.cursor = at;
            // The pointer is on the button, so it is never further than the
            // button's radius from its centre. If it seems to be, its place
            // was not known yet (no movement before the press): grab the
            // centre.
            let grab = Pt::new(at.x - center.x, at.y - center.y);
            let grab = if grab.x.hypot(grab.y) <= BUTTON / 2.0 + 2.0 {
                grab
            } else {
                Pt::new(0.0, 0.0)
            };
            let at = Pt::new(center.x + grab.x, center.y + grab.y);
            m.cursor = at;
            m.pointer = Pointer::Pressed {
                start: at,
                grab,
                was_open: m.open,
            };
            m.timer += 1;
            // The surface keeps its size for now: a plain click must not
            // change it, or the release can be lost while it changes. It
            // grows only once a drag really starts (below).
        }
        Message::Moved(p) => {
            if m.pointer == Pointer::Idle {
                if m.shape == Shape::Full && !m.full_ready {
                    // Still the small surface's coordinates: ignore.
                    return Task::none();
                }
                m.cursor = Pt::new(p.x, p.y);
            } else {
                // A held button: measured from the corner at the press.
                m.cursor = Pt::new(m.press_origin.x + p.x, m.press_origin.y + p.y);
            }
            if let Pointer::Pressed { start, grab, .. } = m.pointer {
                let moved = (m.cursor.x - start.x)
                    .abs()
                    .max((m.cursor.y - start.y).abs());
                if moved > DRAG_START {
                    m.pointer = Pointer::Dragging { grab };
                    m.open = false;
                    m.nothing = false;
                    // Room to drag anywhere.
                    return reshape(m, Shape::Full);
                }
            }
        }
        Message::Released => match m.pointer {
            Pointer::Dragging { .. } => {
                let center = m.button_center();
                let half = SURFACE / 2.0;
                m.spot = Spot::from_px(Pt::new(center.x - half, center.y - half), m.screen);
                save_spot(m.spot);
                m.pointer = Pointer::Idle;
                return close(m);
            }
            Pointer::Pressed { was_open, .. } => {
                m.pointer = Pointer::Idle;
                return if was_open { close(m) } else { open(m, false) };
            }
            Pointer::Idle => {}
        },
        Message::Scrolled(delta) => {
            if m.open || m.windows.is_empty() {
                return Task::none();
            }
            let y = match delta {
                iced::mouse::ScrollDelta::Lines { y, .. } => y * 40.0,
                iced::mouse::ScrollDelta::Pixels { y, .. } => y,
            };
            m.scroll += y;
            if m.scroll.abs() < 40.0 {
                return Task::none();
            }
            // Down or towards you: the next window.
            let step: i32 = if m.scroll < 0.0 { 1 } else { -1 };
            m.scroll = 0.0;
            return cycle(m, step);
        }
        Message::CycleBy(step) => {
            if m.open || m.windows.is_empty() {
                return Task::none();
            }
            return cycle(m, step);
        }
        Message::Key(key) => {
            if !m.open {
                return Task::none();
            }
            let key = match key {
                Key::Forward if m.rtl => Key::Back,
                Key::Back if m.rtl => Key::Forward,
                other => other,
            };
            let others = m.other_desktops().len();
            let outcome = m.nav.press(key, m.windows.len(), others);
            return act_on(m, outcome);
        }
        Message::Hover(row) => {
            if m.nav.level == Level::List {
                m.nav.row = row;
            }
        }
        Message::Activate(row) => return act_on(m, Outcome::Activate(row)),
        Message::OpenMenu(row) => {
            m.nav.row = row;
            m.nav.level = Level::Menu;
            m.nav.menu_row = 0;
        }
        Message::MenuHover(i) => {
            m.nav.menu_row = i;
            let item = m.menu_items().get(i).copied();
            m.nav.level = if item == Some(MenuItem::MoveTo) {
                m.nav.desk_row = 0;
                Level::Desktops
            } else {
                Level::Menu
            };
        }
        Message::MenuPick(item) => {
            if item == MenuItem::MoveTo {
                m.nav.level = Level::Desktops;
                return Task::none();
            }
            let row = m.nav.row;
            return act_on(m, Outcome::Action(item, row));
        }
        Message::DeskHover(i) => m.nav.desk_row = i,
        Message::DeskPick(i) => {
            let row = m.nav.row;
            return act_on(m, Outcome::MoveTo(row, i));
        }
        Message::Background => {
            if m.open && m.nav.level != Level::List {
                // A click beside a menu closes the menu first.
                m.nav.level = Level::List;
                return Task::none();
            }
            if m.open {
                return close(m);
            }
        }
        Message::Timer(token) if token == m.timer => {
            if m.open && m.nothing {
                return close(m);
            }
            if matches!(m.shape, Shape::Label(_)) {
                return reshape(m, Shape::Closed);
            }
        }
        _ => {}
    }
    Task::none()
}
