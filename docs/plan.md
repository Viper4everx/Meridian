# Build plan

Status: **in progress.** Milestones 1 to 15 built and tested in virtual machines; real-hardware testing is next (see `testing.md`). The operating system is named **Amana** (D44). The visual pass (D29) is done. Milestone 16 (Hardening) is finished (tested in VMs, including encrypted installs with a pretend security chip; the fingerprint reader waits for real hardware). Milestone 17 (home-network chat and Contacts) is finished (two computers tested chatting in VMs). The new look (D53) is built (architecture/new-look.md). Milestone 18 (work chat through the organization's own server, D58) is finished (two computers on separate networks tested chatting through a test server).
Written 2026-11-17 from the blueprint only.

> **Important limitation.** The prototype (`test-desktop.html`) did not arrive
> with your message; only the blueprint did. Everything below is based on the
> blueprint text. Once I have the prototype I will re-check this plan against it
> and add any blueprint-versus-prototype disagreements to
> `docs/open-questions.md` before we start.

## How to read this plan

- **Meridian** is the desktop environment. The operating system is called
  **"Distro Name"** (`distro-name` in file names) until you choose a name. That
  name lives in exactly one file, `image/branding.toml`, and everything else
  reads it from there.
- There are 15 milestones, in the blueprint's order. Each one ends with a new
  ISO file, a short write-up, and you seeing it run.
- I do not start a milestone until the previous one is approved by you.

## What every milestone includes

These repeat each time, so I list them once here.

1. **Architect phase.** I write the types, traits, and error types (the
   "shapes" of the code, with no logic yet) and a plain-language explanation in
   `docs/architecture/milestone-N.md`. You review it before I fill anything in.
2. **Implementation phase.** I fill in the logic one module at a time,
   explaining the Rust concepts as they come up.
3. **Compiler check.** `cargo check`, `cargo clippy -- -D warnings`, and
   `cargo fmt`. Zero errors and zero warnings before moving on.
4. **Tests.** `cargo test` for all logic.
5. **Look check.** Screenshots of the real thing next to the prototype, in dark
   and light themes and in a right-to-left language, plus the icon sheet (every
   icon at 16, 24, 32, 48 px). Every window dragged to its minimum size and
   through each breakpoint. Results go in `docs/testing.md`.
6. **ISO.** Named `distro-name-YYYYMMDD-milestone-N-amd64.iso` with a SHA-256
   checksum file beside it.
7. **Testing order.** Virtual machine (UEFI and BIOS) → USB on a spare
   computer → ThinkPad → installer on an erasable disk. Steps 2 to 4 need you
   and real hardware; I will give you a checklist each time.
8. **Write-up.** What the ISO does, what it does not do yet, and updates to
   `docs/decisions.md`, `docs/known-gaps.md`, and `docs/window-sizes.md`.
9. **Commits.** One commit per working step, with a clear message.

## Step 0: Preparation (before Milestone 1)

Nothing here produces an ISO. It makes sure we build the right thing.

| Step | What I do | What you get |
| :-- | :-- | :-- |
| 0.1 | Put the prototype at `reference/test-desktop.html`, open it in a browser, and go through every screen, menu, and panel | A list of every surface and state in the prototype, so nothing is missed later |
| 0.2 | Copy the exact colors, sizes, radii, spacing, fonts, and SVG icons out of the prototype | Raw material for the design tokens and the Meridian icon set |
| 0.3 | Compare prototype and blueprint line by line | Disagreements added to `docs/open-questions.md` for you to settle |
| 0.4 | Set up the repository: folder layout from the blueprint, empty Cargo workspace, `docs/` files | A repository you can browse |
| 0.5 | You choose the UI toolkit (see `docs/decisions.md`). I recommend a small two-day trial of both first | A decision made on evidence |
| 0.6 | Agree where ISOs get built and how you run the VM on Fedora and macOS | `docs/build.md` and `docs/vm.md` |

## Milestones

### 1. Foundation

**You will see:** a USB stick that boots to a branded menu (Try, Install, Try
with saved changes, Safe graphics), then to a grey-wallpaper session signed in
as the demo user, with a working branded installer.

- `image/branding.toml`, the single place for the distro name.
- live-build configuration for a hybrid ISO: UEFI, legacy BIOS, and Secure Boot
  through Debian's signed shim, GRUB, and kernel. No unsigned modules.
- Boot menu and boot splash with the distro name and our colors.
- Live mode with auto sign-in as the demo user and sample files.
- Persistence, with a helper that creates the persistence partition and warns
  before erasing anything.
- Calamares installer, branded, with full-disk encryption (LUKS) preselected
  and an unmistakable erase warning naming the disk and its size.
- Default and policy TOML files in `system/` for everything shown as Managed.
- Design tokens file in `theme/`, and the grey radial wallpaper.
- `docs/usb.md`, `docs/build.md`, `docs/vm.md`, checksum instructions.

**Honest expectation:** this ISO is close to plain Debian with our colors. No
Meridian compositor exists yet, so something temporary has to show the
wallpaper and run the installer. See question A3 in `docs/open-questions.md`.

**Tests:** boot in QEMU in UEFI, BIOS, and Secure Boot modes; Rust tests for
the branding and settings-file readers.

### 2. Compositor and session

**You will see:** a login screen, then real windows you can move, resize, snap,
and switch between desktops, with the accent outline on the focused window.

- `meridian-comp` on Smithay: open, move, resize, minimum sizes enforced, snap
  to halves, drag to top to maximize, double-click title bar to maximize.
- Focused-window outline (1 px border plus 1 px ring); unfocused windows dimmed.
- Multiple desktops (3 by default), switched by shortcut for now.
- Super-key handling: tap alone versus Super combinations.
- `meridian-greeter` with greetd: login screen and lock screen (Super+L).
- The polkit password prompt, in our style.
- `meridian-session`: systemd user units that start and supervise everything.
- Replaces the temporary session from Milestone 1.

**Tests:** snapping geometry, minimum-size clamping, Super tap detection,
desktop switching logic.

### 3. Audit logging foundation

**You will see:** little on screen. A command-line check that shows events being
recorded and the chain verifying, and a way to flip between personal and
organization mode.

- `meridian-daemon`: append-only event store where each record carries a hash
  of the previous one, so tampering is detectable.
- Mock "central log server" that each record is forwarded to.
- Personal / organization mode state, exposed over D-Bus.
- Settings merge: defaults, then IT policy, then user values; locked keys
  refuse changes.
- Rules built in from the start: never message text, clipboard contents, or
  passwords in any record.

**Tests:** hash chain intact and altered cases, policy merge and lock refusal,
redaction rules.

### 4. Top bar

**You will see:** the 32 px translucent bar: desktop pills on the left, nothing
in the center, and Messages, Search, Screenshot, divider, Wi-Fi, Sound,
Battery, Clock on the right.

- `meridian-shell` starts here, drawn with the chosen toolkit as a layer-shell
  surface.
- Pills switch desktops and pulse when a window arrives.
- Icons are present and show live status (battery percent, clock). The panels
  they open come in Milestone 9.
- First set of Meridian interface symbols, exported from the prototype.

### 5. All apps drawer and app menu

**You will see:** Super opens a centered, list-only drawer with categories and a
bottom search box; Ctrl+Alt+A opens the app menu with pinned apps.

- Drawer: fixed height, scrolls inside, accent outline, typo-tolerant search,
  arrow keys, right-click for Open on desktop and Pin/Unpin.
- App menu: search focused, All apps and Nexus entries, Pinned, footer with name,
  Settings, Lock, Power.
- App tiles in each app's unique color, identical everywhere.
- I propose installing and theming the third-party apps here (Brave, VLC, Mail,
  PDF Reader, Task Manager, Terminal) and packaging the "Meridian" icon theme
  and generated GTK/Qt themes, since the blueprint does not say when. See
  question B6.

**Tests:** fuzzy search ranking, category grouping, pin list, tile color
uniqueness.

### 6. Desktop surface and window styling

**You will see:** the desktop right-click menu, flatter windows and menus, and
a Send to desktop button in each title bar.

- Right-click menu in the exact order from the blueprint, including the
  Clipboard submenu (last 5 text items, never from password fields).
- Widget layer below windows as an empty extension point only. No widgets are
  invented. Open questions go in `docs/known-gaps.md`.
- No Desktop folder; `~/Desktop` redirected to Documents; drops refused.
- Show desktop, Arrange windows (respecting minimum sizes).

**Tests:** clipboard history rules, tiling arrangement with minimum sizes, XDG
directory redirection.

### 7. Floating window switcher

**You will see:** the round draggable button on the right edge, with Icons and
List styles, scroll-to-switch, and the window right-click menu.

- Always on; remembers position; full keyboard navigation (Ctrl+Alt+W, Up/Down,
  Right into menu, Left back, Enter, Escape).
- Colors stored as settings; the Settings page that edits them comes in
  Milestone 14.

**Tests:** navigation state machine, automatic icon color from brightness,
fan-out placement near screen edges.

### 8. Shortcuts app

**You will see:** the Shortcuts app: your shortcuts with key chips and Reset,
custom shortcuts, fixed and IT-set sections, search.

- All recording rules: needs Ctrl or Alt, conflict messages that name the other
  action, protected universal keys, and recording that always ends cleanly.
- System shortcuts take priority over the focused app (handled in the
  compositor).
- No shortcuts that run commands or scripts.
- Tested on French AZERTY and German QWERTZ layouts.

**Tests:** conflict detection, protected keys, recording timeout and cancel.

### 9. Top bar panels and tools

**You will see:** working Wi-Fi, Sound, Battery, and Clock panels, universal
search, and the screenshot tool.

- Panels backed by NetworkManager, BlueZ, PipeWire, and UPower.
- Notifications service, Do not disturb, mini calendar with expand button.
- Search across apps, files, people, settings.
- Screenshot (Area, Window, Full screen) in the compositor, offered to apps
  through `meridian-portal`; works over full-screen apps.

**Tests:** airplane-mode state restore, notification filtering, search ranking.

### 10. Audit Log app and IT-controlled protection

**You will see (organization mode):** the Audit Log app behind an auditor
password; Terminal and Appearance Studio asking for an administrator password
when IT policy says so; Appearance Studio themes, colors, and icon packs.

- Audit Log: live table, filters, search, Verify integrity, CSV export.
- Policy keys plus polkit rules, separate per app: protect, do not protect, or
  hide.
- Appearance Studio: five themes, window colorway, built-in and uploaded icon
  packs with SVG sanitizing and size limits.

**Tests:** policy decisions per mode, SVG sanitizer against hostile files, CSV
export.

### 11. Nexus

**You will see:** Nexus with sidebar, icon and list views, breadcrumbs, right-click
menu, the share sheet, and Gallery opening pictures in Image Viewer.

- Access rules (Internal, Confidential, Restricted) in one module, against a
  mock directory.
- Folder and file-type icons exactly as in the prototype; real image thumbnails.

**Tests:** every access rule and its greyed-out reason text; breakpoint column
hiding.

### 12. Messages

**You will see:** the compact drop-down panel and the expanded window, with
Announcements, Channels, Shared channels, and Direct messages from mock data.

- A trait (an interface) for the message source, so a Matrix client can replace
  the mock later without touching the UI.
- File cards from Nexus's share sheet arrive here.

**Tests:** unread counting (announcements never count), posting permissions.

### 13. Remote help (organization mode)

**You will see:** the full consent flow against a mock IT request: request
dialog, orange viewing state, separate control request, red controlling state,
pause, end, and summary.

- Decision between RustDesk and our own portal-based approach is made at the
  start of this milestone and explained in `docs/decisions.md`.

**Tests:** session state machine, 60-second auto-decline, logging of every
transition.

### Visual pass (D29), after Milestone 15 — done

Inter font, smooth motion, depth on panels, richer highlights, applied to
every screen at once; then the light theme and the missing shadows and blur
from the known gaps.

### 14. Calculator, Calendar, and Settings

**You will see:** the three remaining apps of ours, including Settings →
Account → Work or school (Connect / Disconnect).

- Calculator with accountant-style percent and the tape panel.
- Calendar sharing events with the top bar panel.
- Settings pages from section 8, with lock icons and "Managed" in organization
  mode only.

**Tests:** calculator math (including 200 + 10% = 220 and divide by zero),
event storage, settings lock display.

### 15. App Center (your answer, D46)

**You will see:** **App Center**, our own Rust app store for Flathub apps
only: browse, search, install, remove and update, with each app's
permissions in plain words.

- Flatpak with the Flathub remote on the image; apps installed for the
  whole computer.
- Organization computers: installing, removing and updating need the
  administrator password, and every change is in the audit log.
- A quiet notice when updates are available.

**Tests:** reading Flathub's catalogue, permissions in plain words, who may
install, the audit records.

### 16. Hardening

**You will see:** disk unlocking by TPM, fingerprint sign-in, firewall on, and
automatic security updates.

- Your answers are in D50 and D51.
- systemd-cryptenroll for TPM, fprintd, firewall rules, unattended upgrades, no
  admin rights for regular users.
- The read-only image-based question stays in `docs/known-gaps.md`, undesigned.

### 17. Home-network chat (your answer, D40)

**You will see:** Messages on home computers talking to each other over
your own network, without any server: computers find each other, you name
your network, and messages are encrypted between them.

- Plugs into the same message-source interface as the mock (Milestone 12).

### 18. Work chat through the organization's server (D58)

**You will see:** on organization computers, Messages and Contacts work the
same way as at home, but through the organization's own chat server
(Matrix), so people can chat from anywhere: sign in once with the work
account, find people in the organization's directory, contact requests,
rooms by invitation, blocking, everything encrypted.

- The server's address comes from IT's policy; IT's audit log records who
  did what (never message text).

### 19. Roles in an organization: Admin and User (D60, D61, D62) — finished 2026-12-04

Plan: `architecture/milestone-19.md`. Roles kept on the organization's chat
server; Admins give roles and add contacts in Contacts; the Admin's look
applies to every organization computer; Users can't add contacts or change
the look. Home computers: no roles. Only the first Admin makes another Admin a User (D62). Write-up: `milestones/milestone-19.md`.

## Roadmap (later, your choices)

### Signed start-up for the disk chip (D90, option D)

The disk chip today checks Secure Boot and the start-up program's key list
(PCR 7 + 14) and asks for your PIN. The future-proof way, for later:

- Linux and its start-up files packed into one signed file (a "unified
  kernel image"), signed with Amana's own key.
- The chip then checks the *signature*, not exact measurements, so every
  kernel update keeps working with the PIN while a changed system is still
  refused. systemd's `systemd-pcrlock` also predicts firmware updates.
- Costs: Amana's key must be trusted at start-up (one confirmation on a
  blue screen when installing, unless Microsoft signs Amana's start-up
  program); changes to the installer and to how updates install the
  kernel; testing on real computers.
- Before it: the disk recovery key in the installer (in case anything goes
  wrong while the start-up changes), and the ThinkPad hardware test.

### 20. Media player: music and video in the top bar (D104, D105)

Your Media Player Video Update spec and pictures (2026-12-14). One surface
for both: pill → compact shelf → expanded panel → (video only) true full
screen. The same look for music and video, colours from the theme.

**Your answers:** mpv plays the files (a free player run in the
background with no window of its own; Amana's Rust code controls it and
draws everything); VLC is removed once Amana's player works; players
like YouTube in Brave keep the pill and compact shelf only (no [ ]
button for them); music is built first.

1. **Done (D104):** pill and compact shelf for any player.
2. **Done (D105):** **Amana's player:** mpv added to the image; opening a music file in
   Nexus plays it in Amana's player; the shelf gets the [ ] button; the
   expanded **Now Playing** view (cover, song, bars, Up next, shuffle,
   repeat, volume). The shelf's bars match your pictures (rounder, more
   varied).
