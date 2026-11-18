# Milestone 5 write-up: All apps drawer

Date: 2026-11-18. ISO: `distro-name-20261118-milestone-5-amd64.iso`, 1.24 GB.
SHA-256: `c59b08a8adbd5fc9bb386442a909e80cfb155a3846ac5bd65a9ceb94bbf7c934`.

## What works

- **Tap Super (or Ctrl+Alt+D) and the All apps drawer opens** in the middle
  of the screen, over a gently dimmed desktop, with the top bar still
  visible. Tap Super again, press Escape or click beside it to close.
- **List only**, under the blueprint's category headings, each app with its
  coloured tile. The drawer has the same accent outline as the focused
  window and never changes size; the list scrolls inside.
- **Search at the bottom**, ready for typing: it filters at once and
  forgives typos ("brvae" finds Brave, "thunder" finds Mail). Enter opens
  the first result. Arrow keys move the highlight.
- **Right-click an app: Open on desktop**, then a desktop. The app opens
  there and that desktop's pill pulses.
- **The apps** (your choices, decision D20): Brave (from Brave's own
  repository), Mail (Thunderbird), VLC, PDF Reader (qpdfview), Task Manager
  (qps) and Terminal. Apps people install later appear too, with a fallback
  tile in a colour of their own.
- **They look like Meridian:** dark colours in Qt and GTK apps, and a
  "Meridian" icon theme made from our tiles, so the apps' own windows use
  our tiles too.
- **Older X11 apps run** (your answer, decision D22): VLC 3 needs X11, so
  Meridian now includes XWayland. X11 windows get Meridian's frame, and
  their menus work.
- **Power, Lock and Settings live in the battery indicator** (your decision
  D21): click the battery (a plug on computers without one) for Lock, Sign
  out, Restart and Shut down. Live mode shows only Restart and Shut down.
- Right-to-left languages mirror the drawer.
- **Fixed a start-up fault** that had existed since Milestone 2: now and
  then the session failed to start and returned to the sign-in screen after
  90 seconds (systemd lost the compositor's "ready" message). It showed up
  more often with this milestone's extra start-up work.

## Changes from the blueprint, at your request

- No app menu and no Ctrl+Alt+A; no pinning (decision D21).
- Power, Lock and Settings in the battery indicator instead of the app
  menu's footer.

## What does not exist yet

See `docs/known-gaps.md`, Milestone 5. The main ones:

- Settings, Calculator, Calendar, Shortcuts, Appearance Studio and Audit Log
  are not in the drawer yet (built in later milestones); Notes, Contacts and
  Image Viewer will be built in Rust later (your choice).
- Thunderbird draws its own title bar (its toolkit cannot hand it to
  Meridian), so it has no Meridian frame or focus outline.
- An X11 app started in the very first seconds after sign-in does not open
  (XWayland is still starting).
- The tile symbols are mine, not the prototype's.
- Settings is missing from the battery menu until the Settings app exists.

## Waiting for your answer

Still open: the prototype file, a GitHub repository to push to, and the
questions in `docs/open-questions.md`. One older test ISO is in `out/`
(`m5-fourth-build.iso`); it can be deleted if you agree.
