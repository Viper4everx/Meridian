# Milestone 14 architecture: Calculator, Calendar and Settings

The "Architect phase" record for Milestone 14 (blueprint sections 7.5, 7.6,
8 and the Calendar row of section 1), with your answers of 2026-11-24
(decision D42). Built in five parts, each tested before the next.

## Part 1: Calculator (blueprint 7.5)

- Large display, the expression above the result, thousands separators.
- **Percent like accountants expect:** 200 + 10% = 220, 200 − 10% = 180,
  200 × 10% = 20, 200 ÷ 10% = 2000.
- ± key, backspace, full keyboard support with the on-screen key lighting
  up, Copy (into the clipboard history), divide by zero shows "Error".
- **Tape panel** on the right listing finished calculations: click one to
  reuse its result, Clear, and a Tape button that hides it.
- The arithmetic is a small library with tests (exact decimals, no
  floating-point surprises like 0.1 + 0.2 = 0.30000000000000004).

## Part 2: Calendar (section 1)

- **Full month view** and a **day panel**: add and delete events (title,
  all day or start and end time, optional note).
- **Events are kept on this computer** (your answer), in
  `~/.local/share/meridian/calendar.toml`, **shared with the top bar's
  Clock panel**: its mini calendar marks days with events and lists the
  chosen day's, and its **expand button** (top right) now opens Calendar.
- Opened from the drawer and the Clock panel. Narrow windows put the day
  panel under the month (window-sizes.md).

## Part 3: Settings, the app

A window with a sidebar of pages. Anything IT locks shows a lock and
"Managed", on organization computers only; personal computers never show IT
wording (blueprint section 1). **No appearance options** (your answer):
those live in Appearance Studio.

- **Account:** your name, change password; fingerprint (comes with
  Hardening, 15); **Work or school** (your answer): Connect asks for the
  organization's address and the administrator password, then turns on
  organization mode against the made-up directory; Disconnect turns it off.
  On organization computers: the auditors list (today only
  `meridianctl auditor`).
- **Network & Bluetooth:** saved Wi-Fi networks (forget one), VPN on
  organization computers, paired Bluetooth devices (forget one).
- **Sound:** output and input devices, the Messages chime (on/off; more
  sounds later).
- **Display:** screen scaling 100 / 125 / 150 %, turn the screen off after.
- **Power:** power mode, sleep and lock after (IT may cap the lock
  timeout: Managed).
- **Notifications:** Do not disturb, and a schedule for it.
- **Date & time:** time zone, 24-hour clock, set automatically.
- **Language & region:** language (right-to-left languages included),
  formats, keyboard layouts.
- **Keyboard:** layouts, the **Window switcher** section's Icons or List
  style (its colours move to Appearance Studio, your answer), and
  "Keyboard shortcuts: Open Shortcuts".
- **Desktops & windows:** number of desktops (1 to 9, applied at once),
  snapping on or off.
- **Security:** protection status, Firewall, Malware, Safe browsing,
  Phishing warnings (Managed), recent sign-ins with "Report to IT", lost
  device; on organization computers **Remote help from IT** (explanation
  and recent sessions from Milestone 13) and Protected apps.
- **Online accounts:** Google Drive, Box, Dropbox say they connect in a
  later update (your answer).
- **About:** the distro's name and version (from the branding setting),
  computer name, processor, memory, disk.
- Search over the pages; Search (Ctrl+Space) also finds Settings pages.

## Part 4: Appearance Studio additions (your answer)

- Theme Light / Dark / **Auto** (follows the time of day), next to the
  existing theme cards.
- The window switcher's **Button color** and **Border and icon color**
  (moved from the blueprint's Settings → Keyboard).

## Part 5: image, tests, docs

ISO, VM tests of every page, BIOS, UEFI and Secure Boot.

## Tests

Calculator arithmetic (the percent rules, ±, chained operations, divide
by zero, separators); event storage (add, delete, days with events, the two
programs seeing the same events); which settings show as Managed and only
on organization computers; the Connect form's checks; window sizes.
