# Milestone 1 write-up: Foundation

Date: 2026-11-17. ISO: `distro-name-20261117-milestone-1-amd64.iso`, 0.84 GB.

## What this ISO is, honestly

It is close to plain Debian 13 with our colors, wallpaper, name, boot menu and
installer. **There is no Meridian desktop yet.** The compositor, top bar, app
drawer and every Meridian app arrive from Milestone 2 onward. What you see
after starting is the grey wallpaper and a small right-click menu from a
temporary stand-in window manager (labwc), which is removed in Milestone 2.

Live mode from a USB stick runs slower than an installed system, especially on
cheap sticks. Do not judge speed from it.

## What works

- **One ISO file** that starts in a virtual machine, from a DVD, and from a
  USB stick, on both old (legacy BIOS) and new (UEFI) computers.
- **Secure Boot** works switched on, using Debian's signed boot chain. Nothing
  unsigned is used.
- **Boot menu** with the distro name, our colors, and the four choices from the
  blueprint: Try without installing (starts by itself after 8 seconds),
  Install, Try with saved changes, Safe graphics.
- **Boot splash** with the distro name on Meridian's dark base color. On an
  installed computer it also shows start-up messages.
- **Live mode** signs in automatically as the demo user Amina and never
  touches the computer's own disk.
- **Saved changes:** right-click → "Set up saved changes" adds a storage area
  to the stick (after showing exactly what it will do and asking for a typed
  "yes"). Files then survive restarts when starting with "Try with saved
  changes".
- **Installer** with our name, colors and wallpaper. Full-disk encryption is
  ticked by default, and installation asks for confirmation before erasing.
  The installed system has no demo user, no installer and no live-only menu
  entries.
- **The distro name lives in one file.** `image/branding.toml` feeds the boot
  menu, boot splash, installer, `/etc/os-release`, the computer's network
  name, the ISO's volume label and file name. `cargo xtask check` fails if
  any template spells the name out.
- **Design tokens** (`theme/tokens.toml`) drive every color in this ISO. The
  wallpaper and boot-menu pictures are generated from them. Loading the file
  refuses duplicate app colors and text that is too faint.
- **Default and IT policy files** for everything the blueprint lists as
  Managed, in `system/`. Nothing reads them until Milestone 3.
- **Documentation:** `docs/usb.md` (USB sticks from Fedora and macOS, ThinkPad
  boot menu, Secure Boot, checksums, persistence, troubleshooting),
  `docs/build.md`, `docs/vm.md`, `docs/it-policy.md`.

## What does not exist yet

See `docs/known-gaps.md` for the full list. In short:

- No Meridian desktop, apps, icons, or fonts (fonts and icons wait for the
  prototype).
- No live-session notice with an Install shortcut (question A9).
- No demo files or conversations for Amina (they must match the prototype).
- The installed system signs in at a text prompt (Meridian's greeter is
  Milestone 2).
- No TPM unlock or fingerprint yet (Milestone 15).

## Rust in this milestone

Three small crates, all passing `cargo clippy -- -D warnings` with no
warnings and 40 tests:

| Crate | What it does | Tests |
| :-- | :-- | :-- |
| `meridian-config` | Reads and checks the branding file and design tokens | 16 |
| `xtask` | Build helper: fills templates, draws pictures, runs live-build, names the ISO, writes the checksum | 13 |
| `live-tools` | The "Set up saved changes" helper | 11 |

The types and why they look the way they do are in
`docs/architecture/milestone-1.md`.

## Testing

All virtual machine tests pass; details, the bugs found along the way and how
they were fixed, and **your hardware checklist** are in `docs/testing.md`.
Screenshots are in `docs/screenshots/milestone-1/`.

Not checked against the prototype, because the prototype has not arrived.

## Before Milestone 2

I need from you:

1. **The prototype** (`test-desktop.html`).
2. **Your toolkit choice:** iced (my recommendation) or Slint, or approval for
   the two-day trial. See `docs/decisions.md`, D1.
3. **Results from real hardware** using the checklist in `docs/testing.md`.
4. Answers to the open questions you can settle now, especially E1 (one
   color pair fails the contrast rule) and E2 (firmware that is not open
   source). See `docs/open-questions.md`.
