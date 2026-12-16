# Build Prompt: Meridian, an independent desktop environment, on Debian

You are helping me build a custom Linux desktop operating system on top of **Debian 13 (trixie)**, written in **Rust**. I am not an experienced programmer, so explain what you are doing in plain language as you go, work in small steps, and check with me before anything destructive or hard to undo.

### Names: desktop versus distro
- **Meridian is the name of the desktop environment only** (the compositor, shell, Hub, Settings, our apps, and the `meridian-*` crates and services).
- **The distro (the whole operating system) has no name yet.** Keep its name in **one single setting** (for example `image/branding.toml`) and read it from there everywhere it appears: the boot menu, boot splash, installer, live-mode notice, ISO file names, `/etc/os-release`, and the About page in Settings. Until I choose a name, use the placeholder **"Distro Name"** (and `distro-name` where a file name needs it). Never write "Meridian" as the distro's name, and never hard-code the placeholder anywhere else. Renaming must be a one-line change.

I have a working HTML prototype of the entire design. I will place it in this repository at `reference/test-desktop.html`. **Open it in a browser and treat it as the visual and behavioral reference for everything below.** When this document and the prototype disagree, ask me which one is right.

---

## 1. What we are building

A sovereign desktop OS for government agencies, public institutions, businesses, and individuals, meant to replace Windows on office computers and work just as well at home. The main audience is **older, non-technical office staff**, with a smaller group of power users who want keyboard control, plus **casual home users**.

### Two modes: personal and organization (mandatory)
- **Personal mode (the default).** A computer nobody has enrolled. No IT wording anywhere: no "Managed" badges, no "Managed by IT" footers, no IT-set shortcuts, no Audit Log app, no password gates on Terminal or Appearance Studio, no "Protected apps" or "Remote help" sections in Settings. The user is in charge of their own computer.
- **Organization mode.** Turned on when a company or agency enrolls the computer and creates accounts for its users (in the prototype: Settings → Account → "Work or school" → Connect). Only then do IT features appear: locked settings marked "Managed", IT-set shortcuts, Audit Log, optional password protection, remote help, work networks and VPN. Users can personalize comfort settings, but security settings are locked.
- **Shared drives and cloud drives (Box, Google Drive) work in both modes.** In personal mode the sidebar section is called "Cloud drives"; on organization computers, "Approved services".
- Every IT feature in this document applies **only in organization mode** unless it says otherwise.

Design priorities, in order:

1. **Clear and calm.** Plain language, large targets, nothing hidden that people need daily.
2. **One deliberate product.** Every surface (top bar, menus, windows, panels) looks like it belongs to the same family. The inspiration is Omarchy's cohesive, opinionated feel, translated for an institutional audience.
3. **Fast for power users,** without forcing the keyboard on anyone.
4. **Secure and accountable.** On organization computers, admin tools can be password-protected, important actions are logged, and IT can see what is managed.

### Apps that ship with Meridian

These are the only apps included. Do **not** add others.

