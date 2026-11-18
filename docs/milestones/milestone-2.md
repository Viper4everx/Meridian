# Milestone 2 write-up: Compositor and session

Date: 2026-11-17, updated 2026-11-18. ISO: `distro-name-20261118-milestone-2-amd64.iso`, 0.84 GB.
SHA-256: `afbcbf9e5145057bcd8fb2f1734dffeb4ad51deada569796d1c6b66429b56a9e`.

## What this ISO is, honestly

The temporary window manager from Milestone 1 is gone. Everything you see
after starting is now ours: Meridian's own compositor (the program that draws
the screen and manages windows), our sign-in screen, our lock screen and our
administrator password prompt, all written in Rust.

It is still an early desktop. There is **no top bar, no app drawer and no
apps of ours yet**. To get a window to play with, tap Super: a Terminal
opens (a stand-in until the drawer arrives in Milestone 5). Open more
Terminals the same way.

## What works

- **Real windows** with our title bar (title, maximize and close buttons),
  6 px rounded corners on the frame, a soft shadow, and the accent-color outline on the
  focused window. Unfocused windows get a dimmer title.
- **Moving and resizing** by dragging the title bar and the window edges.
  Windows never get smaller than 240 × 140 and never get lost off-screen.
- **Snapping:** drag a window against the left or right edge to fill that
  half; against the top to fill the screen. A see-through preview shows where
  it will land before you let go. Dragging a snapped window away restores its
  size.
- **Maximize:** double-click the title bar, the maximize button, or Super+Up;
  the same again restores.
- **Three desktops:** Ctrl+Alt+Right and Ctrl+Alt+Left, or a three-finger
  swipe on the touchpad. Super+Left/Right snap to a half, Super+Up maximizes, Super+Down restores,
  Alt+F4 closes.
- **Super key:** a quick tap (under 0.6 seconds, no other key) is told apart
  from Super used with another key.
- **Sign-in screen** (installed systems): your name, a password field ready
  for typing, a clear message on a wrong password, and Restart / Shut down
  buttons.
- **Lock screen:** Super+L, or by itself after 5 minutes without activity.
  IT policy files can shorten that time but not lengthen it. The compositor
  is built so that if the lock screen program crashes, the screen stays
  covered and the program restarts (not yet forced to happen in a test).
- **Locks before sleep and when the lid closes** (added 2026-11-18, your
  answer): on battery and on mains power, the screen is covered before the
  computer sleeps, and the lock screen is waiting when it wakes. Closing the
  lid locks even if the computer stays awake (for example with an external
  monitor). The live session is the exception, as before.
- **Administrator password prompt:** when an app needs administrator rights
  it shows our dialog (what is being asked, password, Cancel / Allow; Escape
  cancels).
- **Session start-up through systemd**, so a crashing helper is restarted
  and signing out cleans everything up. Signing out returns to the sign-in
  screen; signing in again works.
- **Live mode** signs in by itself as before. The installer still starts by
  itself from the boot menu's "Install" entry, now inside Meridian.
- Legacy BIOS, UEFI and UEFI with Secure Boot all start. Nothing unsigned is
  used.

## What changed while testing today

Testing the finished ISO found two problems with the administrator password
prompt, both fixed and re-tested on an installed system (details in
`docs/testing.md`, Milestone 2, fixes 1 and 2). In short: systemd starts the
desktop's programs in a separate background session, and the prompt now
registers for that session, which is where app requests come from.

## What does not exist yet

See `docs/known-gaps.md`, Milestone 2 table. The main ones:

- Tapping Super opens a Terminal instead of the All apps drawer (Milestone 5).
- No top bar, so no clock, no desktop numbers, and no sign-out button
  (Milestone 4).
- No minimize button; minimized windows return with the window switcher
  (Milestone 7).
- In live mode, the installer and saved-changes helper are reached through the
  boot menu or the Terminal (`sudo -E calamares`,
  `sudo live-persistence-setup`) until the top bar's live notice exists.
- Fonts, exact colors and layout still wait for the prototype.

## Waiting for your answer

1. Everything still open from Milestone 1: the prototype file
   (`test-desktop.html`), a GitHub repository to push to, and the questions
   in `docs/open-questions.md`.

## Your turn: hardware testing

Please run the Milestone 2 checklist at the end of `docs/testing.md` on the
spare computer and the ThinkPad. The most important things to try on real
hardware: dragging windows (is it smooth?), the three-finger swipe, an
external monitor, and closing and opening the lid (it must show the lock
screen, never your desktop, on battery and on mains power).
