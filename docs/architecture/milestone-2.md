# Milestone 2 architecture: Compositor and session

The "Architect phase" record for Milestone 2. You chose to review this
together with the finished milestone rather than before the code.

## The pieces and how they start

```
computer starts
  └─ greetd (Debian's sign-in service)
       └─ meridian-comp --greeter          compositor in "greeter mode"
            └─ meridian-greeter login      the sign-in screen (iced)
                 │ user signs in
  └─ meridian-session                      run by greetd as the user
       └─ systemd --user: meridian.service
            └─ meridian-comp               the desktop compositor
       └─ systemd --user: meridian-polkit-agent.service
            └─ meridian-greeter polkit     the password prompt (iced)
  Super+L or inactivity
       └─ meridian-greeter lock            the lock screen (iced)
```

In live mode greetd signs the demo user in directly, skipping the sign-in
screen.

## Crates added

| Crate | Folder | Job |
| :-- | :-- | :-- |
| `meridian-wm` | `crates/wm/` | **The rules**, with no graphics: desktops, focus, where windows go, snapping, maximizing, minimum sizes, the Super key, shortcut matching. Pure logic, so it is tested thoroughly. |
| `meridian-comp` | `crates/comp/` | **The compositor**, on Smithay: talks to the screen, keyboard and mouse, draws windows, frames and the wallpaper, and asks `meridian-wm` what to do. |
| `meridian-greeter` | `crates/greeter/` | **Three password screens** in iced: sign-in, lock screen, administrator password prompt. One program with three modes, because they share their look and their password field. |
| `meridian-session` | `crates/session/` | **Session starter:** prepares the environment and starts the compositor and helpers as systemd user services. |

