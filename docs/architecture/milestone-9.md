# Milestone 9 architecture: Top bar panels and tools

The "Architect phase" record for Milestone 9 (blueprint 4.9 to 4.11),
written before the code. It includes your answers of 2026-11-19
(decisions D29 and D30). Built in six parts, each tested before the next.

The look stays as it is for now; the visual pass you approved (D29: Inter,
motion, depth, richer highlights) comes once all features work.

## Shared rules for every panel

- Opened by clicking its top bar icon; **slides down directly under it**
  (blueprint 4.10), in the shared menu style. Clicking the icon again,
  clicking elsewhere or Escape closes it. Only one panel at a time.
- Each panel is a short-lived program, `meridian-shell panel wifi|sound|
  battery|clock` (since D84 the first three are one panel, `meridian-shell
  panel status`), like the menus (fast to open, nothing running when
  closed). The bar now reports exactly where each icon is, so panels line
  up exactly (fixes a Milestone 5 known gap).
- Live values: panels listen to the system services and update while open.

## Part 1: Clock panel and notifications

- Panel: **notifications on the left, a mini calendar on the right**; a
  small **Do not disturb** pill top left; it shrinks to the calendar alone
  when there are no notifications.
- The **expand button** (opens the full Calendar app) is hidden until the
  Calendar app exists (Milestone 14), as with D23 and D28. The mini
  calendar shows the month (today marked, arrows to change month); events
  appear once Calendar exists.
- **Notifications service** (the standard `org.freedesktop.Notifications`
  that apps use) runs in `meridian-daemon --user`, the place the blueprint
  gives it. A new notification shows for a few seconds as a small card
  under the top bar on the right; **Do not disturb** stops the cards but
  keeps the notifications.
- **Blueprint filter:** the Clock panel lists **calendar and system
  notifications only, never messages.** "System" = Meridian itself and
  system services (battery low, updates, network). App notifications (for
  example "Download finished" from Brave) still show as a card but are not
  kept in the panel. Messages get their own panel (Milestone 12).
- Notifications are kept in memory for the session; "Clear all" in the
  panel.

## Part 2: Sound panel