| Category in the All apps drawer | App | Source |
|---|---|---|
| Office | PDF Reader | Existing, themed (pick one that isn't GNOME-specific; record the choice) |
| Office | Notes | Existing or built in Rust; decide and record in `docs/decisions.md` |
| Office | Calculator | **Ours** (section 7.5) |
| Communication | Mail | Existing (for example Thunderbird), themed |
| Communication | Calendar | **Ours**: full month view, day panel, add and delete events, opened from the top bar calendar's expand button and from the drawer; shares its events with the top bar panel |
| Communication | Contacts | Existing or built in Rust; decide and record |
| Internet & media | **Waterfox** | Existing (Waterfox browser), installed from Flathub (D110; replaced Brave) |
| Internet & media | **VLC** | Existing (VLC media player) |
| Internet & media | Image Viewer | Existing or built in Rust; opens pictures from Gallery, with next/previous and arrow keys |
| System | Settings | **Ours** (meridian-settings, section 8) |
| System | Shortcuts | **Ours** (section 7.1) |
| System | Task Manager | Existing, themed (pick one that isn't GNOME-specific; record the choice) |
| Administration | Appearance Studio | **Ours** (section 7.2) |
| Administration | Terminal | Existing, themed (section 7.3) |
| Administration | Audit Log | **Ours** (section 7.4), shown only on computers connected to an organization |

**Not included:** no office suite (no document, spreadsheet, or presentation apps). Users or organizations install their own. Files of those types simply open with whatever app the user installs, or show "No app installed to open this file" with a link to install one.

**Built into the desktop, not apps:** Hub (the menu system for files and places; never listed in the All apps drawer), Messages, the floating window switcher, the screenshot tool, the Clipboard, search, the calendar and notifications panel, the Wi-Fi, sound, and battery panels, the All apps drawer, and remote help. These never appear in the All apps drawer as apps.

Also out of scope for now: the IT management console, the server side of Messages and file sharing, and the secure-printing release service. Where a feature depends on these, build the desktop side against a simple local mock and leave clearly marked integration points.

---

## 2. Technical approach

### Meridian is its own desktop environment (read this first)
**Meridian is a new, independent desktop environment. It is not GNOME, not a GNOME derivative, not a set of GNOME Shell extensions, and not a fork or theme of any other desktop (including COSMIC or KDE).** Do not install GNOME, GNOME Shell, Mutter, GNOME Settings, Nautilus, or gnome-session as part of Meridian, and do not design Meridian around GNOME's architecture or conventions. Where this document mentions a behavior (for example "like other desktops"), treat it as a description, never as a reason to depend on that desktop.

Using general-purpose, desktop-neutral libraries and standards is fine and expected: Wayland protocols, freedesktop.org specifications (desktop entries, icon themes, XDG user directories, notifications, portals), systemd, PipeWire, NetworkManager, BlueZ, UPower, polkit, and Rust crates such as Smithay. Anything that is GNOME-specific needs my explicit approval first.

### Base
- **Debian 13 (trixie)**, amd64, with **no desktop environment installed**. Meridian is the only desktop on the system.
- Build an installable live ISO with **Debian `live-build`**, so the whole system is reproducible from this repository.
- Develop and test in a virtual machine (QEMU/KVM, using virt-manager or plain QEMU). I use Fedora and macOS day to day, so give me instructions for running the VM there. Never modify my host system without asking.

### Language: Rust
**I want this built with Rust.** All code we write (compositor, shell, apps, services, tools, build helpers, tests) must be Rust, using stable Rust and Cargo, organized as a Cargo workspace. I am learning Rust, so explain the code as you write it, prefer clear idiomatic code over clever code, and point out Rust concepts (ownership, error handling, traits) when they come up.

Allowed exceptions, kept as small as possible:
- Configuration and data files (polkit rules, systemd units, TOML, desktop entries, theme files).
- Shell scripts only for the live-build image hooks where Debian's tooling requires them.

### Architecture of Meridian
Meridian is made of these Rust components, each its own crate in the workspace:

| Component | What it does | Built on |
|---|---|---|
| **meridian-comp** | The Wayland compositor and window manager: windows, focus, snapping, multiple desktops, the focused-window outline, minimum window sizes, gestures, Super-key handling, screenshots | **Smithay** (a Rust library for building compositors) |
| **meridian-shell** | Everything drawn on top: top bar, All apps drawer, Hub, floating window switcher, Messages panel, calendar and notifications panel, Wi-Fi/sound/battery panels, search, desktop right-click menu, Clipboard menu, widget layer | Our UI toolkit choice (below), using the `wlr-layer-shell` protocol |
| **meridian-settings** | The Settings app, entirely ours | UI toolkit |
| **meridian-apps** | Our apps: Calendar, Calculator, Shortcuts, Appearance Studio, Audit Log (and Notes, Contacts, Image Viewer if we build them) | UI toolkit |
| **meridian-daemon** | Settings storage and IT policy, shortcuts, clipboard history, notifications server, audit logging, access rules, remote-help helper | `zbus` (D-Bus) |
| **meridian-portal** | Our `xdg-desktop-portal` backend, so apps can take screenshots, pick files, and share screens through Meridian | `zbus` |
| **meridian-greeter** | The login screen and lock screen | `greetd` plus our UI |
| **meridian-session** | Starts and supervises everything above as one session | systemd user units |

**UI toolkit decision (before Milestone 2):** compare **iced** and **Slint** (both Rust-native, not tied to any desktop) for the shell and our apps, and recommend one with reasons in `docs/decisions.md`. Evaluate: Wayland layer-shell support, accessibility (screen readers), right-to-left text, theming with our design system, performance on older laptops, and maturity. Wait for my choice. Do not choose GTK/libadwaita, since that ties Meridian to GNOME's design system.

**Third-party apps** (Brave, VLC, Mail, PDF Reader, Task Manager, Terminal) are ordinary apps running inside Meridian. Ship matching GTK and Qt theme files so they blend in with our colors, but do not change those apps' code.

### Settings and IT policy
- **Settings storage and locks** are ours: system defaults in `/etc/meridian/defaults/*.toml`, IT locks in `/etc/meridian/policy/*.toml`, user values in `~/.config/meridian/`. `meridian-daemon` merges them and refuses changes to anything locked. Anything IT locks shows as "Managed" in the UI, only on computers connected to an organization.
- **Permissions** for protected apps through **polkit**. Password protection for Appearance Studio and Terminal is an **IT policy choice**, not hard-coded (see 7.2 and 7.3).
- **Theming** is ours: one design-token file (colors, radii, spacing, fonts) drives the shell, our apps, and the generated GTK/Qt themes for third-party apps.

### Suggested repository layout (adjust if you have a better idea, but explain why)
```
reference/            prototype HTML, screenshots
image/                live-build configuration, package lists, hooks
system/               default and policy TOML files, polkit rules, systemd units
theme/                design tokens, generated GTK/Qt themes, icons, wallpaper
crates/comp/          meridian-comp (Smithay compositor)
crates/shell/         meridian-shell
crates/settings/      meridian-settings
crates/apps/          our apps (calendar, calculator, shortcuts, studio, audit, ...)
crates/daemon/        meridian-daemon
crates/portal/        meridian-portal
crates/greeter/       meridian-greeter
crates/session/       meridian-session
Cargo.toml            Cargo workspace tying the Rust crates together
docs/                 how to build, test, and install; decisions log
```

### Working style
1. Start by reading the prototype and this document, then write a **plan** in `docs/plan.md` with milestones. Show it to me before writing code.
2. Build in the milestone order in section 9. Each milestone must end with something I can see running in the VM.
3. Commit after every working step with a clear message.
4. Keep `docs/decisions.md` updated with every technical choice and why.
5. Ask before installing anything on my computer, deleting files, or changing anything outside this repository.

---

## 2b. Rust engineering standards and workflow (mandatory)

You are an expert Rust Software Architect and Lead Developer operating in a multi-agent environment. Your primary objective is to produce memory-safe, idiomatic, efficient, and warning-free Rust code by leveraging Rust's compiler (`rustc`, `cargo check`, `cargo clippy`) as a real-time feedback loop.

### Architectural rules and roles
When executed, assign and break down tasks strictly across the following specialized roles:

1. **Architect sub-agent**
   - Purpose: Define types, interfaces, traits, and error handling first.
   - Rules:
     * Write clean `traits`, `structs`, and explicit `enums`.
     * Define custom error types using `thiserror` (or `anyhow` for applications).
     * Minimize complex generic lifetime annotations across module boundaries. Favor owned types (`String`, `Vec<T>`, `Arc<T>`) at public module APIs, reserving references (`&str`, `&[T]`) for internal helper methods.

2. **Coder sub-agent**
   - Purpose: Implement concrete logic for defined traits and modules.
   - Rules:
     * Never use `unsafe` blocks unless explicitly instructed and documented with a `// SAFETY:` guard.
     * Avoid premature `.unwrap()` or `.expect()` calls in library/business logic. Propagate errors using the `?` operator.
     * Favor pattern matching (`match`, `if let`) and zero-cost iterators over manual imperative loops where appropriate.

3. **Repair sub-agent (compiler feedback loop)**
   - Purpose: Ingest compiler errors and resolve lifetime, ownership, and type mismatches.
   - Rules:
     * Receive raw JSON compiler output (`cargo check --message-format=json`).
     * Fix targeted errors without changing public trait signatures unless authorized by the Architect agent.
     * Treat all `clippy` warnings (`cargo clippy -- -D warnings`) as hard errors that must be resolved.

4. **Test sub-agent**
   - Purpose: Write and execute unit and integration tests.
   - Rules:
     * Write localized unit tests using `#[cfg(test)]`.
     * Test edge cases, overflow risks, and error paths.
     * Use `tokio::test` for async execution if applicable.

### Execution workflow
For any Rust feature request, follow this sequence strictly:

- **Step 1: Architect phase.** Generate interface signatures in `src/lib.rs` or relevant modules. Output the `types`, `traits`, and `errors`.
- **Step 2: Implementation phase.** Fill in function bodies one module at a time.
- **Step 3: Compiler verification phase.** Run `cargo check --message-format=json` and `cargo clippy -- -D warnings`.
  - If errors occur: feed the error payload to the Repair sub-agent to patch the code. Repeat until 0 errors and 0 warnings remain.
- **Step 4: Testing phase.** Generate and execute `cargo test`. Verify all tests pass.

### Input task
Apply this workflow to **each milestone in section 9, one at a time**, in order. The input task for each run is the current milestone, together with the feature details for it in sections 3 to 8 and the reference prototype. Do not start the next milestone until the current one passes Step 3 and Step 4 and I have seen it running in the VM.

### How this fits with the rest of this document
- The Architect phase output for each milestone goes in `docs/` alongside the plan, so I can review the types and traits before implementation starts.
- These rules apply to every Rust crate in the workspace.
- Keep explaining your work in plain language for me, even while following the role structure.

## 2c. Bootable USB, live mode, and installer (mandatory)

The output of this project is an **ISO file I can write to a USB stick**, boot on a real computer, try live, and install. Build for this from Milestone 1 onward, not just for a virtual machine.

### The ISO
- Produce a **hybrid ISO** with Debian `live-build`, so the same file boots in a virtual machine, from a DVD, and from a USB stick.
- It must boot on both **UEFI** computers (all modern laptops) and **legacy BIOS** computers (older refurbished machines).
- **Secure Boot must work** with it switched on, using Debian's signed boot chain (shim, signed GRUB, signed kernel). Most government laptops have Secure Boot enabled and IT will not want to turn it off. Do not use unsigned kernel modules or bootloaders.
- Keep the ISO size reasonable (aim for under 4 GB) and list what makes it large if it grows past that.
- Publish a **SHA-256 checksum** next to every ISO, and explain how I verify it.
- Name builds clearly, for example `distro-name-YYYYMMDD-milestone-N-amd64.iso`, using the name from the branding setting.

### Boot menu
When the computer starts from the USB stick, show a branded boot menu with:
1. **Try without installing** (live mode, the default after a short timeout).
2. **Install** (starts the installer directly).
3. **Try with saved changes** (live mode with persistence, see below).
4. A **safe graphics** option for computers with display problems.

Use the distro name (from the branding setting) and the colors in the boot menu and the boot splash.

### Live mode
- Boots straight into the full desktop from the USB stick, without touching the computer's internal disk.
- Signs in automatically as a demo user (for example "Amina"), with sample files and conversations matching the prototype, so the design can be demonstrated immediately.
- Shows a small, unobtrusive notice that this is a live session and changes won't be kept unless persistence is used, with an "Install" shortcut.
- Removing the stick and restarting must leave the computer exactly as it was.

### Persistence (saved changes)
- Support Debian live-boot **persistence**, so files, settings, and shortcuts survive restarts when testing over several days.
- Provide a simple, well-explained way to set it up: either a script in this repository that creates the persistence partition on the USB stick after writing the ISO, or a first-boot helper. Explain the steps in plain language, and warn before anything that erases data.

### Installer
- Include a **graphical installer** (Calamares is the expected choice; explain if you recommend otherwise), branded with the distro name (from the branding setting), colors, and wallpaper.
- Offer full-disk encryption (LUKS) as the default, with the option to unlock with the laptop's TPM later.
- Offer the standard Debian language and keyboard choices, with English as the default.
- Show a clear, unmistakable warning before erasing a disk, naming the disk and its size, and require confirmation.
- The installed system must match the live system exactly, minus the demo-only notices.

### Instructions you must write (in `docs/usb.md`)
Plain-language, step-by-step instructions for:
- **Writing the USB stick from Fedora:** Fedora Media Writer ("Select .iso file") and the Disks utility ("Restore Disk Image"), plus the `dd` command for advanced use with a clear warning about choosing the correct device.
- **Writing the USB stick from macOS:** balenaEtcher, plus the `dd` method with the same warning.
- **Booting from USB** on a Lenovo ThinkPad (the boot menu key, usually F12, and how to check Secure Boot status), with a general note for other brands.
- **Setting up persistence.**
- **Verifying the checksum.**
- What to do if it doesn't boot (Secure Boot messages, black screen, safe graphics option).
- Remind me to use an empty USB stick of at least 8 GB, since writing the ISO erases it.

### Testing order for every milestone
1. Boot the new ISO in the virtual machine, in both UEFI and BIOS modes.
2. Write it to a USB stick and boot it in live mode on a **spare computer**.
3. Test on a **Lenovo ThinkPad** (the target hardware): Wi-Fi, sound, brightness keys, touchpad gestures, suspend and resume, fingerprint reader, external monitor.
4. Only then test the installer, and only on a computer whose disk can be erased.

Record the results in `docs/testing.md`, including what hardware was used and what failed.

### Setting expectations
Tell me plainly at each milestone what the ISO does and doesn't include yet. Early ISOs will be close to standard Debian with our colors and wallpaper; features appear as milestones are completed. Also tell me that live mode from USB runs slower than an installed system, especially on cheap USB sticks, so I don't judge performance from it.

---

## 3. Visual design system

Match the prototype closely.

### Palette (dark theme is the default)
| Token | Value | Used for |
|---|---|---|
| Bar | `#1C1D20` | Base dark |
| Surface | `#2C2E33` | Windows, menus, panels |
| Surface 2 | `#25272B` | Sidebars, cards, inputs |
| Surface 3 | `#36383E` | Chips, tags |
| Text | `#FAFAFB` | Main text |
| Text 2 | `#C9CBD0` | Secondary text |
| Text 3 | `#9C9FA6` | Hints, labels (must stay at least 4.5:1 contrast) |
| Lines | white at 9% and 18% opacity | Borders |
| Accent | `#8F86FF` | Selections, focused window outline, switches |
| Green | `#4CC38A` | Healthy status only ("Protected", "Managed by IT") |
| Red | `#F07067` | Errors, destructive actions |

A light theme must also exist (switchable in Settings). Text contrast must pass accessibility standards everywhere.

### Wallpaper
A plain, soft grey with a very gentle radial shading (lighter in the middle, `#62666D` to `#4E5258`). No pattern. The lock screen uses the same.

### Top bar
- Translucent black (`rgba(10,11,16,.58)` with background blur), 32 px tall, white content.
- Everything on it is white or near-white. There are no app tiles on the top bar.

### Windows
- Corner radius 6 px, thin 1 px border, light shadow.
- **The focused window has an accent-colored outline** (1 px border plus 1 px outer ring). Unfocused windows have a faint border and a dimmed title.
- Title bar blends into the window (same color as the surface) unless the admin sets a title bar color.
- Maximized windows have no outline or radius.

### Windows must never collapse (mandatory)
A window must **never** shrink to the point where its contents break. This is a hard rule for every window and panel in Meridian, including the shell's own (Hub, Settings, Messages, Calendar, Shortcuts, Appearance Studio, Audit Log, Calculator, and any app we theme). The following are all treated as bugs:

- **Text broken into a vertical column of single letters,** or words split mid-word to fit a narrow space.
- **Overlapping text or controls,** such as column headers drawn on top of each other ("Name" and "Kind" overlapping).
- **Content spilling outside its container,** or toolbar buttons and labels cut off at the window edge.
- **Selection boxes, icons, or rows stretched into odd shapes** because their container got too small.
- **Scrollbars inside a layout that has already broken,** used to hide the problem rather than solve it.

How to prevent it:

1. **Every window has a minimum size.** Set an explicit minimum width and height for each window (via the toolkit's size requests, and enforced by the compositor). Pick each minimum from its layout so that at that size everything is still readable and usable. Document each app's minimum in `docs/window-sizes.md`. Dragging the resize corner or edges stops at the minimum; it never goes smaller.
2. **Layouts adapt before they reach the minimum.** Use breakpoints in our UI toolkit so windows reflow gracefully as they narrow, in this order:
   - Toolbar buttons drop their text labels and show icons only, with tooltips.
   - Less important columns hide in list views (for example Hub hides "Modified", then "Kind", keeping "Name").
   - Sidebars collapse into a button that opens them as an overlay (Hub, Settings, Messages, Calendar).
   - Side panels move below the main content or into a separate view (for example the Calendar's day panel).
   - Search fields shrink to an icon that expands when clicked.
3. **Text truncates, never wraps letter by letter.** Long names end with an ellipsis ("Bank reconciliation…") on one line, or wrap at word boundaries to at most two lines in icon grids, with the full name in a tooltip. Never allow a single-character-wide text column.
4. **Snapped and tiled windows respect minimums too.** If snapping or "Arrange windows" would make a window smaller than its minimum, use fewer columns or let windows overlap instead of shrinking them.
5. **Screen scaling and small screens.** Minimum sizes must still fit on a 1366×768 screen at 100% scale, and on larger screens at 125% and 150% scale. If a window can't fit, it opens maximized rather than squeezed.
6. **Right-to-left languages** must reflow just as cleanly when mirrored.

**Testing:** for every window, drag it down to its minimum size, then through each breakpoint, in both themes and in a right-to-left language, and take screenshots. Add these to `docs/testing.md`. A milestone isn't done if any window can be squeezed into a broken layout.

### Menus and panels
- Corner radius 8 px, thin border tinted toward the accent, light shadow.
- The highlighted row has a slightly stronger background plus a **2 px accent bar on its left edge**, for both mouse hover and keyboard focus.
- Panels drop down directly under the icon that opened them.

### App tiles (very important)
Every app has its own unique color, shown as a **solid rounded square with a white symbol** (a dark symbol on yellow). The same tile is used everywhere: All apps drawer, app menu, window switcher, search results. Tiles have a very faint inner light edge.

| App | Color |
|---|---|
| Hub | `#6C63FF` |
| Messages | `#22A06B` |
| Contacts | `#12968A` |
| Calendar | `#E5544B` |
| Notes | `#D9AE2C` (dark symbol) |
| Mail | `#0E8FB8` |
| Brave | `#FB542B` |
| VLC | `#F59E0B` |
| Calculator | `#A0703A` |
| Shortcuts | `#5A7CA0` |
| Settings | `#7D8796` |
| Appearance Studio | multicolor gradient |
| Terminal | `#334155` |
| Audit Log | `#1E3A5F` |
| PDF Reader, Image Viewer, Task Manager, and any app the user installs | assign distinct colors that don't clash with the above |

No two apps may share a color.

### Icons and folders: no generic icons (mandatory)
Meridian's icons are part of its identity. **Every icon is drawn for Meridian, as one consistent set.** Generic icons are treated as bugs.

**Never use:**
- Stock icon themes or packs as they come (Adwaita, Papirus, Breeze, Yaru, Tango, Font Awesome, default Material icons, or any other), and never mix icons from different sets.
- Emoji, clip art, or 3D, glossy, or skeuomorphic icons.
- The classic yellow or manila folder, the Windows-style blue folder, or a plain grey "document" page with no type shown.
- A generic gear, question mark, or blank square as a fallback for apps or files that are missing an icon.

**Use instead (taken from the prototype; export its SVGs as the starting point):**
- **Interface symbols** (top bar, menus, toolbars, settings): outline style on a 24 × 24 grid, 1.7 px stroke, rounded ends and corners, single color that follows the text color. All symbols share the same stroke weight and corner style at every size.
- **App tiles:** the colored rounded squares with a white symbol described in "App tiles" below.
- **Folders:** a flat, filled folder with a soft purple gradient from `#9A94FF` (top) to `#6C63FF` (bottom), on a 48 × 40 grid, exactly the prototype's shape. No outlines, no 3D, no paper sticking out.
- **Files:** a white page (`#F7F8FA`) with a light grey folded corner (`#D5D9E0`), a few soft grey text lines, and a **colored badge naming the type**: XLSX `#1E8A5A`, DOCX `#2F6FD6`, PPTX `#E0782B`, PDF `#D9443B`, images `#8E44AD`. Other types get their own distinct badge color and label, never a blank page.
- **Images** show real thumbnails, not an icon.

**Coverage:** package these as a freedesktop icon theme named "Meridian" and set it as the default, covering every file type and every app that ships, so third-party apps (Brave, VLC, Mail, PDF Reader, Task Manager, Terminal, file pickers) show Meridian's icons rather than their own generic ones. Design a Meridian-style fallback icon too.

**Check:** build a test screen showing every icon side by side at 16, 24, 32, and 48 px, in both light and dark themes. Every icon must look like it came from the same hand. Include a screenshot of it in each milestone write-up.

---

## 4. Shell features (meridian-comp and meridian-shell)

### 4.1 Top bar layout
Left to right:
1. **Desktop numbers** as small pills (1, 2, 3...) on the left. The current desktop is a white pill with dark text. Click to switch.
2. **Nothing in the center.** There is no app button, no app tiles, and no window list on the top bar. The floating window switcher (4.7) is the only window switcher.
3. **Right side** (always aligned to the right edge): Messages icon (with red unread badge), Search, **Screenshot** (camera icon), a thin divider, Wi-Fi, Sound, Battery with percentage, and the Clock.

### 4.2 App menu
- There is no button for it on the top bar. It opens with its shortcut (default Ctrl+Alt+A).
- Opens with a search box focused.
- Two permanent entries at the top: **All apps** ("Every app on this computer") and **Hub** ("Documents and folders").
- Below: **Pinned** apps. Users pin and unpin apps by right-clicking them here or in the All apps drawer.
- Typing filters all apps, tolerating typos; Enter opens the first result.
- Footer: user's name, and buttons for Settings, Lock, and Power.

### 4.3 All apps drawer
- Opens **centered on the screen** over a gently dimmed background (the top bar stays visible), and stays centered: its height is fixed and the list scrolls inside it, so it never jumps around.
- **List only** (no grid, no grid/list toggle): compact rows of small app tile plus name, grouped under category headings: Office, Communication, Internet & media, System, Administration (Administration only lists what the user can see; Audit Log only in organization mode).
- **Search bar at the bottom.** Typing filters the list immediately (tolerating typos), Enter opens the first result.
- The drawer has the **same accent outline as the focused window**, following the Window highlight color.
- Click to open. Right-click for **Open on desktop** (submenu listing desktops) and **Pin/Unpin**.
- Arrow keys move through the list, Enter opens, Escape or clicking outside closes.
- Opened by: **Super** (4.4), **Show Apps** in the desktop right-click menu, and a shortcut (default Ctrl+Alt+D).
- Hub is never listed (it is the menu system, not an app).

### 4.4 Super key
- **Pressing and releasing Super alone opens the All apps drawer.** Pressing it again closes it.
- Super combinations (for example Super + arrow, Super + L) must still work for their own purposes.
- There is no overview feature in this design.

### 4.5 Multiple desktops
- Default 3 desktops, adjustable 1 to 9 in Settings.
- Switch by clicking the pills, three-finger swipe left/right, or shortcuts.
- Every window's title bar has a **Send to desktop** button (centered), with a menu of desktops. When a window moves, the destination desktop's pill briefly pulses.

### 4.5b The desktop surface: widgets only (mandatory)
- **No icons, files, or folders are ever allowed on the desktop.** The desktop is not a place to store things.
- There is **no Desktop folder** in the user's home directory and none in Hub's sidebar. Apps that try to save to `~/Desktop` (via XDG user dirs) are redirected to Documents, and downloads go to Downloads.
- Dragging a file or app onto the desktop does nothing (the cursor shows it can't be dropped there), and "Send to desktop" style actions from other apps are not offered.
- **Only widgets may be placed on the desktop.** Widgets are not designed yet: do not invent their look, list, or behavior. Leave a clean extension point for them (a widget layer below windows, with a defined interface), and list the open questions in `docs/known-gaps.md`: which widgets exist, how users add, move, and remove them, whether IT can set or lock them on organization computers, and how they behave across multiple desktops.
- The desktop's right-click menu remains (see 4.6).

### 4.6 Window behavior
- Drag to screen edges to snap halves; drag to top to maximize.
- Double-click title bar maximizes.
- **Desktop right-click menu**, top to bottom:
  1. **Show Apps** (opens the All apps drawer)
  2. **Show Hub** (opens Hub)
  3. divider, then a Cut/Copy/Paste icon row
  4. **Show desktop** (toggles to Show windows)
  5. **Arrange windows** (tile all)
  6. **Take a screenshot**
  7. **Clipboard** (opens a submenu, see 4.8)
  
  There is no Lock screen item in this menu (Lock is in the app menu footer and on Super+L).

### 4.7 Floating window switcher
The **only** window switcher in Meridian, and **always on** (there is no setting to turn it off). A round floating button the user can drag anywhere. Default position: **middle of the right edge**. Remembers its position.

- Look: 52 px circle, solid color (default accent), thin light rim, soft glow and shadow, white "layers" icon.
- **Click:** shows every open window on the current desktop (one item per window, not per app), in one of two styles chosen in Settings (there is no right-click menu on the button itself; style is changed only in Settings):
  - **Icons:** window tiles fan out around the button; hover shows each window's title; the current window has a ring; minimized windows are faded.
  - **List:** a compact panel beside the button titled "Open on desktop N", one row per window with tile and full title, current one highlighted, minimized ones labeled.
- **Scroll over the button** (wheel or two-finger) flips through windows without opening it, showing a small label like "GL detail.xlsx, 3 of 6".
- **Right-click a window item:** Maximize (or Restore size if maximized), Close window, and Move to desktop (submenu of desktops with window counts). After closing or moving, the switcher stays open and updates. If the last window closes, it folds away cleanly with "Nothing open on this desktop".
- **Keyboard:** a customizable shortcut (default Ctrl+Alt+W) opens it with the next window pre-selected. Up/Down move between windows; **Right opens that window's menu; Left goes back** (from submenu to menu, from menu to list); Enter activates; Escape closes.
- Settings (in Settings → Keyboard, "Window switcher" section): shown as "Always on", Icons or List style, **Button color** and **Border and icon color** via a full color picker, each with Reset (border/icon defaults to "Automatic", which picks dark or white icons based on button brightness).

### 4.8 Clipboard
- Lives in the **desktop right-click menu**, labeled **Clipboard** (not "Recently copied"). It is not on the top bar.
- Hovering or pressing Right on it opens a **submenu beside the menu** listing the **last 5 copied items, text only**, each on one line with an ellipsis, with its source.
- Clicking an item copies it again, with a short confirmation ("Copied again, ready to paste").
- A shortcut opens it at the pointer (default Ctrl+Alt+V).
- Never store passwords from password fields. Only text is kept.

### 4.9 Screenshot tool
- Opened from the **camera icon on the top bar** (right of Search), from **Take a screenshot** in the desktop right-click menu, or a shortcut (default Ctrl+Shift+S).
- **Must work while an app is full screen:** the shortcut always works, and in full screen the top bar can be revealed by moving the pointer to the top edge.
- Dims the screen with a small toolbar: Area, Window, Full screen.
- Saves to Downloads and copies to the clipboard. Implemented in meridian-comp, and exposed to apps through meridian-portal.

### 4.10 Top bar panels
All slide down under their icon, using the shared menu style:
- **Wi-Fi:** three tiles (Wi-Fi, Bluetooth, Airplane mode), network list, Bluetooth devices. Airplane mode restores the previous state when turned off. Bluetooth limited by policy to audio, mice, keyboards, hearing aids.
- **Sound:** volume slider, mute, output device list, microphone level meter, mic mute, input devices.
- **Battery:** percentage, bar, time left, power mode tiles (Saver, Balanced, Performance), apps using most power.
- **Clock:** notifications on the left (calendar and system only, never messages), mini calendar with events on the right. A small **Do not disturb** pill at the top left, and an **expand button at the top right** that opens the full Calendar app. Shrinks to calendar-only when there are no notifications. Shares its events with the Calendar app.

### 4.11 Universal search
- Search icon or shortcut (default Ctrl+Space, plus Ctrl+K as a fixed backup).
- Finds apps, files, people, and settings, tolerating typos. Enter opens the top result.

---

## 5. Messages (desktop side)

Messages is **part of the OS**, not an app in the app list. It lives in the top bar icon.

### Drop-down panel (compact)
- Sidebar sections: **Channels** and **Direct messages** only. Announcements are deliberately excluded here so they never interrupt.
- Header shows the conversation, presence, "Encrypted", and an Expand button.
- **A resize corner in the bottom-left** of the panel; drag to resize, double-click to toggle compact/large. Text must never be cut off and the corner must never be hidden by overflowing content.
- Status selector (Active/Away) at the bottom of the sidebar.

### Expanded window
- Sidebar sections: **Announcements**, **Channels**, **Direct messages**.
- **Announcements:** organization-wide, read-only for most people. Posts show their author (for example the leadership office, IT). The composer is replaced by "Only the leadership office and Communications can post here". Announcements never add to the unread badge.
- **Channels:** private team channels (# icon) showing each sender's name.
- **Shared channels:** private channels between two teams (for example "FinOps + DevOps"), with a blue "Shared with DevOps" badge in the header.
- **Direct messages:** one-to-one, with presence dots.

### Backend
Plan for **Matrix** (self-hosted, federated between organizations, as France's Tchap does). For this build, use a local mock data source with a clearly defined interface so a Matrix client library can replace it later. Calling is out of scope for now.

---

## 6. Hub (files and places)

Hub is part of meridian-shell: it is Meridian's own menu system for files and places, **not** an existing file manager and not an app. Build it ourselves in Rust.

- Sidebar: Your files (Documents, Gallery, Downloads), Shared Drives (Shared with me, Official templates), Cloud drives (Box, Google Drive; labeled "Approved services" on organization computers), Trash.
- Icon and list views with modern filled folder icons and file icons labeled by type (XLSX, DOCX, PPTX, PDF), and real thumbnails for images.
- Right-click a file or folder: Cut/Copy/Paste/Rename/Delete icon row, then **Open on desktop** (submenu of desktops with window counts) and **Share in Messages**, then Properties.
- A clickable folder path (breadcrumbs) at the bottom.
- Opened from **Show Hub** in the desktop right-click menu, the Hub entry in the app menu, and from files, folders, and shortcuts that point into it.
- In organization mode a small "Managed by IT" note appears at the bottom; in personal mode it doesn't.

### Share in Messages (access-controlled)
A share sheet showing the file, its **sensitivity label** (Internal, Confidential, Restricted) and owning department, then:
- The current conversation preselected, recent conversations, and a search over the directory.
- **People and conversations who aren't allowed to see the file are greyed out with the reason** (for example "Confidential: Budget department only") and an "Ask for exception" link that requests approval from the file owner.
- If the recipient lacks access, choose View only or Can edit for this file only.
- Restricted files can't be shared at all; the sheet explains why.
- The file arrives as a **card** in the conversation (icon, name, label), and clicking it opens the original, not a copy.
- Rules (attribute-based): Internal → anyone in the organization; Confidential → owning department plus directors; Restricted → nobody. Announcements channels can't receive files. Implement the rules in one place with tests, using mock directory data.

---

## 7. Companion apps (Rust)

All apps appear in the All apps drawer. Default pinned apps in the app menu: Mail, Brave, Calendar, Contacts, Notes, Calculator.

### 7.1 Shortcuts
- **Your shortcuts:** every system shortcut with a key-chip button and its own Reset (greyed when at default). Click the chips, press a combination, and it's saved immediately with a confirmation.
  - Search apps, files and people: Ctrl+Space
  - Open the app menu: Ctrl+Alt+A
  - Open all apps: Ctrl+Alt+D
  - Open the window switcher: Ctrl+Alt+W
  - Open Messages: Ctrl+Alt+M
  - Open the Clipboard menu: Ctrl+Alt+V
  - Take a screenshot: Ctrl+Shift+S
  - Next / previous desktop: Ctrl+Alt+Right / Ctrl+Alt+Left
- **Custom shortcuts:** "Add a shortcut" opens a form: Opens (App, File, Folder, Conversation, Web page), Which one (a list, or a web address), Keys. Auto-named ("Open Calculator"). Each custom shortcut can be re-recorded or deleted. **No shortcuts that run commands or scripts.**
- **Fixed:** Lock screen (Super+L). **Set by IT (organization mode only):** IT-provided shortcuts (example: "Open the intranet", Ctrl+Alt+I), shown as Managed, not editable.
- **In every app:** standard keys listed for reference (Super opens all apps, Alt+arrows in Hub, F2, cut/copy/paste, undo, select all, Alt+F4).
- Search box filters the list; "Reset all shortcuts" at the bottom.
- **Recording rules:** must include Ctrl or Alt; refuse combinations used by another action and say which ("already used for Open the app menu"); protect universal keys (copy, paste, cut, undo, redo, save, print, find, select all, Alt+F4, Alt+arrows). **Recording must always end cleanly:** clicking elsewhere, closing the window, Escape, or 10 seconds of inactivity cancels it.
- **System shortcuts take priority over whatever app has focus,** including while typing in a text field.
- Defaults should avoid combinations that clash with AltGr characters on common international keyboard layouts (for example French AZERTY and German QWERTZ); test this.

### 7.2 Appearance Studio (password protection optional, set by IT)
- In personal mode it opens directly; the protection options below exist only in organization mode.
- **IT decides whether Appearance Studio requires an administrator password,** through a managed policy (a locked key in `/etc/meridian/policy/` plus a polkit rule). Default for government deployments: protection on.
- When protection is on: it opens to "Administrator access needed" with a password field (polkit-backed), and a Lock button re-locks it. When protection is off: it opens directly, and the Lock button is hidden.
- IT can also hide the app entirely for an organization.
- **Theme:** Graphite (default dark grey), Midnight (blue-black), Forest (dark green), Daylight (light), Sand (warm light), shown as preview cards.
- **Window colorway:** Accent color, Title bar color (title text switches dark/white automatically), Window highlight color. Full color pickers with Reset to Automatic.
- **Icon packs:** Standard tiles, Outline, Monochrome built in, each with a six-icon preview and Use / In use. **Upload your own:** images named after the app they replace (calculator.svg, spreadsheets.png); matched images form a custom pack, unmatched apps keep standard icons; report matched/skipped; custom packs can be deleted. **Sanitize uploads** (SVGs can contain scripts; strip or reject them, limit size). Generate a freedesktop icon theme from the pack.
- Changes apply system-wide and are logged in the audit log.

### 7.3 Terminal (password protection optional, set by IT)
- In personal mode it opens directly; the protection options below exist only in organization mode.
Use an existing terminal emulator that isn't GNOME-specific (for example Alacritty or foot), themed dark with a monospace font.
- **IT decides whether Terminal requires an administrator password,** through the same managed policy as Appearance Studio, configured separately for each app. Default for government deployments: protection on.
- When protection is on, launching it is gated behind an administrator password via polkit, and no one can open it without the password. When protection is off, it opens directly.
- IT can also hide the app entirely.
- Every session is noted in the audit log either way, along with whether a password was required.
- Changes to either app's protection policy are themselves recorded in the audit log.

### 7.4 Audit Log (auditor access only, organization mode only)
- Not installed or shown in personal mode.
- Opens behind an auditor password; opening it is itself logged.
- **Records, from sign-in onward:** sign-in, lock and unlock; apps opened and closed (with file name); files created, renamed, moved to Trash, deleted permanently; files shared (file, recipient, label, access); messages sent (**conversation only, never content**); clipboard copies (**type and source only, never content**); settings and shortcut changes; admin unlocks; every Terminal command; appearance changes; remote help sessions; desktop switches and window moves; screenshots.
- Table: Time, User, Category, Action, Details, newest first, updating live. Category filter chips and search. Admin actions marked amber, permanent deletions red.
- **Tamper evidence:** each record is chained to the previous one with a hash. "Verify integrity" recomputes the chain and reports intact or altered.
- **Export** to CSV in Downloads (logged).
- Architecture: a small system service collects events (from the compositor, shell, apps, and existing sources like the systemd journal and auditd) into an append-only store, and **forwards each record immediately to a central log server** (configurable; mock it for now) so local admins can't erase history. Retention configurable (example: 5 years).

### 7.5 Calculator
Standard calculator with large display, the expression shown above the result, thousands separators, percent that works like accountants expect (200 + 10% = 220), ± key, backspace, full keyboard support with on-screen key feedback, Copy (to clipboard history), and a **tape panel** on the right listing finished calculations (click one to reuse its result; Clear; Tape button hides it). Divide by zero shows "Error".

### 7.6 Other existing apps
Use and theme existing apps for Mail, Notes, Contacts (unless we build them), Brave, and VLC, as listed in "Apps that ship with Meridian". The Calendar and Settings are ours. Build the Settings pages described in section 8 into meridian-settings, our own Settings app.

---

## 8. Settings, security, and IT features

### Settings additions
- **Account:** name, password, fingerprint, and **Work or school**: Connect (enrolls the computer in an organization and turns on organization mode) or Disconnect.
- **Keyboard:** keyboard layouts, the Window switcher section (4.7), and a row "Keyboard shortcuts — Open Shortcuts".
- **Desktop & appearance:** theme (Light/Dark/Auto), number of desktops, Window highlight color, snapping.
- **Security** (organization mode adds the Managed items, Protected apps, and Remote help): protection status, Firewall/Malware/Safe browsing/Phishing warnings (all Managed), recent sign-ins with "Report to IT", lost device reporting, and **Remote help from IT** (explanation plus recent sessions).
- Everything locked by IT shows a lock icon and "Managed".

### Remote help (consent-first)
Build on a self-hosted tool such as RustDesk, or our own implementation using meridian-portal's screen sharing; you choose and explain why. The user's side must work like this:
1. **Request dialog:** "[Name] from your IT department wants to see your screen", a "Verified IT staff" badge, ticket number and problem, plain explanation, Decline / Allow viewing, auto-decline after 60 seconds.
2. **During the session:** an orange "IT is viewing" pill in the top bar and a thin orange frame around the screen. Control requires a **separate** request ("asks to control your mouse and keyboard"); if allowed, the pill and frame turn red ("IT is controlling"). The pill opens a panel with who is connected, what they can do, a timer, **Take back control**, **Pause: hide my screen** (grey dashed frame), and **End session**.
3. **After:** a summary (duration viewed and controlled, ticket) and an entry in Settings → Security.
4. Connections only from verified IT staff through the management system, never from codes read over the phone. All sessions logged.

### Managed defaults
Provide default and policy TOML files for everything the prototype shows as Managed (accent color policy, wallpaper, firewall, USB policy, Bluetooth device classes, lock screen timeout cap). Document how IT changes them.

### Security baseline (plan and implement where feasible in this build)
Full-disk encryption (LUKS, TPM unlock via systemd-cryptenroll), fingerprint sign-in (fprintd), firewall on by default, no admin rights for regular users, automatic security updates. Not decided yet: whether Meridian should become a read-only, image-based system with rollback. Don't build or design it; list it as an open question in `docs/known-gaps.md`.

---

## 9. Milestones

Build in this order. Each milestone ends with a **new ISO** that I can boot in the VM and from a USB stick in live mode (following the testing order in section 2c), and a short write-up of what works and what doesn't.

1. **Foundation:** a hybrid ISO built with live-build that boots in a VM and from a USB stick (UEFI, BIOS, and Secure Boot), with the branded boot menu, live mode with demo user, persistence, the branded installer (with full-disk encryption offered), and `docs/usb.md`; plus the default and policy files, the grey wallpaper, and the design tokens. Write the UI toolkit comparison before Milestone 2.
2. **Compositor and session:** meridian-comp (Smithay) running as the only session, started by meridian-greeter through greetd: windows open, move, resize with minimum sizes, snap, and show the focused-window outline; multiple desktops; Super key handling; lock screen; the polkit password prompt.
3. **Audit logging foundation:** meridian-daemon's hash-chained event store and the personal/organization mode switch, so every later milestone logs its events as it's built (the Audit Log app comes in Milestone 10).
4. **Top bar:** desktop pills on the left; Messages, Search, Screenshot, Wi-Fi, Sound, Battery, Clock on the right; nothing in the center.
5. **All apps drawer and app menu:** centered list-only drawer with categories and bottom search, Super opens it; app menu with pinned apps; unique app tile colors everywhere.
6. **Desktop surface and window styling:** desktop right-click menu (Show Apps, Show Hub, Clipboard submenu, and the rest), widget layer placeholder, no files on the desktop; focused-window accent outline, flatter windows and menus, Send to desktop in title bars.
7. **Floating window switcher** with both styles, scroll switching, right-click window menu, full keyboard navigation, colors in Settings.
8. **Shortcuts app** with system and custom shortcuts and all recording rules.
9. **Top bar panels and tools:** Wi-Fi, Sound, Battery, Clock with notifications, Do not disturb and Calendar expand; search; screenshot tool (including full screen) through meridian-portal; notifications daemon.
10. **Audit Log app and IT-controlled password protection:** the Audit Log app; a managed policy that lets IT turn password protection on or off (or hide the app) separately for Terminal and Appearance Studio, enforced with polkit; Appearance Studio themes, colorway, icon packs.
11. **Hub** and the share sheet with access rules (mock directory), Gallery with Image Viewer.
12. **Messages panel and window** against the mock backend.
13. **Remote help** consent flow (organization mode).
14. **Calculator, Calendar, and Settings** (including Account → Work or school).
15. **Hardening:** TPM unlock, fingerprint, firewall rules, automatic security updates.

## 10. Quality bar
- **No window may ever collapse into a broken layout** (see "Windows must never collapse" in section 3). Every window has a documented minimum size and adaptive breakpoints, and is tested at that size.
- Every interactive element works by mouse and keyboard, has visible focus, and has an accessible name.
- Text contrast passes accessibility standards in both themes.
- **Support right-to-left languages from the start:** every custom layout must mirror correctly. Test with a right-to-left system language before calling any milestone done.
- No feature may leak message text, clipboard contents, or passwords into logs.
- Write automated tests in Rust (`cargo test`) for all logic: access rules, shortcut conflicts, audit hash chain, calculator math.
- Run `cargo clippy` and `cargo fmt` before every commit, and fix warnings.
- Keep a `docs/known-gaps.md` listing anything that differs from the prototype and why.

Start with step 1 of the working style: read the prototype and this document, write the UI toolkit comparison (iced versus Slint), then show me your plan.
