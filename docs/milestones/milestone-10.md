# Milestone 10 write-up: Audit Log, protected apps, Appearance Studio

Date: 2026-11-23. ISO: `distro-name-20261123-milestone-10-amd64.iso`, 1.2G.
SHA-256: `32c32ad68e1c047985757443e9fdbeb6e3a4f7f7f27e8c01de625fee0d7e4643`.

## What works

- **Audit Log** (organization computers, auditors only): every record
  newest first, updating live; category chips and search; administrator
  actions in amber, permanent deletions in red; **Verify integrity** says
  whether anything was changed; **Export** to a spreadsheet file in
  Downloads. Opening, checking and exporting are all recorded.
- **Auditors are separate people** (your answer, D32): IT makes someone an
  auditor with `meridianctl auditor add NAME`. Only an auditor's own
  password opens the log; the computer's administrator cannot.
- **Protected Terminal** (organization computers): IT chooses open,
  administrator password, or hidden. Every Terminal session is recorded,
  with whether a password was asked, and so is every command.
- **Protected Appearance Studio**: "Administrator access needed" with
  Unlock; a Lock button. The settings service itself refuses look changes
  while it is locked. IT can hide it entirely.
- IT's changes to that protection are recorded.
- **Appearance Studio**:
  - **Themes:** Graphite, Midnight, Forest, Daylight, Sand, Black, Glass,
    Frost, and Custom (one colour of your choice; the rest follows).
  - **Window colorway:** accent, title bar (its text turns dark or white by
    itself), window highlight and text colour, each from a **colour
    wheel**, with Reset to Automatic.
  - **Transparency:** menus, panels and Meridian's windows, 0 to 60 %.
  - **Fonts:** DejaVu Sans, Inter, Noto Sans, Atkinson Hyperlegible.
  - **Top bar:** Full width, Floating, Islands (rounded, rectangular,
    parallelogram). (Solid was later folded into Full width.)
  - **Icon packs:** Standard, Outline, Monochrome, and your own uploaded
    pictures, checked for safety, with a report of what matched.
  - Everything applies at once across the desktop; other apps (Brave, VLC)
    follow the next time they open. Every change is recorded on
    organization computers.

## Added after the milestone (your request, D34)

- **Navy** is the default theme: deep navy with silver title bars (any
  title bar colour can still be chosen; Graphite stays available).
- **Wallpapers** drawn for Meridian at 1920×1080 and 3840×2160: **Tide**
  (the default), Ridges, Aurora and Bloom, plus the plain grey and "Use my
  own picture" in Appearance Studio. Larger screens get the 4K copy.
- **Sign-in and lock screens** show each person's chosen wallpaper (your
  request), with cards in Navy. A person's own picture is then visible on
  the sign-in screen to anyone at the computer.
- Fixed: after a session was force-closed, signing in again failed.
- **Title bars** have a clear line between them and the window's contents
  (your request): two pixels in the title text colour, faint, so it shows on
  light and dark title bars.
- **Sign-in screen without a box** (your request): just an account chooser
  (every account on the computer, such as Admin on organization computers)
  and a password field with a round arrow to sign in, floating on the
  wallpaper. Enter also signs in. The lock screen and the password prompt
  keep their card for now.
- **Sign-in, lock and password screens follow each person's theme**
  (your request): their colours, not only their wallpaper. Choosing another
  account on the sign-in screen switches to that person's look. Someone who
  has not signed in yet gets Navy.
- **See-through top bar slider** in Appearance Studio, under Top bar (your
  request): 0 % (solid) to 80 %, with "Use the standard" for the usual
  42 %. The Solid design is always solid. Please check: I chose 80 % as the
  limit (menus stop at 60 %) because the bar only holds white symbols and
  the clock.
- Fixed: the wallpaper and colour files for the sign-in screen could
  overwrite each other when saved at the same moment.
- **Neon theme** (your request): cyberpunk cyan and purple on blue-black
  (your choice of colours).
- **Top bar designs, each its own picture** (your answers): Full width,
  Floating, Rounded islands, Rectangle islands, Parallelogram islands.
  **Solid was removed**: Full width with the see-through slider at 0 % is
  the same; anyone who had Solid gets exactly that.
- **Parallelogram islands reshaped to your picture**: steep slants (24
  pixels across the bar's height), and the outer sides of the first and
  last islands are upright, flush with the screen's sides. Neighbouring
  islands sit close, with an even 10-pixel slanted gap (your request).
- **Glowing outline** switch for the island designs: coloured edges like
  your picture. Neon alternates cyan and purple; other themes use their
  accent colour.
- Please check (my choice): with islands, the right side is now three
  islands (tools; network, sound and battery; clock), like your picture,
  instead of one. The bar still has the same things in it; I did not add
  your picture's RAM, CPU or window title, as they are not in the
  blueprint. Say if you want them.

## Your answers this milestone

- D32: auditors are separate people; I proposed the four new theme
  colours (you approved them).
- D33: also Black, Glass and Frost themes, your own colours from a wheel,
  transparency, text colour and font choice, and top bar designs with
  island shapes. The top bar stays dark in light themes.

## Please check (my choices)

Listed at the end of `architecture/milestone-10.md`: the Audit Log only in
auditors' drawers, unlocking for 30 minutes, the 60 % transparency limit,
the Custom theme's readability adjustment, and others.

## What does not exist yet

See `docs/known-gaps.md`, Milestone 10.

## Waiting for your answer

Still open: the prototype file and the questions in `docs/open-questions.md`.
