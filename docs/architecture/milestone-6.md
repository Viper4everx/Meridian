# Milestone 6 architecture: Desktop surface and window styling

The "Architect phase" record for Milestone 6, written before the code. It
includes your answers of 2026-11-18 (decision D23).

## What people see

### The desktop right-click menu

Right-clicking the empty desktop opens a menu at the pointer (menu style:
8 px radius, border tinted toward the accent, highlighted row with the 2 px
accent bar). Your order of 2026-11-18 (after trying Milestone 6), each text
item with a small symbol before it:

```
  ▦  Applications             opens the All apps drawer
  ▭  Nexus                      opens the Nexus folder; greyed out until Nexus exists
  ─────────────
  [Cut] [Copy] [Paste]        icon row; acts on the last window you used
  ─────────────
  ▢  Show desktop             (reads "Show windows" while the desktop shows)
  ◫  Arrange windows
  ↺  Clipboard          ›     submenu; greyed out while nothing is copied
```

- **Nexus** (Milestone 11) is shown greyed out until it exists (your answer of
  2026-11-18; it replaces "Show Nexus"). **Take a screenshot** (Milestone 9)
  stays hidden until it exists, then takes its place.
- **Cut / Copy / Paste act on the window that was focused before the
  right-click** (your answer to B9): the compositor gives that window the
  keyboard back and presses Ctrl+X / Ctrl+C / Ctrl+V for it. Greyed out when
  no window is open on the desktop.
- **Show desktop** hides every window on the current desktop; the item then
  reads **Show windows** and brings them back. Opening or switching to a
  window also ends it.