Volume slider, mute, output device list, microphone level meter, microphone
mute, input device list. Through PipeWire's own tools, already in the ISO:
`wpctl` (devices, volume, mute) and `pw-record` (the meter reads the
microphone's level while the panel is open; nothing is kept). The bar's speaker icon follows the
volume (0 to 3 waves, muted).

## Part 3: Wi-Fi panel

- Three tiles: **Wi-Fi, Bluetooth, Airplane mode**; the network list (signal,
  lock for secured networks, connect with a password prompt); Bluetooth
  devices (paired first, then nearby; connect / disconnect / pair).
- Through NetworkManager and BlueZ (both over D-Bus).
- **Airplane mode remembers what was on** and restores exactly that when
  turned off (blueprint; tested).
- Bluetooth limited to audio, mice, keyboards and hearing aids **when IT sets
  it** (`[bluetooth] limit_kinds = true` in policy); personal computers have
  no limit. The panel hides other devices then; enforcing it inside the
  Bluetooth service itself belongs to hardening (Milestone 15).

## Part 4: Battery panel

- Percentage, a bar, time left (or time to full).
- **Power mode tiles: Saver, Balanced, Performance** (your answer, D30:
  power-profiles-daemon added to the ISO). Tiles a computer does not
  support are left out.
- **"Using the most power"** (your answer, D30): the apps using the most
  processor time over the last minute, with their tiles.
- **Lock, Sign out, Restart, Shut down** stay in this panel (D21), at the
  bottom; live mode keeps only Restart and Shut down.
- Computers without a battery: the plug icon opens the same panel without
  the battery parts.

## Part 5: Search (Ctrl+Space, Ctrl+K, the search icon)

- A search box under the top bar; results as you type, **typo-tolerant**,
  Enter opens the top result (blueprint 4.11).
- **Apps** (the drawer's catalogue and ranking), **files** in the home
  folder by name (no hidden files; at most a few thousand looked at, so it
  stays instant), **Meridian's own tools by what they do** (for example
  "keyboard shortcuts" finds Shortcuts). **People** and **settings** appear
  when Contacts and Settings exist (Milestones 11 and 14).
- The Search shortcuts become visible in the Shortcuts app (D28).
- **As built:** `meridian-shell search`. Pressing the shortcut again while
  the box is open closes it (like Super and the drawer). "Meridian's own
  tools" are found through the apps' own descriptions: Shortcuts lists
  "keyboard; keys; hotkeys", so "keyboard" finds it. File names count as
  words ("tax-return_2025.pdf" is found by "return").

## Part 6: Screenshot tool

- The **camera icon**, **Take a screenshot** in the desktop menu (D23: it now
  appears), or **Ctrl+Shift+S**.
- The screen dims; a small toolbar: **Area, Window, Full screen**. Area:
  drag a rectangle; Window: click a window; Full screen: the screen under
  the pointer. Escape cancels.
- Saved to **Downloads** as `Screenshot 2026-11-19 14.05.33.png` and copied
  to the clipboard; a notification "Screenshot saved" (part 1).
- Done by the compositor itself (it has the pixels), so it **works over
  full-screen apps**: Ctrl+Shift+S always works.
- **Full screen** (new: apps such as VLC and Brave can go full screen; the
  top bar is revealed by moving the pointer to the top edge).
- Apps ask for screenshots through the standard portal (`xdg-desktop-portal`
  with Meridian's backend, `meridian-portal`, a small program): the same
  toolbar appears, so apps never capture the screen silently.
- Organization computers: recorded in the audit log ("Took a screenshot").
- **As built:** `meridian-shell screenshot` asks the compositor to
  `Capture` the screen under the pointer: the compositor draws it into a
  picture of its own and writes the pixels to a private file. The tool
  shows that frozen picture, so what you pick is what you saw. Once saved,
  the compositor's `ScreenshotTaken` copies the PNG to the clipboard and
  writes the audit event. A full-screen app covers the top bar and the
  switcher button; reaching the top edge brings both back until the
  pointer leaves the bar. `meridian-portal` answers apps' screenshot
  requests by running the same tool and handing the app the saved file.
  It also answers xdg-desktop-portal's "Allow this app to …?" questions
  (the system portal offers screenshots only with such a backend) and
  always answers "not allowed": nothing is granted without the person.
  Apps asking for a screenshot the usual way get the tool instead.

## New packages in the ISO

`power-profiles-daemon` (D30), `bluez` (Bluetooth), `xdg-desktop-portal`
(screenshots for apps). All standard Debian, none from GNOME. (Sound needs
nothing new: PipeWire's own tools are already there.)

## Pure logic, tested

- Airplane mode: save and restore of Wi-Fi and Bluetooth states.
- Notification filtering (panel versus card, Do not disturb), the kept list.
- Search ranking across apps, files and tools.
- Mini calendar: weeks of a month, Monday first, today.
- Volume steps, speaker icon from volume; battery time text.
- Busiest apps from two readings of /proc.
- Screenshot area from a drag (any direction, kept on the screen), file names.

## My choices, for you to check

- Notification cards appear under the top bar on the right.
- App notifications show as cards but are not kept in the Clock panel
  (the blueprint's "calendar and system only").
- The Calendar expand button and people/settings in search are hidden until
  those exist.
- Bluetooth limiting is an IT setting, off on personal computers.
- **Search:** the box sits centred under the top bar (the shortcut has no
  icon to line up with). On an equally good match, apps come before files.
  At most 8 results: up to 5 apps and 6 files. Files only, not folders
  (folders open in Nexus, Milestone 11). The home folder is searched 6
  folders deep, the first 5,000 entries, so it stays instant.
- **Screenshot tool:** Area is selected when it opens; the toolbar sits near
  the bottom of the screen and hides while you drag; the mouse pointer is
  left out of screenshots; with several screens, the one under the pointer
  is used. File names use dots in the time (`14.05.33`) because colons are
  not allowed on Windows, and these files are often shared; a name already
  taken gets " (2)".
- **Apps asking for a screenshot** (through the portal): the picture is
  saved to Downloads, copied and announced like your own, so nothing is
  taken without you seeing it. Picking a colour from the screen (another
  portal request) answers "not available".
- **Full screen:** the switcher button hides with the top bar and comes
  back with it. Going full screen is not written to the audit log (an app
  asks for it; the log records moves people make).
