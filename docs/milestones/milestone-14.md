# Milestone 14 write-up: Calculator, Calendar and Settings

Date: 2026-11-25. ISO: `amana-20261125-milestone-14-amd64.iso`.
SHA-256: `82e9ffd37de41fd6db53e13e79d22371c11d7f29919cf23623bda54a006acd07` (1.26 GB).

## What works

- **Calculator:** large display with the expression above, thousands
  separators, accountant's percent (200 + 10% = 220), ±, backspace, full
  keyboard support with key feedback, Copy, and the tape (click to reuse,
  Clear, hide). Divide by zero shows "Error".
- **Calendar:** month grid, day panel, add and delete events (all-day too),
  kept on this computer (D42). The Clock panel marks days with events, lists
  the chosen day's, and its expand button opens Calendar.
- **Settings** (`meridian-settings`): Account (name, password, Work or
  school Connect / Disconnect, auditors), Network & Bluetooth, Sound (devices,
  group chat sound), Display (scaling 100/125/150 %, screen off), Power
  (mode, sleep, lock), Notifications (Do not disturb and its schedule), Date
  & time, Language & region, Keyboard (layouts, switcher style, Open
  Shortcuts), Desktops & windows (applied at once), Security (protection,
  recent sign-ins with Report to IT, lost device, Remote help history and
  Protected apps on organization computers), Online accounts, About.
  "Managed" with a padlock only on organization computers. Page search, and
  Search (Ctrl+Space) finds Settings pages. Also in the battery menu.
- **Appearance Studio:** Light / Dark / Auto; the window switcher's
  colours; "Window transparency" and "Top bar transparency" wording;
  can't be hidden by IT, only password-protected (D43).
- **Amana** (D44): the name everywhere, the pixel logo on the startup
  screen, the logo on the sign-in screen and in the installer.

## What doesn't exist yet

See `known-gaps.md`, Milestone 14: firewall rules, malware protection, safe
browsing and phishing warnings, and fingerprint come with Hardening (15);
cloud drive sign-ins after it; the organization behind Connect is still
made up; language and keyboard changes apply at the next sign-in.

## Tested

In virtual machines (BIOS, UEFI and Secure Boot), 30 screenshots, three
problems found and fixed. 458 automated tests. Details in
`docs/testing.md`, Milestone 14.

## Please check (my choices, D42 and D44)

- Auto switches at 7:00 and 19:00.
- Group chat sounds: Chime, Bell, Pop, Rising, Off.
- The logo's gradient: light blue → Navy's blue → Meridian's violet.
- New passwords need at least 8 characters.
