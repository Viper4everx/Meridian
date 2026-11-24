# Milestone 6 write-up: Desktop surface and window styling

Date: 2026-11-18. ISO: `distro-name-20261118-milestone-6-amd64.iso`, 1.24 GB.
SHA-256: `5efe349fbb06757f1f6db0c25274a98f0c7a098ff465ba9f513ea92e67705233`
(rebuilt with your menu changes, D24; the first Milestone 6 ISO was
`5401d827…7627fb`).

## What works

- **Right-click the empty desktop** for the desktop menu: Applications,
  Nexus (greyed out until Nexus exists), the Cut / Copy / Paste row, Show
  desktop, Arrange windows and Clipboard, each with a small symbol (your
  changes after trying it, D24). Clipboard is greyed out until something
  has been copied. Arrow keys, Enter and Escape work too, and the menu always
  stays on screen.
- **Cut / Copy / Paste act on the last window you used** (your answer,
  D23). Greyed out when no window is open.
- **Show desktop** hides the windows of the current desktop; the item then
  reads **Show windows** and brings them back.
- **Arrange windows** puts every window of the desktop in a grid, never
  smaller than a window's minimum; if that cannot work, they are cascaded.
- **Clipboard history** (blueprint 4.8): the last 5 copied texts, newest
  first, each with the app it came from. Click one to copy it again
  ("Copied again, ready to paste"). Ctrl+Alt+V opens the same list. Kept in
  memory only, and never anything an app marks as a password.
- **Send to desktop** (blueprint 4.5): a button in the middle of every
  Meridian title bar opens a menu of the other desktops; the window moves
  there and that desktop's pill pulses.
- **The desktop holds nothing** (blueprint 4.5b): there is no Desktop
  folder (apps that save "to the Desktop" save to Documents), and nothing
  can be dropped on the desktop.
- **A place for widgets** exists (for later), with no widgets in it.
- **Fixed along the way:** Ctrl+Alt+D now opens the drawer; X11 apps (VLC)
  get the keyboard properly and open even right after sign-in (two
  Milestone 5 gaps); a dialog always stays above its window.
- Right-to-left languages mirror the menus.

## Please check (my choices)

- **Dialogs stay above their window**, and clicking the window brings its
  dialog to the front (decision D23). The blueprint does not mention
  dialogs; I added this because VLC's first-run dialog opened hidden
  behind VLC and VLC then ignored the keyboard.
- The other choices listed in D23: history in memory only, password-marked
  copies never kept, cascade instead of squeeze.
- The greyed-out Cut / Copy / Paste look (the theme's secondary text
  colour) is quite subtle on the dark theme.

## What does not exist yet

See `docs/known-gaps.md`, Milestone 6. The main ones:

- "Show Nexus" and "Take a screenshot" are hidden until those exist (your
  answer).
- In the Terminal, the menu's Copy presses Ctrl+C, which there means "stop
  the program" (terminals copy with Ctrl+Shift+C). Needs a decision later.
- Copies made in X11 apps are not added to the history.
- Menus are in English in every language (no translations exist yet).

## Waiting for your answer

Still open: the prototype file, a GitHub repository to push to, and the
questions in `docs/open-questions.md`.
