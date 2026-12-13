//! Changing the surface's shape: closed, label, full screen; opening and
//! closing.

use super::*;

pub(super) fn reshape(m: &mut Switcher, shape: Shape) -> Task<Message> {
    if shape != m.shape {
        m.full_ready = false;
    }
    m.shape = shape.clone();
    let at = m.spot.to_px(m.screen);
    let keyboard = if m.open {
        KeyboardInteractivity::Exclusive
    } else {
        KeyboardInteractivity::None
    };
    let (anchor, size, margin) = match shape {
        Shape::Full => (
            Anchor::Top | Anchor::Bottom | Anchor::Left | Anchor::Right,
            (0, 0),
            (0, 0, 0, 0),
        ),
        Shape::Closed => (
            Anchor::Top | Anchor::Left,
            (SURFACE as u32, SURFACE as u32),
            (at.y as i32, 0, 0, at.x as i32),
        ),
        Shape::Label(ref label) => {
            let extra = 8.0 + Switcher::label_width(label);
            let x = if m.label_on_left() {
                at.x - extra
            } else {
                at.x
            };
            (
                Anchor::Top | Anchor::Left,
                ((SURFACE + extra) as u32, SURFACE as u32),
                (at.y as i32, 0, 0, x.max(0.0) as i32),
            )
        }
    };
    Task::batch([
        Task::done(Message::KeyboardInteractivityChange(keyboard)),
        Task::done(Message::AnchorSizeChange(anchor, size)),
        Task::done(Message::MarginChange(margin)),
    ])
}

pub(super) fn open(m: &mut Switcher, by_keyboard: bool) -> Task<Message> {
    // With no windows open the button does nothing (your request of
    // 2026-11-18); a press may have grown the surface, so shrink it back.
    if m.windows.is_empty() {
        return if m.shape == Shape::Closed {
            Task::none()
        } else {
            close(m)
        };
    }
    let (style, button, icon, ring) = read_settings(m.accent, &m.look);
    m.style = style;
    if (button, icon) != (m.button_rgb, m.icon_rgb) {
        m.button_rgb = button;
        m.icon_rgb = icon;
        m.button_image = Some(button_picture(button, icon, ring, m.look.orb));
    }
    m.apps = apps::load_all();
    m.tiles.borrow_mut().clear();
    m.open = true;
    m.nav = if by_keyboard {
        Nav::opened(m.focused_row(), m.windows.len())
    } else {
        Nav::opened(None, m.windows.len())
    };
    if !by_keyboard {
        // Pointer: start on the current window.
        m.nav.row = m.focused_row().unwrap_or(0);
    }
    m.timer += 1;
    reshape(m, Shape::Full)
}

pub(super) fn close(m: &mut Switcher) -> Task<Message> {
    m.open = false;
    m.nothing = false;
    m.nav.level = Level::List;
    m.timer += 1;
    reshape(m, Shape::Closed)
}

pub(super) fn fold_later(m: &Switcher) -> Task<Message> {
    let token = m.timer;
    let wait = if m.nothing { NOTHING_TIME } else { LABEL_TIME };
    Task::perform(tokio::time::sleep(wait), move |()| Message::Timer(token))
}

pub(super) fn act_on(m: &mut Switcher, outcome: Outcome) -> Task<Message> {
    let id = |row: usize| m.windows.get(row).map(|w| w.0);
    match outcome {
        Outcome::Nothing => Task::none(),
        Outcome::Close => close(m),
        Outcome::Activate(row) => {
            let Some(id) = id(row) else {
                return Task::none();
            };
            Task::batch([
                Task::perform(call("Activate", (id,)), |()| Message::Nothing),
                close(m),
            ])
        }
        Outcome::Action(item, row) => {
            let Some(id) = id(row) else {
                return Task::none();
            };
            m.nav.level = Level::List;
            match item {
                MenuItem::Maximize => Task::batch([
                    Task::perform(call("ToggleMaximize", (id,)), |()| Message::Nothing),
                    // Maximizing brings the window to the front: the list
                    // has done its job.
                    Task::perform(call("Activate", (id,)), |()| Message::Nothing),
                    close(m),
                ]),
                // The switcher stays open and updates (blueprint).
                MenuItem::Close => Task::perform(call("CloseWindow", (id,)), |()| Message::Nothing),
                MenuItem::MoveTo => Task::none(),
            }
        }
        Outcome::MoveTo(row, index) => {
            let (Some(id), Some(desktop)) = (id(row), m.other_desktops().get(index).copied())
            else {
                return Task::none();
            };
            m.nav.level = Level::List;
            Task::perform(call("SendWindow", (id, desktop)), |()| Message::Nothing)
        }
    }
}
