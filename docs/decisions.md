# Decisions log

Every technical choice and the reason for it. Newest at the bottom.

---

## D1. UI toolkit: iced versus Slint

- **Status:** **decided: iced** (your choice, 2026-11-17, without the trial)
- **Date:** 2026-11-17
- **Applies to:** meridian-shell, meridian-settings, meridian-apps,
  meridian-greeter

### Recommendation

**iced**, confirmed by a short trial of both before we commit.

The deciding point is the shell. Most of Meridian is not ordinary windows: the
top bar, drawer, panels, floating switcher, and menus are "layer-shell"
surfaces, special Wayland surfaces that sit above or below normal windows. iced
has a maintained way to draw those and is already used for this exact job in
other Rust desktops. Slint does not support them itself.

iced's real weakness is screen-reader support, which the blueprint requires.
That is why I ask for the trial first.

### The two in one paragraph each

**iced** is a Rust library where the whole interface is written in Rust. You
describe the screen as a function of your data, and user actions arrive as
messages that update the data. Licence: MIT (permissive). Current version 0.14,
released December 2025. It has not reached 1.0, so each release changes some
things.

**Slint** describes interfaces in its own small language (`.slint` files) and
connects them to Rust logic. It has a live-preview design tool. Version 1.x has
kept a stable API since 2023, with releases every couple of months (1.18 in
September 2026). Licence: your choice of GPLv3, a free "royalty-free" licence
that requires showing that you use Slint, or a paid one.

### Comparison

| What the blueprint asks | iced | Slint |
| :-- | :-- | :-- |
| **Layer-shell** (top bar, panels, drawer, switcher) | Works through the `iced_layershell` crate (0.17, follows iced 0.14) and other maintained backends. Proven in shipping shells. | Not built in. Slint uses the `winit` windowing library, which has no layer-shell. A small third-party project, `layer-shika`, adds it and says its API may still change. Otherwise we write our own backend. |
| **Screen readers** | **Not in the main release.** A separate branch and the COSMIC project's fork add it through AccessKit; COSMIC labels theirs experimental. | **Built in** since 1.1 through AccessKit, for normal windows. I believe this lives in the `winit` backend, so shell surfaces drawn another way would not get it automatically. To verify in the trial. |
| **Right-to-left** | Arabic and Hebrew text is shaped and ordered correctly. Layouts do not mirror by themselves; we build mirroring into our own layout helpers. | Same for text. Mirrored layouts are an open request since 2023 (issue 2294); reversing rows and columns is also still open. |
| **Theming with our tokens** | Styles are Rust functions reading our token struct. Custom-drawn widgets are straightforward, which matters for matching the prototype exactly. | Tokens become a global in `.slint`. Very good for pixel-precise design, and the live preview is pleasant for a beginner. |
| **Older laptops** | GPU renderer plus a software fallback. 0.14 only redraws what changed. | Light; designed for small devices. Has a software renderer. Slight edge. |
| **Maturity** | Pre-1.0, updates need care. Large community; used for an entire desktop. | Stable API, company-backed, good documentation. Edge on stability. |
| **"All our code is Rust"** | Yes, everything. | The UI would be `.slint` files, which are not Rust. Needs your explicit exception. |
| **Licence** | MIT, no conditions that matter here. | GPLv3 (fine if Meridian is GPL-compatible open source) or royalty-free with attribution. A choice you would need to make deliberately. |

### Why not Slint, given its strengths

Slint is better on stability, documentation, and screen readers for normal
windows. If Meridian were only apps like Settings and Calculator, I would lean
Slint. But:

1. The shell is the heart of the product, and there Slint needs a third-party
   or home-made backend, where its accessibility advantage likely disappears.
2. The interface would not be Rust, against the blueprint's language rule.
3. The licence adds a condition to a product meant for governments. Not a
   blocker, but a decision.

### Costs of choosing iced

1. **Screen readers.** We must either depend on the accessibility branch or
   fork, or contribute to it. If the trial shows this cannot meet the
   blueprint's "every element has an accessible name" rule, I will tell you and
   we revisit.
2. **Right-to-left mirroring is our job.** We write layout helpers that use
   "start" and "end" instead of "left" and "right" from the first day.
3. **Upgrades take work** until iced reaches 1.0. We pin the version.
4. **COSMIC's fork.** The most complete accessibility and shell work lives in
   the COSMIC desktop's fork of iced. Using their fork or `libcosmic` would
   lean on another desktop's code, which the blueprint is wary of. My plan is
   plain upstream iced; anything from that fork needs your approval first.

### Proposed trial (needs your approval, as it is code)

About two days, thrown away afterwards. Build the same tiny thing in both:
a 32 px top bar as a layer-shell surface with three desktop pills, one drop-down
panel, and one normal window with a list. Then check:

- Does the Orca screen reader read the pills and list rows?
- Does it look right in Arabic, mirrored?
- Does it match the prototype's colors, blur, and radii exactly?
- How much memory and CPU does it use when idle on a weak machine?
- How readable is the code to you?

I would run it inside a nested test compositor, with nothing installed on your
computer.

### Not candidates

GTK/libadwaita (excluded by the blueprint), Qt (not Rust), egui (redraws
constantly and weak right-to-left text), Dioxus/Tauri (web views, heavy for a
shell).

### Sources (checked 2026-11-17)

