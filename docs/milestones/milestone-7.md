# Milestone 7 write-up: Floating window switcher

Date: 2026-11-18. ISO: `distro-name-20261118-milestone-7-amd64.iso`, 1.15 GB
(smaller than Milestone 6 because Thunderbird is gone, decision D25).
SHA-256: `2db5a1c46f51e850119f9817d198bbdc4e6f82d82f9765b56fc664096f2aa0ba`.

## What works

- **A round button** at the middle of the right edge on every desktop:
  accent colour, light rim, glow, white "layers" symbol. Always on.
- **Click it:** the List panel "Open on desktop N" (your default, D26), one
  row per window with its app tile; the current window is marked, minimized
  ones are faded and labelled. Click a row to bring that window forward.
- **Right-click a window:** Maximize (or Restore size), Close window, and
  Move to desktop › with the other desktops and how many windows each has.
  The switcher stays open and updates.
- **Scroll over the button** to bring windows forward one by one, with a
  label like "Budget 2027.xlsx, 2 of 3".
- **Ctrl+Alt+W** opens it with the next window highlighted; arrow keys,
  Enter and Escape work through the list, menu and desktops.
- **Drag the button** anywhere; it stays where you put it (also after
  restarting, on an installed computer).
- **Icons style** for those who choose it in the settings: tiles fan out
  around the button, away from the screen edge.
- **The minimize button is back** in title bars.
- Thunderbird removed (your decision D25); the desktop-menu changes you
  asked for (D24) are included.
- Also fixed: the desktop right-click menu assumed a 1280 × 800 screen.

## Please check (my choices)

Listed at the end of `architecture/milestone-7.md`: dialogs are not listed
separately (they come with their window), windows are listed in the order
they were opened, the button's place is remembered per person rather than
as a setting, and the shapes are drawn by me.

## What does not exist yet

See `docs/known-gaps.md`, Milestone 7: changing the style and colours needs
the Settings app (Milestone 14); one button only, on the first screen.

## Waiting for your answer

Still open: the prototype file and the questions in `docs/open-questions.md`.
