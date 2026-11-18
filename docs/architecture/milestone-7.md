# Milestone 7 architecture: Floating window switcher

The "Architect phase" record for Milestone 7 (blueprint 4.7), written before
the code. It includes your answer of 2026-11-18 (decision D26).

## What people see

### The button

- A **52 px round button**, solid colour (the accent by default), a thin
  light rim, a soft glow and shadow, and a white **"layers"** symbol (three
  stacked sheets).
- **Always on** on every desktop of a signed-in session (not on the sign-in
  or lock screen). There is no setting to turn it off.
- Starts at the **middle of the right edge**. Drag it anywhere; it stays
  fully on screen and below the top bar, and is **remembered** (also after
  restarting).
- No right-click menu on the button itself (blueprint).

### Click: the windows of this desktop

One item per window (not per app), in the order the windows were opened.
Dialogs are not listed: they belong to their window and come with it.

- **List** (the default, your answer): a panel beside the button titled
  **"Open on desktop N"**, one row per window: the app's tile and the full
  title (shortened with "…" only when it does not fit). The current window
  is highlighted (stronger background and the 2 px accent bar); minimized
  windows say "minimized".
- **Icons** (chosen in Settings): the windows' tiles fan out in an arc
  around the button, away from the nearest screen edge. Pointing at a tile
  shows its title; the current window has a ring; minimized windows are
  faded.
- Clicking an item brings that window to the front (restoring it if it
  was minimized) and closes the switcher. Clicking the button again,
  clicking anywhere else or pressing Escape closes it.
- With no windows open, clicking shows **"Nothing open on this desktop"**
  briefly.

### Right-click a window item

A menu beside the item: **Maximize** (or **Restore size** when maximized),
**Close window**, and **Move to desktop ›** with a submenu of the other
desktops and how many windows each has ("Desktop 2 · 3 windows"). After
closing or moving, the switcher stays open and updates. When the last window
goes, it shows "Nothing open on this desktop" and folds away.

### Scroll over the button

The wheel (or two fingers on a touchpad) brings the next or previous window
to the front without opening the switcher, and shows a small label beside
the button such as **"GL detail.xlsx, 3 of 6"** for about 1.5 seconds.

### Keyboard

**Ctrl+Alt+W** opens it with the **next** window already highlighted.
Up / Down move between windows; **Right** opens that window's menu (and the
desktop submenu from "Move to desktop"); **Left** goes back (submenu → menu
→ list); Enter activates; Escape closes. Right and Left swap in
right-to-left languages, like the other menus.

### Minimize is back

The title bar's **minimize** button returns (it was hidden until the
switcher existed, decision D10). Minimized windows come back
from the switcher.

### Colours (stored now, edited in Settings in Milestone 14)

`/etc/meridian/defaults/switcher.toml`, section `[switcher]`:

| Key | Default | Meaning |
| :-- | :-- | :-- |
| `style` | `"list"` | `"list"` or `"icons"` |
| `button_color` | `"accent"` | `"accent"` or a colour like `"#8F86FF"` |
| `border_and_icon_color` | `"auto"` | `"auto"`: dark or white from the button's brightness; or a colour |

IT can set or lock these like any setting. The button's **position is not a
setting** but remembered per person in
`~/.local/state/meridian/switcher.toml`, so dragging it does not create
"setting changed" audit records on organization computers.

## The pieces

```
meridian-comp  (D-Bus org.meridian.Desktops1, new members)
  Windows() -> a(tsbbb)        this desktop's windows, opening order, no dialogs:
                               (id, title, app, focused, minimized, maximized)
  WindowCounts() -> ay         windows per desktop (for "Move to desktop")
  Activate(id)                 front + focus, restoring a minimized window
  CloseWindow(id)
  ToggleMaximize(id)
  Cycle(step) -> (s, u, u)     next/previous window to the front: (title, n, of)
  signal WindowsChanged()      the list (or a title) changed
  signal OpenSwitcher()        Ctrl+Alt+W was pressed
  SendWindow(id, desktop)      exists (Milestone 6)

meridian-shell switcher        always running (systemd user unit
                               meridian-switcher.service), one layer surface:
  closed   76 x 76 px around the button, anchored top-left with margins
  label    wider, for the scroll label
  open     the whole screen, transparent; keyboard while open
  drag     the whole screen while the button is held
```

The surface grows to the whole screen only while the switcher is open or
the button is being dragged, so it never blocks clicks on windows
otherwise.

## Pure logic (`meridian-shell/src/switcher_logic.rs`, tested)

- **Navigation state machine:** list → window menu → desktop submenu and
  back, with Up/Down/Right/Left/Enter/Escape, wrap-around rules, disabled
  items skipped.
- **Automatic border and icon colour** from the button colour's brightness
  (WCAG relative luminance): white on dark buttons, near-black on light ones.
- **Fan-out placement** for the Icons style: tiles on an arc facing away
  from the nearest edge, every tile fully on screen, none overlapping, for 1
  to 12 windows, near every edge and corner (more than 8: a second, wider
  arc).
- **Position memory:** pixels ↔ fractions of the free space, so the button
  stays at "middle of the right edge" on any screen size; always kept on
  screen and below the top bar.
- **Panel placement:** beside the button on the side with more room,
  vertically centred on it, kept on screen.
- **Scroll label** text ("Title, 3 of 6").

## My choices (blueprint leaves them open), for you to check

- Dialogs are not listed separately.
- Order: the order windows were opened (stable; it does not jump around when
  you switch).
- The position is remembered per person, not as a setting (no audit noise).
- "Nothing open on this desktop" also shows when clicking with no windows.
- Shapes: the "layers" symbol, the arc for Icons, the label's look, all
  drawn by me (the prototype has not arrived).
