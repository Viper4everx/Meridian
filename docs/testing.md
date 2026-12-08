# Test results

Every milestone is tested in this order (blueprint section 2c):

1. Virtual machine, UEFI and legacy BIOS (and Secure Boot).
2. USB stick on a spare computer, live mode.
3. Lenovo ThinkPad (the target hardware).
4. Installer, only on a computer whose disk can be erased.

Steps 2 to 4 need real hardware, so they are done by you. Fill in the
checklist at the bottom of each milestone and I will fix what fails.

---

## Milestone 1: Foundation

ISO: `distro-name-20261117-milestone-1-amd64.iso` (0.84 GB).
SHA-256 of the final build:
`97da39e3416944125429c2c078a8a179d14cbcf7797b6e8bf6ed42cb4f8ca0e4`
(also in the `.sha256` file beside it).

The tests below ran on the builds made during the day. The final build adds
only fix 10 (installer background), which changes one installer file.

### 1. Virtual machine tests (done by me, 2026-11-17)

Run in QEMU 8.2 with software emulation (no hardware acceleration was
available), 4 processors, 4 GB of memory, 1280×800 screen. Firmware: SeaBIOS
for legacy BIOS; OVMF (edk2) for UEFI, with Microsoft's keys enrolled for the
Secure Boot runs.

| Test | BIOS | UEFI | UEFI + Secure Boot | Screenshot |
| :-- | :-- | :-- | :-- | :-- |
| Boot menu shows the distro name and four choices | ✅ | ✅ | ✅ | `01-boot-menu.png` |
| "Try without installing" starts by itself after the countdown | ✅ | ✅ | ✅ | |
| Boot splash shows the distro name | ✅ | ✅ | ✅ | `02-boot-splash.png` |
| Live session signs in as the demo user with no password | ✅ | ✅ | ✅ | `03-live-desktop.png` |
| Grey wallpaper, lighter in the middle | ✅ | ✅ | ✅ | |
| Right-click menu offers Install and Set up saved changes | ✅ | ✅ | ✅ | `04-live-menu.png` |
| Secure Boot is really on inside the system (`mokutil --sb-state`) | | | ✅ | |
| System reports its name as "Distro Name" (`/etc/os-release`) | ✅ | ✅ | ✅ | |
| "Install" in the boot menu opens the installer by itself | | | ✅ | |
| Started from a USB stick (simulated) | | ✅ | | |
| Set up saved changes, then a file survives a restart | | ✅ | | `05`, `06`, `07` |
| Full install with disk encryption | ✅ | | ✅ | `08` to `12`, `17` |
| Installed system starts and unlocks | ✅ | | ✅ | `13`, `14`, `18`, `19` |
| Installed system has no demo user, installer or live-only menu | | | ✅ | `16` |

Screenshots are in `docs/screenshots/milestone-1/`.

**Install test in detail (UEFI + Secure Boot, empty 20 GB disk):**

- Location, keyboard: defaults (American English, US keyboard).
- Disk: "Erase disk". **"Encrypt system" was already ticked**; both the system
  and the swap partitions became encrypted (LUKS).
- The summary page names the disk (`/dev/vda`) and its size (20 GiB) and says
  it will be erased. Clicking Install asks "Continue with Installation? …
  You will not be able to undo these changes" with Install Now / Go Back.
- The installed system started through Debian's signed boot chain
  (`shimx64.efi`) with Secure Boot on, asked for the disk passphrase once, and
  showed the boot splash, then the sign-in prompt.

**Legacy BIOS install (empty 20 GB disk):** same steps. The installer
offered encryption ticked by default and put the boot loader in the disk's
Master Boot Record. The installed system asked for the disk passphrase on
GRUB's text screen, unlocked, and reached the sign-in prompt showing
"Distro Name".

**Sleep test in detail (2026-11-18).** In this emulator a virtual machine
that goes to sleep never wakes up again, whatever is installed (the log
ends at "suspend entry"; tried with two firmware types and two graphics
cards). So two checks were made instead:

1. Real sleep: the system log shows Meridian's "computer is about to sleep"
   and "locking the screen" first, and the computer going to sleep about
   1 second later.
2. The kernel's test mode (`echo freezer > /sys/power/pm_test`), which goes
   through the whole going-to-sleep sequence, pauses 5 seconds and wakes up.
   Screenshots every 1.5 seconds: the Terminal disappeared at once (only the
   wallpaper showed during the pause), the lock screen was there on waking,
   and the password unlocked it.

Closing the lid could not be tried: the virtual machine has no lid. It uses
the same lock path as sleep, and logind's lid messages were checked in
systemd's source code.

### Problems found and fixed during these tests

| # | Problem | Cause | Fixed by |
| :-- | :-- | :-- | :-- |
| 1 | ISO build stopped at the last step | A Debian helper package (`apt-utils`) was missing on the build machine | Added to `docs/build.md` and to the build tool's check |
| 2 | ISO build stopped copying installer packages | The BIOS and UEFI boot loader packages cannot be listed together | Split into two lists |
| 3 | System still called itself "Debian" | live-build replaces the name file late in the build | The build now puts our name file back |
| 4 | A black box covered the wallpaper while starting | The boot menu's text area was only part of the screen | Text area now fills the screen |
| 5 | "Set up saved changes" said "not started from a USB stick" | The stick is used whole, not by partition, so the helper looked in the wrong place | Helper now recognises both |
| 6 | Saved changes were not kept | Linux will not open part of a stick that is running the system | "Try with saved changes" now loads the system into memory first; the helper formats through a loop device |
| 7 | Helper failed: "Failed to add #4 partition" | Wrong partition type code for this kind of partition table | Uses `linux`; covered by a test |
| 8 | Installer refused every password ("error loading dictionary") | The password checker's word list was missing | Added `cracklib-runtime` |
| 9 | Installer partly in default colors; partition named "Debian" | The stylesheet alone did not reach every part | Qt color scheme from our tokens; partition and menu entries now use the distro name |
| 10 | White frame around the installer's progress message | Slideshow background was the default white | Background now fills the area. **Not yet re-checked on screen** |

### Not tested yet

- Persistence on a real USB stick (only a simulated one).
- "Safe graphics" (it only adds a start-up option; needs a computer with
  display problems to be meaningful).
- Any real hardware.
- Light theme, right-to-left languages, minimum window sizes and the icon
  sheet: Milestone 1 has no Meridian windows or icons yet.

### 2 to 4. Your hardware checklist

Please copy this, fill it in, and send it back (or edit this file).

```
Computer model:
USB stick (brand, size, USB 2 or 3):
Written with (Fedora Media Writer / Disks / dd / balenaEtcher):
Checksum OK (yes/no):

Spare computer, live mode
  Boot menu appears with the name and four choices:
  Try without installing reaches the grey desktop:
  Secure Boot on or off in setup:

ThinkPad, live mode
  Model:
  Secure Boot on:            reaches the desktop (yes/no):
  Wi-Fi works (Terminal from the right-click menu, then: nmcli device wifi list):
  Sound (not testable yet: no sound controls until Milestone 9):
  Brightness keys change brightness:
  Touchpad moves the pointer:
  Suspend (close the lid) and resume:
  External monitor shows a picture:
  Fingerprint (not testable yet: Milestone 15):

Saved changes (on the USB stick)
  Set up saved changes finished with "Done":
  After restart with "Try with saved changes", a file you made is still there:

Installer (ONLY on a computer whose disk may be erased)
  Installed with encryption:
  Restarted, asked for the passphrase, reached the sign-in prompt:

Anything else that looked wrong:
```

---

## Milestone 2: Compositor and session

ISO: `distro-name-20261118-milestone-2-amd64.iso` (0.84 GB).
SHA-256 of the final build:
`afbcbf9e5145057bcd8fb2f1734dffeb4ad51deada569796d1c6b66429b56a9e`
(also in the `.sha256` file beside it).

The install and sign-in tests ran on an earlier build with the corrected
password prompt copied in (fix 2), and the sleep tests with the new
compositor copied in. The final build (2026-11-18) contains both and was
started in all three firmware modes (legacy BIOS, UEFI, UEFI with Secure
Boot), each reaching Meridian with the password prompt and the sleep watch
running.

### 1. Virtual machine tests (done by me, 2026-11-17)

Same QEMU set-up as Milestone 1, with two changes (see `docs/vm.md`): the
virtual processor is "Nehalem" and the graphics card is "virtio". With QEMU's
default processor the software graphics (llvmpipe) crashed, in our compositor
and in the old stand-in alike; that is a quirk of QEMU's emulation, not of real
computers.

| Test | Result | Screenshot |
| :-- | :-- | :-- |
| Live mode signs in by itself and reaches Meridian (our wallpaper and pointer) | ✅ | `01` |
| Tapping Super opens the Terminal (temporary, until the drawer in Milestone 5) | ✅ | `02` |
| Windows get our title bar, close and maximize buttons, focus outline and shadow | ✅ | `02` |
| Dragging a window to the left edge shows a preview, letting go fills the left half | ✅ | `14`, `15` |
| Double-clicking the title bar maximizes; again restores | ✅ | `16` |
| Ctrl+Alt+Right shows the next desktop (empty), Ctrl+Alt+Left comes back | ✅ | `17` |
| Making a window smaller than 240 × 140 stops at that size | ✅ | |
| "Install" in the boot menu opens the installer by itself, inside Meridian | ✅ | `03` |
| Installer's "are you sure?" box appears on top of the installer | ✅ | `04` |
| Full install (UEFI + Secure Boot, encrypted, 20 GB disk) | ✅ | `05`, `06` |
| Installed system shows our sign-in screen with the person's name | ✅ | `07` |
| Wrong password: "That password is not right. Please try again." | ✅ | `08` |
| Right password: Meridian starts | ✅ | `09` |
| An app asking for administrator rights gets our password prompt (`pkexec`) | ✅ after fix 2 | `10`, `11` |
| Wrong administrator password: message, prompt stays; Cancel and Escape close it | ✅ | `18` |
| Super+L locks; the lock screen shows the local time; the password unlocks | ✅ | `12`, `13` |
| Signing out returns to the sign-in screen; signing in again works | ✅ | |
| "Shut down" on the sign-in screen turns the computer off | ✅ | |
| Live mode does not lock (the demo password is unknown to visitors) | ✅ | |
| Locks by itself after inactivity; an IT policy file of 1 minute overrode the 5-minute default | ✅ | |
| Going to sleep (`systemctl suspend`): the screen is covered at once, sleep waits for it (about 1 second), then the computer sleeps | ✅ (added 2026-11-18) | `19` |
| Waking up: the lock screen is shown; the password unlocks | ✅ with the kernel's sleep test mode, see below | `20` |
| Final ISO: live session with Meridian and the password prompt running, legacy BIOS | ✅ | |
| Final ISO: the same, UEFI with Secure Boot on (`mokutil --sb-state`) | ✅ | |

Screenshots are in `docs/screenshots/milestone-2/`. Screenshots `14` to `18`
come from testing the compositor on its own earlier in the day; the rest from
the ISO.

### Problems found and fixed during these tests

| # | Problem | Cause | Fixed by |
| :-- | :-- | :-- | :-- |
| 1 | The administrator password prompt restarted every 2 seconds, forever | systemd runs the person's background programs in a separate "manager" session; polkit refused a prompt registered for the sign-in session | Prompt now asks the sign-in manager (logind) which session it is really in; restarts are capped at 5 a minute |
| 2 | After fix 1, `pkexec` still asked for the password in the Terminal | Registering by process number made polkit treat the prompt as private to itself | Registers by session number instead. Checked on the installed system |
| 3 | The wallpaper showed a dark disc in the middle | The graphics card's low-precision maths overflowed | Higher precision, smaller numbers |
| 4 | Title text crashed the compositor | A bug in the newest version of the text library | Older, stable version; our own "…" shortening |
| 5 | Password screens: no typing cursor until clicked; shadow drawn over the card; Escape did nothing | Toolkit defaults | Field gets focus at once; shadow removed; Escape handled |

M1's open item "white frame around the installer's progress message" is now
checked: it is gone (screenshot `05`).

### Not tested yet

- Real hardware, including real graphics cards (the VM uses software drawing).
- Three-finger swipes (QEMU has no touchpad).
- Two monitors.
- Sleep with a real wake-up, and closing a real lid (no lid and no working
  wake-up in the emulator).
- Legacy BIOS and plain UEFI full installs of this ISO (the Milestone 1
  installs in those modes used the same installer; this milestone changes only
  what happens after sign-in). The live session was checked in both modes.

### 2 to 4. Your hardware checklist