- [iced 0.14 release](https://github.com/iced-rs/iced/releases/tag/0.14.0)
- [iced_layershell 0.17](https://docs.rs/crate/iced_layershell/0.17.0/source/Cargo.toml)
- [iced accessibility tracking issue 552](https://github.com/iced-rs/iced/issues/552)
- [libcosmic (COSMIC's iced-based toolkit)](https://www.github.com/pop-os/libcosmic)
- [Slint layer-shell discussion 1765](https://github.com/slint-ui/slint/discussions/1765)
- [layer-shika](https://docs.rs/crate/layer-shika/latest)
- [Slint right-to-left issue 2294](https://github.com/slint-ui/slint/issues/2294)
- [Slint 1.16 release](https://slint.dev/blog/slint-1.16-released) and [releases](https://github.com/slint-ui/slint/releases)
- [Slint licence](https://cdn.jsdelivr.net/gh/slint-ui/slint@1.16.0/LICENSE.md)
- [AccessKit](https://github.com/AccessKit/accesskit)

---

## D2. Build helper in Rust (`cargo xtask`)

- **Date:** 2026-11-17
- **Choice:** the ISO is built by a small Rust program in `xtask/`, started
  with `cargo xtask iso`, instead of live-build's usual `auto/` shell scripts.
- **Why:** the blueprint allows shell only for live-build hooks. A Rust helper
  also lets the build read `image/branding.toml` and `theme/tokens.toml`
  directly and refuse to build when they break a rule.

## D3. One boot loader, GRUB, for both BIOS and UEFI

- **Date:** 2026-11-17
- **Choice:** live-build option `--bootloaders grub-pc,grub-efi` instead of the
  usual syslinux for BIOS.
- **Why:** one boot menu to brand, identical on old and new computers. For
  UEFI the image uses Debian's signed shim and signed GRUB
  (`--uefi-secure-boot enable`, which fails the build if they are missing).

## D4. Distro name through templates and `/usr/lib/os-release`

- **Date:** 2026-11-17
- **Choice:** files in `image/live-build/` contain markers such as
  `@DISTRO_NAME@`; the build fills them in. Paths never contain the name
  (they use the neutral `os-branding`), so renaming never moves files. The
  running system's name is set by replacing `/usr/lib/os-release` with
  `dpkg-divert`, which stops Debian updates from overwriting it.
- **Why:** renaming must be a one-line change. `cargo xtask check` fails if a
  template spells the name out.

## D5. Temporary session for Milestone 1: labwc

- **Date:** 2026-11-17
- **Choice:** `labwc` (a window manager, not a desktop environment), with
  `swaybg` for the wallpaper and `foot` as a terminal for hardware testing.
  Started through `greetd`, which stays for Milestone 2.
- **Why:** the Milestone 1 ISO must show a graphical installer before
  Meridian's compositor exists. All three are removed in Milestone 2.

## D6. Installer: Calamares with Debian's own step sequence

- **Date:** 2026-11-17
- **Choice:** keep the package `calamares-settings-debian` for its tested
  helper steps (boot loader, encryption, package sources), and override only
  the branding, the disk-step settings, and the confirmation question.
- **Why:** those helpers are what Debian's official live images use; rewriting
  them would add risk for no visible gain. Encryption uses Calamares'
  default LUKS1 format because GRUB must unlock the disk at boot and Debian's
  GRUB handles LUKS1 most reliably. Moving to LUKS2 with TPM unlock is part of
  Milestone 15.

### Update after VM testing (2026-11-17)

- The installed system's boot menu entries now show the distro name
  (`bootloaderEntryName`). Only the hidden boot-loader folder keeps the name
  `debian` (`efiBootloaderId`), because Debian's signed boot loader looks for
  that folder.
- Qt programs (the installer now, VLC later) get Meridian's colors from a
  color scheme file generated from the tokens (`qt6ct`), so the installer is
  styled everywhere, not only where the stylesheet reaches.

## D7. Persistence set up from inside the live session

- **Date:** 2026-11-17
- **Choice:** a Rust helper on the ISO (`live-persistence-setup`) instead of a
  script run on your own computer.
- **Why:** it works the same whether the stick was written on Fedora or macOS
  (macOS cannot create Linux partitions without extra software), and it can
  find the right stick by itself: the one the system started from.
- **Learned in VM testing,** and now built in:
  1. A stick written from the ISO keeps its partition table's backup copy
     where the ISO ended. The helper moves it to the end of the stick first.
  2. Linux will not format a partition on the stick that is running the live
     system. The helper formats the new area through a "loop device", a
     window onto just that part of the stick.
  3. For the same reason, the live system cannot open the storage area at
     start-up while running from the stick. **"Try with saved changes" loads
     the system into memory first** (`toram`), which frees the stick. This
     costs one to two extra minutes at start-up and needs 4 GB of memory.
  4. The partition type must be written as `linux`, not `83`, on this kind of
     partition table.

## D8. IT policy format: "written means locked"

- **Date:** 2026-11-17
- **Choice:** any setting present in `/etc/meridian/policy/*.toml` is locked.
  See `docs/it-policy.md`.
- **Why:** no separate "locked" flag to forget. Provisional until the daemon
  is designed in Milestone 3.


## D9. Compositor: one GPU path, software rendering allowed

- **Date:** 2026-11-17
- **Choice:** a single OpenGL ES renderer on the main graphics card. When there
  is no hardware acceleration (virtual machines, rare old PCs) Meridian draws
  in software instead of refusing to start, as Smithay's example does.
- **Learned in testing:** software rendering must draw into plain ("linear")
  memory buffers, the compositor must wait until a frame is fully drawn
  before showing it, and the shaders must use high precision (medium
  precision overflowed above 255 pixels). All three are now built in.

## D10. Meridian draws every title bar

- **Date:** 2026-11-17
- **Choice:** apps are asked to let Meridian draw their title bars
  (xdg-decoration "server side"), so all windows match. Frames, the focus
  outline and the shadow are drawn by a small GPU program; title text by
  cosmic-text (which handles right-to-left text).
- **Title bar height 36 points** and **minimum window frame 240 × 140**: my
  choices until the prototype arrives.
- **No minimize button until Milestone 7:** minimized windows come back
  through the floating window switcher; before it exists they would be lost.
- **cosmic-text 0.15, not 0.19:** 0.19 (released weeks ago) crashed while
  laying out titles in VM testing; 0.15 is the version iced uses. 0.15 has no
  built-in "…", so Meridian cuts long titles itself.

## D11. Temporary: tapping Super opens the Terminal *(replaced in Milestone 5: Super opens the drawer)*

- **Date:** 2026-11-17
- **Choice:** blueprint 4.4 says a Super tap opens the All apps drawer, which
  arrives in Milestone 5. Until then a tap opens the Terminal (foot), the only
  way to start programs while testing. Removed in Milestone 5.

## D12. Password screens: one program, opaque wallpaper backdrop

- **Date:** 2026-11-17
- **Choice:** the sign-in screen, lock screen and administrator password
  prompt are one program (`meridian-greeter`) with three modes, drawn in
  software by iced (no GPU needed).
- They draw the wallpaper themselves (the administrator prompt dims it),
  instead of showing what is behind them. Software drawing cannot be
  see-through, and hiding the open windows while a password is typed is safer
  (Windows does the same for its administrator prompt).
- **The sign-in screen has Restart and Shut down buttons.** Not in the
  blueprint; without them a computer could not be switched off from the
  sign-in screen. Easy to remove if you prefer.
- **No lock in live mode:** the demo user's password is not known to the
  people trying the system, so Super+L and the inactivity lock are off in
  live sessions.
- **The administrator prompt checks the password through polkit's own
  helper program,** so the password goes only from the dialog to polkit.
- **iced's "wayland" feature compiles in winit's title-bar helper
  (sctk-adwaita).** It never runs (these screens are panels, not ordinary
  windows) and is not GNOME software, but it is styled after GNOME's look,
  so I am noting it. Avoiding it would mean patching iced.

## D13. The session runs as systemd user services

- **Date:** 2026-11-17
- **Choice:** `meridian-session` (started by greetd) hands the sign-in's
  details to systemd and starts `meridian.service` (the compositor). Helpers
  such as the password prompt are services that start with the session
  (`graphical-session.target`), so systemd restarts them if they crash and
  stops everything at sign-out.

## D14. Lock before sleep and when the lid closes

- **Date:** 2026-11-18
- **Your answer:** "Yes, lock the screen immediately when the lid closes or
  the computer goes to sleep, both on AC power and battery, before the
  system suspends."
- **How:** the compositor holds a logind *delay lock*, so logind waits for it
  (at most 5 seconds) before sleeping. When sleep starts, every screen is
  covered at once and the lock screen starts; sleep continues only after a
  covered picture has been shown. Closing the lid locks too, even when the
  computer stays awake (external monitor, or IT set the lid to do nothing).
  Power source makes no difference.
- **Exception kept:** the live session still does not lock (decision D12).

## D15. The computer's purpose is chosen when it is installed

- **Date:** 2026-11-18
- **Your answers:** personal computers record nothing (question B4). "Ideally
  an organization computer is only used for work and a personal computer only
  for personal use; the use should be decided at installation." Personal
  users "might also want to network their computers like an organization
  would", so connecting later stays possible. The installer asks only for the
  choice.
- **Choice:** the installer asks "What is this computer for?" (personal or
  organization) and stores the answer in `/etc/meridian/purpose.toml`. No
  file (live sessions, older installs) means personal. An administrator can
  change it later: `meridianctl purpose ...` now, Settings → Account → Work
  or school → Connect from Milestone 14. Each change is recorded.
- **Differs from the blueprint:** the blueprint turns organization mode on
  only through Connect in Settings; this adds the installer question in
  front of it, at your request.

## D16. One daemon program, two services

- **Date:** 2026-11-18
- **Choice:** `meridian-daemon system` (root, system bus) owns the audit log,
  the computer's purpose and forwarding; `meridian-daemon user` (the signed-in
  person, session bus) owns settings. Same program and crate, as the
  blueprint lists one `meridian-daemon`.
- **Why:** the log must be out of reach of the person being recorded, and
  personal settings code should not run with root powers.
- **Events are a fixed list of kinds** with no room for message text,
  clipboard contents or passwords, instead of filtering text afterwards.
  Window titles are not recorded (they can contain message text).

## D17. No vendor cloud: organizations run their own central log server

- **Date:** 2026-11-18
- **Your decision:** "As an OS vendor, you do not host a cloud backend.
  Customer organizations must host their own central log server or use open
  industry standards (such as Syslog over TLS or OpenTelemetry) that point
  directly to their own internal infrastructure."
- **What it means:** Meridian never sends records anywhere we control. The
  server address is set by the organization's IT (`[audit] server` in a
  policy file). The forwarding format will be an open standard so any
  existing log system can receive it; which one is still to be chosen
  (see the open question below). The stand-in server stays only for testing.

## D18. Top bar: see-through drawing, D-Bus to the compositor, new packages

- **Date:** 2026-11-18
- **See-through:** a copy of `softbuffer` with one change (Argb8888) lets
  iced's software-drawn surfaces be translucent. Details in
  `docs/architecture/milestone-4.md` and `third_party/README.md`.
- **Compositor ↔ bar:** a D-Bus interface (`org.meridian.Desktops1`), since
  the Wayland workspace protocol is not available in our libraries yet.
- **Packages added to the ISO:** `pipewire`, `pipewire-pulse`, `wireplumber`
  (sound, needed for the volume symbol and for sound at all) and `upower`
  (battery). Standard Debian, not GNOME.
- **Choices the blueprint leaves open, made here and listed in known gaps:**
  battery hidden on computers without one; a cable symbol when connected by
  cable; the clock reads `Tue 18 Nov 14:05` (24-hour) until the prototype
  shows its format.

## D19. Live notice: a card in the bottom-right corner

- **Date:** 2026-11-18
- **Your answer** to question A9: a small card in the bottom-right corner in
  live mode only, with Install and Close. It is a floating message, not a
  desktop item, so the "nothing on the desktop" rule holds.

## D20. Third-party apps

- **Date:** 2026-11-18
- **Your choices:** PDF Reader = qpdfview; Task Manager = qps; Notes,
  Contacts and Image Viewer are built in Rust later and not listed until
  then. Mail = Thunderbird, Brave from Brave's own repository, VLC, Terminal
  = foot (as planned). Installed in Milestone 5 (question B6).

## D21. No app menu; Power in the battery indicator; no pinning

- **Date:** 2026-11-18
- **Your answers:** "No app menu, only an app drawer that appears in the
  center." Power, Lock and Settings: "put it in the battery indicator".
  Pinning: does not apply.
- **Differs from the blueprint** (sections 4.2 and 4.3): no app menu and its
  Ctrl+Alt+A shortcut, no Pin/Unpin in the drawer. The battery indicator
  opens a menu with Lock, Sign out, Restart, Shut down (Settings once it
  exists). On computers without a battery it shows a plug symbol, so the
  menu is always reachable (my choice; tell me if you prefer otherwise).

## D22. X11 apps through XWayland

- **Date:** 2026-11-18
- **Your answer** to question B8 (after VLC 3 turned out to need X11):
  "Add X11 support now."
- **How:** Smithay's XWayland support and Debian's `xwayland` package. The
  compositor starts XWayland at sign-in; ordinary X11 windows get Meridian's
  layout, frame, title bar and desktops like any other window; X11 menus
  and tooltips place themselves above the windows.
- **Brave and Thunderbird still run natively on Wayland** (sharper, safer);
  only apps that need X11 use it.

## D23. Desktop right-click menu before Nexus and the screenshot tool

- **Date:** 2026-11-18
- **Your answers:** Cut / Copy / Paste "act on the last window" (question
  B9): they press Ctrl+X / Ctrl+C / Ctrl+V for the window that was focused
  before the right-click. "Show Nexus" and "Take a screenshot" are hidden
  until Nexus (Milestone 11) and the screenshot tool (Milestone 9) exist.
- **My choices, listed for you to check:** the clipboard history is kept in
  memory only (gone at sign-out); copies marked as passwords
  (`x-kde-passwordManagerHint`) are never kept; Arrange windows cascades
  instead of squeezing when a grid would break a minimum size.
- **Added while testing (also my choice, for you to check):** a dialog
  always stays above the window it belongs to, and clicking that window
  brings the dialog to the front with the keyboard. This is how most
  desktops behave; the blueprint does not mention dialogs. Without it, VLC's
  first-run dialog opened behind VLC and VLC ignored the keyboard.

## D24. Desktop menu changes after trying Milestone 6

- **Date:** 2026-11-18
- **Your changes:** "Show Apps" is now **Applications**; **Nexus** sits right
  below it and opens the Nexus folder (greyed out until Nexus exists, your
  answer); every text item has a small symbol before it (your answer:
  every item); **Clipboard** is greyed out while nothing has been copied;
  a second divider below the Cut / Copy / Paste row.
- **My choices, listed for you to check:** the symbols (a grid of squares
  for Applications, a folder for Nexus, a screen for Show desktop, a split
  screen for Arrange windows, a clock with a turning arrow for Clipboard),
  and the divider now sits below Nexus instead of below Applications.

## D25. No email app

- **Date:** 2026-11-18
- **Your decision:** remove Thunderbird ("Mail"); you don't need an email
  app. It is no longer on the ISO, in the drawer, or in the icon theme. This
  replaces the Mail part of D20. The drawer's Communication heading
  disappears while it has no apps (empty headings are never shown).

## D26. Window switcher: List by default

- **Date:** 2026-11-18
- **Your answer:** the floating window switcher opens in the **List**
  style by default ("Open on desktop N", one row per window). Icons stays
  available in Settings (Milestone 14).
- **My choices, listed for you to check:** see the end of
  `architecture/milestone-7.md` (dialogs not listed separately, opening
  order, position remembered per person rather than as a setting, the
  shapes).

## D27. The switcher does nothing while no windows are open

- **Date:** 2026-11-18
- **Your request:** clicking the window switcher's button (or pressing
  Ctrl+Alt+W) does nothing until windows are open. "Nothing open on this
  desktop" now only shows when the last window closes while the switcher
  is open (blueprint 4.7). The button can still be dragged.

## D28. Shortcuts app before Search, Messages, the screenshot tool and Nexus

- **Date:** 2026-11-19
- **Your answers:** shortcuts for Search, Messages and Take a screenshot are
  hidden until those features exist (their keys stay reserved). Custom
  shortcuts open an App, a File or a Web page for now; Folder and
  Conversation are added with Nexus (11) and Messages (12).
- **Following D21:** "Open the app menu" (Ctrl+Alt+A) is not listed.
- **My choices, listed for you to check:** see the end of
  `architecture/milestone-8.md`.

## D29. A visual pass at the end

- **Date:** 2026-11-19
- **Your answers:** the desktop looks too plain. Approved upgrades, to be
  done **in one visual pass once all features work** (your wording: "work on
  the visuals at the end when all the functions work"):
  1. **Inter** as the interface font (instead of DejaVu Sans);
  2. **smooth motion**: short fades and slides (about 0.15 s) for menus,
     panels and the drawer, off when reduced motion is chosen;
  3. **depth on panels**: slight top-to-bottom shading and a faint accent
     glow at the top edge;
  4. **richer highlights**: accent-tinted hover and selection, a gentle
     accent glow on hovered buttons.
- Until then new screens use the existing look, so they all change together.
- The prototype file is still welcome whenever it is available.

## D30. Battery panel: power modes and busiest apps

- **Date:** 2026-11-19
- **Your answers:** add `power-profiles-daemon` to the ISO for the Saver,
  Balanced and Performance tiles. "Apps using most power" shows the apps
  using the most processor time over the last minute, labelled "Using the
  most power" (Linux cannot measure power per app precisely).
- **My choices, listed for you to check:** see the end of
  `architecture/milestone-9.md`.

## D31. Search, screenshots and full screen: my choices to check

- **Date:** 2026-11-19
- No questions were needed: the blueprint covers these. The smaller
  choices I made while building them (search ranking and limits, where the
  screenshot toolbar sits, file names, what happens when an app asks for a
  screenshot, the switcher button in full screen) are listed for you at
  the end of `architecture/milestone-9.md`.

## D32. Auditors and theme colours

- **Date:** 2026-11-19
- **Your answers:** the Audit Log opens only with an **auditor's** own
  password: IT marks accounts as auditors, and the computer's
  administrator cannot read the log unless made an auditor too. For the
  four new themes (Midnight, Forest, Daylight, Sand) I **propose the
  colours now**, show them as pictures, and we fine-tune them in the visual
  pass (D29).
- **My choices, listed for you to check:** see the end of
  `architecture/milestone-10.md`.

## D33. Appearance Studio: more themes and your own look

- **Date:** 2026-11-19
- **Your answers:** the four proposed themes are approved (Midnight,
  Forest, Daylight, Sand); the top bar stays dark in light themes. **Added
  at your request** (beyond the blueprint):
  - Themes **Black** (solid, for OLED screens), **Glass** (dark,
    see-through) and **Frost** (light, see-through).
  - **Your own colours** from a colour wheel (a Custom theme).
  - A **transparency** slider for menus, panels and Meridian's own
    windows. Other apps (Brave, VLC) stay solid so pages and videos stay
    readable.
  - **Text colour** and **font**: Inter, Noto Sans, Atkinson
    Hyperlegible, DejaVu Sans.
  - **Top bar designs:** Full width (today), Floating, Solid, and Islands
    (separate pills) in three shapes: rounded, rectangular and
    parallelogram.
- **My choices, listed for you to check:** see the end of
  `architecture/milestone-10.md`.

## D34. Navy by default, and wallpapers

- **Date:** 2026-11-23
- **Your answers:** a new **Navy** theme (deep navy, bright blue accent)
  becomes the default, with **silver title bars** for contrast; people
  can still choose any title bar colour, and Graphite stays available.
  Four wallpapers drawn for Meridian, each at **1920×1080 and 3840×2160**:
  **Tide** (the default), **Ridges**, **Aurora**, **Bloom**. A Wallpaper
  section in Appearance Studio, with "use my own picture". The plain grey
  stays as a choice.
- **Differs from the blueprint**, which calls for the plain grey wallpaper
  and Graphite by default; changed at your request.

## D35. Nexus, Shared Drives and Storage Devices

- **Date:** 2026-11-23
- **Your answers:** Nexus is a **normal window** (move, resize, snap), still
  part of the desktop and not listed as an app. **Image Viewer is our own,
  in Rust.** Nexus provides **Meridian's own Open and Save windows** for apps.
  The sidebar is **Home** (Documents, Gallery, Music, Downloads), **Shared
  Drives** (Google Drive, Box, Dropbox, NAS), **Storage Devices** (USB
  sticks, memory cards, portable drives, MP3 players) and **Trash**. NAS
  drives connect **for real** (SMB and NFS; adds `cifs-utils` and
  `nfs-common`); Google Drive, Box and Dropbox connect later. Storage
  devices appear when plugged in, with Eject, and follow IT's USB rule on
  organization computers (uses udisks2).
- **Differs from the blueprint:** its sidebar had "Your files", "Shared
  Drives" with "Shared with me" and "Official templates", and "Cloud
  drives"; at your request those two organization folders are left out,
  cloud services join Shared Drives (with Dropbox added), and Music, NAS
  drives and Storage Devices are added.

## D36. Hub is now called Nexus; its new toolbar

- **Date:** 2026-11-24
- **Your request:** the blueprint's "Hub" is renamed **Nexus** everywhere
  (the window, the desktop menu, the program `meridian-nexus`). Its toolbar
  now runs across the whole window under the title bar, as in your picture,
  with a visible line below it: Back and Forward together, the folder's
  name, a Search box in the middle, and New folder, Rename, Delete and View
  (each with its name under the symbol). Storage Devices is left out of the
  sidebar completely while nothing is plugged in.
- **Your answers:** no Up button (the folder path at the bottom and
  Backspace still go up); Search looks in the current folder only, showing
  the items whose names match as you type.
- **Differs from the blueprint:** the name, and the toolbar layout.

## D37. Folders drawn from your picture; folder colours

- **Date:** 2026-11-24
- **Your request:** folders look like your reference picture: a darker
  back panel with a tab, and a front with a light strip along its top,
  shading from #8F89FF to #6C63FF (the tokens' folder top changes from
  #9A94FF to #8F89FF to match). The same folder is used everywhere: Nexus,
  Search, and other apps' file windows (icon theme).
- **Your request:** right-click a folder in Nexus to change its colour.
  "Folder color" in the menu shows round swatches; the choice is kept per
  folder in `~/.config/meridian/folder-colors.toml`, and stays when the
  folder is renamed or moved in Nexus.
- **My choices (please check):** the colours offered: the theme's purple
  (default), blue, teal, green, yellow, orange, red, pink and grey. A
  folder's back and strip are worked out from its colour, so every colour
  has the same look. The colour shows in Nexus (icons, list, Open and Save
  windows); Search still shows every folder in the default colour.

## D38. Starred in Nexus; bigger Back and Forward

- **Date:** 2026-11-24
- **Your request:** "Starred" at the top of the sidebar's Home section,
  above Documents. Right-click any folder or file and choose **Add to
  Starred**; it then appears in Starred for quick access (**Remove from
  Starred** takes it off). Starring only remembers where the item is
  (`~/.config/meridian/starred.toml`); nothing is copied or moved. Stars
  stay when an item is renamed or moved in Nexus. Back and Forward are a
  little bigger.
- **My choices (please check):** the name is spelled "Starred"; items
  show folders first, then by name; something starred that is in the
  Trash or on a drive that isn't connected is hidden until it is back;
  Delete in Starred puts the real item in the Trash (as anywhere else).

## D39. The list view as a table

- **Date:** 2026-11-24
- **Your request:** in the list view, a header row with the column names
  (Name, Size, Modified, Kind) and rows shaded every other line, like your
  pictures, in the theme's colours. The columns are in that order now
  (Modified used to come before Size).
- **My choices (please check):** clicking a column name sorts by it, and
  clicking it again turns the order round; an arrow (▲ or ▼) shows which
  column and which way. Folders always stay above files. The sort applies
  to the icon view too. Folders show "—" for size. "Compressed archive" is
  now called "Archive" so it fits. The header stays in place while the rows
  scroll. In the Trash the columns are Name, From and Deleted.

## D40. Messages (Milestone 12)

- **Date:** 2026-11-24
- **Your answers:**
  - **Home computers keep Messages.** Later, a home user will be able to
    chat with other computers on their own network, which they can name as
    they like. That home-network chat is **its own milestone (16)**, after
    the blueprint's list; Milestone 12 uses made-up data, built so it can
    plug in.
  - **The expanded window** moves and resizes like a normal window, but its
    title bar has **only a minimize button**; minimizing goes back to the
    top-bar drop-down; it is **never in the window switcher**.
  - **The red badge counts direct messages only; no pop-up cards.** While
    the expanded window is open, a **sound** plays for new channel
    messages. One sound now; choosing it goes into Settings (Milestone 14).
  - **Pretend replies** from made-up people while testing the live system.
  - **After testing (your requests):** Active/Away is **one button** that
    switches between them; the drop-down has a **clear border all the way
    round**; the expanded window keeps its single minimize button but also
    has **Send to desktop** in the middle of its title bar, like every other
    window.
- **Differs from the blueprint:** the blueprint's badge counts unread
  messages generally (announcements never); here it counts direct messages
  only. The window's single minimize button and its absence from the
  switcher are new.

## D41. Remote help: RustDesk for the connection, our own consent screens

- **Date:** 2026-11-24
- **The blueprint's choice (section 8):** build on a self-hosted tool such
  as RustDesk, or on our own implementation using meridian-portal's screen
  sharing; "you choose and explain why".
- **My choice: RustDesk for carrying the picture and the mouse and
  keyboard, with every screen you see ours.** Reasons:
  - RustDesk is open source, written in Rust, and organizations run its
    server themselves (on their own computers, not someone else's cloud).
    That fits a sovereign, self-hosted setup.
  - Remote control is security-critical: encryption, authenticating the
    IT staff member, getting through networks. RustDesk has years of use
    and outside scrutiny. Writing our own would put a large,
    hard-to-get-right piece of security code in our hands for no visible
    benefit.
  - On Wayland, RustDesk captures the screen and sends input through the
    standard desktop portals (ScreenCast and RemoteDesktop). We add those
    to meridian-portal and the compositor, so the same pieces also serve
    other apps (video calls sharing a screen) and nothing is tied to
    RustDesk.
  - RustDesk's own pop-ups are not used: Meridian's consent dialog, pill,
    frame and panel decide what happens, and RustDesk is only started,
    paused and stopped by Meridian.
- **In Milestone 13:** the consent flow is built and tested against a
  pretend IT request; no picture leaves the computer yet. Connecting
  RustDesk needs the IT management system and server (out of scope for this
  build, blueprint section 1); the place where it starts, pauses and stops
  is marked in the code.
- **Your answer after testing:** no **Take back control** button in the
  panel. Your own mouse and keyboard keep working while IT controls;
  **Pause: hide my screen** and **End session** are enough to stop IT.
  (Differs from the blueprint, which lists Take back control.)
- **My choices (please check):** after **Pause**, Resume goes back to
  viewing only (IT must ask again to control); both requests decline
  themselves after 60 seconds; the pretend IT person is "Sam Patel, IT
  Service Desk", ticket IT-2041.

## D42. Milestone 14: Settings pages, appearance in Appearance Studio

- **Date:** 2026-11-24
- **Your answers:**
  - **All appearance options live in Appearance Studio**, not Settings:
    theme (adding Light/Dark/Auto), colours, and the window switcher's
    colours (the blueprint put those in Settings → Keyboard and Desktop &
    appearance). Settings keeps desktops and snapping, as "Desktops &
    windows". Note: on organization computers where IT protects Appearance
    Studio, these comfort settings need the administrator password too.
  - Settings pages, besides the blueprint's: Network & Bluetooth; Sound,
    Display, Power; Notifications, Date & time, Language; About.
  - **Work or school → Connect** asks for the organization's address and
    the administrator password (made-up organization until a real
    management system exists).
  - **Calendar events are kept on this computer**; online calendars later.
  - **Google Drive, Box and Dropbox sign-ins come after Hardening**.
- **My choices (please check):**
  - **Light / Dark / Auto:** each theme card counts as light or dark.
    Light uses your last light card (Daylight at first), Dark your last
    dark card (Navy at first); **Auto** uses the light one from 7:00 to
    19:00 and the dark one at night (sunrise and sunset would need your
    location).
  - **Messages sound:** Chime (the Milestone 12 one), Bell, Pop, Rising or
    Off, made in code so no sound files or packages are needed; a Play
    button lets you hear it.
  - **Settings is also in the battery indicator's menu** (as D21 said, once
    Settings exists).
  - **Security page:** Malware protection, Safe browsing and Phishing
    warnings say "Comes with Hardening" until Milestone 15 provides them;
    recent sign-ins are kept on every computer (the last 100); "Report to
    IT" appears on organization computers; "Lost device" shows the details
    that identify the computer, with Copy.
  - New passwords need at least 8 characters.
  - Language, formats and keyboard layouts apply at the next sign-in.

---

## D43. Appearance Studio can never be removed; "Transparency" wording

- **Date:** 2026-11-25
- **Your answers:**
  - **Appearance Studio is critical, so it can never be removed.** Today
    nothing can remove it: the drawer has no Uninstall, and the program is
    part of the system, not a separate package. **When removing apps is
    built, Appearance Studio never offers Uninstall and the system refuses
    to remove it.**
  - **Administrators can still password-protect it** (organization
    computers, `[protected_apps] appearance_studio`, from Milestone 10).
  - **IT can't hide it** ("no need to hide it, just password protect"):
    the hide option was removed for Appearance Studio; Terminal keeps it.
  - Appearance Studio says **"Window transparency"** and **"Top bar
    transparency"** instead of "See-through", to sound professional.

---

## D44. The name is Amana, with your logo

- **Date:** 2026-11-25
- **Your answers:** the operating system is called **Amana**; the logo
  (three arches over the AMANA wordmark) is yours, kept in
  `reference/logo/`. The pixel version is for the startup screen; its
  colours may follow the distro's theme.
- **What I did:**
  - `image/branding.toml` now says Amana (file names: `amana-…iso`). The
    desktop environment keeps its own name, Meridian.
  - Clean see-through masks of your logo are in `theme/logo/`
    (`amana-logo.png` with the wordmark, `amana-mark.png` the arches only).
  - The image build colours them **silver (the title-bar colour,
    #D5DBE5) brightening to white**, for contrast on the navy screens
    (your choice after the first blue-violet version looked blue on blue);
    the same for the pixel version.
  - **Startup screen:** the pixel-style logo, in those colours, at most a
    third of the screen tall; the disk password prompt sits under it.
  - **Installer:** the clean arches.
  - **Sign-in screen** (your request): the clean logo with the name, above
    the account and password fields.

---

## D45. Touchpad gestures and Mouse & touchpad settings

- **Date:** 2026-11-25
- **Your answers:**
  - **Three-finger swipes:** left or right changes desktop (blueprint);
    **up arranges all windows into tiles**; **down minimizes all
    windows**. (Up and down are additions to the blueprint.)
  - **Settings → Mouse & touchpad:** Tap to click, Natural scrolling and
    Pointer speed, applied at once.
- **My choices (please check):** swiping up after swiping down brings the
  minimized windows back, arranged; the defaults stay as before (tap to click
  on, natural scrolling off, normal speed); the pointer speed also applies
  to mice; the page lists the three gestures.

---

## D46. App Center: a Rust app store for Flathub only (Milestone 15)

- **Date:** 2026-11-25
- **Your answers:**
  - Build our own app store in Rust, **Flatpak / Flathub only**, kept
    simple. Name: **App Center**. It is Milestone 15; Hardening moves to
    16 and home-network chat to 17.
  - First version: **browse and search, install and remove, updates, and
    each app's permissions shown**.
  - **Organization computers: the administrator password** to install,
    remove or update; every change is recorded. Personal computers install
    freely.
- **My choices (please check):**
  - Apps are installed **for the whole computer** (every account sees
    them), done by meridian-daemon on your behalf, so the password rule
    above is decided in one place.
  - The catalogue (featured, popular, new, categories, search, screenshots)
    comes from **Flathub's public website API**; installing uses the
    `flatpak` program itself. Nothing from GNOME Software or KDE Discover.
  - Every Flathub app is listed; a **Verified** badge shows where Flathub
    has verified the app's developer.
  - Updates: checked a few minutes after sign-in and then every 6 hours; a
    quiet notification card "Updates are available for N apps" opens App
    Center. Nothing updates without you pressing Update.
  - Our own built-in apps (Appearance Studio, Settings, …) are not Flatpaks
    and never appear in App Center, so they can't be removed there (D43).
- **Environment note:** Flathub's two web addresses (`dl.flathub.org`,
  `flathub.org`) were added to this build machine's allowed list so
  installs can be tested.

---

## D47. App Center's Featured apps are our own list

- **Date:** 2026-11-25
- **Your answers:** Featured is a list you choose; Popular, New and
  Recently updated stay as Flathub's. The list, **in alphabetical order**
  (your request): 1Password, Bitwarden, Blender, Discord, Dropbox,
  Firefox, GIMP, Inkscape, Joplin, LibreOffice, OBS Studio, Obsidian,
  Podman Desktop (Docker Desktop isn't on Flathub), Spotify, Steam,
  Todoist, Visual Studio Code, Zotero.
- **Left out (your answers):** DaVinci Resolve (not on Flathub), Adobe
  Reader (Flathub only has version 9.5.5 from 2013, with no security
  fixes), "Task Manager TMOG" (not on Flathub; Amana already ships a Task
  Manager).
- **Where it lives:** `system/defaults/appcenter.toml` (`featured`, Flathub
  app IDs). An app Flathub stops listing is simply left out; an empty list
  falls back to Flathub's trending apps.
- **Note:** nine of these are packaged on Flathub by volunteers rather than
  the company, so they show no Verified badge: Joplin, Blender, Spotify,
  Steam, Visual Studio Code, Dropbox, Todoist, Zotero (and Adobe Reader).

---

## D48. Next / previous window shortcuts

- **Date:** 2026-11-25
- **Your answers:** a shortcut cycles through the windows: each press brings
  the next window on this desktop forward (with the small "Title, 3 of 6"
  label, like scrolling over the window switcher's button); people choose
  the keys in the Shortcuts app.
- **Starting keys:** Alt+Right (next) and Alt+Left (previous), as you first
  asked. Note: browsers and Nexus use Alt+Left/Right for Back/Forward, and
  while these shortcuts are set those apps don't get them (their own Back
  buttons and the mouse's back button still work).

---

## D49. Visual pass: how it is built (my choices, please check)

- **Date:** 2026-11-25
- The four D29 upgrades and the gaps left for this pass, in four parts
  (`docs/architecture/visual-pass.md`).
- **Motion and shadows are drawn by the compositor** for every menu, panel
  and window, so they look the same everywhere and avoid the software
  drawing problems seen before.
- **Reduce motion** goes in Settings → Display, off by default.
- **Inter** becomes the default font; anyone who picked a font keeps it.
- Kept as they are (your earlier answers): the window switcher starts as
  Ctrl+Alt+W, and Flathub apps keep Meridian's tile in the drawer, until
  you say otherwise.

---

## Decisions still to come

| Decision | When |
| :-- | :-- |
| PDF Reader, Task Manager, Terminal, Mail choices (none GNOME-specific) | Milestone 5 |
| Notes, Contacts: existing or built in Rust | Milestone 5 (Image Viewer: ours, D35) |

## D50. Hardening: fingerprint, update restarts, firewall

- **Date:** 2026-11-25
- **Fingerprint as the admin password (your answer):** on personal
  computers, a fingerprint can be used wherever the admin password is asked
  (sign-in and admin prompts). On organization computers, admin prompts
  always need the password; the fingerprint can still be used to sign in.
- **Restarts after updates (your answer):** always ask, never restart on
  their own. Security updates still download and install automatically;
  when one needs a restart, a notice offers "Restart now" or "Later".
- **Firewall (your answer: best practices, details are my choices, please
  check):** nftables, written by Meridian (no extra firewall program).
  - Incoming: blocked by default. Allowed: replies to connections this
    computer started, loopback, the ICMP/ICMPv6 messages networks need
    (ping replies, IPv6 neighbour discovery, "too big" messages), and DHCP
    replies.
  - Outgoing: allowed (normal for desktops).
  - Home computers: nothing else is open. Milestone 17 (home-network chat)
    will open only what it needs, on the local network only, when you turn
    it on.
  - Organization computers: IT policy can add rules; people cannot turn the
    firewall off.
  - Settings shows that the firewall is on; turning it off needs the admin
    password, and is not possible on organization computers.

## D51. Hardening: disk encryption, admin account, fingerprint setup

- **Date:** 2026-11-25
- **Disk encryption (your answer):** people choose to encrypt the disk or
  not when they install. If they encrypt, it unlocks with the security chip
  (TPM) plus a short PIN typed at startup.
- **Admin account (your answer):** on home computers, the first account
  created is the admin; later accounts are regular users.
- **Fingerprint setup (your answer):** offered in the first-start setup and
  in Settings → Account.

## D51. Hardening: disk encryption, first account, fingerprint setup

- **Date:** 2026-11-25
- **Disk encryption (your answer):** the installer offers a choice: encrypt
  the disk or not. When encrypted, the disk unlocks with the security chip
  (TPM) plus a short PIN typed at startup.
- **First account (your answer):** on a home computer, the first account
  created is the admin. Later accounts are regular users unless the admin
  chooses otherwise.
- **Fingerprint setup (your answer):** offered in both places: during
  first-start setup (can be skipped) and in Settings → Account.

## D52. Roles are given to people in Contacts

- **Date:** 2026-11-25
- **Your answer:** roles for people in a network are added in the Contacts
  app. This applies to both home networks (the home-network chat,
  Milestone 17) and organization networks.
- **Still open:** which roles there are (a fixed list or free text), and
  what each role allows. Contacts itself is not built yet (planned in Rust).

## D53. The "Omarchy-style" look

- **Date:** 2026-11-26
- **Your answers:** inspired by Omarchy's out-of-the-box look, add:
  - **Whole-system themes:** one theme colours everything, including the
    terminal and the colours other apps can follow, not only Meridian's
    own parts.
  - **Gaps and a thin accent border:** small gaps between arranged windows
    and a thin accent-coloured outline on the active window.
  - **Matched wallpapers:** each theme comes with its own wallpapers in the
    same colours.
  - **The feel:** the soft, colourful "anime colour palette" look (like
    Tokyo Night, Catppuccin, Rosé Pine, Kanagawa).
- **Not changing (you stressed this):** do not touch the top bar or any of
  the top bar designs (Full width, Floating, Solid, Islands in all three
  shapes): not their layout, shape, size or how they draw. Your words:
  "Those are perfect." Windows stay floating by default (tiling stays an
  option).
- **Still open:** our own palettes or those well-known ones (credited, they
  are free to use); where the wallpapers come from; before or after
  Hardening.

## D54. Five new palettes (waiting for your check)

- **Date:** 2026-11-26
- **Your answer:** build the new themes from the five colour palettes you
  sent (only the colours, not the characters).
- **My suggestions, waiting for your answer:** theme names Ember, Dusk,
  Mist, Cipher and Jade, and which colour does which job, in
  `architecture/palettes-d54.md`.

## D55. New theme names; existing themes stay; top bar colour

- **Date:** 2026-11-26
- **Your answers:**
  - Theme names are my choice: **Ember, Dusk, Mist, Cipher, Jade** (D54).
  - **Mist** is a light theme; I add lighter and darker shades of its three
    colours.
  - **All existing themes stay** (Midnight, Forest, Daylight, Sand, Black,
    Glass, Frost, Navy, Custom). The five new ones are added next to them.
  - **Top bar colour:** follows the chosen theme by default. A new choice in
    Appearance Studio lets people pick their own top bar colour instead.
    Only the colour; the top bar designs themselves stay untouched (D53).

## D56. Organization computers: only IT is administrator

- **Date:** 2026-11-30
- **Your answer:** on organization computers only IT is administrator.
- **How (my choices, please check):**
  - IT's accounts are the group `meridian-it`. On organization computers
    only its members count as administrators, for password prompts
    (polkit) and for `sudo` in the terminal (PAM). The audit log keeps its
    own rule (auditors).
  - An organization computer is installed by IT, so the account made in
    the installer is IT's administrator account; people's accounts are
    regular ones.
  - IT adds or removes administrator accounts with
    `meridianctl it-admin list | add NAME | remove NAME` (administrator
    password; recorded in the audit log).
- Personal computers don't change: the first account is the administrator
  (D51).

## D57. Home-network chat (Milestone 17)

- **Date:** 2026-12-01
- **Your answers:**
  - **Joining:** the first computer creates the network and names it (for
    example "Smith Home"). Another computer joins by typing a 6-digit code
    shown on a computer that is already in it, so neighbours or people on
    the same Wi-Fi can't join or listen in.
  - **Conversations:** one room for everyone on the network, direct
    messages between any two people, and **rooms people create**. People
    are **invited** to a room and only join when they **accept** the
    invitation; nobody is added without accepting.
  - **When a computer is off:** messages wait on the sender's computer and
    arrive when the other computer comes back on. History stays on each
    computer; nothing goes to the cloud.
  - **What can be sent:** text only for now.
  - **Roles (D52):** later, together with the Contacts app.
- **People come from Contacts (your answer):** you message people, not
  computers, and only people in your Contacts. Messages' search looks
  through your contacts; each contact has a **Message** button that opens
  a chat in Messages. Contacts is built as part of this milestone.
- **Nobody else on the network (your answer):** Messages shows no rooms
  at all (no Everyone room, no "New room"), just a note that nobody else
  is on the home network yet.
- **Adding a contact (your answer):** you add a person; they get a request
  **in Messages** and can **Add**, **Reject** or **Block** it. People can
  also **block** a contact later, so that person can't message them.

## D58. Home chat stays on the home network; work chat later through the organization's server

- **Date:** 2026-12-02
- **Your answers:** home computers chat **only with computers on the same
  home network** (no relays, no servers). Work computers will chat through
  **the organization's own chat server** (Matrix, an open standard), so
  people working anywhere in the country or the world can chat; that is a
  later milestone of its own, with the same Messages and Contacts features.
- People away from home: their messages wait and arrive when they are back
  on the home network (D57). A "connect to home from away" VPN may come
  later, if you want it.
- Contacts on home computers hold people on the home network.

## D59. Mist's top bar stays pale

- **Date:** 2026-12-03
- **Your answer:** with the Mist theme the top bar is pale grey, matching
  the theme (choice A). Only its colour; the design is unchanged (D53).

## D60. App icons from Flathub, the window switcher's keys, and roles

- **Date:** 2026-12-04
- **Your answers:**
  - Apps from Flathub: people choose in Appearance Studio between Amana's
    icons (the icon pack's tiles, as before) and the icons the apps come
    with. Setting `flathub_icons` (`amana`, the default, or `own`); IT can
    lock it like the other appearance settings. Replaces the D49 note.
  - The window switcher opens with **Super+M** by default (was
    Ctrl+Alt+W). People can still choose their own in Shortcuts; recorded
    shortcuts still need Ctrl or Alt (blueprint), and Reset brings Super+M
    back.
  - Roles: only two, **Admin** and **User**. In an organization the admin
    has full access: adds the contacts, gives roles, sets the themes, sets
    the network settings, and so on. At home everyone has full access, like
    an admin. (How it is built: to be planned with you first.)

## D61. Roles in an organization: how (Milestone 19)

- **Date:** 2026-12-04
- **Your answers:**
  - Admins are given in Contacts (IT's first account starts as Admin, named
    in IT's policy) and count on every organization computer.
  - In an organization only Admins add contacts; Users can't send contact
    requests.
  - Only Admins change the look; a User's Appearance Studio is view-only,
    and the Admin's look applies to every organization computer.
  - System settings (network, firewall, disk, apps) still need an IT
    administrator password on the computer (D56): the chat server can't
    make anyone a system administrator.
  - Home computers: no roles, and Contacts shows none.
- **How:** `architecture/milestone-19.md` (you approved the plan).

## D62. Who can take the Admin role away (Milestone 19)

- **Date:** 2026-12-04
- **Why it came up:** Matrix, the chat system on the organization's chat
  server, never lets someone lower a person who has the same permission
  level as themselves. So equal Admins can't take the role from each
  other on the server.
- **Your answer:** any Admin can make a User an Admin; only the **first
  Admin** (the account IT names in its policy) can make another Admin a
  User again; any Admin can go back to User themselves; the first Admin
  always stays Admin, so there is always one. The chat server enforces
  all of it.
- **How:** on the server the first Admin has level 100 (in Matrix room
  version 12, the room's maker, who outranks everyone), other Admins 50,
  Users 0.

## D63. The organization directory and own wallpapers (after Milestone 19)

- **Date:** 2026-12-05
- **Your answers:**
  - Everyone in an organization chooses their own wallpaper. It is no
    longer part of the organization's look; the rest of the look stays the
    Admin's choice.
  - Contacts at work is a directory of everyone in the organization:
    **everyone sees everyone**, with no adding and no requests. Only an
    Admin removes someone, and that removes them from the whole
    organization.
- **How:** the directory is everyone who has joined the organization room.
  **Message** starts a private chat at once; Messages lists only chats that
  have been started. **Remove** bans the person from the organization room
  (the same rules as roles: not yourself, not the first Admin, and another
  Admin only by the first Admin). The Admin's **Add** and **Add to
  someone's contacts** are gone.

## D64. Third-party apps: portals, their own title bars, dragging files out

- **Date:** 2026-12-05
- **Why it came up:** testing real apps from Flathub and Debian (GTK,
  Qt, X11, Electron) showed four gaps (`testing.md`, Third-party apps).
- **Your answer:** build 1, 2 and 3:
  1. **Three more portals** (the standard ways sandboxed apps ask the
     desktop for things), in `meridian-portal`:
     - **Settings:** apps are told light or dark and the accent colour, and
       are told again when the look changes (Appearance Studio, Auto at
       7:00 and 19:00). Only `org.freedesktop.appearance` is shared.
     - **Notifications:** passed to Meridian's notification service, with
       buttons; clicks go back to the app.
     - **Opening links and files in another app:** an app chooser with no
       window (the blueprint has no "Open with" window): web links go to
       Brave; files to the app chosen last time, then this computer's
       usual app, then the first app offered.
     - GTK apps also read their window buttons from Settings, so they are
       told Amana's: minimize, maximize and close.
  2. **Apps that draw their own window buttons keep them** (Obsidian,
     VS Code and other Electron apps), so there is one set, not two.
     Apps that let Meridian draw the title bar still get it.
  3. **Drag files out of Nexus:** press on a file and move the mouse
     (8 pixels or more); the compositor runs the drag. Other apps get
     the files as addresses (`text/uri-list`), as paths (text), and, for
     sandboxed apps, through the document portal (read-only).
- The fourth gap (GTK 4 and Qt apps showing light) is mostly fixed by the
  Settings portal.

## D65. App drawer: a new look

- **Date:** 2026-12-05
- **Why it came up:** you sent an example picture of a launcher you like
  and asked for that style in Amana's colours, without its bottom row of
  key hints.
- **Your answers:**
  - Search stays at the **bottom** (as in the blueprint).
  - **One A–Z list**: no category headings (Office, System…).
  - **Just the app's name** on each row (you first said yes to a short
    line under it, then changed your mind).
  - **No F1–F4 keys.**
  - **More square**, like the example.
- **How:** bigger rows (60 pixels) with 32-pixel icons; square corners on
  the drawer, the rows and the search box; the highlighted row is a filled
  band (the thin accent bar on its edge is gone, as in the example); the
  search box is a filled field. The drawer is 600 × 580. Colours come
  from the theme, so it follows Light and Dark. The accent outline stays
  (blueprint).
- **Differs from the blueprint** (section 4.3): no category headings.
- Screenshot: `screenshots/app-drawer/03-new-style.png`.

## D66. Battery menu: laptop statistics and a tidier look

- **Date:** 2026-12-05
- **Your answers:** "improve it, add some statistics for laptop use, make
  it more aesthetically cohesive"; keep the rounded look of the other
  top-bar menus; change the Restart and Shut down buttons too. Statistics
  chosen: battery health, power use now, time on battery.
- **How:**
  - Under the charge level, four tiles (two by two): **Battery health**
    (how much it holds compared with new), **Charge cycles** (times fully
    charged), **Power use now** (watts) and **On battery** (time since
    unplugged, or "Plugged in"). A dash when the battery doesn't say.
    Read from UPower; computers without a battery show none of this.
  - **Lock, Sign out, Restart, Shut down** are small circles with a
    symbol in the top right corner (your follow-up: "don't need to be so
    big and square"); the name shows when the pointer rests on one. Three
    new symbols: a door with an arrow, a circling arrow, the power sign.
    The time left moved under the percentage to make room. The
    trying-Amana mode still shows only Restart and Shut down.
  - **No Settings button** (your follow-up: "remove the setting button
    too"). This changes D21, which put Settings in this menu; Settings
    opens from the app drawer.
  - **"Using the most power" shows only when an app uses a fair amount
    of power**; no "Nothing is using much power" line (your follow-up).
  - Every tile and button uses one style: filled, 8-pixel corners, a thin
    line; the chosen power mode in the accent colour. The menu is a little
    wider (360 pixels).
- **Not in the blueprint:** the statistics (your request).
- Screenshots: `screenshots/battery-menu/02` and `03` (tested
  with a pretend battery: the test computer has none).

## D67. Messages can be turned off

- **Date:** 2026-12-05
- **Your request:** "give people the option to remove [the Messages icon]
  if they don't want to use the feature." Your answers: the switch is in
  Appearance Studio; Off turns messaging off completely; on organization
  computers the Admin decides.
- **How:**
  - Appearance Studio, Top bar section: a **Messages** row with **On**
    and **Off** (setting `messages` in the `appearance` section; On is
    the standard).
  - **Off:** the top bar shows no Messages icon and no red badge, and
    stops checking for unread messages. The Messages keyboard shortcut
    does nothing. **On** brings everything back right away.
  - Like every look setting, on organization computers only the Admin
    can change it, and it reaches everyone's computer with the rest of
    the organization's look (D61). On home computers each person
    chooses. IT can also lock it in policy.
  - **Off means the whole Messages app is off** (your follow-up: "if they
    don't want to use it, it means they don't want to use the messaging
    app"): the Messages window and drop-down don't open from anywhere,
    and Contacts hides its **Message** and **Open Messages** buttons. A
    contact request then says "To answer, turn Messages on in Appearance
    Studio." Contacts itself (adding, blocking, roles) still works.
- **Not in the blueprint:** the switch (your request).
- Screenshots: `screenshots/messages-off/`.

## D68. Drivers and app compatibility

- **Date:** 2026-12-05
- **Your request:** "work on gpu drivers and other driver compatibility. I
  want to make sure the majority of apps function on here." Your answers:
  NVIDIA: offer both (the open driver for everyone, NVIDIA's own driver
  for those who want it), in Settings; on organization computers IT
  decides. Printing: yes, with no printer page. Screen sharing and the
  camera question: yes, both.
- **More drivers on the system** (nothing to set up):
  - **Graphics:** Vulkan (games, Steam, many newer apps) for Intel, AMD
    and NVIDIA's open driver; OpenGL for older X11 apps; videos played by
    the graphics card (smoother, less battery). NVIDIA's firmware file, so
    the open driver works well on NVIDIA cards from 2018 on.
  - **Sound:** the built-in speakers and microphones of many newer
    laptops, **Bluetooth headphones and speakers** (they didn't work
    before), and apps that use ALSA directly.
  - **Wi-Fi and Bluetooth:** Broadcom (MacBooks, many Dell and HP), TI;
    Cirrus and Intel sound chips.
  - **Apps installed with apt:** opening links and files in other apps,
    their icons, emoji, and fonts that match Microsoft Office documents in
    size.
- **Printing:** printers on the network or USB show up in apps' Print
  windows by themselves (printers from about the last ten years need no
  driver). The printer finder only looks: it announces nothing about this
  computer. The firewall lets in only the printers' answers, and only
  from the local network.
- **Screen sharing:** video calls and recorders can share a screen or one
  window. A **"Share your screen"** window asks what to share; nothing is
  shared without that choice. Pictures are sent at most 30 times a second.
  When an app asks for its choice to be kept (browsers do, because they
  show a small preview first and then start the real sharing), the choice
  is kept **only while that app stays open**, never after it quits;
  without this, the person was asked twice for one share.
  The pictures are put in memory the app can open (a memory-only file per
  picture): browsers drop pictures in any other kind of memory.
- **Camera:** an app from Flathub that wants the camera asks once:
  **"Allow … to use the camera?"** (Allow / Don't allow). The answer is
  remembered for that app. Apps installed with apt (like Brave) use the
  camera directly, as before.
- **NVIDIA's own driver:** Settings → About shows the graphics card and
  its driver. On computers with an NVIDIA card, a **Graphics driver**
  section offers **Install NVIDIA's driver** (administrator password,
  internet, a few minutes). With Secure Boot on, the driver is signed with
  a key made on that computer; at the next restart a blue screen asks the
  person to approve that key once, with a code Settings shows. On
  organization computers this is offered only when IT allows it
  (`[drivers] nvidia_driver = true`). Not offered in "Try" mode.
- **Changes the blueprint rule** "no unsigned kernel modules" (question
  C5), only for people who choose NVIDIA's driver; the driver is still
  signed (by the computer's own key).
- **Not in the blueprint:** the share window, the camera question and the
  Graphics driver section (your answers).

## D69. A sign while the screen is shared, and sharing in the activity log

- **Date:** 2026-12-05
- **Your answers:** "yes to both" (a sign that sharing is on, with Stop;
  sharing in the activity log on organization computers). Where: a
  floating label.
- **The label:** while an app sees your screen or a window, a small pill
  sits at the top centre, just under the top bar (the bar itself is
  unchanged): **● Sharing your screen with Brave  [Stop]** ("a window"
  when one window is shared). It stays above full-screen windows, so it
  can't be hidden, and it never takes the keyboard.
- **Stop** ends the sharing for the app at once, as if the app had
  stopped it. The label goes away by itself when the app stops.
- It appears as soon as the app sees the screen, which for browsers is
  already their preview in their own picker.
- **Activity log (organization computers only):** "Started sharing the
  screen with APP" and "Stopped sharing the screen with APP", in the
  Sharing category. Never what was shown. On personal computers nothing
  is written. The log keeps the app's exact ID (for Brave:
  `org.chromium.Chromium`, what Brave calls itself); the label shows its
  name.
- **Not in the blueprint** (your answers).

## D70. Fewer app crashes: compressed memory and AppImages

- **Date:** 2026-12-05
- **Your question:** "do we have everything that ensures optimum
  compatibility for user applications? I don't want any crashes
  happening." Your answer to the gaps found: "do 1 and 3 now".
- **Compressed memory (zram):** when memory runs low, little-used memory
  is compressed instead of the system closing an app by force (which
  looks like a crash). Up to half the memory, at most 8 GB, compressed
  with zstd. `systemd-zram-generator` (part of systemd, written in Rust;
  no GNOME). Settings: `/etc/systemd/zram-generator.conf`,
  `/etc/sysctl.d/90-meridian-zram.conf`.
- **AppImages** (single-file apps downloaded from websites) start:
  `libfuse2t64`, the older library they need.
- **Left for later:** a password keyring (Milestone 16, already planned);
  Chinese, Japanese and Korean fonts (only if you want them); 32-bit
  graphics drivers (your choice: left out).
- **Not in the blueprint** (your answer).

## D71. Security holes plugged

- **Date:** 2026-12-06
- **Your question:** "are there any security holes we need to plug? i
  don't want to create an exposed system". A check of the running system
  found five; your answer: "fix all".
- **rpcbind switched off** (port 111). Only old network drives (NFS
  version 3) need it; NFS version 4 works without it. Now nothing listens
  for the network except home-network chat (and only while the firewall
  opens it for the local network).
- **Apps can't read each other's memory** (`kernel.yama.ptrace_scope =
  1`): only a program can look inside one it started itself.
- **The kernel's memory addresses are hidden** (`kernel.kptr_restrict =
  2`).
- **The network can't redirect traffic:** "go this way instead" messages
  are ignored and never sent; packets with a made-up sender are dropped
  (loose check, so VPNs keep working).
- **The stand-in log server runs on organization computers only.**
  meridian-daemon starts it when a computer becomes one; on a computer
  that becomes personal it stops at the next start-up.
- Settings: `/etc/sysctl.d/40-meridian-hardening.conf`; hook
  `9040-hardening.hook.chroot`.
- **Not changed:** live mode's demo user can still use `sudo` without a
  password (D12); the printing settings page (this computer only) stays.

## D72. The last hardening gaps closed

- **Date:** 2026-12-06
- **Your question:** "what's left in known gaps for hardening?", then "fix
  all", with three answers: Syslog over TLS; Meridian's own keyring, in
  Rust; ClamAV scans downloads.
- **Central log server: Syslog over TLS.** Each audit record is sent as a
  standard syslog message (RFC 5424: facility "log audit", app
  `meridian`, the record's JSON line with its hash chain as the text) over
  an encrypted connection (RFC 5425, TLS 1.2/1.3 with rustls, written in
  Rust). The server's certificate is checked against IT's authority file
  (`[audit] ca_file`) or the computer's trusted authorities. Any
  organization's log system (rsyslog, syslog-ng, Graylog, Splunk...) can
  receive it. The stand-in server speaks the same.
- **USB rule for the whole computer.** `[security] usb_storage` is now a
  kernel device rule (udev), written by `meridian-device-rules.service`
  at start-up: "block" switches off the storage part of USB devices (a
  keyboard in the same device works); "read-only" makes USB disks and
  memory cards refuse writing for every program.
- **Bluetooth limit enforced.** On organization computers with the limit
  on, meridian-daemon blocks devices of other kinds in the Bluetooth
  service itself, which then refuses them. Lifting the limit unblocks
  only what Meridian blocked.
- **Terminal recording can't be switched off.** It is set up before the
  person's own settings, the recording step is read-only, and nothing is
  left out of the history (not even lines starting with a space).
- **Opened files are recorded with their name** when opened from Nexus
  ("Opened report.pdf with Document Viewer").
- **Meridian's keyring: oo7**, a Secret Service keyring written in Rust
  (MIT licence; no GNOME parts). It starts with each person's session;
  the typed sign-in password unlocks it (pam_oo7), and changing the
  password changes the keyring's. After a fingerprint sign-in the
  stand-in "marker" is never given to the keyring (it stays locked).
  Brave and other apps keep their passwords there; Nexus keeps network
  drive passwords there and moves old saved ones in.
- **Malware protection: ClamAV.** New files in Downloads (once finished)
  and everything on a plugged-in USB stick or memory card are checked at
  low priority. A harmful file is moved to a locked folder
  (`~/.local/share/meridian/quarantine`) and the person is told; freshclam
  updates the threat list. Settings → Security shows Malware protection
  on, and that safe browsing and phishing warnings come from Brave.
- **Small fixes:** the Debian welcome text on text consoles is gone (empty
  `/etc/motd`); an app that asks for full screen before its window first
  appears now opens full screen.
- **Not done (suggestion, your call):** a "keyring password" window, so
  the keyring can be unlocked after a fingerprint sign-in (done in D73).

## D73. Keyring password window; round power buttons on the sign-in screen

- **Date:** 2026-12-06
- **Your request:** "yes build the keyring password window", and "change
  the shut down and restart buttons to circles on the log in screen".
- **Keyring password window.** When an app needs the keyring while it is
  locked (after a fingerprint sign-in), a window asks: "Unlock your saved
  passwords — An app wants to use a password saved in your keyring. Type
  your sign-in password to unlock it." Cancel or Escape says no; a wrong
  password shows "Incorrect Password, Try Again" (the keyring
  allows a few tries). Built as `meridian-keyring-prompter`, which answers
  the standard "system prompter" requests every Secret Service keyring
  makes (D-Bus name `org.gnome.keyring.SystemPrompter`; no GNOME program
  is used), and the window `meridian-shell keyring-ask`. The password goes
  back encrypted with the standard "secret exchange" (key agreement with
  the RFC 3526 group, HKDF-SHA256, AES-128), checked against oo7's own
  published test values, so other programs on the session can't read it.
  The same window also handles a new keyring password (asked twice).
- **Sign-in screen:** Restart and Shut down are round buttons with their
  symbols (as in the battery menu, D66); the name shows when the pointer
  rests on one.
- **Top bar spacing (your decision):** the visible gap between the icons
  on the right went from about 24 pixels to 18, then (after seeing it) to
  about 12, like GNOME and Windows (`group(..., 2)` in
  `crates/shell/src/bar.rs`; was 14; each icon adds 5 px padding per
  side). Nothing else on the bar changed.
- **One wrong-password message (your decision):** every place that checks
  a password now says "Incorrect Password, Try Again": sign-in screen,
  lock screen, admin-password window, keyring window, and the organization
  chat sign-in and lost-recovery-key pages in Messages.

## D74. Remove asks first; terminal copy keys; "Open with"; CJK fonts; adding people

- **Date:** 2026-12-06
- **Your answers:** "1. YES 2. YES 3. YES, let them pick, 4. yes add those
  fonts 5. do whatever is best, [6.] yes".
- **1. Remove asks first.** In Contacts, **Remove** now asks "Remove from
  your contacts? Are you sure?" (organization computers: "Remove from your
  organization? Are you sure?") with **Cancel** and **Remove**.
- **2. Copy and paste in terminals.** The Cut / Copy / Paste menu presses
  Ctrl+Shift+C / Ctrl+Shift+V when the last window is a terminal (Foot,
  Kitty, Alacritty, GNOME Console and others), because Ctrl+C stops a
  program there. Terminals can't cut, so Cut copies.
- **3. "Open with" (let them pick).** A window lists the apps that can open
  the file; the person picks one and **Open**. "Always use this app for this
  kind of file" makes it the usual app (saved the standard way, so every app
  follows it).
  - **Nexus:** right-click a file → **Open with…**. Double-click still
    opens the usual app.
  - **Apps in a sandbox** (Flatpak) that open a file: when more than one
    app can open it and the person hasn't chosen one for good, the window
    asks. Web links still open in Brave; a single app opens without asking.
- **4. Chinese, Japanese and Korean fonts** (`fonts-noto-cjk`) are on the
  ISO, about 90 MB more.
- **5. Adding people (my choice, as you asked).** Settings → Account has a
  new card, **People on this computer**: everyone's name, account name and
  whether they are an administrator, and **Add a person** (their name, an
  account name suggested from it, a password typed twice, and an
  "Administrator" box, off by default). The administrator password is asked
  every time and the addition is recorded. New people get the same everyday
  groups as the first account (sound, printers, USB sticks, Bluetooth).
  - Personal computers only: on organization computers the card says "Your
    organization manages the accounts on this computer."
  - Not in "Try Amana" (nothing would be kept).
  - Not built (suggestion for later, if you want it): removing a person, or
    changing someone to or from administrator.
- **6.** The out-of-date row about Flathub app icons in `known-gaps.md` is
  struck through (done in D60).

## D75. Chatting with people anywhere, peer to peer over Tor; categories in Messages

- **Date:** 2026-12-06
- **Why:** home chat (D57/D58) only reaches computers on the same home
  network, but the idea was a place for friends to talk wherever they are.
- **Your answers:** privacy is "a very very big concern": peer to peer, no
  servers (you don't host any, and nobody else's are used), no accounts.
  "Go", and "yes to renaming as well".
- **How it works:**
  - **Tor is built in** (Arti, the Tor Project's Tor written in Rust):
    nothing to install or set up. Each person who uses Messages gets their
    own Tor address, made on their computer. Tor hides where both
    computers are, even from each other.
  - **Messages go straight from computer to computer**, locked end to end
    (Noise, pattern XK: each side knows for sure who is on the other end).
    Nothing is stored anywhere else. A message waits on the sender's
    computer until the other computer is on and confirms it (as home chat
    already does).
  - **The first key known for a person wins:** a code or a caller with a
    different key for the same person is refused, so nobody can pretend to
    be someone else.
  - Runs while the computer is on, so messages can arrive (your answer).
  - **Off on organization computers** (your answer): they use the
    organization's chat (Milestone 18).
- **Friend codes (your answer):** each person has one (136 letters and
  digits, shown in groups of four, with **Copy**), given to people any way
  they like. It's typed **only in Contacts** (**Add with a friend code**),
  which sends a request: **Add**, **Reject** or **Block** as always. Until
  their computer answers, the person shows as "Someone".
- **One list of people (your answer):** people from anywhere and from the
  home network are the same; nothing marks where someone connects from.
- **Rooms (your answer):** invite-only, made in Messages, only contacts can
  be invited. An invitation carries how to reach the room's other members,
  so a room can hold people from anywhere.
- **Text and emojis only** (your answer).
- **Categories (your answers):** in the **expanded Messages window only**
  (a menu under its title bar: **New room**, **New category**, your
  request); the drop-down panel stays as it is. People sort their contacts any way they like (Family, Friends,
  anything); a person can be in **several**; **Edit** renames a category,
  changes who is in it, or **deletes** it (its people go back under
  "Contacts", the heading for contacts in no category). Kept on the
  person's own computer.
- **Without a home network**, Messages and Contacts now work too (friends
  only); the Everyone room still needs a home network.

## D76. Nexus lists online services only once connected (2026-12-07)

- **Your request, after trying the test ISO:** Nexus's sidebar no longer
  lists Google Drive, Box and Dropbox under **Shared Drives** while they
  are not connected; it stays empty there until a person connects one.
  Their own network drives and **Connect a drive…** stay as before.
- **Changes D35:** its sidebar listed the three services from the start.
  Settings → Online accounts still lists them (where they will be
  connected).

## D77. Do not disturb belongs to Messages; Messages sounds (2026-12-07)

- **Your request, after trying the test ISO:** Do not disturb for
  notifications made no sense; it belongs to Messages.
- **Removed:** Settings → Notifications (Do not disturb and its nightly
  schedule), the Do not disturb pill in the clock panel, and the setting
  behind them. App notifications always pop up now. (Changes the
  Milestone 9 and Milestone 14 choices.)
- **Do not disturb is a status** next to Active and Away, at the bottom of
  the Messages list: one button goes Active → Away → Do not disturb (a red
  dot). Your contacts see it next to your name, so they know not to bother
  you; their messages still arrive, quietly. It travels between computers:
  on the home network and over Tor as a small "status" message to your
  contacts (only the newest waits), and on organization computers as the
  chat server's own presence ("unavailable" with the note "dnd").
- **Sounds (your answers):** every new **direct message** plays the
  Messages sound, even while Messages is closed (the top bar plays it);
  **channels** only while the expanded Messages window is open (as
  before, D40). The sound is still chosen in Settings → Sound.
- **A small speaker button** next to your status mutes every Messages
  sound (`messages.muted`). Do not disturb mutes them too.
- **My choices (please check):** the speaker button sits at the bottom of
  the Messages list next to your status, not at the top; and Do not
  disturb also mutes channel sounds.

## D78. Handing the first-Admin role to someone else (2026-12-08)

- **The problem (from the outside review):** if IT named a new first
  Admin in its policy, the old one kept the top level in the organization
  room, because Matrix never lets anyone lower a room's maker.
- **Your answer:** fix it.
- **How it works:** IT changes `[messages] first_admin` in the policy, as
  before. That's the whole step for IT. When the new first Admin's
  computer next checks in, it makes a fresh organization room that they
  own, and copies into it everything from the old one: the Admins (the old
  first Admin becomes a normal Admin, whom the new first Admin can now
  lower), the organization's look, and the people who were removed. Every
  other computer sees the new first Admin's room and moves to it by
  itself. Nobody has to do anything.
- **The new room's address** is `#amana-organization-<name>:<server>`
  (the original stays `#amana-organization`). A room at that address
  only counts if the first Admin IT named really made it, so nobody can
  take over the organization by grabbing the address first.
- **Handing it back** to an earlier first Admin works the same way: they
  get a fresh room with what the latest one held.
- **Until the new first Admin's computer checks in,** everyone stays in
  the old room, so nothing breaks in between.


## D79. A quieter Audit Log (2026-12-08)

- **The worry (from the outside review):** the Audit Log gets too busy to
  read when an owner needs to check what happened.
- **What was already true:** file events are only recorded when a person
  works with files in Nexus, never from background programs, so the flood
  the review describes can't happen.
- **Your answers:**
  - **Window moves are no longer recorded** (moving, resizing, snapping,
    maximizing, sending to another desktop). Older logs that have them
    still read fine.
  - **The Audit Log opens on "Important".** It hides everyday things;
    one click on "All" shows everything. Nothing is removed from the log
    itself, and Export still saves everything.
- **My choices (please check):** "Important" hides locking and
  unlocking, apps opened and closed, switching desktops, messages sent and
  work-chat actions, clipboard copies, look changes and opening a
  terminal. It keeps everything else: signing in and out, admin
  passwords, setting and shortcut changes, files, USB drives, sharing,
  screenshots, terminal commands, remote help, installing and removing
  apps, and the audit log's own entries.

## D80. A font list instead of four font cards (2026-12-08)

- **Your request:** four fonts are too few; a drop-down with a library of
  fonts.
- **Your answers:** one drop-down only (the four font cards are gone), and
  its fonts come from both places:
  - **17 more free fonts ship with Amana** (about 40 MB): Roboto, Roboto
    Slab, Open Sans, Lato, Source Sans 3, Cantarell, Carlito, Caladea,
    Karla, Manrope, Quicksand, League Spartan, Comic Neue, OpenDyslexic,
    EB Garamond, Linux Libertine and Gentium. They join Inter, DejaVu,
    Noto, Atkinson Hyperlegible and Liberation, which were already there.
  - **Any font someone adds to the computer** shows up in the list too.
- **What the list leaves out (my choice, please check):** fonts with every
  letter the same width (made for code), emoji and symbol fonts, fonts
  without ordinary Latin letters, and the Chinese, Japanese and Korean
  fonts (they would add ten look-alike entries). A sample line under the
  drop-down shows the chosen font.
- **The setting** keeps its short names for the original four fonts
  (`inter`, `dejavu`, `noto`, `atkinson`); any other font is saved by its
  name, for example `font = "Open Sans"`. IT can lock it the same way.

## D81. No Light, Dark and Auto buttons in Appearance Studio (2026-12-08)

- **Your request:** remove the Light, Dark and Auto buttons and the text
  under them.
- **Now:** the theme card you pick is the theme, all day. Picking a card
  also turns off an earlier Light, Dark or Auto choice, so nothing
  switches by itself any more. (Changes D42.)
- **Kept behind the scenes:** the `mode` setting still works, so an IT
  policy that sets it keeps working.

## D82. No "Plain grey" wallpaper card (2026-12-08)

- **Your request:** remove Plain grey from the wallpaper choices.
- **Kept behind the scenes:** the grey still shows while a picture is being
  drawn, and an IT policy or older setting of `grey` still works.

## D83. Appearance Studio in pages (2026-12-08)

- **Your request:** make sure Appearance Studio is organized well and laid
  out efficiently.
- **Your answers:**
  - **A side list of pages,** like Settings, instead of one long page:
    Theme, Wallpaper, Colors, Top bar, Font & transparency, Icons. Only
    the chosen page shows, so there is little scrolling (all 16 themes fit
    on one screen). Each page has a small icon, like Settings (your
    request).
  - **Wallpaper comes right after Theme.**
  - **Colors are together:** the window colors and the window switcher's
    two colors are on one page.
  - **Transparency is together:** the window and top bar sliders are on
    the Font & transparency page.
  - **"Reset to Automatic" is now a small "Reset"** button, like the
    switcher colors already had.
  - **The Messages On/Off switch moved to Settings → Sound,** next to the
    Messages sound (it turns a feature on or off; it isn't about looks).
    It works the same way (D67), and IT can still lock it.

## D84. Network, sound and battery in one panel (2026-12-08)

- **Your request:** group the network, sound and battery icons and make
  them one pop-out panel, so there are fewer icons to press, organized
  efficiently.
- **Your answers:**
  - **The three icons stay on the bar** (you still see Wi-Fi, volume and
    battery at a glance), but they are **one button** with one hover
    highlight; clicking anywhere on it opens the one panel. The bar looks
    the same otherwise.
  - **Lists open on demand.** The main page is short: the charge and the
    power buttons at the top, then the volume (and microphone), the
    Wi-Fi, Bluetooth and Airplane tiles, and the power mode. A small
    arrow opens a page inside the panel: on the Wi-Fi tile (networks), the
    Bluetooth tile (devices), by the volume (outputs, microphone level and
    inputs) and by the charge (battery details and the busiest apps). A
    back arrow, or Escape, returns to the main page; Escape there closes
    the panel.
- **Kept:** everything the three panels did, unchanged. Pressing a tile
  still turns it on or off. Without a battery, the busiest apps show on
  the main page, as before. The microphone is listened to (for the level
  meter) only while the Sound page is open.
- Built as `meridian-shell panel status` (status_panel.rs), using the
  parts in wifi_panel.rs, sound_panel.rs and battery_panel.rs.

## D85. A Settings button in the status panel (2026-12-08)

- **Your request:** add Airplane mode, Lock screen and Settings to the
  status panel.
- **Already there:** Airplane mode is the third tile (next to Wi-Fi and
  Bluetooth), and Lock is one of the round buttons at the top. Lock and
  Sign out are hidden in the live session (Try Amana), which has no
  password to unlock with.
- **New:** a round **Settings** button first in the top row (three
  sliders, like the Settings app's tile), before Lock, Sign out, Restart
  and Shut down. It opens Settings and closes the panel. It shows in the
  live session too. This replaces D66's "no Settings button".
- **Later the same day (your requests):** the tile is called **Airplane
  Mode**, and the three tiles are now **full-width pill rows** (your
  choice): the icon, the name and its state ("Wi-Fi · HomeNet"), and the
  arrow on the right. Pressing a row still turns it on or off.

## D86. Power Mode as one row (2026-12-08)

- **Your request:** one button called Power Mode, like GNOME's, that shows
  Performance, Balanced and Power Saver when clicked.
- **Built:** the Saver/Balanced/Performance buttons are replaced by a
  **Power Mode** row, the same pill shape as Wi-Fi, Bluetooth and Airplane
  Mode, with a gauge icon and the chosen mode ("Power Mode · Balanced").
  Clicking it opens the Power Mode page: Performance, Balanced and Power
  Saver (only those the computer offers), the chosen one with a check
  mark. Choosing one switches to it and returns to the main page.
- **Settings → Power** also says "Power Saver" now (your answer).
- **Later (your request):** a dash between the name and its state
  ("Wi-Fi - Not Available", "Airplane Mode - Off"), and "Not Available"
  with a capital A.

## D87. Shorter desktop right-click menu (2026-12-09)

- **Your request:** remove Applications and Take a screenshot from the
  desktop's right-click menu.
- **Now:** Nexus; Cut, Copy, Paste; Show desktop; Arrange windows;
  Clipboard. The apps are still in the drawer (the round button and the
  Super key), and screenshots still come from the camera icon on the top
  bar and Ctrl+Shift+S.

## D88. Sixteen new themes, stage 1 (2026-12-11)

- **Your request:** replace every theme with the 16 from your theme files
  and pictures, keep Custom, and build them in stages.
- **The themes:** Grid Matte (the new default), Obsidian Glow, Smoked
  Bento, Cyberpunk, Riced, Army Green, Swiss Ink, Prism Glass, Strawberry
  Ribbon, Industrial, Futuristic, Paper, Nordic Frost, Espresso, CRT
  Terminal and Mecha Cockpit, plus Custom. Navy, Graphite, Midnight,
  Forest, Daylight, Sand, Black, Glass, Frost, Neon, Ember, Dusk, Mist,
  Cipher and Jade are gone; a computer set to one of them shows Grid Matte.
- **The default:** you didn't pick one, so I chose Grid Matte: it is the
  only one that looks complete without blur. Easy to change.
- **Stage 1 (this):** each theme's colours (windows, sidebars, title
  bars, borders, accent), its top bar (colour, see-through, text, the
  desktop pills' colours and roundness, and a floating pill bar for Riced
  and Strawberry Ribbon), window corner roundness, its font (DejaVu Sans
  Mono for Army Green, CRT Terminal and Mecha Cockpit; Noto Serif for
  Paper; Comic Neue, a free hand-drawn style font, for Swiss Ink in place
  of the Apple-only Bradley Hand), window titles in capitals for the
  tactical themes, its folder colours, and a faint pattern behind Nexus's
  files (dots, grid, notebook lines with a red margin, scanlines, or radar
  rings).
- **Choosing a theme** puts the font, the top bar shape and both
  see-through settings back to the theme's own ("auto"); picking a
  different one afterwards still wins.
- **Stage 2 (2026-12-11, "keep going"):**
  - Windows are cut to the theme's corners all round. Before, only the
    title bar's corners were shaped and the bottom corners were square in
    every theme; the window engine now trims the app's picture too.
  - Cut corners (Mecha Cockpit 22 px, Futuristic 14 px, Army Green 6 px);
    hand-drawn uneven corners with a hard black ink shadow (Swiss Ink).
  - A theme can give the focused window its own outline colour: black ink
    for Swiss Ink, cyan for Mecha Cockpit (the accents stay red and gold).
  - Mecha Cockpit's desktop pills lean like the picture.
  - The window switcher button takes the theme's shape: octagon (Army
    Green), hexagon (Futuristic), diamond (Mecha Cockpit), square (CRT
    Terminal, Prism Glass), rounded square (Industrial).
  - Smoked Bento: in Nexus, the title bar and toolbar, the sidebar and the
    files are separate rounded islands with 8 px gaps showing the desktop.
    Other apps keep their usual layout under a title bar island.
  - Nexus's window can now be see-through, so see-through themes really
    show what is behind it.
- **Stage 3 (2026-12-11, "yes go ahead"): blur.**
  - Obsidian Glow, Smoked Bento, Riced, Cyberpunk and Prism Glass show the
    desktop softly blurred behind see-through windows and behind the top
    bar (full width or floating; islands bars stay clear in their gaps).
  - How: when a wallpaper picture loads, a small blurred copy is made once
    in the background (an eighth of the size, three soft passes). Windows
    and the bar draw their part of it under themselves, cut to their
    shape. It blurs the wallpaper only, not other windows behind (the
    same trick other desktops call "x-ray" blur): nearly free to draw.
    The plain grey wallpaper has nothing to blur.
  - In blur themes the window frame fills only the title bar, so the blur
    shows under see-through apps.
  - Appearance Studio → Font & transparency → **Blur: On / Off** (setting
    `blur`, on by default). Themes without blur say so there.
  - Afterwards ("keep going"): every Meridian app's window can be
    see-through now (Settings, Appearance Studio, App Center, Audit Log,
    Calculator, Calendar, Contacts, Image Viewer, Shortcuts, Messages), not
    just Nexus, and the Terminal follows the theme's see-through too.
    Apps that stack two see-through layers (Settings' sidebar) stay nearly
    solid, as their design already did.
- **Finishing touches from your theme file ("keep going"):**
  - A soft coloured glow around the window in front: cyan (Obsidian Glow,
    Mecha Cockpit, Futuristic), pink with a tighter cyan (Cyberpunk),
    light blue (Riced), phosphor green (CRT Terminal).
  - A thin light line inside the top edge of glass windows (Obsidian
    Glow, Smoked Bento, Prism Glass, Industrial).
  - Paper: two sheets peek out under the window.
  - Folder icons in the theme's shape: tech folders with an outline, a cut
    corner and a coloured bar (Mecha Cockpit, Industrial, Futuristic, Army
    Green, Cyberpunk), square outlined blocks (CRT Terminal), and ink
    folders with an offset shadow and a red dot (Swiss Ink). A colour
    chosen for a folder still applies.
- **The small details (your "yes finish the small details"):**
  - A line under the top bar in every theme's own colour (all round a
    floating bar); Mecha Cockpit adds a glowing gold line under its cyan
    one; Army Green, Industrial and Swiss Ink use a thicker line.
  - Title bars: a pink fade (Cyberpunk), a cyan fade (Futuristic), a red
    fade (Mecha Cockpit) from the left, and diagonal milled stripes
    (Industrial).
  - Boxes around the title bar's buttons (Army Green, Swiss Ink, Prism
    Glass, Industrial), leaning ones for Mecha Cockpit, whose Back and
    Forward buttons in Nexus also sit in a leaning frame.
  - Swiss Ink: dashed pen lines in Nexus, hand-drawn desktop pills with an
    ink edge, and the current folder in a yellow highlighter.
  - Mecha Cockpit's current folder in gold.
  - Cyberpunk's grid has pink upright lines and cyan across.
  - Paper uses its serif font for titles only (window titles and the
    folder name in Nexus); everything else is the standard font.
  - CRT Terminal's screen edges are darker, like an old monitor.
  - Not possible: a glow on CRT Terminal's text (the toolkit draws text
    without glows).
- **Your request:** the window title, then the close button, were pressed
  against Mecha Cockpit's cut corner. The title and the buttons now sit
  in from the corners by the cut size (or by how much rounder than usual
  the corners are, for Nordic Frost and Strawberry Ribbon); clicks follow.
- **Not changed (you didn't ask):** the Nexus layout and the title bar's
  size.
- The boot screen and installer follow the default theme, so they are now
  Grid Matte's colours; the Amana logo keeps its silver.
- Hint text is now readable on chips in every theme, so the old
  exception (open question E1) is gone.

## D89. A faster app drawer (2026-12-11)

- **Your request:** follow the review's advice on speeding up the drawer
  (its #1 and #2).
- **Always ready:** the drawer no longer starts from scratch on every
  Super tap. The window engine starts it hidden when the session begins;
  Super (and Ctrl+Alt+D, Show Apps) sends it a signal to show or hide.
  Its apps, pictures and look stay loaded between uses, so opening only
  makes its panel. The app list is read again each time it opens (a new
  app shows up), and a theme change is picked up at once. If it ever
  stops, the next Super tap starts it again.
- **Smaller panel:** the drawer's panel is only the drawer's own size
  (580 × 380), not the whole screen. The window engine dims the screen
  behind it (as the drawer did itself before) and closes it on a click
  beside it; that click goes no further, as before. Locking the screen
  hides it.
- **Unchanged:** how it looks and behaves (the dim, the border in the
  accent colour, the search, Escape, the "Open on desktop" menu, which now
  stays inside the drawer).
- **Not changed (already fine):** typing during the opening animation
  already reached the drawer. **Not done (your earlier choice):** the
  review's grey drawer border.
- In the test machine (very slow, no graphics card) the drawer appeared in
  about 4 to 8 seconds instead of 10 to 20; on a real computer both are
  far quicker.

## D90. Security fixes from the review (2026-12-11)

- **Remote help's history file** (`/var/lib/meridian/remote-help.jsonl`)
  was readable by everyone on the computer. It is now private to the
  system service (mode 600), and a file made by an older version is made
  private the next time a session is kept. Settings → Security still
  shows the history: it asks the service for it, as before.
- **The disk chip (your choice: B).** Before giving the disk key, the chip
  now checks two things: that Secure Boot is unchanged (PCR 7, as before)
  and that nobody added a key to the start-up program's own key list
  (PCR 14). Someone with the computer alone could add their own key there
  to start a changed system; now the chip refuses and the disk asks for its
  password. Your PIN is still needed as before.
- **NVIDIA's driver** adds such a key, so after approving it the disk asks
  for its password once. For people who aren't technical (your request),
  this is said kindly and in advance:
  - On the NVIDIA screen in Settings, under the blue-screen code: "Then, one
    time only: your disk password", explaining why and that it's normal.
  - After the restart, a card a minute after sign-in: "Turn your start-up
    PIN back on", which opens Settings → Security, where the button says
    "Turn PIN back on" and the same PIN may be used again.
  - The card only comes once the key was really approved, and stops as
    soon as the PIN is set up again.
- Computers that set up the PIN before this change keep the old check
  until the PIN is changed or set up again.
- **Tested:** in a virtual machine with a test security chip and Secure
  Boot, the two checked values were identical over two separate starts,
  so the PIN keeps working from one start to the next. Not yet tested: a
  full install with the PIN, then NVIDIA's key added (this needs a real
  NVIDIA computer, so it is part of the ThinkPad test).
- **Option D** (signed start-up, the most future-proof) is on the roadmap
  in docs/plan.md.

## D91. Messages waits to be told about news (2026-12-11)

From the review: Messages asked the chat service for everything once a
second, the whole time it was open, opening a new connection each time.
That wastes battery and keeps the computer busy for nothing.

- **Now:** Messages asks once when it opens, then waits. Home chat and
  work chat already say "something changed" (their `Changed` signal); only
  then does Messages ask again. One connection is kept the whole time.
- **Only my news wakes the window.** The home chat service tells everyone
  when anyone's chats change; Messages checks whether *mine* changed before
  waking the window.
- **A safety net:** it also asks once a minute, in case a signal was
  missed (the service restarted, say), and connects again if the
  connection is lost.
- The chime, "seen" marks and unread counts work as before.
- The made-up chat (organization computers without a chat server) is
  files on this computer, so it still looks once a second; that is cheap.
- **Tested:** a test with a pretend chat service checks that nothing is
  asked while nothing changes, that someone else's news doesn't wake the
  window, and that my news does, at once. Not yet tried in a virtual
  machine (next ISO).

## D92. Search and the top bar's panels open faster (2026-12-11)

From the review: Search and the top bar's panels started a new program
from scratch every time they opened, as the drawer did before D89.

- **Now:** one helper keeps Search and all four panels (clock, status,
  Messages, remote help) ready. The window engine starts it, with nothing
  on screen, when the session begins. Opening a panel only makes the
  panel, not a whole new program.
- **One helper, not five:** the panels share it, so it costs about the
  memory of one program. Only one panel is open at a time, as before:
  opening another closes the first.
- **Unchanged:** how each panel looks and behaves (Escape, a click beside
  it, the Messages resize corner, pressing Ctrl+Space or Ctrl+Alt+M again
  to close). Each panel still starts fresh when opened (new
  notifications, the network, your chats). Search also keeps its app
  pictures between openings and redraws them only when the app list
  changes.
- **If the helper stops,** the next click or shortcut starts it again.
- **A fix found on the way:** after a language change, the drawer (D89)
  and this helper start again, so they show the new language. Before, the
  drawer kept the old one until the next sign-in.
- The window switcher already kept running (Milestone 7).
- **Tested** in the test machine (very slow, no graphics card): the
  clock panel, status panel, Messages and Search all open and close as
  before. Escape works, and so does clicking beside a panel. Ctrl+Space
  pressed again closes Search, and opening an app from Search closes it.
  Only one helper runs, using about 21 MB of memory. When the helper was
  stopped on purpose, the next click on the clock started it again. The
  clock panel showed about 3 seconds after the click in that machine; a
  real computer is far quicker. Not tested: the language-change restart
  (it needs a second language installed).

## D93. A recovery key for the encrypted disk (2026-12-11)

From the review: if someone forgot the disk password (and the PIN), their
files were lost for good. Your choice: the installer makes the key.

- **The installer** quietly adds a recovery key while it still knows the
  disk password: 64 letters in 8 groups (the same kind of key systemd
  uses; its letters sit in the same place on most keyboard layouts). One
  key opens every encrypted part of the disk. Nobody has to type anything.
- **At the first sign-in** (for administrators), a card says "Write down
  your recovery key". It opens Settings → Security, where "Show my
  recovery key" shows it after the administrator password. "I've written
  it down" makes this computer delete its copy. Until then, the copy is
  kept in a file that only the system can read, inside the encrypted disk.
- **Using it:** at start-up, type it where the disk password is asked.
- **Lost it?** Settings → Security → "Make a new recovery key" (disk
  password + administrator password). The old key stops working. Before
  removing the old key, the system checks that it really is the old key
  (never the disk password's own slot, never the security chip's).
- If the key can't be made during installation, installing carries on
  without one, and Settings offers "Make a recovery key".
- The installer step is a small Python job (the installer, Calamares,
  runs its steps in Python or shell; there is no Rust option there).
- **Only one password prompt:** after seeing the key, "I've written it
  down" doesn't ask for the administrator password again (for the same
  person, within 30 minutes; it only deletes the computer's copy). The
  password window now says "Changing how the disk unlocks, or seeing its
  recovery key, needs the administrator password."
- **Tested** in the test machine: a real install with encryption. The
  installer's log said "recovery key added", and the disk had a second
  key slot. The key file was readable only by the system. At sign-in the
  card "Write down your recovery key" came up. Settings showed the key
  after the administrator password; "I've written it down" deleted the
  copy. "Make a new recovery key" (disk password) showed a new key and
  removed the old one's slot, leaving only the disk password's slot. After a restart,
  typing the new key at the start-up prompt unlocked the disk. Not yet
  tried in the test machine: the single-password change above (checked
  by a test), and a computer with the security chip.
- **The start-up prompt** now says "Enter your disk password or
  recovery key" (your choice), so people know the key goes there.

## D94. Three new themes, a smaller title bar, and Nexus's list view (2026-12-12)

From your document "New Themes 2026", with your yes to its changes for
every theme.

- **New themes** in Appearance Studio:
  - **Cosmic:** deep-space glass (see-through, with blur), violet and
    cyan glows round the window in front, a violet line under the top bar,
    pink desktop pills, and a starfield behind Meridian's windows (a new
    "stars" pattern: three scattered layers of tiny white, gold and cyan
    stars). Violet folders.
  - **Executive Pro:** solid charcoal, executive blue, no blur.
  - **Executive Light:** clean cool grey with dark text, executive blue,
    no blur.
- **What the themes can't do yet** (the existing theme settings don't
  have these; say if you want them): gradient desktop pills (Cosmic's pink
  to violet is one pink), gold section headings, a nebula wallpaper chosen
  with the theme, and theme-coloured terminal accents beyond what the
  Terminal already takes from the theme.
- **Title bar, every theme:** 28 points tall (it was 36), with 24-point
  buttons (they were 40) and 12-point symbols drawn with 2-point lines.
- **App drawer:** its edge now uses the theme's line colour and corner
  roundness, not the accent colour; the search box too.
- **Nexus:**
  - Opens in the **list view**: Name | Date Modified | Size | Kind,
    24-point rows, every other row shaded, a shaded header, "--" as a
    folder's size, a › mark before folders, and a folder's colour as a dot
    after its name. The Gallery keeps its photo grid until you pick a view
    with View.
  - The **icon view** has no boxes round items, only a soft tint under the
    pointer (and the accent on selected ones).
  - The sidebar is narrower (176 points), with HOME and SHARED DRIVES as
    small bold capitals, and "+ Connect drive" on one line.
  - Sidebar and toolbar symbols are drawn with 1.8-point lines at any
    size; Back and Forward are bolder (14 points, 2.4-point lines).
  - Already as asked: the toolbar's labelled New folder, Rename, Delete
    and View buttons, the bold folder name, and Trash at the bottom.
  - Kept (not in your choices): the search box in the toolbar.
- **Tested** in the test machine, all three themes switched live from the
  settings service:
  - **Cosmic:** starfield in Nexus, violet glow and border, pink pill,
    violet switcher orb. The drawer and panels were too see-through to
    read (text behind showed through: unlike windows, they have no blur),
    so Cosmic's menus and panels are a little more solid (0.84 instead
    of the document's 0.72).
  - **Executive Pro and Executive Light:** solid, readable everywhere
    looked (Nexus, the drawer, the top bar).
  - Nexus: the list view (columns, 24-point rows, "--", the › mark) and
    the icon view (no boxes, a soft tint under the pointer).
  - The drawer: grey edge; the line above its search box now matches it
    too (it was still the accent).

## D95. The 16 themes follow your pictures (2026-12-12)

You said the themes didn't look like the pictures you sent. They didn't:
I had worked from the colour values, not compared the pictures. This
time every theme was photographed in the test machine with the same
folders and files as the pictures and compared side by side, three times.

- **Every theme:**
  - The window's edge, and the lines inside Nexus, are each theme's own
    subtle colour (read from the pictures), not the bright accent.
  - Title bar buttons small and thin, in a softer colour; the Send to
    desktop symbol is an arrow into a bracket, in the accent.
  - Nexus: no search box until you press Ctrl+F or start typing (Escape
    hides it); "New Folder"; buttons that can't be used now only a
    little softer; a bigger folder name; the View button shows the view
    it switches to.
  - Nexus's list: thin lines between the column names, the sort mark at
    the column's end, sizes lined up on the right, dates as "Today at",
    "Yesterday at" or "Dec 7, 2026 at" (24-hour time, like the clock),
    kinds such as "PNG Image", "Plain Text", "Markdown", plain page
    symbols, folders in the theme's colour with a folder's colour as a
    dot at the end of its name (the icon view still shows coloured
    folders).
  - Nexus's footer: "8 items" on the right; the current folder in each
    theme's own chip.
  - Sidebar: "+ Connect drive" with a drive symbol.
  - The window switcher button: two-windows symbol, in each theme's own
    face, ring and symbol colours (unless chosen in Settings).
- **Per theme** (from the pictures): the selected place in the sidebar
  (a fill, a bar down its left side, an outline, its own text colour),
  the section names' colour, the colour of dates, sizes and kinds, and
  the footer's colour, typewriter font and capitals.
- **Swiss Ink** now uses Kalam, a handwriting font like the picture's
  (free, Open Font License; added to Amana with its licence file).
- **Paper's** list names and column names are in italic serif.
- **Desktops:** Strawberry Ribbon (pink), Swiss Ink (cream) and Paper
  (dark brown) have their own background, while the wallpaper setting is
  "auto", the new default; every other theme keeps the Tide picture. A
  wallpaper chosen in Appearance Studio still wins.
- **Fixed on the way:** a plain-colour background kept its old colour
  after a theme change.
- **After your second look** (the title bars, and the lines stopping):
  - Title bars: the buttons are spread out (28 points each) with a gap
    from the window's edge; in the boxed themes each button is its own
    small box with room between; the line under the title bar is one
    pixel; Army Green, Industrial, Futuristic and Mecha Cockpit have
    spaced-out capitals in a typewriter font (Mecha Cockpit and
    Strawberry Ribbon bold).
  - Nexus's list runs edge to edge, and its shaded rows go on to the
    bottom of the window, as in the pictures.
- **Not matched yet** (small): Swiss Ink's desktop dots, the exact sort
  arrow, and the 12-hour times in the pictures (the clock uses 24 hours).

**Executive Pro and Executive Light (later in D95).** You sent two more pictures. I measured
their colours and set them in `theme/tokens.toml`: title bar, toolbar, sidebar, list, footer,
the blue selected item with its left bar, the breadcrumb chip, the rounded-square switcher
button and the desktop colour. A new theme setting, `heading_weight = "regular"`, makes the
big folder name in the toolbar not bold (Executive Light and Swiss Ink, as in the pictures).
Tested in the VM side by side with the pictures; clippy and tests pass.

## D96. Calculator in Search, auditors in Settings, every monitor, friend codes (2026-12-12)

**Calculator in Search.** Typing a sum in Search ("12*8", "200 + 10%",
"1,250 / 4") shows the answer as the first result, with the Calculator's
icon: "12 × 8 = 96". Enter or a click copies the answer and closes Search.
The compositor holds the copy (new `CopyText` method), because Search's
own clipboard goes away when its box closes; it shows in the clipboard
list (Ctrl+Alt+V) as "from Search".
It uses the Calculator's own arithmetic (moved from the Calculator app to
`meridian-shell`'s `calc_math.rs` so both share it), so the answers match:
exact decimals, percent like accountants expect, and left to right like a
desk calculator (D42: 2 + 3 × 4 = 20). Dividing by zero shows "Error",
which isn't copied. Anything that isn't a sum (a word, a lone number,
"1+") is searched as before. You can type `*` or `x` for ×, and `/` for ÷.

**Auditors in Settings.** On organization computers, Settings → Account
has a new "Audit log readers" card under "Work or school". It lists
everyone on the computer with "Can read the audit log" or "Can't read the
audit log" and an **Allow** or **Stop** button. Pressing it asks for the
administrator password (the same rule as `meridianctl auditor add/remove`,
which still works) and is recorded in the log. It takes effect from that
person's next sign-in. Personal computers don't show it: there, nobody
reads an audit log (D32).

**Every monitor.** With a second screen plugged in, it now gets its own top
bar and its own window switcher button, the same as the first screen.
`meridian-shell bar` and `meridian-shell switcher` start one copy per
screen (`--screen NAME`), and start or stop copies when a screen is
plugged in or out (the compositor's new `ScreensChanged` signal). A copy
that crashes starts again two seconds later. Super+M and the next-window
keys open the switcher on the screen with the mouse pointer. All the bars
show the same desktops, clock and status. The switcher remembers one
position for all screens. At the start of a session the bar waits up to
half a minute for the compositor before falling back to a single bar
(found in testing: it asked too early).

**Tested in the test computer (two screens, 1280×800 and 1024×768):**
- Both screens get a top bar and a switcher button, at login and after a
  session restart. Super+M opens only the switcher on the screen with the
  mouse.
- Search: "12*8" shows "12 × 8 = 96", "200+10%" shows "200 + 10% = 220";
  Enter copies it (the clipboard list shows "220, from Search").
- Not tested there: plugging a screen in or out while running (the test
  computer's fake screen can't send that signal; the compositor's plug-in
  code is older and unchanged), the auditors card (needs an organization
  computer) and the "Not delivered yet" note (needs a second computer).
  Their logic has unit tests. To check on real hardware.

**"Not delivered yet" notice.** In Messages, when a message to a friend or
someone on the home network is still waiting half a minute after sending,
a small grey line appears above the typing box: "Not delivered yet: Sam's
computer is off or asleep. Your messages will arrive when it's on." (For a
room: "Not delivered yet to Sam and Ana: their computers are off or
asleep..."). It goes away once their computer takes the messages. Work
chat doesn't need it: its server always takes the message.

**Friend codes as QR codes, without a webcam (your choice).** In Contacts:
- **Your friend code** has **Show QR code** (the same code as a black and
  white QR code, readable on any theme) and **Save as a picture** (saved
  in Pictures as "My Amana friend code.png", to send by email or any chat
  app).
- **Add with a friend code** has **From a QR picture…** (the Open window
  starts in Downloads, where pictures friends send usually land) and
  **Read QR code on screen** (Amana looks at the screen once, using the
  same screen picture as the screenshot tool; the picture is deleted at
  once and never saved). Either fills in the code box with "Friend code
  found. Press Add to send them a request." Adding works as before (Add,
  Reject, Block).
- Your own QR code is skipped (it may be showing in Contacts at the same
  time); a picture of only your own code says "That's your own friend
  code."
- Copy and paste of the text code still works.
- Two small Rust libraries were added: `qrcode` (makes QR codes) and
  `rqrr` (reads them), both MIT/Apache licensed, no GNOME.

**Tested in the test computer:** Show QR code, Save as a picture, From a
QR picture (Sam's picture in Downloads was found; my own saved picture
gave "That's your own friend code"), and Read QR code on screen (Sam's QR
in the Image Viewer was found while my own QR was also showing). Unit
tests: a code survives being turned into a QR code and read back; my own
code is skipped; a blank picture finds nothing.

**Only the QR code (your answer, later the same day).** The text friend
code is hidden; the QR code is the only way it is shown or added. In
Contacts:
- **Your QR code:** always shown (no Show button), with "Send this picture
  to people you want to chat with, any way you like", and **Save as a
  picture** (now "My Amana QR code.png" in Pictures).
- **Add a friend:** **From a QR picture…** and **Read QR code on screen**.
  Once a code is found, "Found your friend's QR code. Press Add to ask to
  add them." and an **Add** button appear; Add says "Request sent."
- **Removed:** the code text, its **Copy** button, and the "Paste or type
  their friend code" box. (Underneath, the QR code still holds the same
  friend code; nothing changed in how people connect.)
- Messages' empty list now says "anywhere with their QR code".
- **Not added:** a 20-letter invite code (it would need the friend's
  computer to be on and a temporary Tor address; you decided against it)
  and a "Copy picture" button (only suggested).
- **Tested in the test computer:** the new layout, From a QR picture
  (Sam's picture in Downloads), Add, and "Request sent."

## D97. Calculator: Scientific and Finance tabs (2026-12-12)

- **Your request:** make the Calculator a scientific and finance
  calculator. **Your answers:** three tabs; school math order in
  Scientific; Finance with Loan and mortgage, Savings growth, and Percent /
  discount / markup.
- **Tabs** at the top: **Basic | Scientific | Finance**. **Basic is
  unchanged** (left to right like a desk calculator, D42).
- **Scientific:** the Basic keys on the right, 20 more on the left: 2nd,
  Deg/Rad, ( ), sin, cos, tan (2nd: sin⁻¹, cos⁻¹, tan⁻¹), π, ln, log, e,
  x!, x² (2nd: x³), xʸ, √, 1/x, Ans, eˣ, 10ˣ, ∛. **School math order**
  (2 + 3 × 4 = 14), brackets left open are closed at the end, 2π and
  3(4+1) multiply without a × sign. Degrees by default ("Deg" shows on the
  display). Impossible things (√ of a negative, log 0, tan 90°, dividing by
  zero) show "Error". Answers are rounded to 12 digits, so sin 180° is 0;
  very big or small answers show as "1.5 × 10²⁰". After an answer, an
  operation goes on from it (Ans) and a number starts afresh. Keyboard:
  digits, + − * / ^ ( ) ! % Enter, Backspace, Escape. The tape works in
  Scientific too (click a line to use its answer).
- **Finance:** three forms, answers appear as the boxes are filled in
  (boxes take "250,000", "$1,200", "5%"):
  - **Loan or mortgage:** amount, yearly rate, years → **monthly
    payment**, total paid, total interest.
  - **Savings growth:** starting amount, each month (optional), yearly
    rate, years → **what you'll have**, what you put in, interest earned
    (interest added monthly).
  - **Percent:** percent change (from → to); discount (price, % off → new
    price, you save); markup on cost or profit margin on price (cost, % →
    price, profit).
  - Empty boxes show an example as "e.g. 250,000" (found in testing: a
    plain grey "250,000" looked like a value already typed in).
- **Window:** the same size as before (640 × 520). Scientific has 8
  columns of keys, so below 820 wide its tape takes turns with the keys
  (Basic: below 560, as before).
- **Tests:** 14 new: math order, brackets, functions in degrees and
  radians, errors, tidy answers; a 200,000 mortgage at 6% over 30 years is
  1,199.10 a month; 10,000 at 5% for 10 years grows to 16,470.09; percent,
  discount, markup and margin; the keys build the right expression; Basic
  unchanged. **In the test computer:** sin(30)+2² = 4.5 by the keys,
  2+3×4 = 14 by the keyboard, the loan and savings answers above, and the
  Percent forms.

**Themes in the Calculator (your request).** The Calculator already took
the theme's colours when it opened. Now also:
- It **follows a theme change at once**, while open (like Nexus and the
  Image Viewer).
- The keys, display, tabs and tape use the **theme's own corners**:
  square in CRT Terminal, nearly square in Mecha Cockpit, Army Green and
  Industrial, round in Grid Matte (never rounder than before). A new
  `corner` value in the shared look carries the theme's window roundness
  for this.
- The text uses the **theme's font** even after a live change (Swiss
  Ink's handwriting, CRT Terminal's typewriter-style font).
- **Tested in the test computer:** all 19 themes switched while the
  Calculator stayed open; each picture showed the theme's colours, font
  and corners.

**New look, from your picture (2026-12-13), in every theme's own colours,
corners and font:**
- **Tabs** are one joined switch: **Standard** (was "Basic") |
  Scientific | Finance, the chosen one filled with the accent. Finance's
  Loan | Savings | Percent and Markup | Margin choices use the same switch.
- **Display:** a card a touch darker than the window (lighter on light
  themes) with a thin edge; a **DEG/RAD chip** (Scientific), a **Copy**
  link and a **History** link on its top line; the sum small and the
  answer large and bold.
- **Keys:** all one soft face with a thin edge; operators tinted with the
  accent; **=** solid accent. Top row **AC ⌫ % ÷**, bottom row
  **± 0 . =** (⌫ moved up and ± down, as in the picture).
- **History** (was "Tape") is hidden at first; the History link shows it.
- **Window:** opens narrow, 380 × 520, like the picture. Scientific and
  Finance fit it (Finance's boxes stack one under another); a wider window
  gives them more room. *Not possible:* growing the window by itself when
  a tab needs room: Amana's window manager decides window sizes (tried; it
  left a dark frame, so it was removed).
- *Different from the picture:* "History" sits in the display, not in
  the title bar, because Amana draws every app's title bar the same way;
  the DEG chip shows only in Scientific (it means nothing in Standard).
- **Tested in the test computer:** all 19 themes, Standard, Scientific,
  Finance and History.

## D98. 12-hour clock by default, everywhere (2026-12-13)

- **Your answer:** people choose 12-hour or 24-hour (Settings → Date &
  time → **24-hour clock**, which already existed), but **12-hour is the
  default** ("2:05 PM").
- **Before:** the setting was on by default, and only the top bar's clock
  followed it; Nexus, Messages, the Calendar, the lock screen, Settings'
  sign-in list and the Audit Log always showed 24-hour times.
- **Now** they all follow the setting, through one shared helper
  (`meridian_config::clock`). It reads the setting at most every three
  seconds, so long lists stay fast and a change shows quickly.
- **The Calendar** accepts times typed either way: "2:30 PM", "2pm",
  "12 am", "14:30". Its example times follow the setting ("9:00 AM" or
  "09:00"). Events are still saved as "14:30" in the calendar file, so
  the file reads the same whatever the setting (found in testing: saving
  the shown time would have broken reading events back).
- **Tests:** the helper (12 AM, 12 PM, seconds), AM/PM typing in the
  Calendar, and the older tests updated to the new default. **In the test
  computer:** with the default, the top bar showed "1:42 AM" and Nexus
  "Today at 1:42 AM"; after turning 24-hour on, "01:52" and "Today at
  01:42".

## D99. Nexus's Trash: Restore and Delete Forever (2026-12-13)

- **Your request:** in the Trash, the toolbar's **New Folder**, **Rename**
  and **Delete** are replaced by **Restore** (puts what's selected back
  where it was) and **Delete Forever**; **View** stays where it is.
  **Empty Trash** stays as before (you didn't ask to remove it).
- Restore works on everything selected at once. Delete Forever asks
  first, as before: "Delete "New folder" forever? They can't be
  restored."
  with **Cancel** and **Delete Forever**.
- The right-click menu in the Trash uses the same words: **Restore** (was
  "Put back") and **Delete Forever** (was "Delete permanently").
- **Deleted column:** it showed the raw date ("2026-12-12 12:59:47"); it
  now reads like the other dates ("Today at 12:59 PM") and follows the
  12/24-hour setting (D98).
- **Tested in the test computer:** two items in the Trash; Restore put
  "Old notes.txt" back in Documents; Delete Forever asked, then removed
  "New folder"; the Trash was empty.
- **Icons, not plain text (your request):** **Empty Trash** now has an
  icon too (the bin), like the other buttons. Two new icons make the
  others easy to tell apart: **Restore** is an arrow turning back, and
  **Delete Forever** is a bin with an ✕. The right-click menu uses the
  same icons. Checked in the test computer.
- **Delete Forever left the toolbar (your answer):** Empty Trash covers
  it. The toolbar in the Trash is now **Empty Trash**, **Restore** and
  **View**. Deleting only some items forever stays in the right-click
  menu (**Delete Forever**) and on the Delete key; both ask first.
- **Network drives (your request):** **Disconnect** (eject icon) and
  **Forget** (✕ icon) are icon buttons like the rest of the toolbar; no
  plain text buttons are left in Nexus's toolbar. Not seen on screen yet
  (it needs a network drive); clippy and tests pass.

## D100. Being told about changes instead of checking on a timer (2026-12-13)

- **From your plan ("eliminate polling", part 2; part 1 was Messages,
  D91):** places that looked every few seconds whether something changed
  now wait to be told. Nothing runs while nothing changes, which saves
  battery.
- **How they are told** (one shared helper, `crates/shell/src/watch.rs`):
  - **System services announce their changes** on D-Bus:
    NetworkManager (network icon, Wi-Fi panel), UPower (battery icon and
    panel).
  - **The kernel reports file changes** (inotify): Nexus's open folder,
    the Trash, network drives and USB sticks appearing; the Calendar's
    file (another Calendar window saved).
  - **The sound service's report** (`pw-mon`, part of PipeWire): volume,
    mute, speakers plugged in (sound icon and panel). Only speakers,
    microphones, sound cards and the default-device settings count;
    programs connecting don't (reading the volume connects, so otherwise
    it would wake itself over and over; found in the test computer).
  - **Amana's own services:** the chat service's `Changed` signal
    (Contacts; the unread count on the top bar) and a new `RecordAdded`
    signal from the audit service (Audit Log). `RecordAdded` says only
    that a record was added, nothing about it.
- **Notifications cards** wake exactly when the first card should go,
  instead of checking every half second.
- **A slow safety check stays everywhere** (from 20 seconds to 2 minutes),
  in case a message is missed (a service restarted, a network drive
  doesn't report changes). Calendar checks once a minute so "today"
  moves at midnight.
- **Timers that stay (on purpose):** animations, the clock, the lock
  screen clock, the Calculator's flashes, App Center's progress bar,
  animated pictures, the busy-computer check (it has to measure), and
  retries while a service is starting.
- **Tested in the test computer:** a new file appeared in an open Nexus
  folder within seconds (well before its safety check); the sound
  watcher runs and stays quiet; the audit service shows `RecordAdded`;
  nothing uses the processor while idle. The sound icon's change on mute
  could not be seen (the test computer has only a pretend speaker
  without volume) — check on your ThinkPad.

## D101. Translations: which languages, and the plan (2026-12-13)

- **Your list:** Japanese, Korean, Chinese, German, Italian, French,
  Spanish, Dutch, Portuguese, Russian, Arabic, Hindi, Indonesian and
  English (UK). Not every language in the world (your words).
- **Your answers:** Chinese is **Simplified**; Portuguese is **Brazil's**;
  Spanish is **one neutral Spanish** for everywhere; English is **US by
  default** with **UK** as the extra one.
- **Screen reader support** is skipped for now (your answer).
- **Only Amana's own words** are translated (about 1,200: menus,
  Settings, Nexus, messages). Apps such as Brave bring their own.
- **How:** all of Amana's English moves into one file; each language is
  one more file with the same list. A language without a file, or a
  word missing from one, shows English. Adding a language later is one
  file, no code changes.
- **Who translates:** I write first drafts; each should be checked by
  someone who speaks the language.
- **Already in place:** fonts for Japanese, Korean, Chinese, Arabic and
  Hindi are on the ISO; Arabic's right-to-left layout already works; the
  toolkit draws joined letters (Arabic, Hindi) properly for any
  non-English text. Still to be seen on screen.
- **Steps:** (1) move the English out and add one language to prove it;
  (2) the other languages a few at a time; (3) check each on screen,
  Arabic and Hindi especially.
- **Step 1 done (2026-12-13):** `meridian_config::words` (`t`, `tf`), the
  language files in `system/lang/` (installed to
  `/usr/share/meridian/lang/`), `cargo xtask words` (what each language
  lacks), and how-to notes in `docs/architecture/translations.md`. The
  Calculator uses it for all 48 of its words; `de.toml` is a first German
  draft. Seen in the test computer: the Calculator in German (Rechner,
  Wissenschaftlich, Finanzen, Kredit oder Hypothek...).
- **Noticed:** numbers are still written the English way ("250,000",
  "1.5"); German writes "250.000" and "1,5". Number formats are a
  separate step from words.
- **Step 2 done (2026-12-13/14):** every app and the desktop show their
  text through `t()`, about 1,060 words, including Amana's own app names
  (brand names such as Brave stay as they are). Text the code compares or
  hands to other programs (D-Bus names, folder names on disk, `nmcli` and
  `bluetoothctl` arguments) stays English on purpose.
- **Step 3 done:** first drafts for all 14 languages, written by Claude
  helpers working in parallel (your request) from one shared guide:
  formal "Sie"/"vous", "tú" in neutral Spanish, "você", "вы", polite
  Japanese and Korean, Modern Standard Arabic, everyday Hindi, "Anda".
  UK English lists only its 44 different spellings (colour, organisation,
  Maximise...). Every file passes the checks (every word present, no
  `{mark}` lost). **Each needs checking by someone who speaks it.**
- **Seen in the test computer:** Settings in German and Arabic (the window
  turns right-to-left, the letters join correctly), Nexus in Japanese
  and Hindi (Devanagari joins correctly).
- **Not translated yet:** messages that come from the background service
  (some error notes); number formats (1,5 or 1.5); Russian and Arabic
  plurals are written in a form that avoids them ("Выбрано: 3").

## D102. The status panel, redesigned to your picture (2026-12-14)

- **Top:** the charge as a pill ("Plugged in · 100%", or on battery
  "72% · 3 h 25 min left"; it opens the Battery page) and four round
  buttons: Settings, Lock, Restart, Shut down. **Sign out is removed**
  (your answer). In live mode Lock is left out, as before.
- **Sliders in cards:** volume (with the arrow to the Sound page),
  microphone, and **screen brightness (new, your answer)**: a sun and a
  slider, only on screens that can be dimmed (laptops); it changes the
  level through logind, so no password is needed, and never goes fully
  dark (at least 5%).
- **Four tiles, two by two:** Wi-Fi, Bluetooth, Airplane, **Do Not
  Disturb**. The round icon turns a tile on or off; the name opens its
  list (Wi-Fi networks, Bluetooth devices). A tile that's on is
  outlined and tinted in the theme's accent, its icon filled. Do Not
  Disturb is **Messages' own status** (your answer, D77): the same
  setting as in Messages; "Not set up" when this computer has no chat.
- **Power mode:** "POWER MODE" and the chosen mode's name above a
  three-part switch: Saver, Balanced, Performance (those the computer
  offers). The separate Power Mode page is gone.
- **New icons:** a sun and a crescent moon.
- **Colours** come from the theme (accent, surfaces, lines), like the
  rest of the desktop, so the panel matches every theme.
- **Seen in the test computer** (with a pretend battery): the pill, the
  three buttons of live mode, volume, the four tiles (Do Not Disturb
  turned on and showed it), the power mode switch. Not seen: the
  brightness slider (the test computer's screen can't be dimmed) — check
  on your laptop.

## D103. Glide between the top bar's panels (2026-12-14)

- **Your request, as in GNOME:** once a panel is open (clock, status,
  Messages, remote help), moving the pointer onto another panel's icon in
  the top bar opens that panel instead; no click needed. With no panel
  open, passing over the icons does nothing (a click opens one, as
  before). Search and the screenshot button are not part of it.
- **How:** panels now start just below the top bar instead of covering
  the whole screen, so the bar keeps seeing the pointer; it tells the
  panel helper "hover KIND", which switches only if another panel is
  open. Clicking beside a panel still closes it; clicking the open
  panel's own icon still closes it.
- **Also fixed on the way (your pictures):** window titles are centred on
  their capital letters (they sat high, most visibly in the all-capitals
  themes); the clock panel's month arrows line up with the last day
  column, and "Nothing planned." is gone from the panel (it stays in the
  Calendar app).
- **Then (your request):** the gap under the top bar is 2 px (was 6); a
  panel opened by gliding appears at once and the old one goes at once
  (no two panels fading over each other).
- **Seen in the test computer:** clock → status → Messages by gliding;
  moving to an empty part of the bar leaves the open panel as it is.

## D104. Media pill and pull-down shelf, part 1 (2026-12-14)

- **From your Media Shelf spec, part 1 only:** while any player plays
  (Brave and YouTube, VLC, Spotify... anything that speaks MPRIS, the
  standard Linux players use), a pill sits in the middle of the top bar:
  the cover as a small circle, three little bars that move while it
  plays (low and faint when paused), the song's name, and an arrow.
  Nothing playing: no pill.
- **Click the pill:** the shelf drops down under it, flush with the bar:
  cover, song, "Artist · Album", previous / play-pause / next, the time
  played, a row of bars that fill as the song goes on (click one to jump
  there), and the length. The pill says "Now Playing" with the arrow up
  while it is open. Escape or a click elsewhere closes it; the music
  keeps playing. It drops with a gentle spring (420 ms; 280 ms back up),
  none with Reduce motion.
- **Right-click the pill:** Stop & Close pauses the player and hides the
  pill until that player plays again.
- **Your answer: the bars are look-alike.** They only look like sound:
  their heights come from the song's name, the same each time, nothing
  is measured.
- **Not in part 1 (later decisions):** the full player (library, queue),
  the equalizer, and the spec's Expand button (nothing to expand to yet).
- **How:** no timers to check players; they announce every change and
  the pill works the time out between announcements. Covers from the web
  are downloaded (up to 8 MB); colours come from the theme. On Islands
  bars the pill is its own island.
- **Seen in the test computer** (with a pretend player): pill, shelf,
  pause, next (a song with no cover shows a music note), jumping by
  clicking a bar, Stop & Close and the pill coming back on Play, Escape.
  Not yet seen: a real player (try YouTube in Brave on your computer) and
  the Islands look.

## D105. Media player for music and video: the plan (2026-12-14)

- **Your spec (Media Player Video Update) replaces the music-only scope:**
  one top-bar surface for music and video, the same look for both:
  pill, compact shelf, expanded panel (music: Now Playing, Library,
  Equalizer; video: Watching, Library), and true full screen for video.
- **Your answers:**
  - **mpv plays the files.** A free, well-known player, run in the
    background with no window of its own. Amana's Rust code controls it
    and draws every button; mpv does the decoding (every common format)
    and has the equalizer built in, so it works on films too. Chosen over
    GStreamer, a C library that would be mixed into Amana's own program.
  - **VLC is removed** once Amana's player works: one player for
    everything.
  - **Other players (YouTube in Brave...)** keep the pill and compact
    shelf only; the [ ] button shows for Amana's own player.
  - **Music first,** then the equalizer, then video.
- **The steps** are in `plan.md`, section 20. Nothing in them is built
  yet beyond D104.
- **Step 2 done (2026-12-14):** music opened in Nexus plays in the
  desktop's own player (mpv in the background; mpv-mpris lets the pill
  see it), with the folder's other songs after it, and the big panel
  opens: cover, song, album and year, bars (click to jump), Up Next (click
  a song to play it), shuffle, previous / play-pause / next, repeat (all,
  then one), volume. The shelf has the [ ] button for this player only;
  the big panel's [-] goes back to the shelf. Song details and covers are
  read from the files (the lofty library). While mpv starts (a few
  seconds on a slow computer) the panel says "Starting the player…"; if
  mpv stops at once it is started once more, and its messages go to
  meridian-player.log in the runtime folder.
- **Seen in the test computer** (build22 plus the fixes): opening from
  Nexus, Up Next with three songs, covers, repeat-one, volume, [ ] and
  [-]. VLC is still in the image (removed in step 7).
- **Step 3 done (2026-12-14): the Music Library.** The big panel has
  tabs, Now Playing and Library. The Library reads the Music folder (and
  folders inside it) into albums on this computer only; songs without an
  album name are grouped under their folder's name. What was read is
  kept (`~/.cache/meridian/music-2.json`), so only new or changed songs
  are read again. Search (album, artist or song), All / Saved / Recent,
  order (A–Z, artist, year, newest), List or Grid, as in your pictures;
  click an album to play it from its first song. The heart on Now
  Playing saves the album (Saved); albums played go to Recent. The
  order, List/Grid, saved and recent albums are kept in
  `~/.local/share/meridian/media.json`. Covers: a picture in the album's
  folder (cover.jpg...) or the first song with one inside.
- **Media Player is in the drawer** and opens on the Library. mpv's own
  "mpv Media Player" entry is hidden (found while testing: two "Media
  Player" apps would confuse people; mpv only works in the background).
- **Seen in the test computer:** the drawer entry, two albums (one from
  a folder of loose songs), the cover, list and grid (remembered after a
  restart), playing an album, the heart, Saved, Recent, search.
- **Step 4 done (2026-12-15): the Equalizer**, as in your picture: the
  switch, a preset list and Reset, preset buttons (Flat, Warm, Bass Boost,
  Vocal Clarity, Podcast, Electronic, Rock, Late Night), ten sliders
  (32 Hz to 16 kHz, ±12 dB) with their values above, the preamp, and
  Loudness and Stereo Wide. mpv's own audio filters do the work (one
  equalizer per band; Loudness keeps quiet and loud parts even; Stereo
  Wide widens; a limiter at the end so boosts never crackle). Choosing a
  preset turns the Equalizer on. Sliders change the sound when let go.
  The settings are kept (media.json) and used from the player's start;
  they will apply to films too. UK English says "Equaliser".
- **Found and fixed while testing:** the big panel didn't open from a
  music file if the panels helper wasn't running (now started then);
  the mpv-mpris add-on reports shuffle as on when it isn't, so for the
  desktop's own player the shuffle state is kept in mpv itself.
- **Seen in the test computer:** the tab, Warm (mpv took the filters,
  no errors), kept after mpv restarted, Loudness, shuffle on/off.
- **Step 5 done (2026-12-15): films in the panel (Watching).** A film
  opened in Nexus (mp4, mkv, webm, mov...) plays in the desktop's player
  and the big panel opens on **Watching**: the film fills the panel under
  the tabs, its title at the top left, and a glass deck at the bottom with
  the seek bar, play/pause, −10 s / +10 s, the time, the volume, CC
  (shown when the film has subtitles; a .srt beside it counts) and the
  speed (1×, 1.25×, 1.5×, 2×). A click on the picture pauses or plays.
  The tab strip shows the film's size and kind ("720p · MP4"). The pill
  says **Now Watching**; the shelf shows the film's folder.
- **How:** mpv draws the film into its own window, named
  "meridian-video". The compositor (video.rs) never treats it as an
  ordinary window (no desktop, switcher, focus); the panel tells the
  compositor where the film goes (`VideoArea` on D-Bus), and it is drawn
  there on black, just under the panel's controls, only while the panel
  is open. Closing the panel hides the picture; the film's sound carries
  on. Full screen (step 7) uses the same route with the whole screen.
- **Found and fixed while testing:** the panel asked for the film's place
  before it was on screen (the compositor now keeps the request and
  places the film each time it draws); subtitles were hidden behind the
  controls (raised above them); the time ran ahead on a slow computer (it
  is now taken from mpv once a second while a film plays).
- **Not yet:** the Video Library (step 6), full screen and picture-in-
  picture (step 7). The Library and Equalizer tabs are hidden while a
  film plays until then (the Equalizer still applies to films).
- **Seen in the test computer:** a 720p test film with subtitles: the
  picture in the panel, play/pause, −10 s, speed, CC, closing the panel.
- **Step 6 done (2026-12-15): the Video Library.** Your answer: a
  **Music | Videos** switch in the panel's top strip while the Library
  tab is open (while a film plays the Library shows films only). The
  Video Library reads the Videos folder and the folders inside it;
  the folders become the buttons next to the search box (All, Movies,
  Shows, Clips... as they exist, up to four). List (title, folder,
  quality, type, length) or Grid (three wide cards with the quality in
  the corner), as in your pictures. Each film shows a preview picture
  with a thin line for how far it was watched; a click plays it, from
  where it was left.
- **How:** mpv itself (no new package; it has FFmpeg inside) gives each
  film's length and size and makes its preview, one film at a time in
  the background, kept in `~/.cache/meridian/videos/`; a `poster.jpg`
  (or a picture with the film's name) beside a film is used instead.
  Where a film was left: mpv's own resume notes (in
  `~/.local/share/meridian/watch-later/`), written every 15 s while the
  panel is open, on Stop & Close, and before another film starts; a film
  watched to the end starts from the beginning next time.
- **Found and fixed while testing:** mpv's "quiet" setting also hid the
  line with a film's details; very short clips read "0m" (now "0:20");
  a film's picture could hang out of its area when mpv kept its first
  size (the compositor now fits the picture into the area); a stopped
  film showed through the Library tab (the panel is see-through on
  Watching only, and tells the compositor once on opening whether to
  show the film, in order).
- **Seen in the test computer:** three test films in Movies, Shows and
  Clips: list and grid, folder buttons, lengths and sizes, previews,
  playing from the Library, the progress line, Stop & Close, the Library
  over a stopped film.
- **Step 7 done (2026-12-15): full screen, picture-in-picture, VLC
  removed.** The button at the end of the deck makes the film fill the
  whole screen, over the top bar; the controls fade after 3 s without
  the mouse moving (not while paused) and come back when it moves;
  Escape or the button again goes back to the panel. **PiP** (top right
  of the film) closes the panel and keeps the film playing in a small
  picture in the bottom-right corner of the screen; a click on it opens
  the panel again. Stop & Close in the pill's menu also ends the small
  picture. VLC is no longer in the image; Amana's player opens all
  music and films.
- **Found and fixed while testing:** each command to mpv opened a new
  connection, and on a slow computer mpv ran out of open files and the
  film never showed; now one connection is kept and a new question waits
  for the last answer.
- **Seen in the test computer:** full screen in and out (Escape and the
  button), controls resting and coming back, PiP in the corner, a click
  on it reopening the panel, Stop & Close from PiP. The test computer
  has no hardware speed-up, so there the panel took a few seconds to
  catch up while a film played.
- **Your fixes after trying build24 (2026-12-15):**
  - **Media Player from the drawer shows the pill first.** The pill
    reads "Media Player" in the middle of the top bar, even with
    nothing playing; a click on it opens the Library. Right-click →
    Stop & Close takes it away.
  - **The media panels stay open while the mouse passes over the
    clock, the battery or the other top-bar icons.** The other panels
    still swap when the mouse glides over their icons (D103).
  - Play at the end of a film starts it again.
- **Matched to your 16 pictures (2026-12-15):** the pill has a thin ring
  in the theme's colour; the shelf's bars are taller; Now Playing has
  the little bars before "PLAYING", the artist in soft white, rounded
  cover corners, and an **Equalizer** chip beside Saved (it opens the
  Equalizer tab); Up Next ends long names with "…"; the Library lists
  have a thin line under the column names; the Equalizer's ten sliders
  are wide rounded tracks, filled below a flat handle. Left as they are:
  the colours follow your chosen theme (your pictures use a purple
  one); the soft glow behind the cover (this drawing engine makes it a
  hard block); "Type" instead of "FMT" (plainer for beginners).
- **Where the sound comes out (your "Studio Monitor" button, 2026-12-15):**
  bottom left of the player, headphones and the real name of the device
  in use (speakers, headphones, a Bluetooth speaker by its name). A
  click lists the others; choosing one moves the sound there at once
  (the same switch as the sound part of the status panel). The list is
  read again each time it opens, so newly plugged-in headphones show.
- **The player is solid (your note on build25):** the shelf and the big
  panel no longer let windows behind them show through (the theme's
  see-through setting made a terminal readable through the songs). The
  other top-bar panels keep the theme's setting. While a film plays in
  the panel, the film area stays as it is.

## D106. A new scroll bar for every Meridian window and panel (2026-12-16)

- **Your choice, from a picture of four options:** a mix of "thin pill,
  pointed at" and "only when needed". Nothing shows until the mouse is
  over a list or page. Then a thin rounded bar in the theme's colour
  appears, with no grey track behind it. Pointing at it (or dragging it)
  makes it twice as wide, so it is easy to grab.
- **Where:** every scrolling area in the shell and the apps (about 30
  places: panels, the drawer, Nexus, Settings, Calendar, Contacts, App
  Center, the media player...). One shared style (`Look::scroller`,
  `style::scroll`), so a later change is made once.
- **How "wider" works:** the toolkit cannot change a scroll bar's width
  while it is in use, so the bar is always 8 points wide and, when thin,
  only its middle half is painted.
- **Seen in the test computer:** Settings: no bar at first, the thin bar
  with the mouse over the page, the wide bar when pointed at.

## D107. Window corners: the theme's own, round or square (2026-12-16)

- **Your request:** some themes don't look good with rounded windows.
  Appearance Studio → Theme now has **Window corners** under the themes:
  **Theme's own** (the default, so no theme changes until you choose),
  **Round** or **Square**. It applies to every window at once, on every
  theme, and changes right away.
- **Round** keeps a theme's own roundness when it already has some, and
  gives nearly square themes a gentle 10-point rounding. **Square** also
  replaces the cut corners (Army Green, Futuristic, Mecha Cockpit) and
  the hand-drawn ones (Swiss Ink).
- **How:** a new `window_corners` setting (`theme`, `round`, `square`)
  in `/etc/meridian/defaults/appearance.toml`; IT can lock it like the
  other look settings. Words in all 13 languages.
- **Seen in the test computer:** the setting under the themes; Square
  made the window corners square at once; Round brought them back.

## D108. A test song and film clip in test ISOs (2026-12-16)

- **Your request:** the test computer has no internet and can't take
  copy and paste, so test ISOs now come with a 20-second test song in
  Music ("Test Song", a short made-up tune by "Amana") and a 20-second
  film clip in Videos ("Test Clip", coloured test pictures with the same
  tune), ready to open in Nexus or the media player.
- **Test ISOs only:** the build tool puts them in only when asked
  (`xtask iso --test-media`); a real release leaves them out. They go in
  `/etc/skel`, so every new account gets a copy, including the live
  session. The files are in `system/test-media/` (about 1.3 MB).
- Both were made with mpv itself (a made-up tune and test pictures), so
  they are free to share.

## D109. Nexus: "Music" becomes "Media" (2026-12-16)

- **Your request and answer:** the sidebar's Music is now **Media**, and
  it opens a place showing two folders, **Music** and **Videos**, so
  films are as easy to find as songs (Videos had no sidebar entry).
- The folders on disk stay as they are (~/Music, ~/Videos, or their
  names in the person's language), so the media player keeps finding
  them. Media lights up in the sidebar inside either folder too.
- **Safe for beginners:** in Media itself the two folders can't be
  deleted, renamed or cut away (the buttons are greyed and the keys do
  nothing); the songs and films inside them work as usual.
- **Seen in the test computer:** Media showing Music and Videos; the
  Delete key leaving Music in place; Music opening on the Test Song.

## D110. Waterfox replaces Brave as the web browser (2026-12-16)

- **Your decision:** Meridian ships Waterfox instead of Brave.
- **Where it comes from (your answer):** Flathub (`net.waterfox.waterfox`),
  installed for the whole computer while the ISO is built
  (`hooks/normal/9060-waterfox.hook.chroot`). Waterfox has no maintained
  Debian package source (the old openSUSE one is abandoned).
- **Updates:** like every Flathub app, App Center's update notice offers
  them; the person presses Update.
- **Web links** open in Waterfox (shortcuts, the link chooser, and
  `/etc/xdg/mimeapps.list` for other apps). Its tile is a blue globe
  (`waterfox = "#2F6FDB"` in theme/tokens.toml).
- **Safe browsing and phishing warnings** in Settings now name Waterfox,
  which has the same built-in protection as Firefox.
- **Also fixed:** run 2 of the ISO build failed because the build system had
  no CA certificates, so HTTPS downloads were refused; they are now installed
  at bootstrap (needed for Flathub too).
- **Not yet seen:** Waterfox inside a built ISO. The Brave-era notes in
  docs/testing.md stay as the record of what was tested then.
