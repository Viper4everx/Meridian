# Where we left off (2026-12-13)

Everything below is saved on GitHub (branch `main`).

**Newest ISO:** `out/build21/amana-20261214-milestone-19-amd64.iso`,
SHA-256 `24a9b6daf8086a7375dad6ce5a5a48f08223528feaddd426fe6e7dd2d33fd5ab`.
Download page: GitHub release `test-20261214-build21`. It boots with
Secure Boot and has everything below. For testing only, its Music folder
holds a made-up song (Sunday Morning Drive) that plays in VLC; the song
is not part of the project. build18, build19 and build20 are still in
`out/` (waiting for your OK to delete).

## Done since the last notes (D76–D100, details in `decisions.md`)
- **Nexus, Messages, Audit Log, Appearance Studio (D76–D87):** online
  services only once connected; Do not disturb belongs to Messages, with
  sounds; handing over the first-Admin role; a quieter Audit Log; a font
  list; Appearance Studio in pages; network, sound and battery in one
  panel with a Settings button; Power Mode as one row; a shorter desktop
  menu.
- **Themes (D88, D94, D95):** 16 themes plus Cosmic, Executive Pro and
  Executive Light, matched to your pictures; blur, shine, glow, Smoked
  Bento islands; 28 px title bars; Nexus's list view and thin icons.
- **Speed (D89, D91, D92):** the app drawer, Search and the top bar's
  panels stay running; Messages waits for news instead of checking every
  second.
- **Security (D90, D93):** fixes from the review; a disk recovery key made
  by the installer.
- **D96:** sums in Search; choosing audit log readers in Settings (on
  organization computers); a top bar and switcher on every screen; the
  "Not delivered yet" note in Messages; friends added by **QR code only**
  (from a picture or read off the screen; the text code is hidden).
- **D97:** the Calculator has Standard, Scientific and Finance tabs, and
  the new look from your picture in every theme.
- **D98:** 12-hour clock by default; every time shown follows the
  setting.
- **D99:** the Trash's toolbar: Empty Trash, Restore, View (all with
  icons); Delete Forever in the right-click menu. Network drives'
  Disconnect and Forget have icons too.
- **D100:** the top bar, its panels, notification cards, Nexus, Contacts,
  Calendar and Audit Log wait to be told about changes instead of
  checking every few seconds (in build18).
- **Big files split (after build18):** Nexus, Settings, Appearance
  Studio, the background service's system part, the window switcher and
  Shortcuts are now folders with one file per part. The code was moved,
  not changed; each was checked in the test computer.

- **D103:** glide between top bar panels; titles centred; clock panel arrows. In build20.
- **D104:** media pill + pull-down shelf (part 1). In build21.
- **D102:** the status panel redesigned to your picture (brightness slider,
  Do Not Disturb tile, power mode switch; Sign out removed). Not in an
  ISO yet (now in build19).

## Still to do
- **From your plan (`amana-meridian-v2-action-plan.md`):**
  1. Translations (D101): Japanese, Korean, Chinese (Simplified),
     German, Italian, French, Spanish (neutral), Dutch, Portuguese
     (Brazil), Russian, Arabic, Hindi, Indonesian, English (UK). Screen
     reader support is skipped for now (your answer, 2026-12-13).
     Done: all of Amana's words in all 14 languages (first drafts by
     Claude; each needs a native speaker's check). In build20.
- **Needs real computers (try build20):**
  2. Your ThinkPad: sleep and wake, the sound icon changing by itself, disk PIN, fingerprint reader,
     NVIDIA, camera, printer, external monitors (plugging a screen in and
     out while running).
  3. Speed compared with a normal Debian/GNOME install.
  4. Two computers: adding a friend by QR code, chatting over the real
     Tor network, the "Not delivered yet" note.
  5. An organization computer: the "Audit log readers" card.
- **Open for you:** the "Please check" lists in the Milestone 18 and 19
  write-ups, the "your call" rows in `known-gaps.md`, E1 and E2 in
  `open-questions.md`, and the blueprint's undesigned topics (desktop
  widgets; an update system that can be undone).

## Earlier
- Top bar network icon: Wi-Fi icon on Wi-Fi, cable icon only on a real
  cable, crossed-out Wi-Fi icon with no connection. Wi-Fi is the default
  for any other connection type. Screenshot: `screenshots/top-bar/network-icons.png`.
- Battery: the plug stays (it only shows on computers without a battery).

