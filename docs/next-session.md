# Where we left off (2026-12-06)

Everything below is saved on GitHub (branch `main`).

**Newest ISO (the only one kept):** `out/d75d/amana-20261206-milestone-19-amd64.iso`,
SHA-256 `ff6c7cacee989b5e30fb2dd88608abd304929a3bbd49a229b6231e0f6968dee6`.
It has everything below. All older ISO folders were deleted at your request,
so the ISO folders named further down no longer exist.

## Last finished
- **Milestone 19 (roles: Admin and User) is finished.** Write-up:
  `milestones/milestone-19.md`; ISO in `out/milestone-19-final/`.
- After it (D63, your answers): Contacts at work is a directory of
  everyone; only an Admin removes someone; everyone chooses their own
  wallpaper. Tested on two test computers.
- Third-party apps (D64): three more portals (light/dark and accent,
  Flatpak notifications, opening links and files), apps keep their own
  window buttons, and files drag out of Nexus. Tested with Text Editor,
  Kate, Obsidian and xterm (`testing.md`, Third-party apps). ISO in
  `out/messages-off/` (the older ISO was deleted). Remaining gaps in `known-gaps.md`.
- App drawer new look (D65): one A–Z list, names only, square.
  Tested on a test computer; in the ISO in `out/messages-off/`.
- Battery menu (D66): statistics tiles; actions as circles, top right.
  Tested on a test computer; in the ISO in `out/messages-off/`.
- Messages can be turned off (D67): Appearance Studio, Top bar. Off hides
  the icon and badge, the shortcut (Ctrl+Alt+M) does nothing, and the
  Messages window and drop-down don't open. Tested on the new ISO in
  `out/messages-off/`, which also has D65 and D66. Not seen yet: the
  hidden Message buttons in Contacts (needs a home network with a
  contact).
- Drivers and app compatibility (D68, your answers): more graphics,
  sound, Wi-Fi/Bluetooth and font packages; printing with no printer
  page; screen sharing with a "Share your screen" window; the camera
  question; NVIDIA's own driver as a choice in Settings → About (IT
  decides at work). Tested on a test computer (`testing.md`, Drivers);
  sharing needed two fixes found in that test. Not testable here: a
  real NVIDIA card, camera and printer (`known-gaps.md`). ISO with
  everything above in `out/hardened/` (see D70 below).
- Sharing label and activity log (D69, your answers): a pill under the
  top bar while an app sees the screen, with Stop; start and stop in the
  activity log on organization computers. Tested on a test computer
  (`testing.md`). In the ISO in `out/hardened/` (the older ISOs were
  deleted).
- Fewer app crashes (D70, your answer "do 1 and 3"): compressed memory
  (zram) and AppImage support. Tested (`testing.md`). ISO with D68 to
  D70: `out/hardened/` (has D71 too).
- Security holes plugged (D71, your answer "fix all"): rpcbind off,
  apps can't read each other's memory, kernel addresses hidden, network
  redirects ignored, the stand-in log server only on organization
  computers. Tested (`testing.md`). ISO: `out/hardened/`.
- Last hardening gaps (D72, your answer "fix all"): Syslog over TLS to
  the log server; USB rule and Bluetooth limit for the whole computer;
  terminal recording can't be switched off; opened files recorded with
  their name; Meridian's keyring (oo7, Rust); ClamAV checks downloads and
  USB sticks; no Debian welcome text; full screen at start. Tested
  (`testing.md`).
- Keyring password window and round Restart / Shut down buttons on the
  sign-in screen (D73, your request). Tested (`testing.md`). ISO with
  everything: `out/keyring-window/` (deleted since). Top bar icon spacing:
  done, about 12 pixels like GNOME and Windows (your decision, D73).
- D74 (your answers): Remove asks "Are you sure?" first; Cut / Copy /
  Paste use the terminal's own keys in a terminal; the "Open with" window
  when several apps can open something; Chinese, Japanese and Korean
  fonts; Settings → Account → People on this computer. Tested
  (`testing.md`).
- D75 (your answers): chatting with people anywhere, peer to peer over
  Tor (built in, no server). Each person has a friend code in Contacts;
  adding by code is only in Contacts; rooms are invite-only. The expanded
  Messages window has a menu under its title bar (New room, New category);
  categories can hold a person in several, and be renamed or deleted. A
  wrong code says "Incorrect friend code, try again". Tested on two test
  computers (`testing.md`). Not tried yet: the real Tor network (needs two
  computers on the internet; my build machine can't reach Tor).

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

## Next in the plan
- Every milestone in the plan is built (1–19 and the visual pass), and
  the work after it (D63–D75).
- Tests on your own hardware: Tor chat between two computers on the
  internet (most important), fingerprint reader, touchpad, NVIDIA card,
  camera, printer, speed with a graphics card.
- Open for you: the "Please check" lists in the Milestone 18 and 19
  write-ups, the "your call" rows in `known-gaps.md`, E1 (one hint-text
  colour pair at 4.42:1) and E2 (hardware makers' firmware) in
  `open-questions.md`.
- Suggestion waiting for your answer: a QR code for friend codes.

## Notes for testing in a virtual machine
- Start test machines with `CPU=Nehalem VGA=virtio`; other settings make
  the software graphics driver crash in the test machine (not a Meridian bug).