Why split `meridian-wm` from `meridian-comp`: Smithay code is hard to test
without a screen. Every decision ("where does this window go?", "is this a
Super tap?") lives in `meridian-wm` as plain functions that take numbers and
return numbers, so `cargo test` can check them all. `meridian-comp` only
carries the decisions out.

## `meridian-wm`

```rust
// geometry.rs: plain rectangles in screen points
pub struct Point { pub x: i32, pub y: i32 }
pub struct Size  { pub w: i32, pub h: i32 }
pub struct Rect  { pub x: i32, pub y: i32, pub w: i32, pub h: i32 }

// window.rs
pub struct WindowId(u64);
pub enum Placement {
    Floating,                       // free position and size
    Snapped(Side),                  // left or right half
    Maximized,
}
pub struct WindowRecord {
    pub id: WindowId,
    pub desktop: DesktopIndex,
    pub frame: Rect,                // outer rectangle incl. title bar
    pub restore: Rect,              // where it goes back to after un-maximizing
    pub placement: Placement,
    pub min_size: Size,             // larger of the app's own minimum and ours
}

// layout.rs
pub struct Layout { … }             // every window, every desktop, focus order
impl Layout {
    pub fn new(desktops: u8) -> Result<Self, WmError>;
    pub fn add_window(&mut self, min: Size, preferred: Size, area: Rect) -> WindowId;
    pub fn remove_window(&mut self, id: WindowId);
    pub fn focus(&mut self, id: WindowId);
    pub fn focused(&self) -> Option<WindowId>;
    pub fn stacking(&self) -> impl Iterator<Item = &WindowRecord>; // bottom to top
    pub fn switch_desktop(&mut self, to: DesktopIndex) -> Result<(), WmError>;
    pub fn send_to_desktop(&mut self, id: WindowId, to: DesktopIndex) -> Result<(), WmError>;
    pub fn move_to(&mut self, id: WindowId, at: Point, area: Rect);
    pub fn resize(&mut self, id: WindowId, edges: Edges, by: Point, area: Rect);
    pub fn toggle_maximize(&mut self, id: WindowId, area: Rect);
    pub fn snap(&mut self, id: WindowId, side: Side, area: Rect) -> Result<(), WmError>;
}

// snapping.rs: what happens when a dragged window is let go
pub enum DropZone { None, Left, Right, Maximize }
pub fn drop_zone(pointer: Point, area: Rect) -> DropZone;
pub fn snap_rect(side: Side, area: Rect) -> Rect;
pub fn fits(min: Size, rect: Rect) -> bool;   // never shrink below minimum

// superkey.rs: tap alone versus combination
pub enum SuperEvent { Tap, None }
pub struct SuperKey { … }
impl SuperKey {
    pub fn press(&mut self) ;
    pub fn other_key(&mut self);            // any other key or button while held
    pub fn release(&mut self) -> SuperEvent;
}

// shortcuts.rs
pub struct KeyCombo { pub mods: Mods, pub key: KeyName }
pub enum Action { NextDesktop, PreviousDesktop, Lock, SnapLeft, SnapRight,
                  Maximize, Restore, Close, OpenAllApps, … }
pub struct Shortcuts { … }               // combo -> action
impl Shortcuts {
    pub fn defaults() -> Self;
    pub fn lookup(&self, combo: &KeyCombo) -> Option<Action>;
}

// error.rs
pub enum WmError { NoSuchDesktop(u8), BadDesktopCount(u8), TooSmall { … } }
```

Choices:

- **Owned, copyable types** (`Rect`, `WindowId`) so the compositor can hold
  them freely. No lifetimes in the public API.
- **The compositor never computes a window position itself.** It reports
  what happened (pointer moved, key pressed, window opened) and applies the
  rectangles `Layout` returns. This keeps the rules testable and the same on
  every screen size.
- **Minimum sizes are enforced in one place** (`Layout`), using the larger of
  the app's own declared minimum and Meridian's floor. Snapping refuses when
  half the screen is smaller than a window's minimum, as the blueprint
  requires ("use fewer columns or let windows overlap instead of shrinking").

## `meridian-comp`

```
main.rs        command line: normal, --greeter, --nested (in a window, for development)
state.rs       MeridianState: Smithay's protocol states + Layout + mode
backend/udev.rs   real screens: GPU via DRM/GBM/EGL, input via libinput, seat via libseat/logind
backend/winit.rs  nested in another compositor's window, for development
handlers/      one file per Wayland protocol Smithay asks us to answer
input.rs       keyboard/pointer/gesture handling, shortcuts, Super key
grabs.rs       move and resize with the pointer
render.rs      the list of things to draw, back to front
frame.rs       window frames: shadow, border, accent outline, title bar
shaders/       two small GPU programs: frame.frag, wallpaper.frag
text.rs        title text (cosmic-text, so right-to-left titles shape correctly)
cursor.rs      the pointer drawn by Meridian (no stock cursor theme)
lock.rs        session lock: what is shown and who gets input while locked
sleep.rs       locks before sleep and on lid close (talks to logind; added
               2026-11-18 at your request)
```

Protocols supported in this milestone: core Wayland, xdg-shell (windows and
menus), xdg-decoration (Meridian draws title bars), wlr-layer-shell (for the
top bar and panels from Milestone 4, and the password prompt now),
ext-session-lock (lock screen), cursor-shape, data-device (copy and paste),
viewporter, fractional-scale, presentation-time, dmabuf.

Choices:

- **One GPU path.** A single `GlesRenderer`. Software rendering is allowed
  (Smithay's example refuses it) because virtual machines and some older PCs
  have nothing else. Laptops with two GPUs render on the main one; see
  `known-gaps.md`.
- **Meridian draws every title bar.** Apps are asked for server-side
  decorations, so every window gets the same frame. Apps that insist on
  drawing their own still get our border and outline.
- **Frames are drawn by a shader**, so the 6 px corners, 1 px border,
  1 px accent ring and shadow are exact at any scale.
- **Wallpaper is drawn by a shader** from the two token colors, so it is
  smooth on every screen size without a picture file.
- **Locking fails safe.** If the lock screen program crashes, the screen stays
  covered and input stays blocked until a new lock screen authenticates.

## `meridian-greeter`

```
main.rs        meridian-greeter login | lock | polkit
style.rs       colors and sizes from theme/tokens.toml, shared by all three
password.rs    the password field and its error message, shared
login.rs       greetd conversation (greetd_ipc) and the sign-in screen
lock.rs        ext-session-lock via iced_sessionlock; checks the password with PAM
polkit.rs      registers with polkitd over D-Bus (zbus), runs polkit's helper,
               shows the prompt as an overlay (iced_layershell)
```

## `meridian-session`

A small program, not a shell script (blueprint: Rust only): copies the
session's environment into the systemd user manager, starts
`meridian.service`, and waits. The systemd units live in `system/systemd/`.

## Errors

- Libraries (`meridian-wm`): one `thiserror` enum each.
- Programs (`meridian-comp`, `meridian-greeter`, `meridian-session`):
  `anyhow`, with a readable message for each failure that reaches the log.
- No `unwrap()` outside tests. Smithay's own examples use it freely; ours
  log and carry on, or exit with a message.