3. **Done (D105):** **Music Library:** ~/Music read on this computer only (no internet
   look-ups), list and grid, search; covers from the files.
4. **Done (D105):** **Equalizer:** 10 bands, presets (Flat, Warm, Bass Boost, Vocal
   Clarity, Podcast, Electronic, Rock, Late Night), preamp, Loudness,
   Stereo Wide; it applies to music and, later, films.
5. **Done (D105):** **Video:** **Watching** (the video edge to edge in the panel, the
   controls deck: seek, play, −10 s / +10 s, volume, subtitles, speed)
   and the pill's "Now Watching"; opening .mp4 / .mkv / .webm in Nexus
   goes straight to Watching.
6. **Done (D105):** **Video Library:** ~/Videos, list and grid, folder filters (All,
   Movies, Shows, Clips), quality (4K HDR, 1080p), pictures made with
   ffmpeg in the background (or a poster.jpg beside the film), carry on
   where you stopped.
7. **Done (D105):** **True full screen** for video (above the top bar; Escape leaves),
   then picture-in-picture. VLC removed; VM test, ISO.

Each step ends usable on its own; new questions get asked when a step
reaches them (for example the output picker, "Studio Monitor").

## Risks I want you to know about now

1. **Size.** This is a very large project: a compositor, a shell, eight or more
   apps, and a distribution. Expect each milestone to take many working
   sessions. The small-step approach is what keeps it manageable.
2. **Hardware testing depends on you.** I cannot plug in a USB stick or test a
   ThinkPad fingerprint reader. I will give checklists; you report results.
3. **Third-party apps cannot be made pixel-identical.** We can theme Brave, VLC,
   and others with colors and icons, but not change their layouts.
4. **The toolkits are young.** Both candidates have gaps in screen-reader and
   right-to-left support. Details are in `docs/decisions.md`.
5. **Smithay moves fast.** It has few formal releases, so we pin an exact
   version and upgrade deliberately.