```
Computer model:
USB stick and how it was written:

Live mode (spare computer and ThinkPad)
  Reaches the grey desktop with a pointer:
  Tap Super: a Terminal window opens:
  Drag the window by its title bar; it follows smoothly (yes / jerky):
  Drag it to the left screen edge: preview, then fills the left half:
  Double-click the title bar: fills the screen; again: back:
  Ctrl+Alt+Right / Ctrl+Alt+Left switch desktops:
  Three-finger swipe left / right on the touchpad switches desktops:
  Three-finger swipe up arranges the windows into tiles (Milestone 14, D45):
  Three-finger swipe down minimizes all windows; swipe up brings them back:
  Settings → Mouse & touchpad: tap to click off/on, natural scrolling,
    pointer speed slider all take effect at once:
  External monitor: windows can be dragged onto it:

Installed (ONLY on a computer whose disk may be erased)
  Sign-in screen appears after the disk passphrase:
  Wrong password gives a message; right one signs in:
  In the Terminal: pkexec true  -> our password prompt appears:
  Super+L locks; password unlocks:
  Leave it alone for 5 minutes: it locks by itself:
  Close the lid, wait 10 seconds, open it: the lock screen is showing,
  never your desktop, and the password unlocks:
  Same on battery (unplugged):
  With an external monitor attached, close the lid: the screen locks:
  There is no Sleep button yet. In the Terminal: systemctl suspend,
  then press the power button to wake: lock screen first:

Anything else that looked wrong:
```

---

## Milestone 3: Audit logging foundation

ISO: `distro-name-20261118-milestone-3-amd64.iso`. SHA-256: in the `.sha256`
file beside it and in `milestones/milestone-3.md`.

### 1. Virtual machine tests (done by me, 2026-11-18)

Same set-up as Milestone 2. One full install, UEFI with Secure Boot,
choosing **Organization use**, then the tests below on the installed system.
They ran on the build before the final one, with the daemon fixes (2 and 3
below) copied in; the final build contains them.

| Test | Result | Screenshot |
| :-- | :-- | :-- |
| The installer lists a "Purpose" step after Users | ✅ | `01` |
| The Purpose page explains both choices; Personal use is pre-selected | ✅ | `02` |
| The choice is saved: `/etc/meridian/purpose.toml` says organization | ✅ | `03` |
| Recorded: sign-in, app opened, desktop switches, maximize, restore, two setting changes, administrator password accepted, log viewed | ✅ | `05` |
| Reading the log asks for the administrator password, with our message | ✅ | `04` |
| The log folder cannot be read without administrator rights | ✅ | |
| Every record reached the stand-in central server ("not yet confirmed: 0") | ✅ | `03` |
| Untouched log: "intact" | ✅ | |
| One word changed in the log file as administrator: "ALTERED at record 2: its contents were changed"; the server's copy still has the original | ✅ | `06` |
| Changing the purpose asks for the administrator password | ✅ | `07` |
| After switching to personal: the last record ("purpose changed") reached the server, and locking, unlocking and switching desktops add nothing | ✅ after fix 3 | `08` |
| Final ISO, live mode, in legacy BIOS, UEFI and UEFI with Secure Boot: Meridian, the password prompt and the audit service run; purpose is personal; the log folder is closed to the demo user | ✅ | |

Screenshots are in `docs/screenshots/milestone-3/`.

### Problems found and fixed during these tests