- **Arrange windows** tiles every window on the current desktop into a grid
  that never makes a window smaller than its minimum: fewer columns if
  needed, and if even one column is too small, windows are cascaded
  (overlapping) instead of squeezed (blueprint, "Windows must never
  collapse", rule 4). Arrange can be undone with Restore on each window.
- Keyboard: Up/Down, Right opens the Clipboard submenu, Left closes it,
  Enter, Escape.

### Clipboard (blueprint 4.8)

- **Clipboard** opens a submenu beside the menu: the **last 5 copied text
  items**, one line each with an ellipsis, and the app it came from.
  Clicking one copies it again and shows "Copied again, ready to paste"
  briefly.
- **Ctrl+Alt+V** opens the same list at the pointer.
- **Only text** is kept, **in memory only** (never written to disk; gone at
  sign-out), and **never anything an app marks as a password**.
- On organization computers each copy is recorded as "Copied text from App"
  (the kind and source only, never the content, as built in Milestone 3).

### Send to desktop (blueprint 4.5)

Every Meridian title bar gets a **Send to desktop** button in the middle (a
small symbol: a window with an arrow). Clicking it opens a menu of the other
desktops under the button. The window moves there, and that desktop's pill
pulses. Hidden when there is only one desktop. The title text then stops
before the middle.

### The desktop holds nothing (blueprint 4.5b)

- **No Desktop folder:** at sign-in, `meridian-session` sets the person's
  Desktop folder (XDG user directories) to their Documents folder and
  removes an empty `~/Desktop`. Apps that save "to the Desktop" save to
  Documents. A Desktop folder with files in it is left alone and reported in
  the journal (files are never deleted).
- **Drops on the desktop are refused:** nothing there accepts a drop, and
  while something is dragged over the desktop the pointer shows "not
  allowed".

### Widget layer (extension point only)

No widgets are designed, so none are invented. The interface they will
use is fixed now:

- A widget is a **wlr-layer-shell surface on the `bottom` layer with a
  namespace starting `meridian-widget`**. The compositor draws it above the
  wallpaper and below all windows, gives it pointer input, and keeps it on
  the desktop where it was created.
- Anything else on the `bottom` or `background` layer is drawn as before.
- The open questions (which widgets, how to add/move/remove them, IT
  control, behaviour across desktops) stay listed in `docs/known-gaps.md`.

### Found while testing: dialogs and X11 typing

Not part of the original plan; fixes for what testing showed.

- **A dialog stays above its window.** Apps say which window a dialog
  belongs to (Wayland: the toplevel's parent; X11: "transient for"). The
  dialog is kept above that window and on the same desktop; clicking the
  window brings its dialog along on top, with the keyboard. VLC's first-run
  dialog used to open behind VLC, so VLC ignored every key until it was
  found.
- **X11 apps get the keyboard properly.** The compositor now also tells the
  X11 side which window has the focus. Before, keys went to the X11 window
  under the pointer, or nowhere after a dialog closed.
- **Apps asked for in the first second after sign-in wait for XWayland**
  (at most 10 seconds), so X11 apps such as VLC open then too.
- **Cut / Copy / Paste wait a moment** (0.12 s) after giving the window the
  keyboard back, then press the keys. Brave ignored keys that arrived
  together with the focus.

## The pieces

```
meridian-comp
  right-click on the empty desktop  →  meridian-shell desktop-menu X Y
  Ctrl+Alt+V                         →  meridian-shell clipboard X Y
  click on Send to desktop          →  meridian-shell send-menu X Y WINDOW
  watches the clipboard (text only) and keeps the history
  D-Bus org.meridian.Desktops1, new members:
    ShowApps()                       open the drawer
    Edit(action: s)                  "cut" | "copy" | "paste" to the last window
    ToggleShowDesktop()              and property DesktopShown (b)
    ArrangeWindows()
    SendWindow(window: t, desktop: y)
    ClipboardHistory() → a(ss)       newest first: (text, source app)
    Recopy(index: u)

meridian-shell desktop-menu | clipboard | send-menu   short-lived menus
meridian-wm                         show desktop and arrange: pure logic
meridian-session                    the Desktop-folder redirect
```

### Why the compositor watches the clipboard

On Wayland only the compositor sees every copy, whichever app makes it. It
reads the copied text straight away (on a background thread, with a limit
of 64 KB and 2 seconds) only when the copy offers plain text and **does not
carry the password marker** `x-kde-passwordManagerHint` = `secret`, which
password managers and browsers set. Apps that mark nothing cannot be told
apart; listed in known gaps.

X11 apps (VLC) and Wayland apps share one clipboard: the compositor passes
copies between them.

## `meridian-wm` additions

```rust
impl Layout {
    pub fn show_desktop(&mut self) -> bool;       // false if nothing to hide
    pub fn show_windows(&mut self);
    pub fn desktop_shown(&self) -> bool;
    pub fn arrange(&mut self, area: Rect);
}
/// Grid cells for n windows with these minimum sizes in `area`, or a
/// cascade when no grid fits.
pub fn arrangement(mins: &[Size], area: Rect, gap: i32) -> Vec<Rect>;
```

## Clipboard history rules (`meridian-comp/src/clipboard.rs`, tested)

```rust
pub struct History { items: VecDeque<Item> }        // at most 5
pub struct Item { pub text: String, pub source: String }
impl History {
    /// Adds a copy; a copy equal to one already listed moves it to the top.
    /// Empty or whitespace-only text is ignored. Longer than 64 KB: ignored.
    pub fn add(&mut self, text: String, source: String);
}
pub fn is_password(mime_types: &[String], hint: Option<&[u8]>) -> bool;
pub fn wanted_mime(mime_types: &[String]) -> Option<&str>;   // text/plain;charset=utf-8, ...
pub fn one_line(text: &str, max_chars: usize) -> String;     // for the menu
```

## Tests

- Arrange: 1, 2, 3, 4, 7 windows in grids; minimums force fewer columns;
  minimums too big for one column cascade; every result inside the area
  and never below a minimum.
- Show desktop: hides only the current desktop's windows, Show windows
  brings back exactly those, a newly opened window ends it.
- Clipboard: limit 5, duplicates move up, password marker refused, text
  only, empty ignored, one-line shortening.
- Desktop folder: the user-dirs file is rewritten with `XDG_DESKTOP_DIR`
  pointing at Documents, other lines kept; an empty `~/Desktop` is removed,
  a non-empty one kept.
- Title bar: the Send to desktop button is hit in the middle, hidden with
  one desktop, mirrored correctly in right-to-left languages.
