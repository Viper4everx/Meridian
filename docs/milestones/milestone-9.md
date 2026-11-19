# Milestone 9 write-up: Top bar panels and tools

Date: 2026-11-19. ISO: `distro-name-20261119-milestone-9-amd64.iso`, 1.2G.
SHA-256: `b0a0752eb7fe750aab29cc249fd2794c3edc6b383262db172637fb207ed9c339`.

## What works

- **Clock panel:** notifications on the left (calendar and system ones
  only, never messages), a mini calendar on the right (Monday first, today
  marked, arrows for other months), a **Do not disturb** pill top left,
  Clear all. It shrinks to the calendar alone when there is nothing to show.
- **Notifications:** Meridian now answers the standard notifications
  service apps use. A new one shows as a card under the top bar on the
  right for a few seconds; Do not disturb keeps them quiet (urgent ones
  still show).
- **Sound panel:** volume slider, mute, output devices, a live microphone
  meter, microphone mute, input devices. The speaker icon follows the
  volume.
- **Wi-Fi panel:** Wi-Fi, Bluetooth and Airplane mode tiles; the network
  list with signal and padlock; joining a network with a password (a wrong
  password is said clearly and nothing is left behind); Bluetooth devices.
  Airplane mode puts back exactly what was on before.
- **Battery panel:** percentage, bar, time left or time to full; **Saver,
  Balanced, Performance** (your answer, D30); "Using the most power" (the
  busiest apps over the last minute); Lock, Sign out, Restart, Shut down.
- **Search** (Ctrl+Space, Ctrl+K, the magnifier): apps and files in your
  home folder, forgiving typos ("holday" finds holiday-song.mp3), and apps
  by what they do ("keyboard" finds Shortcuts). Enter opens the top result.
- **Screenshot tool** (Ctrl+Shift+S, the camera icon, "Take a screenshot"
  in the desktop menu): the screen freezes and dims; **Area** (drag),
  **Window** (click one) or **Full screen**. Saved to Downloads as
  "Screenshot 2026-11-19 14.05.33.png", copied to the clipboard (paste it
  into Brave, for example), and a "Screenshot saved" notification. Escape
  cancels. Recorded in the audit log on organization computers.
- **Full screen:** apps can now fill the whole screen (F11 in Brave). Move
  the pointer to the top edge and the top bar comes back; the screenshot
  shortcut still works on top.
- **Apps asking for a screenshot** go through Meridian's new portal
  (`meridian-portal`): you get the same tool and choose, so no app can take
  a picture of your screen without you seeing it.
- **New file icons** from the blueprint (page, folded corner, coloured
  badge), used in search results.

## Your answers this milestone

- D29: the look gets four upgrades (Inter font, smooth motion, depth on
  panels, richer highlights) in one visual pass once every feature works.
- D30: power-profiles-daemon added for the power mode tiles; "Using the
  most power" means the busiest apps over the last minute.

## Please check (my choices)

Listed at the end of `architecture/milestone-9.md` (decision D31):
search limits and order, where the screenshot toolbar sits, file names,
what happens when an app asks for a screenshot, the switcher button in
full screen.

## What does not exist yet

See `docs/known-gaps.md`, Milestone 9.

## Waiting for your answer

Still open: the prototype file and the questions in `docs/open-questions.md`.