| # | Problem | Fixed by |
| :-- | :-- | :-- |
| 1 | The Purpose page said "Package Selection" with a stock package picture, and offered an "introduction" line that could itself be selected | Our wording and picture; Personal use pre-selected (the blueprint's default, and the choice that records nothing) |
| 2 | Desktop numbers in the log were one too high | Corrected |
| 3 | The record saying the computer switched to personal never reached the server | The daemon keeps sending until the server has every record |
| 4 | A new window could open partly below the screen (seen while testing; Milestone 2 code) | Windows open entirely on screen, and stay there when the app makes them bigger; tests added |

### Not tested yet

- Legacy BIOS and plain UEFI installs of this ISO.
- Retention removing year-old records (unit-tested; needs a clock moved forward).
- A server that is down for a while, then comes back (unit-tested; not in the VM).

### 2 to 4. Your hardware checklist

```
Installer (ONLY on a computer whose disk may be erased)
  The Purpose page appears after Users and reads clearly:
  Chose: personal / organization
  After installing, in the Terminal: meridianctl status
    shows the purpose you chose:

Organization install only
  meridianctl log  (asks for your password) lists your sign-in:
  meridianctl verify says "intact":

Anything else that looked wrong:
```

---

## Milestone 4: Top bar

ISO: `distro-name-20261118-milestone-4-amd64.iso`. SHA-256: in the `.sha256`
file beside it and in `milestones/milestone-4.md`.

### 1. Virtual machine tests (done by me, 2026-11-18)

Live mode, same set-up as before, with a virtual sound card added.

| Test | Result | Screenshot |
| :-- | :-- | :-- |
| The bar appears by itself: translucent, 32 px, pills left, nothing in the center, tools and status right | ✅ | `01` |
| See-through: the bar's colour is its dark tint mixed with the wallpaper, not solid black | ✅ (measured) | `01` |
| Volume symbol appears with a sound card; network shows the cable symbol; no battery symbol (the VM has none) | ✅ | `01` |
| Clock shows weekday, day, month and time, and moves on with the minute | ✅ | |
| A maximized window stops below the bar | ✅ | `02` |
| Clicking pill 2 shows desktop 2; Ctrl+Alt+Right and Left move the white pill; clicking pill 1 brings the windows back | ✅ | `03` |
| A window arriving on desktop 3 (signal sent by hand) makes pill 3 pulse once | ✅ | `05` |
| Arabic (right-to-left): the bar mirrors | ✅ | `05` |
| Live card appears bottom-right; Install opens the installer and the card closes | ✅ | `01`, `04` |
| Icon sheet: every symbol at 16, 24, 32, 48 px, on dark and light | ✅ | `06` |
| Legacy BIOS and UEFI with Secure Boot (`mokutil`: enabled): bar, compositor and password prompt running | ✅ | |

### Not tested yet

- Wi-Fi signal and battery on real hardware (the VM has neither).
- Close on the live card (same code path as Install, without starting it).
- Two monitors.

### 2 to 4. Your hardware checklist

```
Live mode, ThinkPad
  The bar is translucent; the wallpaper shows faintly through it:
  Wi-Fi symbol shows signal arcs; unplug Wi-Fi (airplane key): crossed symbol:
  Battery symbol and percentage match the battery; plug in: bolt appears:
  Volume keys change the speaker waves within 2 seconds; mute: crossed:
  Clicking pills switches desktops:
  The live card's Install button opens the installer:

Anything else that looked wrong:
```

---

## Milestone 5: All apps drawer

ISO: `distro-name-20261118-milestone-5-amd64.iso` (1.24 GB, larger because
of the apps). SHA-256: in the `.sha256` file and `milestones/milestone-5.md`.

### 1. Virtual machine tests (done by me, 2026-11-18)

Live mode, UEFI, same set-up as before.

| Test | Result | Screenshot |
| :-- | :-- | :-- |
| Tapping Super opens the drawer: centred, dimmed background, top bar visible, accent outline, categories in order, search at the bottom | ✅ | `01` |
| Tapping Super again, Escape, or clicking beside it closes it | ✅ | |
| Up and Down move the highlight (stronger background and 2 px accent bar); Enter opens | ✅ | `02` |
| Typing filters at once; a typo ("brvae") still finds Brave; Enter opens the first result | ✅ | `03` |
| Right-click → Open on desktop → Desktop 2: Mail opens on desktop 2, desktop 1 stays empty | ✅ after fix 3 | `04` |
| Every app opens: Brave, Mail, VLC, PDF Reader, Task Manager, Terminal | ✅ after fixes 4 and 5 | `05` |
| PDF Reader and Task Manager (Qt 6), VLC (Qt 5) and its menus in Meridian's dark colours | ✅ | `05`, `06` |
| Brave shows only Meridian's title bar | ✅ after fix 6 | `05` |
| Installer and helper entries are not listed | ✅ after fix 1 | `01` |
| Arabic (right-to-left): the drawer mirrors | ✅ | `07` |
| Battery indicator (a plug here: no battery) opens the menu under it; live mode offers Restart and Shut down only | ✅ | `08` |
| Tile sheet: every tile at 16 to 64 px on dark and light | ✅ | `09` |
| Shut down from the battery menu turns the computer off | ✅ | |
| Final ISO in legacy BIOS, UEFI, and UEFI with Secure Boot (`mokutil`: enabled): desktop with bar, drawer opens VLC (X11), compositor, bar and password prompt running, XWayland running | ✅ | `10` |

### Problems found and fixed during these tests

| # | Problem | Fixed by |
| :-- | :-- | :-- |
| 1 | The installer's own "Install Debian" entry was listed | Hidden |
| 2 | Rows: the tile and name sat at the top of the row | Centred |
| 3 | "Open on desktop" put Mail on the current desktop: under emulation it took longer than 15 seconds to open | The compositor now matches the window to the app's own process, and waits up to 60 seconds |
| 4 | VLC never opened: VLC 3 needs X11 | XWayland added (your answer, decision D22) |
| 5 | VLC's disc entries ("Open DVD") could be picked instead of VLC itself | Ignored |
| 6 | Brave and Thunderbird showed two sets of window buttons | Brave: told to use the system title bar. Meridian now only draws its title bar for apps that agree to it, so Thunderbird keeps just its own |
| 7 | "Sign out" in live mode would lead to a password nobody knows | Hidden in live mode |
| 8 | Sometimes (2 of 4 starts under emulation) the desktop appeared without the top bar and ended after 90 seconds, back at the sign-in screen | systemd never got the compositor's "ready" message: the helper program that sent it could exit before systemd read it, and the message was then dropped. The compositor now sends it itself. Afterwards 5 sign-ins in a row and every start below came up complete. This also affected Milestones 2 to 4, more rarely |

### Not tested yet

- Lock, Sign out, Restart and Shut down on an installed system (live mode
  only offers Restart and Shut down).
- A real battery (percentage and menu on the ThinkPad).
- Playing a video in VLC, opening a PDF, sending mail (needs files and an
  account; the apps themselves are unchanged Debian/Brave builds).

### 2 to 4. Your hardware checklist

```
Live mode, ThinkPad
  Tap Super: the drawer opens quickly (how long, roughly?):
  Type "brave" and press Enter: Brave opens:
  Open each app once (Mail, VLC, PDF Reader, Task Manager, Terminal):
  Right-click an app > Open on desktop > 2: it opens on desktop 2:
  Click the battery: the menu shows Restart and Shut down:

Anything else that looked wrong:
```

## Milestone 6: Desktop surface and window styling

ISO: `distro-name-20261118-milestone-6-amd64.iso` (1.24 GB). SHA-256: in the
`.sha256` file and `milestones/milestone-6.md`.

### 1. Virtual machine tests (done by me, 2026-11-18)

Live mode, UEFI unless noted, same set-up as before. Screenshots in
`screenshots/milestone-6/`.

| Test | Result | Screenshot |
| :-- | :-- | :-- |
| Right-click on the empty desktop opens the menu at the pointer: Show Apps, divider, Cut/Copy/Paste row, Show desktop, Arrange windows, Clipboard › | ✅ | `01` |
| With no window open, Cut / Copy / Paste are greyed out and do nothing | ✅ | `01` |
| Near a screen corner the menu stays fully on screen | ✅ | `02` |
| Show Apps opens the drawer | ✅ | |
| Arrange windows: 4 Terminal windows tile into a grid, none below its minimum size | ✅ | `03` |
| Show desktop hides the windows; the item then reads "Show windows" and brings them back | ✅ | `04` |
| Send to desktop button in the middle of every Meridian title bar; its menu lists the other desktops; the window moves and that pill pulses | ✅ | `05` |
| Clipboard: the last copies, newest first, one line each with the app they came from | ✅ after fix 2 | `06` |
| Clicking an entry copies it again, shows "Copied again, ready to paste", and pasting works | ✅ | `07` |
| The submenu opens on the other side when there is no room | ✅ | `11` |
| Ctrl+Alt+V opens the clipboard list at the pointer | ✅ | `13` |
| Menu Paste into the Terminal | ✅ | |
| Menu Paste into Brave's address bar | ✅ after fix 4 | `08` |
| No Desktop folder: home holds Documents, Downloads, Music, Pictures, Videos; `XDG_DESKTOP_DIR` points to Documents | ✅ | `10`, `12` |
| Ctrl+Alt+D opens the drawer (did not work in Milestone 5) | ✅ after fix 1 | |
| VLC started right after sign-in opens (was a Milestone 5 gap) | ✅ after fix 5 | |
| VLC's first-run dialog is above VLC; clicking VLC keeps it on top; Enter answers it | ✅ after fix 6 | `09` |
| VLC gets typing with the pointer elsewhere (Ctrl+O opens its file dialog; typing fills it) | ✅ after fix 7 | `10` |
| Arabic (right-to-left): the menu mirrors (accent bar right, icon row reversed, arrow on the left pointing left) | ✅ after fix 8 | `11` |
| Final ISO in legacy BIOS, UEFI, and UEFI with Secure Boot (`mokutil`: enabled): desktop with bar, menu, XWayland running | ✅ | `01`, `12` |

### Problems found and fixed during these tests

| # | Problem | Fixed by |
| :-- | :-- | :-- |
| 1 | Ctrl+Alt+D (All apps) did nothing: the shortcut was never connected in Milestone 5 | Connected |
| 2 | The clipboard list stayed empty: the compositor read the copy before Smithay had stored it | Reads it a moment later |
| 3 | The Clipboard arrow sat right after the word, not at the end of the row | Rows use their full width |
| 4 | Menu Paste did nothing in Brave (worked in the Terminal) | Brave ignores keys that arrive together with the keyboard focus; the keys now follow 0.12 s later |
| 5 | An X11 app asked for in the first second after sign-in did not open | Apps wait for XWayland (at most 10 seconds) |
| 6 | VLC's first-run dialog opened behind VLC, so VLC ignored every key | Dialogs stay above their window (my choice, listed in D23) |
| 7 | X11 apps got typing only with the pointer over them, and none after a dialog closed | The X11 side is told which window has the keyboard |
| 8 | In Arabic the Clipboard arrow pointed right | Points left in right-to-left languages |

### Your changes after trying it (decision D24), tested 2026-11-18

| Test | Result | Screenshot |
| :-- | :-- | :-- |
| Menu reads Applications, then Nexus, then the divider; a symbol before every text item | ✅ | `14` |
| Nexus is greyed out and does nothing | ✅ | `14` |
| With nothing copied, Clipboard is greyed out; pointing at or clicking it opens nothing | ✅ | `14` |
| After copying a word, Clipboard is active and opens the list | ✅ | `15` |
| Arabic: the symbols sit on the right, after the words | ✅ | `16` |

### Not tested yet

- Copying in an X11 app (VLC) and pasting in a Wayland app: works through
  XWayland, but X11 copies are not added to the history (known gap).
- A password copied from a password manager is kept out of the history:
  tested with the rules (unit tests), not with a real password manager.
- Organization mode: "Copied text from …" audit records (the record type was
  tested in Milestone 3).

### 2 to 4. Your hardware checklist

```
Live mode, ThinkPad
  Right-click the empty desktop: the menu opens at the pointer:
  Open two apps, then Arrange windows: they sit side by side:
  Show desktop, then Show windows: they come back:
  Click the Send to desktop button (middle of a title bar) > Desktop 2:
    the window moves and pill 2 pulses:
  Copy a few words in two apps, then right-click > Clipboard:
    they are listed, newest first:
  Click a window's text field, right-click the desktop, click Paste:
    the text appears:
  Open VLC: its first window takes the keyboard (Ctrl+O opens a file):

Anything else that looked wrong:
```

## Milestone 7: Floating window switcher

ISO: `distro-name-20261118-milestone-7-amd64.iso`. SHA-256: in the `.sha256`
file and `milestones/milestone-7.md`.

### 1. Virtual machine tests (done by me, 2026-11-18)

Live mode, UEFI unless noted. Screenshots in `screenshots/milestone-7/`.

| Test | Result | Screenshot |
| :-- | :-- | :-- |
| The round button sits at the middle of the right edge: accent colour, light rim, glow and shadow, white "layers" symbol | ✅ after fix 2 | `01` |
| Click: List panel "Open on desktop 1", one row per window with its app tile, the current window marked | ✅ after fixes 1 and 4 | `02` |
| Clicking a row brings that window to the front and closes the switcher | ✅ | |
| Right-click a row: Maximize, Close window, Move to desktop › with the other desktops and their window counts | ✅ | `03`, `04` |
| Move to desktop 2: the window moves, the switcher stays open and updates | ✅ | |
| Ctrl+Alt+W opens it with the next window highlighted; Down, Right (menu), Right (desktops), Escape | ✅ | `04` |
| Scrolling over the button brings the next window forward and shows "Title, 2 of 3" | ✅ | `05` |
| Minimize button back in title bars; a minimized window is faded and labelled, clicking it restores it | ✅ | `06` |
| Dragging the button moves it; the place is remembered after restarting the switcher; the list opens on the side with room | ✅ after fix 3 | `07` |
| Icons style (set as the person's own setting): tiles fan out away from the edge, the highlighted tile has a ring and its title beside it | ✅ after fix 5 | `08` |
| X11 app (VLC) listed with its own tile | ✅ | `08` |
| With no windows open, clicking the button or Ctrl+Alt+W does nothing (your request, D27) | ✅ | |
| The first click right after the switcher starts opens it (sometimes failed before fix 7) | ✅ after fix 7 | |
| Final ISO in legacy BIOS, UEFI, and UEFI with Secure Boot (`mokutil`: enabled): desktop with bar and button, switcher service running, list opens | ✅ | `01`, `09` |

### Problems found and fixed during these tests

| # | Problem | Fixed by |
| :-- | :-- | :-- |
| 1 | The switcher never shrank to the button and covered the screen, so clicks on windows did nothing | Its first size arrives as an "opened" event, not "resized"; both are read now. The desktop menu had the same flaw (it assumed a 1280 × 800 screen) |
| 2 | The symbol was dark on the accent colour | The blueprint's white symbol is kept unless the button is truly light |
| 3 | Dragging put the button in the wrong place | While a button is held the compositor measures from where the press began; the switcher now does too |
| 4 | PDF Reader showed a grey tile | Qt's "local.qpdfview" style names are matched to the app |
| 5 | Icons style: the title label covered a neighbouring tile | The label sits on the tile's outer side |
| 6 | "Nothing open on this desktop" disappeared before a slow computer had drawn it | It stays 2.5 seconds (now only shown when the last window closes, D27) |
| 7 | A click sometimes did nothing: the surface grew to full screen on the press, and the release could be lost meanwhile | It grows only once a drag really starts |

### Not tested yet

- A touchpad's two-finger scroll (only a mouse wheel in the VM).
- More than 8 windows in the Icons style (the placement rules are tested
  up to 12 in unit tests).

### 2 to 4. Your hardware checklist

```
Live mode, ThinkPad
  The round button is at the middle of the right edge:
  Open three apps, click the button: the list shows them:
  Click one: it comes to the front:
  Right-click one > Move to desktop > 2: it moves, pill 2 pulses:
  Scroll over the button with two fingers: windows come forward in turn:
  Drag the button somewhere else, restart the computer: still there?
     (live mode forgets it; only on an installed system)
  Ctrl+Alt+W, arrow keys, Enter:

Anything else that looked wrong:
```

## Milestone 8: Shortcuts app

ISO: `distro-name-20261119-milestone-8-amd64.iso`. SHA-256: in the `.sha256` file and `milestones/milestone-8.md`.

### 1. Virtual machine tests (done by me, 2026-11-19)

Live mode, UEFI unless noted. Screenshots in `screenshots/milestone-8/`.

| Test | Result | Screenshot |
| :-- | :-- | :-- |
| Shortcuts is in the drawer under System, keyboard tile | ✅ | `12` |
| Sections: Your shortcuts, Custom shortcuts, Fixed, In every app; Search, Messages and Take a screenshot hidden (D28) | ✅ | `01` |
| Click a chip, press Ctrl+Alt+Y: saved at once, "Saved" shows, Reset becomes active | ✅ | `02` |
| The new keys work at once (Ctrl+Alt+Y opens all apps, Ctrl+Alt+D no longer does) | ✅ | |
| Refused: "Already used for Open the window switcher", "Ctrl+C is copy in every app", "Shortcuts need Ctrl or Alt", "Already used for Take a screenshot, which arrives later"; the old keys stay | ✅ | `03` |
| Recording ends cleanly: after 10 seconds, on Escape, on a click elsewhere | ✅ | |
| While recording, Ctrl+Alt+Right is recorded instead of switching desktops (refused: "Already used for Next desktop", desktop stays 1) | ✅ | `13` |
| Add a shortcut: App → VLC, keys Ctrl+Alt+P, named "Open VLC" automatically | ✅ | `04`, `05` |
| Ctrl+Alt+P opens VLC | ✅ | `06` |
| French AZERTY (`keyboard-layouts=fr`): typing gives "azerty"; Ctrl+Alt+W, Ctrl+Alt+D, Ctrl+Alt+Right work; AltGr+0/3/E give @ # € | ✅ after fix 1 | `07` |
| German QWERTZ: typing gives "qwertz"; AltGr+Q/E/8 give @ € [; Ctrl+Alt+W, Ctrl+Alt+D work | ✅ after fix 1 | `08` |
| Organization computer with an IT policy: the switcher's shortcut shows Managed (no chip, no Reset); "Set by IT: Open the intranet, Ctrl+Alt+I, Managed" | ✅ | `09`, `10` |
| Search filters every section ("intranet") | ✅ | `10` |
| Organization computer: the change is recorded ("Changed shortcuts.all_apps from Ctrl+Alt+D to Ctrl+Alt+Y"); changing a Managed shortcut is refused | ✅ | `11` |
| Unit tests: clashes, protected keys, recorder, custom targets, default keys on us/fr/de layouts (no AltGr) | ✅ | |
| Final ISO in legacy BIOS, UEFI, and UEFI with Secure Boot (`mokutil`: enabled), Shortcuts opens | ✅ | |

### Problems found and fixed during these tests

| # | Problem | Fixed by |
| :-- | :-- | :-- |
| 1 | Every session used the US keyboard layout, whatever was chosen (since Milestone 2) | The compositor now reads the chosen layout (/etc/default/keyboard) |
| 2 | Refusal messages stayed until the window closed | They fade after 6 seconds |
| 3 | "Add a shortcut" was clickable only on its words; an empty box showed while adding | The whole row is the button; no empty box |

### Not tested yet

- Custom shortcuts that open a File or a Web page (tested with unit tests;
  App tested on screen).
- Changing a shortcut from an X11 app having the focus (VLC) while typing.

### 2 to 4. Your hardware checklist

```
Live mode, ThinkPad
  Open Shortcuts (Super, type "short"):
  Change "Open all apps" to Ctrl+Alt+Y; press Ctrl+Alt+Y: the drawer opens:
  Try Ctrl+C: it is refused with a reason:
  Add a shortcut: App > Brave > keys > Save; press them: Brave opens:
  Reset all shortcuts at the bottom:

Anything else that looked wrong:
```

## Milestone 9: Top bar panels and tools

ISO: `distro-name-20261119-milestone-9-amd64.iso`. SHA-256: in the `.sha256` file and `milestones/milestone-9.md`.

### 1. Virtual machine tests (done by me, 2026-11-19)

Live mode, UEFI unless noted. Screenshots in `screenshots/milestone-9/`.

| Test | Result | Screenshot |
| :-- | :-- | :-- |
| A notification from an app shows as a card under the top bar, then fades | ✅ | `01` |
| Clock panel: system notifications on the left, mini calendar on the right, Clear all, ✕ per notification | ✅ | `02` |
| Do not disturb: no cards for app notifications; urgent ones still show | ✅ | `03` |
| Nothing to show: the panel shrinks to the calendar | ✅ | `04` |
| Sound panel: volume slider, mute, devices, microphone meter; speaker icon follows the volume | ✅ | `05`, `06` |
| Wi-Fi panel (simulated Wi-Fi): network list with signal and padlock; join with a password; a wrong password is said clearly and leaves nothing saved | ✅ | `07` to `09` |
| Airplane mode turns Wi-Fi off and puts back exactly what was on | ✅ | `10` |
| Battery panel: power mode tiles, "Using the most power", Restart and Shut down in live mode | ✅ | `11` |
| Search from the magnifier: "holday" (typo) finds both holiday files with their folders; hidden files are not listed | ✅ | `12` |
| Search: "keyboard" finds Shortcuts; Enter opens it | ✅ | `13` |
| Ctrl+Space opens search (final ISO) | ✅ | `22` |
| Screenshot, Area: drag a box, saved at exactly the dragged size, notification "Screenshot saved" | ✅ after fix 1 | `14`, `17` |
| Screenshot, Window: the window under the pointer is picked, saved at the window's size | ✅ | `15` |
| Screenshot from the desktop menu ("Take a screenshot", between Arrange windows and Clipboard), Full screen: 1280×800, the menu is not in the picture | ✅ | `16` |
| The screenshot is on the clipboard: pasted into a page in Brave | ✅ | `18` |
| Full screen: Brave's F11 fills the screen; top edge brings back the bar and switcher button; they go when the pointer leaves the bar; F11 puts the window back exactly | ✅ | `19`, `20` |
| Ctrl+Shift+S over a full-screen app; Escape cancels it without leaving full screen | ✅ | `21` |
| An app asks for a screenshot through the system portal: Meridian's tool appears; the file is saved; the app is answered with the file (or "cancelled" after Escape) | ✅ after fix 2 | `23` |
| New packages present: power-profiles-daemon (4 lines from `powerprofilesctl list`), bluez, xdg-desktop-portal | ✅ | |
| Unit tests: search ranking and file walk, screenshot areas/cropping/names/Downloads folder, file addresses, full screen placement and layer order, notifications, calendar, sound, Wi-Fi, battery parsing | ✅ | |
| Final ISO in legacy BIOS, UEFI, and UEFI with Secure Boot (`mokutil`: SecureBoot enabled); the screenshot tool opens in each | ✅ | |

### Problems found and fixed during these tests

| # | Problem | Fixed by |
| :-- | :-- | :-- |
| 1 | When the computer was busy, an Area drag started in the wrong place | Each mouse event is read in order with its own position |
| 2 | The system portal did not offer screenshots to apps | It needs the backend to answer "Allow this app…?" questions too; Meridian's always answers "not allowed" |
| 3 | (earlier parts) The Wi-Fi password box was not focused; failed attempts left saved networks behind | Fixed in part 3 |

### Not tested yet

- Full screen in an X11 app (VLC): no video file in the test machine.
- Bluetooth and a real battery: the test machine has neither.
- "Took a screenshot" in the audit log of an organization computer (the
  event and its wording are covered by unit tests).

### 2 to 4. Your hardware checklist

```
Live mode, ThinkPad
  Click the clock: notifications and calendar show:
  Click the speaker: move the volume; speak: the microphone meter moves:
  Click the network icon: your Wi-Fi is listed; turn Bluetooth on: devices appear:
  Click the battery: percentage and time left look right; try Saver:
  Press Ctrl+Space, type "brave", Enter: Brave opens:
  Press Ctrl+Shift+S, drag a box: "Screenshot saved"; the file is in Downloads:
  In Brave press F11; move the mouse to the top edge: the bar shows; F11 again:

Anything else that looked wrong:
```

## Milestone 10: Audit Log, protected apps, Appearance Studio

ISO: `distro-name-20261123-milestone-10-amd64.iso`. SHA-256: in the `.sha256` file and `milestones/milestone-10.md`.

### 1. Virtual machine tests (done by me, 2026-11-19 to 2026-11-23)

Live mode, UEFI unless noted; an organization computer for the Audit Log and protection tests. Screenshots in `screenshots/milestone-10/`.

| Test | Result | Screenshot |
| :-- | :-- | :-- |
| Nobody is an auditor: the Audit Log stays locked | ✅ after fix 1 | `01` |
| `meridianctl auditor add lee`: the prompt says "Auditor password needed" and asks for lee's password; a wrong one is refused | ✅ after fixes 2, 3 | `02` |
| The Audit Log: newest first, live, categories, admin rows amber | ✅ | `03` |
| The Audit Log opens on "Important" (everyday rows hidden, "All" shows them); window moves are no longer recorded (D79) | unit tests | |
| Verify integrity: "intact (17 records)"; after editing a record on disk: "altered at record 1" | ✅ | `04` |
| Export: "Audit log 2026-11-19.csv" in Downloads, with numbers and hashes; the export is recorded | ✅ | `04` |
| Admin filter chip | ✅ | `05` |
| Terminal not protected: opens directly; each command recorded ("Ran: …") | ✅ | `06` |
| Terminal protected: administrator password asked; Cancel → "Terminal did not open"; password → opens; session recorded "password required" | ✅ after fix 4 | `07`, `08` |
| Terminal hidden: gone from the drawer and search; refused when started; IT's change recorded ("from password to hidden") | ✅ | `09`, `10` |
| Theme proposal shown to you and approved (D33) | ✅ | `11` |
| Top bar: Islands (parallelogram, rounded, rectangle), Floating, Solid, Full, changing live | ✅ | `12`, `13` |
| Daylight and Forest themes with a custom title bar colour (text turns dark/white by itself) and highlight | ✅ after fix 5 | `14`, `15` |
| Appearance Studio: theme cards; Sand applies everywhere at once (windows, panels, switcher) | ✅ | `16`, `17` |
| Colour wheel: click picks a colour; "Use this color" applies it everywhere | ✅ after fix 6 | `18`, `19` |
| Icon pack upload: brave.svg and vlc.png matched; spreadsheets.png "no app has this name"; terminal.svg refused (event handler) | ✅ | `20` |
| The custom icons appear in the drawer | ✅ | `21` |
| Appearance Studio protected: "Administrator access needed"; a direct settings change is refused too; Unlock → password → changes work; Lock locks again | ✅ | `22` to `24` |
| Recorded: protection change, administrator unlock, "Changed theme from sand to forest" | ✅ | `25` |
| Unit tests: audit table and CSV, protection rules and change detection, themes and contrast, Custom theme readability, transparency limits, bar shapes, icon pack matching and SVG safety, colour wheel, other apps' colour files | ✅ | |
| Final ISO in legacy BIOS, UEFI, and UEFI with Secure Boot (`mokutil`: enabled); all four fonts installed (`fc-match`); Studio drawn in Atkinson Hyperlegible and Noto Sans | ✅ after fix 7 | `26`, `27` |

| Navy and wallpapers (D34), rebuilt ISO: Navy with silver title bars; Tide on the desktop in BIOS, UEFI and Secure Boot; the Wallpaper section; Aurora chosen and shown at once | ✅ | `32` to `35` |
| Sign-in and lock screens show the person's chosen wallpaper (your request): Ridges chosen, then the lock screen and, after the session was force-closed, the sign-in screen both show Ridges with Navy cards; signing in again works | ✅ after fix below | `36`, `37` |
| Sign-in screen without a box: account chooser lists Amina and Admin; wrong password shows a message without moving the fields; signing in works. Title bars show a 2-pixel line above the contents | ✅ | `38` to `40` |
| Forest theme chosen: lock screen and sign-in screen use Forest colours on Ridges; top bar slider at 0 % makes the bar solid at once, at 80 % it is faint with symbols still readable | ✅ after fix below | `41` to `44` |
| Neon theme on desktop, windows, sign-in screen; Parallelogram, Rounded and Rectangle islands with glowing outline (alternating cyan and purple); five design pictures and the outline switch in Appearance Studio; old "solid" setting becomes Full width at 0 % (unit test) | ✅ after fixes below | `45` to `49` |
| Parallelogram islands match your picture: steep slants, upright outer ends, close together with an even slanted gap; no seams or gaps (measured in the screenshot); preview in Appearance Studio matches | ✅ | `49`, `50` |

### Problems found and fixed during these tests

| # | Problem | Fixed by |
| :-- | :-- | :-- |
| 1 | The live system's "allow everything" polkit rule let anyone read the log | Meridian's rule runs first and always asks for a password for it |
| 2 | `meridianctl auditor add` did nothing: the service may not write /etc/group | The change runs as its own short system job |
| 3 | After polkit restarted, every password request was refused silently | The prompt registers again when polkit comes back |
| 4 | Password requests naming a group (sudo) failed silently | Groups are expanded to their members |
| 5 | The month arrows and other symbols were invisible on light themes | Symbols use the theme's text colours |
| 6 | The colour wheel only followed the pointer; clicking did nothing | Click or drag picks; unavailable buttons look faded |
| 7 | The first ISO had no Latin Noto Sans (the small Noto package has other scripts only) | fonts-noto-core (about 42 MB installed) |
| 8 | After a session was force-closed, signing in again failed ("a Meridian session is already running"): the old desktop kept running | Sign-in now stops a desktop left over from a session that no longer exists |
| 9 | The sign-in screen showed Tide although Ridges was chosen: the wallpaper and colour files were saved through the same temporary file at the same moment | Each file now has its own temporary name |
| 10 | Parallelogram islands had a faint seam where the slanted ends meet the middle | The middle is now always a whole number of pixels wide |
| 11 | With the outline on, the first island stretched across half the bar | The edge lines are laid over the island instead of inside it |
| 12 | The gaps between parallelogram islands stayed wide however small the spacing: each island had its own slanted end, side by side | The space between two islands is now one shared piece with a narrow, even gap |
| 13 | With a right-to-left language, the right-hand islands had no gaps between them | They are now laid out the same way in both directions |

### Not tested yet

- A real auditor workflow with the central log server on another machine.

### 2 to 4. Your hardware checklist

```
Live mode, ThinkPad
  Open Appearance Studio (Super, type "appearance"):
  Try Midnight, then Daylight: everything changes at once:
  Accent color > pick a colour on the wheel > Use this color:
  Top bar > Islands > Parallelogram:
  Font > Atkinson Hyperlegible: the text changes:
  See-through slider to 30%: menus and panels show the wallpaper:
  Back to Graphite, Full width, DejaVu Sans when done:

Anything else that looked wrong:
```

## Milestone 11: Nexus, Share in Messages, Gallery, Image Viewer

ISO: `distro-name-20261124-milestone-11-amd64.iso`. SHA-256: in the `.sha256` file and `milestones/milestone-11.md`.

### 1. Virtual machine tests (done by me, 2026-11-24)

Live mode, UEFI unless noted; an organization computer for sharing, "Managed by IT" and the audit log. Screenshots in `screenshots/milestone-11/`.

| Test | Result | Screenshot |
| :-- | :-- | :-- |
| Nexus opens from the desktop menu: your sidebar (Home, Shared Drives, Storage Devices, Trash); icon and list views; "Managed by IT" | ✅ | `01` |
| Gallery: real picture thumbnails | ✅ after fix 3 | `02`, `10` |
| Right-click: Open on desktop shows each desktop's window count | ✅ | `03` |
| Delete puts files in the Trash; Put back returns them | ✅ after fix 1 | `04` |
| Purple folders, white pages with a coloured type badge | ✅ after fix 2 | `05` |
| Copy and paste makes "readme (2).txt"; rename; new folder named straight away | ✅ after fix 5 | |
| Share in Messages: Confidential file greyed for people outside the department with the reason; View only / Can edit; sent cards saved; shares in the audit log | ✅ | `06` to `09` |
| Image Viewer: next and previous, Fit and 100 %; its fuchsia tile in the drawer | ✅ | `11`, `12` |
| USB stick plugged in: appears under Storage Devices, opens, Eject works; the boot medium itself is not listed | ✅ after fix 4 | `13` |
| Connect a drive: "http://…" refused with a hint; wrong NAS shows "Could not connect…" after the time limit | ✅ | `14`, `15` |
| Plugging in and removing the stick recorded in the audit log | ✅ | `16` |
| Open window from Appearance Studio's "Choose…": Gallery pictures, Open, the picture becomes the wallpaper | ✅ | `17`, `18` |
| Double-clicking a picture opens it in Image Viewer, once | ✅ after fix 6 | `19` |
| Unit tests: file names and copies, Trash files, thumbnails (MD5, file names, cropping), access rules (labels, departments, exceptions), drive addresses (SMB and NFS forms, unsafe text refused), USB rules, Open/Save arguments | ✅ | |
| Final ISO in legacy BIOS, UEFI, and UEFI with Secure Boot (`mokutil`: enabled); Nexus and Image Viewer installed; the boot disc is not listed under Storage Devices | ✅ | `20` to `23` |
| Your changes after Milestone 11 (D36): Hub renamed Nexus; toolbar across the window under the title bar with a clear line below it; Back and Forward; Search narrows the folder as you type (Escape clears it); View menu (Icons, List); Rename and Delete faded until something is selected; Storage Devices hidden until a stick is plugged in; narrow window shows symbols only | ✅ after fix 7 | `24` to `27` |
| Folders drawn from your picture (D37); right-click > Folder color: Recipes orange, Travel teal, Work red; renaming Recipes to Cooking keeps orange; colours show in the list view too; unit tests for the folder drawing and saved colours | ✅ | `28` to `30` |
| Starred (D38): above Documents; Add to Starred on the Travel folder and Lease.pdf; both listed in Starred; Remove from Starred takes Lease.pdf off at once; Paste and New folder unavailable there; bigger Back and Forward; unit tests for stars (renaming, moving, missing items, saving) | ✅ | `31` to `33` |
| List view as a table (D39): header Name, Size, Modified, Kind; every other row shaded; one line per row; Size clicked twice: biggest first with ▼, folders still on top; unit test for sorting by each column both ways | ✅ | `34`, `35` |
| A clear line above the folder path at the bottom (your request), the same as the one under the toolbar | ✅ | `36` |

### Problems found and fixed during these tests

| # | Problem | Fixed by |
| :-- | :-- | :-- |
| 1 | On the live system every delete was permanent (the Trash check thought every file was on another drive) | Nexus always tries the Trash first and only asks about deleting permanently when that really fails |
| 2 | My first folder and file pictures did not use the blueprint's colours | The shared Meridian file icon and the theme's folder colours |
| 3 | Gallery covers spilled out of their frames | Thumbnails are cut to size before they are drawn |
| 4 | The live USB/DVD itself was listed under Storage Devices | The boot medium is left out |
| 5 | A new folder's name box was not ready for typing | The name is selected and ready to type over |
| 6 | One double-click opened two Image Viewer windows (two double-click detectors) | Only one remains |
| 7 | Buttons that can't be used (Back, Rename, Delete, menu items) were not faded: symbols ignore see-through colours | Faded colours are blended into the background |

### Not tested yet

- Connecting to a real NAS successfully (there is no NAS in the test setup); the failure path is tested.
- Brave using the Open and Save windows (the portal answers; tested with Appearance Studio).

## Milestone 12: Messages

ISO: `distro-name-20261124-milestone-12-amd64.iso`. SHA-256: in the `.sha256` file and `milestones/milestone-12.md`.

### 1. Virtual machine tests (done by me, 2026-11-24)

Live mode, UEFI unless noted. Screenshots in `screenshots/milestone-12/`.

| Test | Result | Screenshot |
| :-- | :-- | :-- |
| Home computer: Messages says home-network chat comes later (D40) | ✅ | `01` |
| Organization computer: red badge "1" for Ravi's unread direct message (the badge counts direct messages only) | ✅ | `02` |
| Drop-down from the icon and Ctrl+Alt+M: Channels and Direct messages only, presence dots, Encrypted, Expand, Active/Away, each person's own colour | ✅ | `03` |
| Resize corner: dragging resizes with the right edge kept; it stops at the smallest size with text wrapping, not cut; double-click switches compact and large; the size is remembered | ✅ after fix 1 | `04`, `05` |
| Narrow drop-down: a shared channel's badge goes under the name and Expand stays visible | ✅ after fix 2 | `06` |
| Expand opens the window: only a minimize button; Announcements, Channels and Direct messages | ✅ | `07` |
| Minimize closes the window and opens the drop-down on the same conversation | ✅ after fix 3 | `08` |
| Share in Messages from Nexus: the file card (icon, name, Confidential) appears in Budget team | ✅ | `09` |
| Sending a direct message, closing the panel: the pretend reply brings the badge back | ✅ | `10` |
| Announcements: "Only the leadership office and Communications can post here" in place of the composer | ✅ | `11` |
| Shared channel in the wide window: "Shared with Harbor Consulting" badge on the same line | ✅ | `12` |
| A channel member posts while the window is open: the chime plays (its sound file is made at that moment); the audit log records "Sent a message in Ravi Menon", never the text | ✅ | `13` |
| Window switcher (Ctrl+Alt+W) lists the terminal but not Messages | ✅ | `14` |
| Unit tests: unread counting (announcements never count, badge = direct messages, reading clears), posting rules, sending and reading back across two programs, file cards, pretend replies, presence, times, colours, panel sizes, the chime, the compositor's minimize-only title bar | ✅ (414 tests in all) | |
| Final ISO in legacy BIOS, UEFI, and UEFI with Secure Boot (`mokutil`: enabled); `meridian-messages` installed | ✅ | `15` to `17` |
| Your changes after testing: one Active/Away button (Active, click, Away; the window shows the same); a clear border all round the drop-down; Send to desktop in the expanded window's title bar, sending it to Desktop 2 works | ✅ | `18` to `20` |

### Problems found and fixed during these tests

| # | Problem | Fixed by |
| :-- | :-- | :-- |
| 1 | Dragging the resize corner sometimes closed the panel instead: the press went to the empty area behind it | The panel works out from the pointer's position whether a press is on the corner, and a click before the panel has seen the pointer never closes it |
| 2 | At the smallest size, a shared channel's badge pushed Expand out of the panel | Narrow: the badge (or a person's Active/Away) goes under the name, which is cut at the edge if needed; the word "Encrypted" is left out, the padlock stays |
| 3 | After minimizing the window, the drop-down opened on another conversation | The conversation you were in is remembered |
| 4 | Almost everyone's initials circle was the same pink | A better spread of colours (each person always gets the same one) |
| 5 | Nexus's "Sent" message still said the card comes "once Messages arrives" | New wording |

### Not tested yet

- Hearing the chime (the virtual machine has no speakers; the test shows it is played).

## Milestone 13: Remote help (organization mode)

ISO: `distro-name-20261124-milestone-13-amd64.iso`. SHA-256: in the `.sha256` file and `milestones/milestone-13.md`.

### 1. Virtual machine tests (done by me, 2026-11-24)

Live mode, UEFI unless noted, organization computer. The pretend IT management system is `sudo meridianctl remote-help request | control | end`. Screenshots in `screenshots/milestone-13/`.

| Test | Result | Screenshot |
| :-- | :-- | :-- |
| IT asks to see the screen: "Sam Patel from your IT department wants to see your screen", Verified IT staff badge, team and ticket, problem, explanation, Decline / Allow viewing, countdown | ✅ after fix 1 | `01` |
| Allow viewing: orange "IT is viewing" pill and thin orange frame round the screen | ✅ | `02` |
| Separate control request ("asks to control your mouse and keyboard") while viewing goes on | ✅ | `03` |
| Allow control: red pill and frame; the panel shows who, what they can do, the timer, Take back control, Pause, End session | ✅ | `04` |
| Take back control: back to orange, control marked as not allowed | ✅ | `05` |
| Pause: "Screen hidden", grey dashed frame; Resume shows the screen again (viewing only) | ✅ | `06` |
| End session: summary with time viewed and controlled, ticket, "Ended by you"; frame and pill gone | ✅ | `07` |
| Every step in the audit log (requests, answers, take back, hide, show, end with durations) | ✅ | `08` |
| IT ends a session: summary "Ended by IT"; history lists every session, newest first | ✅ | `09` |
| Personal computer: the request is refused ("remote help exists only on computers connected to an organization") | ✅ | `10` |
| No answer: declined automatically after 60 seconds, with its summary | ✅ | `11` |
| Unit tests: every allowed and refused move, both 60-second declines, durations (viewed, controlled, paused), audit lines, pill and frame per state, the frame's pieces, timer text | ✅ (426 tests in all) | |
| Final ISO in legacy BIOS, UEFI, and UEFI with Secure Boot (`mokutil`: enabled); with Secure Boot, a request shows the dialog straight away | ✅ | `12` to `14` |
| Your change after testing: no Take back control; while IT controls, the panel has only Pause and End session; the control request says your own mouse and keyboard keep working | ✅ | `15`, `16` |

### Problems found and fixed during these tests

| # | Problem | Fixed by |
| :-- | :-- | :-- |
| 1 | The request dialog darkened every second (the see-through dimmed background, shadow and tints were painted over themselves at each countdown redraw) | The dialog and the panel use only solid colours; no dimmed background or shadow behind the dialog |

### Not tested yet

- A real connection (RustDesk, D41): needs the IT management system and server.


## Milestone 14: Calculator, Calendar and Settings

ISO: `amana-20261125-milestone-14-amd64.iso`. SHA-256: in the `.sha256` file and `milestones/milestone-14.md`.

### 1. Virtual machine tests (done by me, 2026-11-24 and 25)

Live mode, UEFI unless noted, personal computer. Screenshots in `screenshots/milestone-14/`.

| Test | Result | Screenshot |
| :-- | :-- | :-- |
| Calculator by keyboard: 200 + 10% = 220, separators, 0.1 + 0.2 = 0.3, divide by zero shows Error; the tape keeps finished calculations | ✅ after fix 1 | `01`, `02` |
| Calendar: add an event and an all-day event; the day panel lists them | ✅ | `03`, `04` |
| Clock panel: dots on days with events, the chosen day's events, the expand button opens Calendar | ✅ | `05`, `06` |
| Settings opens from the drawer and from the battery menu's new Settings button; every page draws | ✅ | `07`, `09` to `15`, `17` to `19` |
| Account: changing your name saves it; the sign-in screen shows the new name | ✅ | `08` |
| Desktops & windows: 5 desktops appear at once on the top bar | ✅ | `16` |
| Display: 125% scaling at once; the top bar and panels fit the new size | ✅ after fix 2 | `20` |
| Search (Ctrl+Space) finds Settings pages: "firewall" opens Security | ✅ | `21` |
| Security: recent sign-ins and lost-device details | ✅ | `17` |
| Appearance Studio: Light (Daylight), a light card becomes the light theme, Auto at night uses the dark theme | ✅ | `22`, `23` |
| Appearance Studio: the window switcher's button colour; a yellow button gets dark icons by itself | ✅ after fix 3 | `24` |
| Amana: the boot menu, the pixel-style logo on the startup screen, the logo on the sign-in screen, "You are trying Amana" | ✅ | `25` to `27` |
| Final ISO boots to the Amana desktop in legacy BIOS, UEFI, and UEFI with Secure Boot | ✅ | `28` to `30` |
| Settings → Mouse & touchpad (D45): tap to click, natural scrolling, pointer speed and the three-finger gestures listed; Search "touchpad" opens it. Gestures themselves need a real touchpad | ✅ (screen only) | `31` |
| Unit tests: calculator rules, events, live settings, DND schedule, Light/Dark/Auto, sign-ins, name and password checks, Settings readings, page search, Search results, sounds, the logo picture | ✅ (458 tests in all) | |

### Problems found and fixed during these tests

| # | Problem | Fixed by |
| :-- | :-- | :-- |
| 1 | Calculator ignored keys typed with Shift (%, +, *) | Reading the key as typed, with Shift |
| 2 | After 125% scaling the top bar kept its old width and the clock was cut off | The top bar and panels are laid out again after a scaling change |
| 3 | Chosen buttons in Settings and Appearance Studio looked faded; "C" was listed as a language; Version said "Unknown"; the colour editor for the switcher was titled "Custom theme color" | Fixed each |

### Not tested yet

- The password prompts for name, password, Connect, time zone and language: the live user may change these without a password, so the prompts don't appear in live mode. They need an installed system.
- Connect / Disconnect (organization mode) on an installed system.

## Milestone 15: App Center

ISO: `amana-20261125-milestone-15-amd64.iso`. SHA-256: in the `.sha256` file and `milestones/milestone-15.md`.

### 1. Virtual machine tests (done by me, 2026-11-25)

Live mode, UEFI unless noted. The test VM reaches Flathub only through the build machine's web proxy, so a test-only script pointed its network there; a real computer connects directly. Screenshots in `screenshots/milestone-15/`.

| Test | Result | Screenshot |
| :-- | :-- | :-- |
| Flathub is added as the app source at first start; installed apps' folders are in the session | ✅ | |
| Discover: Featured, Popular, New, Recently updated, with icons and Verified badges, from Flathub | ✅ after fix 1 | `01` |
| Search ("minetest", "luanti") | ✅ | `02` |
| App page: icon, developer, Verified, screenshots, description, permissions in plain words (important ones marked), details | ✅ | `03`, `04` |
| Install (personal computer, no password): progress, then Open / Remove; "Luanti is installed. It's in the All apps drawer." | ✅ after fixes 2 and 4 | `05`, `06`, `14` |
| The installed app is in the All apps drawer and on the Installed tab | ✅ | `07`, `08` |
| Remove | ✅ | `09` |
| Updates ("Everything is up to date"), Categories, a category's apps | ✅ | `10` to `12` |
| Organization computer: Install and Remove ask for the administrator password; Cancel changes nothing | ✅ after fix 3 | `13`, `16` |
| "Also needs": the shared runtime and its size on the app page | ✅ | `15` |
| Final ISO in legacy BIOS, UEFI, and UEFI with Secure Boot: App Center opens; without internet it says so plainly, with Try again | ✅ | `17` to `19` |
| After the milestone (D47): Featured shows our own list of 18 apps in order, with icons and Verified badges | ✅ | `20` |
| After the milestone (D48): Alt+Right / Alt+Left bring the next / previous window forward with its label; both listed (and changeable) in Shortcuts | ✅ | `21`, `22` |
| Unit tests: Flathub's answers, descriptions, permissions in plain words, flatpak's lists, app ID checks, who may install, progress and stage words, update notice titles, audit records (plus a live test against Flathub) | ✅ (477 tests in all) | |

### Problems found and fixed during these tests

| # | Problem | Fixed by |
| :-- | :-- | :-- |
| 1 | Without internet, App Center showed a long technical error and a wrapped "Try again" button | A plain message ("Flathub can't be reached right now…"), a tidy Try again button, the details go to the log |
| 2 | The progress bar looked full at 0% | The bar is drawn as filled part and rest |
| 3 | On the live system no password was asked on organization computers (its demo rules allow everything) | A Meridian rule always asks for the administrator password for App Center changes, like Terminal and Appearance Studio |
| 4 | Flatpak prints no progress outside a terminal, so the bar stood still for minutes | A moving "working" bar from the start; flatpak's lines are read as they come and the bar fills once real progress is known |

### Not tested yet

- The update notice card and Update all with a real waiting update (none were waiting during the test).
- Installing on an installed system (live mode keeps apps in memory until restart).

## Visual pass (D29, D49)

ISO: `out/visual-pass/amana-20261125-milestone-15-amd64.iso` (the Milestone 15 ISO with the visual pass; kept in its own folder). Screenshots in `screenshots/visual-pass/`.

| Test | Result | Screenshot |
| :-- | :-- | :-- |
| Inter is the interface font everywhere; depth and the accent glow on the drawer, Search and the top bar panels; accent-tinted hover | ✅ after fix 1 | `01`, `02` |
| Menus and panels fade and slide in (checked with a slowed-down test build: the VM draws about four frames a second, so the real 0.15 s looks instant there) | ✅ | |
| Settings → Display → Reduce motion | ✅ (screen) | `05` |
| Soft shadows under menus and panels, drawn by the compositor | ✅ | `04` |
| Remote help dialog: dimmed screen behind it, no darkening as the countdown redraws (15 s compared) | ✅ | `03` |
| After choosing 150 %, the open Settings window shrinks and moves to fit the screen | ✅ after fix 2 | `05` |
| Image Viewer plays animated GIFs (unit test with a two-frame GIF) | ✅ | |
| Final ISO in legacy BIOS, UEFI, and UEFI with Secure Boot: the new look from the first sign-in (SHA-256 `b0cd746ad0a82f069677f3d61fb2f1bdf40549c5ab113f05ba127b22730f0aa0`) | ✅ | `06` to `08` |
| Unit tests: hover colours, motion timing and which surfaces move, panel boxes from pictures, windows fitting after scaling, GIF frames | ✅ (491 tests in all) | |

### Problems found and fixed during these tests

| # | Problem | Fixed by |
| :-- | :-- | :-- |
| 1 | The accent glow was missing on the top bar's panels (its row had no width) | The panel's column fills its width |
| 2 | A scaling saved before signing in was not applied to the screen (an older bug from Milestone 14), so choosing it again looked like "no change" | Screens are set up with the saved scaling |

### Tried and dropped

- The toolkit's own shadow and a shadow made of see-through rings: the first draws nothing on the software renderer, the second barely shows. The compositor draws the shadows instead.

## Milestone 16 (Hardening)

ISO: `out/milestone-16-final/amana-20261130-milestone-16-amd64.iso`. Screenshots in `screenshots/milestone-16/`. VM: UEFI, `CPU=Nehalem VGA=virtio`.

| Test | Result | Screenshot |
| :-- | :-- | :-- |
| Firewall loaded at start-up: incoming blocked (policy drop), replies and loopback let in, forwarding blocked, outgoing allowed | ✅ | `m16-checks` |
| Settings → Security shows the firewall's real state; Off asks for the administrator password ("Turning the firewall off needs the administrator password."), then it is off; On needs no password | ✅ after fix 1 | `m16-sec`, `m16-prompt`, `m16-off` |
| Security updates: daily, security only, `Automatic-Reboot "false"`; no updates on the live system | ✅ | `m16-checks` |
| Restart notice card with **Later** and **Restart now**; Later closes it | ✅ | `m16-card` |
| Sign-in with the new password-or-fingerprint rules: a wrong password is refused, the right one signs in; no "Use fingerprint" button without a reader | ✅ | `m16-wrong` |
| Administrator prompt with the new rules (password) | ✅ | `m16-prompt` |
| Debian's fingerprint step is not in `common-auth`; the helper says "fingerprint" only for the button's marker | ✅ | `m16-checks` |
| Disk encryption section: "not encrypted" on the live system | ✅ | `m16-sec` |
| Unit tests: firewall rules and who may switch, update restart detection, card buttons, fingerprint marker, fprintd steps, crypttab and key slots, PIN rules, reminder | ✅ (502 tests in all) | |
| Final ISO in legacy BIOS, UEFI, and UEFI with Secure Boot: reaches the desktop (SHA-256 `88865db8b4a8c27b4632041cf5932a0d2d65a961a78040cb1cf70b1b717fea6c`) | ✅ | `f16-bios`, `f16-uefi`, `f16-sb` |
| Install onto an encrypted disk (UEFI + Secure Boot, empty 20 GB disk, pretend security chip `swtpm`): Erase disk makes EFI 300 MiB, unencrypted `boot` 1 GiB, LUKS2 `root`, swap file; install completes | ✅ | `tpm-01` to `tpm-03` |
| Installed system: start-up asks for the passphrase on the splash; it unlocks | ✅ after fix 3 | `tpm-04` |
| Wrong password at sign-in: "Incorrect Password"; the right one signs in | ✅ | `tpm-05` |
| Settings → Security → Disk encryption: "unlocks with your passphrase", PIN form; Set up PIN asks for the administrator password; afterwards "unlocks with the security chip and your PIN" | ✅ | `tpm-06` to `tpm-08` |
| After a restart, start-up asks for the PIN (not the passphrase); PIN 2468 unlocks the disk and the sign-in screen appears | ✅ | `tpm-09`, `tpm-10` |
| Start-up PIN prompt reads "Enter your PIN" (your wording; the splash turns systemd's three PIN questions into it); the PIN still unlocks | ✅ (theme changed on the installed disk) | `tpm-11` |
| Lock screen on the installed system (it locked during a long wait): unlocks with the password under the new rules | ✅ | `tpm-12` |
| Fresh install from the rebuilt ISO (`out/milestone-16-v2/`): start-up asks for the passphrase without any manual fix (fix 3 confirmed) | ✅ | `fresh-01` |
| The person's background service starts at sign-in, and the "Set up a start-up PIN" card appears a minute later | ✅ after fix 4 | `fresh-02` |
| Organization install: purpose "organization"; the installer's account (Ada) is in `meridian-it` and may use `sudo` | ✅ | `org-01` |
| A regular person (Lee), even in the `sudo` group: `sudo` is refused; an administrator prompt asks for **IT's** password (Ada), not Lee's | ✅ | `org-02`, `org-03` |
| Start-up passphrase prompt reads "Enter your disk passphrase" (your wording); the passphrase unlocks | ✅ | `org-04` |
| Final ISO `out/milestone-16-v3/amana-20261201-milestone-16-amd64.iso` in legacy BIOS, UEFI, and UEFI with Secure Boot: reaches the desktop (SHA-256 `c7bd92eb3792f7536f86b6886ca3f08bde79cf4ce5c036d9cc9d28ec4b3ff86e`) | ✅ | `final-bios`, `final-uefi`, `final-sb` |
| Fingerprint reader | not yet (needs real hardware) | |

### Problems found and fixed during these tests

| # | Problem | Fixed by |
| :-- | :-- | :-- |
| 1 | Settings couldn't read the firewall and disk states (they were methods, not properties, on D-Bus) | Made them properties |
| 2 | The image check refused two files that spelled out the system's name | Neutral wording |
| 4 | The person's background service only started when something called it, so the reminders (PIN, restart after updates, App Center updates) didn't run after sign-in on an installed system | Started at every sign-in |
| 3 | The installed encrypted system waited for its disk forever: Debian's dracut builds a general start-up image that doesn't read `/etc/crypttab` | The installer step tells start-up about the disk on the kernel's command line (`rd.luks.name`, `rd.luks.options=tpm2-device=auto`) and names the unlock modules; checked by applying the same fix to the installed disk (the ISO with it is not rebuilt yet) |

## Milestone 17 (home-network chat and Contacts)

ISO: `out/milestone-17/amana-20261202-milestone-17-amd64.iso` (plus the fixes below, put into the running test machines). Two VMs on their own private network (QEMU multicast socket, 192.168.77.11 "kitchen" with Ada, .12 "laptop" with Ben). Screenshots in `screenshots/milestone-17/`.

| Test | Result | Screenshot |
| :-- | :-- | :-- |
| Settings → Network & Bluetooth → Home network: Start / Join | ✅ after fix 1 | `m17-01` |
| Ada creates "Smith Home" | ✅ | `m17-02` |
| Add a computer shows a 6-digit code (396 641) | ✅ | `m17-03` |
| Ben types the code: "This computer joined the home network", 1 other computer seen | ✅ | `m17-04` |
| Ada's Contacts lists Ben under "On your home network" with Add; after Add: "Waiting for their answer" | ✅ | `m17-05`, `m17-06` |
| Ben's Messages shows "Ada wants to add you as a contact" with Add / Reject / Block; Add makes Ada a contact | ✅ | `m17-07`, `m17-08` |
| Ben's message reaches Ada's computer; Ada's reply reaches Ben's (encrypted, within about 15 seconds) | ✅ after fix 2 | `m17-09`, `m17-10` |
| Ada creates the room "Holiday" and invites Ben; Ben sees "Ada invited you to the room Holiday" (Join / Decline) and the room is not his until he joins | ✅ | `m17-11`, `m17-12` |
| Ben joins and writes "Count me in!"; it appears in Holiday on Ada's computer | ✅ | `m17-13` |
| Contacts on Ben's: Ada with Message / Block / Remove; Block moves her to Blocked ("Can't message you", Unblock) | ✅ | `m17-14`, `m17-15` |
| Ada then sends Ben "Are you there?": it never appears on Ben's computer | ✅ | `m17-16` |
| Alone on a network (your request): no rooms, no New room; a note that nobody else is on the home network yet | ✅ | `m17-17` |

### Problems found and fixed

| # | Problem | Fixed by |
| :-- | :-- | :-- |
| 1 | Settings → Network & Bluetooth waited forever (and said the home network service wasn't running): without a Bluetooth adapter `bluetoothctl` never answers | A 5-second limit for the system tools Settings runs |
| 2 | Typing in Messages lost letters: every second the window waited for the home network service before drawing | News is fetched in the background; the window never waits |

### Not yet

- Settings' Home network section doesn't refresh by itself (after a computer joined, it still showed the used code until reopened).
- In the test machines, Messages draws typed letters a little late (the machines are slow); the letters all arrive.

## Milestone 18 (work chat through the organization's server)

ISO: `out/milestone-18/amana-20261203-milestone-18-amd64.iso` (plus the fixes below, put into the running test machines). The pretend organization server is Tuwunel (a Matrix server in Rust) on the build machine. Ada's and Ben's computers are two VMs, each on **its own private network** (QEMU user networking); they can only reach each other through the server, like "Ada at the office" and "Ben working from home". Each was made an organization computer whose IT policy sets `[messages] chat_server = "http://10.0.2.2:8008"`. Screenshots in `docs/screenshots/milestone-18/`.

Before the screens: `crates/workchat/tests/live.rs` (run by hand against a test server) signed in two accounts and passed: directory search, contact request → Add, encrypted messages both ways, room invitation (not in the room before accepting) → join → room message, block → nothing more arrives.

| Test | Result | Screenshot |
| :-- | :-- | :-- |
| Messages on an organization computer whose IT set a chat server: "Sign in to work chat", with the server's address | ✅ | `m18-01` |
| A wrong password: "Incorrect Password" | ✅ | `m18-02` |
| Ada and Ben sign in once with their work accounts | ✅ after fix 1 | |
| Contacts (work): search "ben" lists Ben under "In your organization" with Add | ✅ | `m18-03` |
| After Add: "Waiting for their answer" (Cancel) | ✅ | `m18-04` |
| Ben's Messages: "Ada Park wants to add you as a contact" with Add / Reject / Block; Add makes Ada a contact | ✅ | `m18-05` |
| Ben's message (lock shown: encrypted) reaches Ada's computer; Ada's reply reaches Ben's | ✅ | `m18-06`, `m18-07`, `m18-08` |
| Ada creates the room "Planning" inviting Ben; Ben sees the invitation (Join / Decline) and is not in the room until he joins | ✅ | `m18-09` |
| Ben joins; Ada's message in Planning appears on Ben's computer | ✅ | `m18-10` |
| Ben blocks Ada in Contacts: Blocked, "Can't message you", Unblock | ✅ | `m18-11` |
| Ada then sends "Are you there": it never reaches Ben; Ada disappears from his Messages (her room message too) | ✅ | `m18-12` |
| Ben blocks Ada again, Ada sends "Sent while blocked", Ben unblocks: Ada is back in his contacts but that message stays hidden | ✅ after fix 5 | `m18-13` |
| The top bar's badge counts work chat (gone once read); after restarting the user services both stay signed in | ✅ after fix 2 | `m18-14` |
| Your changes after the milestone: no name in the sidebar's bottom corner; "+ New room" only in the expanded window (home and work chat) | ✅ | `m18-15`, `m18-16` |
| Key backup, first computer: a new account (Dana Reyes) signs in and is shown the recovery key once, with "I've saved it" | ✅ | `m18-17` |
| Key backup, new computer: Dana signs in on a second computer and is asked for the recovery key; "Not now" leaves the old message locked (hidden) with a card "Earlier messages are locked on this computer" | ✅ | `m18-18`, `m18-19` |
| A wrong key is refused ("That recovery key is not right"); the right key unlocks the old message "The budget is in the blue folder" and the card goes away | ✅ | `m18-20` |
| Your change: the recovery key keeps showing until "I've saved it". New account (Erin Walsh): closing Messages, and restarting the desktop services, both bring back the same key; after "I've saved it" it's gone | ✅ | `m18-21` |
| Your change: Expand shows in the panel even with no conversations; it opens the larger window with "+ New room" | ✅ | `m18-22`, `m18-23` |
| Your change: a lost recovery key. New account (Hana Ito) on a second computer: "Lost your recovery key?" → "Make a new recovery key" (warning + work password). A wrong password is refused and nothing is lost (the old key still works, checked in the live test); the right password shows a new key and the locked card goes away | ✅ after fix 6 | `m18-24`, `m18-25` |
| Live test `a_lost_recovery_key_is_replaced`: wrong password refused, old key still works after the mistake, new key made; on a third computer the old key is refused and the new key unlocks the message sent after it | ✅ | |
| D60: Appearance Studio → Icon packs → "Apps from Flathub": Amana icons (default) or Their own icons. A stand-in Flathub app (desktop entry starting `flatpak run`, its own SVG icon) shows Amana's tile, then its own icon; other apps keep their tiles; switching back works | ✅ after fix 7 | `icons-01`, `icons-02`, `icons-03` |
| D60: window switcher default Super+M (shortcut tests: Super+M opens the switcher; a custom shortcut on Super+M loses to it) | ✅ (tests); on a test computer with the Milestone 19 ISO ✅ | `milestone-19/10` |

### Problems found and fixed

| # | Problem | Fixed by |
| :-- | :-- | :-- |
| 1 | In the sign-in form, Tab didn't move to the password box and Enter in the account box did nothing | Tab / Shift+Tab move between boxes; Enter in the account box goes on to the password |
| 2 | The top bar's red badge still counted the made-up conversations on organization computers | It counts work chat when IT set a chat server |
| 3 | Every second each window asked the server for every conversation again (heavy for a real organization's server) | The user daemon keeps a ready copy, made again only when the server says something new arrived |
| 4 | Linking failed: the chat toolkit needs SQLite | SQLite is built into the program (no extra package) |
| 5 | After unblocking, Matrix handed back what the person sent while blocked | Meridian remembers when someone was blocked and keeps those messages hidden (D57: nothing a blocked person sends reaches you) |
| 6 | Making a new recovery key deleted the old backup before the password was checked, so a mistyped password lost the old messages for good | The password is checked first (a short sign-in, signed out at once); nothing is changed until it's right |
| 7 | Choosing "Their own icons" did nothing: the settings service only accepts settings listed in the defaults file | `flathub_icons = "amana"` added to the defaults |

### Not yet

- In the test machines, keys typed quickly were sometimes dropped or repeated (an "a" became "aaaaaa"); typing one letter at a time worked. This is the test tool sending keys faster than the slow test machines take them, as in Milestone 17, but Tab followed at once by typing should be checked on a real computer.
- Signing in takes about 20 seconds in the test machines (setting up encryption keys) and "Signing in…" wasn't seen on screen in that time.
- Two people with the same name look the same in the directory search (suggestion below).

## Milestone 19 (roles in an organization: Admin and User)

Live tests against a fresh test chat server, then two test computers from
the Milestone 19 ISO (Ida Admin, the first Admin named in IT's policy, on
UEFI with Secure Boot; Dana Reyes, a User, on UEFI). Screenshots in
`screenshots/milestone-19/`.

| Check | Result | Screenshot |
| :-- | :-- | :-- |
| Live test `roles_in_an_organization`: no organization room until the first Admin signs in; then everyone joins it. A User's contact request, role change and look change are refused (the look by the server itself). The first Admin makes Ana Admin; Ana makes Bo Admin but can't make him a User; the first Admin can; Ana steps down; the first Admin can't. The look saved by the Admin is read by a User. The Admin pairs Bo and Cy: both are contacts with no request or answer, they message each other, the Admin is out of their chat. A User's look-alike pairing chat is turned down. The Admin's own Add is accepted at once | ✅ | |
| Live test `two_people_at_work` (Milestone 18), now with Ada as first Admin: Ben (a User) can't add; Ada's Add makes them contacts at once; messages, rooms and Block as before | ✅ | |
| The ISO starts with UEFI Secure Boot | ✅ | `00` |
| Ida (first Admin): Contacts says "You're your organization's first Admin."; searching shows each colleague with their role and Add, Add to someone's contacts, Make Admin | ✅ | `01` |
| Ida adds Dana to someone's contacts: the note "Adding Dana Reyes to someone's contacts…" with Cancel, search Erin, Choose | ✅ | |
| Dana (User): roles shown, no buttons; Erin is in Dana's contacts by herself (Message, Block, Remove) | ✅ after fix 1 | `02`, `03` |
| Dana's Appearance Studio: the current look, every control off, "Your organization's admin chooses the look."; clicking a theme does nothing | ✅ | `04` |
| Ida chooses Forest: Dana's whole screen (windows, top bar colours, the button) turns Forest within a minute | ✅ | `05` |
| Ida: Make Admin on Dana; the button becomes Make User (first Admin only). On Dana's computer: "You're an Admin in your organization." with Make me a User, and Make Admin on Erin | ✅ | `06`, `07` |
| Dana: Make me a User → back to a User (no buttons) | ✅ | `08` |
| IT's audit log: "gave the Admin role" and "made an Admin a User" with the account | ✅ | `09` |
| Super+M opens the window switcher (the default from D60) | ✅ | `10` |

### After the milestone: directory and own wallpapers (D63)

| Check | Result | Screenshot |
| :-- | :-- | :-- |
| Live tests `roles_in_an_organization` and `two_people_at_work`: everyone is in the directory; Message starts a chat the colleague joins by themselves; a look-alike chat is turned down; a User's Remove is refused, the first Admin can't remove itself, then removes Ana, who can't rejoin | ✅ | |
| Ida (first Admin): "Your organization" lists Dana and Erin with Message, Make Admin, Block, Remove | ✅ | `11` |
| Dana (User): Erin and Ida (Admin) with Message and Block only; Message on Ida opens the chat; Ida gets "Hello Ida" | ✅ | `12` |
| Ida presses Remove on Erin: Erin is gone for Ida and Dana; IT's audit log says "removed someone from the organization" | ✅ | `13`, `15` |
| Dana chooses the Jade wallpaper in a view-only Appearance Studio; it stays after the look syncs | ✅ | `14` |

### Problems found and fixed

| # | Problem | Fixed by |
| :-- | :-- | :-- |
| 1 | A computer that signed in before the first Admin made the organization room never learned it appeared, so Dana stayed without a role | While there is no organization room, the computer looks again every 30 seconds |
| 2 | The test server uses Matrix room version 12, where the maker of a room outranks everyone and must not be listed; making the organization room failed | Amana lets the server give the maker the top level (version 12, or 100 in older versions) and counts the maker as first Admin |

## Third-party apps (2026-12-05)

One test computer from the Milestone 19 ISO (UEFI), with real apps
installed the normal way: from Flathub (`flatpak install`) and from Debian
(`apt install`). Screenshots in `screenshots/third-party-apps/`.

Apps: GNOME Text Editor (GTK 4, Flathub), Kate (Qt 6, Flathub), Obsidian
(Electron, Flathub), xterm (X11, Debian).

| Check | Result | Screenshot |
| :-- | :-- | :-- |
| Flathub and Debian installs work; the new app appears in the launcher | ✅ | |
| GTK 4 app opens | ✅ (draws its own title bar; shows light, not Amana's theme) | `01` |
| GTK app's Save opens Amana's Save window (Nexus); the file is saved | ✅ | `02` |
| Copy in the GTK app, paste in Amana's Terminal | ✅ | `03` |
| Qt app opens with Amana's title bar | ✅ (shows light) | `05` |
| Qt app's Open opens Amana's Open window and opens the GTK app's file | ✅ | `06`, `07` |
| Drag text from the GTK app into the Qt app | ✅ | `08` |
| X11 app (xterm) opens through Xwayland with Amana's title bar | ✅ | `09` |
| Electron app (Obsidian) opens | ✅ but two sets of window buttons (Amana's title bar and the app's own) | `10` |
| A regular app's notification shows | ✅ | `11` |
| A Flatpak app's notification, light/dark setting, opening a link | ❌ Amana has no Notification, Settings or OpenURI portal | `04` |
| Drag a file out of Files (Nexus) into an app | ❌ Files has no drag-out | |

### After the fixes (D64), same day

The next ISO, Secure Boot on, same apps.

| Check | Result | Screenshot |
| :-- | :-- | :-- |
| GTK 4 app shows dark and has minimize, maximize and close | ✅ | `12` |
| Flatpak app's notification shows as Amana's card, with its button | ✅ | `13` |
| Flatpak app opens a web link: it opens in Brave | ✅ | `14` |
| Electron app (Obsidian) shows one set of buttons (its own) | ✅ | `15` |
| Qt app (Kate) shows dark | ✅ | `17` |
| Drag a file from Nexus into the GTK app (Flatpak): it opens | ✅ | `16` |
| Drag a file from Nexus into the Qt app (Flatpak): it opens | ✅ | `17` |
| Switch to Light while apps are open: they turn light at once | ✅ | `18` |

Found and fixed during the test: GTK apps lost minimize and maximize once
the Settings portal existed (GTK's own default is close only), so the
portal also tells them Amana's buttons. The drag first failed for Flatpak
apps because Nexus closed its connection to the document portal too soon,
which made the portal forget the files.

## Drivers and app compatibility (D68, 2026-12-05)

One test computer from the test ISO (UEFI, Secure Boot on, no graphics
card: everything is drawn in software). Screenshots in
`screenshots/drivers/`.

| Check | Result | Screenshot |
| :-- | :-- | :-- |
| Vulkan drivers (Intel, AMD, NVIDIA open, virtual) and video drivers are installed | ✅ | |
| Sound files for newer laptops, Bluetooth audio, emoji and Office-size fonts, `xdg-open` | ✅ | |
| Printing service and printer finder run; finder announces nothing (`disable-publishing=yes`) | ✅ | |
| Firewall lets in only printers' answers from the local network | ✅ | |
| NVIDIA install script and the portal's ScreenCast entry are in place | ✅ | |
| Settings → About shows the graphics card; no NVIDIA section without an NVIDIA card | ✅ | `04` |
| Brave → share screen → Meridian's "Share your screen" window | ✅ | `01` |
| The shared screen shows live in Brave, right colours | ✅ (after the fixes below) | `02` |
| Brave asks once, not twice | ✅ (after the fixes below) | |
| "Allow Discord to use the camera?"; Allow answers yes | ✅ | `03` |

Found and fixed during the test:

- Brave got no pictures: the compositor told PipeWire it would provide the
  picture memory and then didn't; and the memory PipeWire provides on its
  own is a kind browsers silently drop. Now the compositor provides
  memory-only files (checked by reading Brave's capture code).
- Brave asked twice (preview, then the real sharing): the portal now keeps
  the choice while the app stays open, when the app asks for that.

Not tested here (no such hardware in a test computer): installing
NVIDIA's driver on a real NVIDIA card, a real camera, a real printer, and
how fast sharing is with a graphics card (see `known-gaps.md`).

### The sharing label and activity log (D69, 2026-12-05)

Same test computer, made an organization computer.

| Check | Result | Screenshot |
| :-- | :-- | :-- |
| Brave shares the screen: "● Sharing your screen with Chromium [Stop]" under the top bar; the bar is unchanged | ✅ | `05` |
| Brave's preview tile in its own picker now shows the live screen | ✅ | |
| Stop: the label goes, the sharing stops, Brave's own "is sharing" bar goes | ✅ | |
| Activity log: "Started sharing the screen with org.chromium.Chromium" and "Stopped sharing …", category Sharing | ✅ | |
| Unit tests: the label's words; clippy clean | ✅ | |

## Compressed memory and AppImages (D70, 2026-12-05)

Test computer from the new ISO (UEFI, Secure Boot on, 4 GB memory).

| Check | Result |
| :-- | :-- |
| Compressed memory is on: `/dev/zram0`, about half the memory (1.9 GB), zstd, used before anything else | ✅ |
| Memory settings for zram: swappiness 180, page-cluster 0 | ✅ |
| An AppImage from 2019 that needs `libfuse.so.2` starts and answers | ✅ |

## Security holes plugged (D71, 2026-12-06)

Test computer from the new ISO (UEFI, Secure Boot on).

| Check | Result |
| :-- | :-- |
| Listening for the network: only home-network chat (port 47200, closed by the firewall unless in a home network) and printer finding; rpcbind (port 111) gone | ✅ |
| rpcbind switched off (masked) | ✅ |
| Apps can't read each other's memory (`ptrace_scope` 1); kernel addresses hidden (`kptr_restrict` 2) | ✅ |
| Network redirects ignored and never sent; made-up senders dropped on every connection (`rp_filter` 2) | ✅ |
| Personal computer: the stand-in log server doesn't run | ✅ |
| `meridianctl purpose organization`: it starts at once and receives the records (nothing waiting) | ✅ |
| Brave still runs; compressed memory still on | ✅ |

## Last hardening gaps (D72, 2026-12-06)

Test computer from the new ISO (UEFI, Secure Boot on). Screenshots in
`screenshots/hardening/`.

| Check | Result |
| :-- | :-- |
| Text consoles: no Debian welcome text (`/etc/motd` empty) | ✅ |
| Malware protection: a test file (the harmless EICAR test virus, with a local threat list) that is still downloading (`.crdownload`) is left alone; once finished it is moved to the locked folder within 6 s and a "Harmful file found" card appears; a normal file stays | ✅ (wording of the card improved after the test) |
| A USB stick with the test file: checked when plugged in; the file is moved away within 2 s, the other file stays | ✅ |
| Settings → Security: Malware protection, Safe browsing, Phishing warnings say "On" with what does it | ✅ |
| Organization computer, `usb_storage = "block"`: a plugged-in stick gets no disk (its storage part is switched off); the mouse keeps working | ✅ |
| `usb_storage = "read-only"`: the stick appears read-only; writing to it directly fails | ✅ |
| Bluetooth limit: switched on for "audio" (the test computer has no Bluetooth, so no device to block; the blocking is checked by tests) | ✅ (partly) |
| Audit records reach the stand-in log server over TLS (Syslog); nothing waiting | ✅ |
| Terminal recording: `trap - DEBUG`, `set +o history`, a leading space, `PROMPT_COMMAND=`, `HISTSIZE=0`: each attempt and every command after it is recorded | ✅ (first try found two holes; fixed and retested) |
| Opening `report-2026.txt` from Nexus records "file_opened" with the path and the app | ✅ |
| An app asking for full screen at start (`foot --fullscreen`) opens full screen | ✅ |
| Keyring: signing in with a password unlocks the "Login" keyring; a secret is stored, read back, and saved encrypted (`~/.local/share/keyrings/v1/login.keyring`); after signing out and in again it opens with the password | ✅ |
| Not testable here: a fingerprint sign-in (the keyring then stays locked), real Bluetooth devices | — |

## Keyring password window and round sign-in buttons (D73, 2026-12-06)

Test computer from the new ISO (UEFI, Secure Boot on); a test account
with a password. Screenshots `screenshots/hardening/04` to `06`.

| Check | Result |
| :-- | :-- |
| Sign-in screen: Restart and Shut down are round buttons with symbols; the name shows on hover | ✅ |
| Keyring locked, an app asks for a saved password: "Unlock your saved passwords" window appears, the password field ready for typing | ✅ |
| Wrong password: "Incorrect Password, Try Again" | ✅ |
| Right password: the keyring unlocks and the app reads its saved password | ✅ |
| Escape (Cancel): the app is told no; the keyring stays locked | ✅ |
| Later change: top bar icons 18 px apart (was 24); screenshot `07` | ✅ |
| Later change: top bar icons 12 px apart; screenshot `09` | ✅ |
| Later change: keyring window shows "Incorrect Password, Try Again"; screenshot `08` (sign-in, lock, admin and Messages use the same words; checked by tests, not in the test computer) | ✅ |

## D74: Remove asks first, terminal copy keys, Open with, CJK fonts, adding people (2026-12-06)

Test computer from the new ISO (UEFI, Secure Boot on). Screenshots in
`screenshots/d74/`.

| Check | Result |
| :-- | :-- |
| Chinese, Japanese and Korean letters show in the Terminal (`01`) | ✅ |
| Desktop menu → Copy in the Terminal copies the selection (Clipboard list shows it, "from foot") (`02`) | ✅ |
| Desktop menu → Paste in the Terminal pastes it at the prompt (`03`) | ✅ |
| Nexus: right-click a file → **Open with…** lists the apps for it, the usual one picked (`04`) | ✅ |
| Picking Image Viewer and **Open** opens the picture in it | ✅ |
| Found in testing: Brave was listed twice (a hidden copy of its launcher), and the menu symbol showed a folder. Fixed: hidden launchers are left out, an app is listed once, the apps symbol shows (`05`) | ✅ after fix |
| Settings → Account → **People on this computer** lists the accounts, administrators marked; **Add a person** form, account name suggested from the name ("Dana Kim" → "dana") (`06`) | ✅ |
| In Try Amana, adding says "Install Amana first: nothing is kept in Try Amana." (`10`) | ✅ |
| With live mode hidden from the service (as on an installed computer): the administrator password is asked, "Adding a person needs the administrator password. This is recorded." A wrong one: "Incorrect Password, Try Again" (`07`) | ✅ |
| Right password: Dana Kim appears as "Standard account" (`08`); the account has a private home folder and the everyday groups (audio, video, printers, Bluetooth…, not sudo); signing in as dana with the new password works (`09`) | ✅ |
| Contacts: Remove asks "Are you sure?" | Not tried on screen: it needs a home network with a second computer and an accepted contact. Built and checked by building only |
| Final ISO `amana-20261206-milestone-19-amd64.iso` (SHA-256 `bed0b614f05ddad9b84f89f09400d8bf137783f8f540f912d8e222c176d62fdd`) boots with Secure Boot on; the fixed Open with (`05`) | ✅ |

## D75: friends anywhere over Tor; categories in Messages (2026-12-06)

Automatic tests (`cargo test`): friend codes survive spaces, capitals and
grouping and catch typos; only the right key gets through the encrypted
connection; **three people on three "computers"** (over local pipes standing
in for Tor) add each other by code, chat, and share a room where Cat only
knew Ada (the invitation told her how to reach Ben); **someone pretending to
be Ben** with another key is refused, both when typing a code and when
calling. Categories: make, rename, delete, a person in several.

Two VMs (UEFI, Secure Boot on) on their own private network, "kitchen" with
Ada and "laptop" with Ben. Their internet can't reach Tor (the build
machine's is filtered), so messages that need Tor wait; the home network
carried them instead. Screenshots in `screenshots/d75/`.

| Check | Result |
| :-- | :-- |
| Found in testing: Tor stopped right after starting (two encryption libraries in Amana, and Tor's couldn't tell which to use). Fixed: the service picks one | ✅ after fix |
| Contacts → **Your friend code** shows a real code (136 letters and digits in groups of four) with **Copy**, even before Tor connects (`01`) | ✅ |
| A wrong code: "Incorrect friend code, try again" (your wording; `02`) | ✅ |
| Ada types Ben's code (letter by letter): "Someone, Waiting for their answer" (`03`) | ✅ |
| Once both computers are in one home network, Ada's request (made with the code) reaches Ben: "Ada wants to add you as a contact" (`04`) | ✅ |
| Ben adds her; Ada appears under "Contacts" | ✅ |
| Expanded Messages: "Family" and "Friends" both with Ada: she shows in both (`05`) | ✅ |
| **Edit** renames "Friends" to "Old pals" (`06`); **Delete** removes "Family" (`07`); deleting the last one puts Ada back under "Contacts" (`08`) | ✅ |
| A message with emojis from Ada arrives and shows them (`09`); 👍 draws faint | ✅ |
| Two computers chatting over the real Tor network | Not tried: needs two computers on the internet |
| Your change: a menu under the expanded window's title bar with **New room** and **New category** (`10`); the drop-down panel has no menu | ✅ |
| Each opens its form at the top of the list (`11`, `12`); opening one closes the other | ✅ |
| Final ISO `out/d75d/amana-20261206-milestone-19-amd64.iso`, SHA-256 `ff6c7cacee989b5e30fb2dd88608abd304929a3bbd49a229b6231e0f6968dee6`: boots with Secure Boot, menu and forms checked on it | ✅ |

## Cancel, language at once, fades (2026-12-06)

Screenshots in `docs/screenshots/d75/` (13–15). ISO `out/build5/amana-20261206-milestone-19-amd64.iso`, SHA-256 `c061c0cf98737ec10aabf050d7ea520e0d800c39c0d3faae5309cd298b46772b`, Secure Boot on.

| Check | Result |
|---|---|
| App Center: **Cancel** beside the progress bar while installing GIMP (`13`); shows "Cancelling…", then "Installing was cancelled. Nothing was installed." (`14`) | ✅ (first try the button was squeezed too small to click: fixed) |
| Found while testing: Settings could never save language or keyboard layouts (Debian refuses every write through the system locale service). Meridian's daemon now saves them | ✅ |
| Keyboard layouts set to French: the next keys typed come out French at once (q w q w → "azaz", `15`); back to US the same way | ✅ |
| Language set to `C.UTF-8`: saved in /etc/default/locale, the session gets the new LANG, and the top bar and window switcher start again on their own | ✅ |
| Menus and panels close with their fade, windows open with theirs; the compositor keeps running, no errors in its log | ✅ (the test machine is too slow to catch a frame halfway through a fade) |
| Changing the scale fits open windows | ✅ (done in the visual pass, see above) |

## D76–D77: Nexus without online services; Do not disturb in Messages (2026-12-07)

Two test computers (Ada and Ben) on one home network, from
`out/build6/amana-20261207-milestone-19-amd64.iso`, SHA-256
`65ac29fab10c8db9841ce8abe3a9465b3b052da8074aa703e9d54dc3ac67f1a9`,
Secure Boot on. Screenshots in `docs/screenshots/d77/`.

| Check | Result |
|---|---|
| Ada messages Ben while Ben's Messages is closed: the chime plays on Ben's computer | ✅ |
| Ada sets Do not disturb: Ben sees a red dot and "Do not disturb" next to Ada (`01`) | ✅ |
| Ben's status button goes Active → Away → Do not disturb (`02`) | ✅ |
| Ben on Do not disturb: Ada's next message arrives (badge, `03`) but no sound | ✅ |
| Ben mutes with the speaker button (crossed out, `04`): no sound; unmuted: the sound is back | ✅ |
| Clock panel has no Do not disturb pill (`05`); Settings has no Notifications page (`06`) | ✅ |
| Nexus: Shared Drives lists no Google Drive, Box or Dropbox, only "Connect a drive…" (`07`) | ✅ |
| Work chat (organization computers): status through the chat server's presence | Not tried in a test computer: needs the three-computer chat server setup; built and checked by the compiler only |
| Channel sound only while the expanded window is open | Unchanged from D40; not re-tested |
