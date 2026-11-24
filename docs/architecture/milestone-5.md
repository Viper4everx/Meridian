# Milestone 5 architecture: All apps drawer

The "Architect phase" record for Milestone 5, written before the code.
It includes your answers of 2026-11-18 (decisions D20 and D21).

## What changes from the blueprint, at your request

- **No app menu.** Only the All apps drawer, centred. Ctrl+Alt+A does
  nothing.
- **No pinning.** Right-click in the drawer offers only "Open on desktop".
- **Power, Lock and Settings live in the battery indicator** on the top bar.
  Clicking it opens a small menu under it.

## What people see

### The drawer

Opened by tapping Super, or Ctrl+Alt+D (later also "Show Apps" in the
desktop right-click menu, Milestone 6). Tapping Super again closes it, as do
Escape and clicking outside it.

```
        ┌──────────────────────────────────────┐   centred, fixed height,
        │ Office                               │   accent outline like the
        │  ▣ PDF Reader                        │   focused window
        │ Communication                        │
        │  ▣ Mail                              │   the list scrolls inside;
        │ Internet & media                     │   the drawer never resizes
        │  ▣ Brave                             │
        │  ▣ VLC                               │
        │ System                               │
        │  ▣ Task Manager                      │
        │ Administration                       │
        │  ▣ Terminal                          │
        ├──────────────────────────────────────┤
        │ 🔍 Search apps                       │   search at the bottom
        └──────────────────────────────────────┘
```

- The screen behind is gently dimmed; the top bar stays visible.
- List only: a small app tile and the name, under category headings in the
  blueprint's order: Office, Communication, Internet & media, System,
  Administration. Empty categories are not shown.
- Typing filters at once, tolerating typos ("brvae" finds Brave, "pdf"
  finds PDF Reader); Enter opens the first result.
- Up and Down move the highlight (the menu style: stronger background and a
  2 px accent bar on the left); Enter opens; Escape closes.
- Right-click an app: "Open on desktop" with one entry per desktop. The app
  opens there, and that desktop's pill pulses.
- Apps people install later appear too: placed in a category from their own
  description, with a Meridian fallback tile in a colour of their own.
- Right-to-left languages mirror the drawer.

### Apps listed in this milestone

| Category | App | Program | Tile |
| :-- | :-- | :-- | :-- |
| Office | PDF Reader | qpdfview (your choice) | `#B4235A`, document symbol |
| Communication | ~~Mail~~ | ~~Thunderbird~~ (removed, your decision D25) | |
| Internet & media | Brave | Brave, from Brave's own repository | `#FB542B`, globe |
| Internet & media | VLC | VLC | `#F59E0B`, play symbol |
| System | Task Manager | qps (your choice) | `#4D7C0F`, activity line |
| Administration | Terminal | foot | `#334155`, prompt `>_` |

Our own apps (Calculator, Calendar, Settings, Shortcuts, Appearance Studio,
Audit Log) and Notes, Contacts and Image Viewer (built in Rust later, your
choice) are listed once they exist. Nexus is never listed.

The installer, the Qt colour tools and similar helper entries are hidden.

### The battery indicator menu

Clicking the battery symbol (on computers without a battery: a plug
symbol, so the menu is always reachable) opens, directly under it:

```
   ┌──────────────────┐
   │ Lock             │   hidden in live mode (decision D12)
   │ Sign out         │   hidden in live mode (no password to sign back in)
   │ Restart          │
   │ Shut down        │
   └──────────────────┘
```

Settings joins this menu when the Settings app exists (Milestone 14). The
battery details (time left, power modes) come in Milestone 9.

## The pieces

```
meridian-comp
  Super tap / Ctrl+Alt+D  →  starts `meridian-shell drawer`, or stops it if open
  D-Bus org.meridian.Desktops1 (from Milestone 4), new methods:
    Launch(argv: as, desktop: y)   start an app; 0 = current desktop
    Lock()                          lock the screen (same as Super+L)

meridian-shell drawer       the drawer (a short-lived program: one per opening)
meridian-shell power-menu   the battery indicator's menu (same)
meridian-icons (new crate)  symbols and app tiles, shared by the shell and the
                            image build (which turns tiles into the "Meridian"
                            icon theme)
```

### Why the compositor starts the apps

Apps started by the compositor belong to the session, not to the drawer, so
closing the drawer never closes them. And only the compositor knows when an
app's first window appears, which "Open on desktop" needs: it remembers
"the next window started by this launch goes to desktop N" (for 15 seconds,
in case the app is slow).

### Why the drawer is a short-lived program

It starts in a fraction of a second, has nothing to keep up to date while
closed, and cannot get stuck half-open. If opening proves too slow on real
hardware it can become a resident program later without changing its look.

## `meridian-shell` additions

```text
apps.rs      reads .desktop files (XDG_DATA_DIRS/applications), applies
             Meridian's catalogue: names, categories, tiles, hidden entries
search.rs    typo-tolerant matching and ranking (tested)
drawer.rs    the drawer
menu.rs      the battery indicator's menu
```

```rust
pub enum Category { Office, Communication, InternetMedia, System, Administration }

pub struct App {
    pub id: String,            // desktop file id: "org.qpdfview.qpdfview"
    pub name: String,          // "PDF Reader"
    pub category: Category,
    pub tile: Tile,            // colour + symbol, or a fallback
    pub exec: Vec<String>,     // argv, with %f/%u field codes removed
}

/// 0 = no match; higher is better. Exact prefix > word start > contains >
/// in-order letters > one typo (insertion, deletion, swap, change).
pub fn score(query: &str, name: &str) -> u32;
```

## `meridian-icons`

The symbols from Milestone 4 move here unchanged, plus:

```rust
pub enum AppSymbol { Document, Envelope, Globe, Play, Activity, Prompt, Fallback, ... }
pub fn tile(symbol: AppSymbol, colour: Rgb, px: u32) -> Pixmap
```

Tile: solid rounded square (radius 22 % of the size), white symbol (dark on
yellow, Notes), and a very faint light line just inside the edge. App
symbols are drawn by me, as the bar's are, until the prototype arrives. They
deliberately do not copy the apps' own logos.

## Themes for the third-party apps

- **GTK** (Thunderbird, Brave's dialogs): a "Meridian" GTK 3 theme that
  starts from GTK's built-in dark theme (part of GTK itself, not GNOME) and
  replaces its colours with ours from `theme/tokens.toml`.
- **Qt** (qpdfview, qps, VLC, the installer): the Qt colour scheme already
  generated for the installer, applied to Qt 5 and Qt 6 apps.
- **Icons:** a freedesktop icon theme named "Meridian" holding the app
  tiles at 16 to 256 px, set as the default, so the apps' own windows and
  task lists show Meridian's tiles. File-type icons come with Nexus
  (Milestone 11). Toolbar icons inside third-party apps stay theirs (known
  gap).

## Tests

- Search: ranking order, typo tolerance, no false matches for short
  unrelated queries, empty query lists all.
- Catalogue: field codes removed from Exec, hidden entries skipped, unknown
  apps get a category and a unique fallback colour, categories in order.
- Tiles: every tile renders at 16 to 256 px; tile colours stay unique
  (existing test, extended with the new colours); symbol colour white
  except Notes.
- Compositor: "next window to desktop N" assignment and its time limit.