## Open questions for you
(Answered in D60: Flathub icons are a choice in Appearance Studio, done;
the window switcher opens with Super+M, done; roles are Admin and User,
done in Milestone 19.)

## Hardening answers already given (D50, D51)
- Fingerprint works as the admin password on personal computers; organization
  computers need the password for admin prompts.
- Restarts after updates: always ask.
- Firewall: best practices (details in D50 for you to check).
- Disk encryption is a choice in the installer; unlocking uses the chip + a
  short PIN (D51).
- First account on a home computer is the admin (D51).
- Fingerprint setup: in first-start setup and Settings → Account (D51).
- Ready to build Milestone 16.
- D51: encryption is a choice at install, unlocked by security chip + short
  PIN; first account on a home computer is admin; fingerprint setup in
  first-start setup and Settings → Account.
- Milestone 16 is ready to build.

## Contacts and roles (D52)
- Roles for people are given in the Contacts app, on home and organization
  networks. Decided and built in Milestone 19 (D60–D62): Admin and User,
  organizations only.

## New look (D53)
- Whole-system themes, window gaps + thin accent border, matched
  wallpapers, soft colourful "anime palette" feel. DO NOT touch the top bar or any top bar design
  ("Those are perfect").
  Open questions are listed at the end of D53.
- Palettes: five from you, in `architecture/palettes-d54.md` (D54).
- Names Ember, Dusk, Mist (light), Cipher, Jade; old themes stay; top bar
  follows the theme, with an Appearance Studio choice for its own colour (D55).

## Milestone 16 progress (see architecture/milestone-16.md)
- Milestone 16 is finished (milestones/milestone-16.md). Only the
  fingerprint reader is untested (needs real hardware).

## Milestone 17 progress (architecture/milestone-17.md)
- Milestone 17 is finished (milestones/milestone-17.md). Two test
  computers created a network, joined with a code, added each other,
  chatted both ways, used a room with an invitation, and blocking worked.
- Decisions: D57 (home chat, contacts with requests, rooms with
  invitations), D58 (home network only; work chat later via the
  organization's Matrix server).
- The cloud computer may be reset: the Debian build folder (/opt/mbuild) is
  rebuilt with debootstrap, apt packages (see below), and Rust copied from
  the host (rustup's website is blocked by the network filter).
  Build-folder packages: build-essential pkg-config live-build apt-utils
  libxkbcommon-dev libwayland-dev libinput-dev libudev-dev libseat-dev
  libgbm-dev libegl-dev libgles-dev libdrm-dev libpam0g-dev
  libfontconfig-dev libfreetype-dev libdbus-1-dev libclang-dev clang
  libdisplay-info-dev git. Host: debootstrap qemu-system-x86 qemu-utils
  ovmf swtpm swtpm-tools python3-pil.

## New look (architecture/new-look.md)
- Done (its ISO was deleted at your request; the Milestone 18 ISOs include it): five themes, matched wallpapers,
  terminal colours, gaps for snapped windows; starts in BIOS, UEFI and
  Secure Boot.
- Mist's top bar stays pale (D59).

## Milestone 18 progress (architecture/milestone-18.md)
- Milestone 18 is finished (milestones/milestone-18.md): work chat on
  organization computers through the organization's own Matrix server.
- Test server: Tuwunel (Rust Matrix server, Apache-2.0), built from source
  in /opt/mbuild/root/opt/tuwunel (you allowed it); settings and the
  account script in /opt/mbuild/root/opt/worktest (start it with
  `tuwunel -c /opt/worktest/tuwunel.toml` inside the build folder).
  Test accounts adapark / benortiz, password test-password.
- Live check: `WORKCHAT_SERVER=http://127.0.0.1:8008 cargo test -p
  meridian-workchat --test live -- --ignored` (needs fresh accounts ada/ben).
- After the milestone (your requests): no name in the sidebar corner;
  "+ New room" only when expanded; key backup with a recovery key, shown
  until "I've saved it"; asked for on a new computer (card in the sidebar
  until entered). Newest ISO: out/milestone-18-keybackup/ (SHA-256
  5a551f29…, Secure Boot checked). out/milestone-18-final/ kept.
- Test accounts added: dana, erin, fay (password test-password).
- Open questions:
  1. The "please check" list in the write-up.
- Done since (your answers): "make a new key" for a lost recovery key;
  Expand always shows in the panel. Same-name accounts: not needed (you).

## Notes for testing in a virtual machine
- Start test machines with `CPU=Nehalem VGA=virtio`; other settings make
  the software graphics driver crash in the test machine (not a Meridian bug).
