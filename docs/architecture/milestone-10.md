# Milestone 10 architecture: Audit Log, protected apps, Appearance Studio

The "Architect phase" record for Milestone 10 (blueprint 7.2, 7.3, 7.4),
written before the code. It includes your answers of 2026-11-19 (decision
D32). Built in four parts, each tested before the next.

Much of the base exists since Milestone 3: the tamper-evident log store
(each record chained to the previous one with a hash), "verify integrity",
forwarding to the organization's own log server, and the
`[security.protected_apps]` settings.

## Part 1: Auditors and the Audit Log app

- **Auditors are separate people (your answer, D32).** IT marks accounts as
  auditors (`meridianctl auditor add NAME`, administrator password; it puts
  the account in the `meridian-auditors` group). Only an auditor's own
  password opens the log; the computer's administrator cannot, unless IT
  made them an auditor too. Enforced by a polkit rule on the system service,
  not by the app.
- **Organization computers only**, and listed in the drawer only for
  auditors. Personal computers record nothing, so there is nothing to show.
- **Opening it is logged** ("Viewed the audit log") before anything is shown.
- The app (`meridian-audit-log`, in meridian-apps): a table **Time, User,
  Category, Action, Details**, newest first, **updating live**; category
  filter chips and a search box; administrator actions marked **amber**,
  permanent deletions **red**.
- **Verify integrity:** recomputes the whole chain; says "Intact (N
  records)" or where it was altered. The check itself is logged.
- **Export to CSV** in Downloads ("Audit log 2026-11-19.csv"); the export
  is logged.
- One password per window: the service remembers that this window was
  unlocked until it closes, so live updates do not ask again.
- Minimum window size and narrow layout (the Details column folds under the
  Action), right-to-left mirroring.

## Part 2: Protected apps (Terminal, Appearance Studio)

- IT's policy, per app (organization computers only; personal computers
  always open directly): **open**, **password** (administrator password,
  through polkit), or **hidden** (not in the drawer, search or shortcuts,
  and refused if started another way). Default for the government example
  policy: password.
- **Terminal:** starting it (drawer, search, shortcut) goes through the
  system service: if protected, the administrator password prompt appears
  first; without it, Terminal does not open. **Every session is logged**,
  with whether a password was required. **Every command typed** is logged on
  organization computers (blueprint 7.4).
- **Appearance Studio:** when protected it opens to "Administrator access
  needed"; once unlocked, a **Lock** button locks it again. When not
  protected, it opens directly and Lock is hidden.
- **Changes to the protection policy are logged** (the service compares the
  policy with what it last saw, at start and when the files change).

## Part 3: Themes

- Five themes: **Graphite** (today's look), **Midnight** (blue-black),
  **Forest** (dark green), **Daylight** (light), **Sand** (warm light).
  The four new palettes are my proposal (your answer, D32), checked for
  readable contrast, shown to you as pictures before they are final, and
  fine-tuned in the visual pass (D29).
- All in `theme/tokens.toml`, so one file still drives every colour.
- A theme change applies everywhere at once: top bar, panels, menus,
  windows' frames and title bars, our apps, and the GTK and Qt themes that
  dress Brave, VLC and the others (generated from the same tokens).

## Part 4: Appearance Studio

- **Theme** cards with a small preview of each.
- **Window colorway:** Accent, Title bar (its text turns dark or white by
  itself), Window highlight; full colour pickers, each with **Reset to
  Automatic**.
- **Icon packs:** Standard tiles, Outline, Monochrome, each with a six-icon
  preview and Use / In use. **Upload your own:** pick a folder of images
  named after the apps they replace (`calculator.svg`, `brave.png`);
  matching images form a custom pack, other apps keep the standard tiles;
  it reports what matched and what was skipped; custom packs can be
  deleted.
- **Uploads are made safe:** PNG and SVG only, at most 1 MB each; SVG files
  with scripts, links to other files or embedded web content are refused;
  every image is redrawn into a fresh PNG before use, so nothing from the
  original file is kept. The pack becomes a standard icon theme that every
  app uses.
- Every change applies system-wide and is logged ("Changed the theme from
  Graphite to Forest").

## New pieces

- `meridian-audit-log` and `meridian-appearance` (meridian-apps),
  `meridian-terminal` (the small launcher that asks before starting foot).
- Polkit actions: read the log (auditors), open Terminal, unlock
  Appearance Studio. A polkit rules file for the auditors group.
- `resvg`, a pure-Rust library, to read uploaded SVG icons safely. No new
  packages in the ISO.

## Pure logic, tested

- Who may open what: purpose × policy (open, password, hidden) × app.
- Policy change detection (what changed, from what, to what).
- Audit table: filters, search, colours (amber, red), CSV export (quoting).
- Theme palettes: every text colour readable on its background (contrast
  4.5:1 or better); title text dark or white from the title bar colour.
- Icon uploads: name matching, size limit, SVG safety check.

## My choices, for you to check

- The Audit Log is listed in the drawer only for auditors.
- One password per Audit Log window (not per refresh).
- "Hidden" apps are refused even when started another way.
- Appearance Studio's "Administrator access needed" screen uses Meridian's
  standard password prompt (the one used everywhere else) behind an
  "Unlock" button, rather than a password box drawn inside the window: the
  password then never passes through the app itself.
- Terminal commands are recorded when Enter is pressed, from Meridian's
  own shell settings for Terminal; someone who deliberately switches them
  off inside Terminal is noticed at hardening (Milestone 15).

### Added while building (your answers D33 and my choices)

- Eight themes plus **Custom**: everything follows from one background
  colour you pick on the wheel; if no text colour can be read on it (a
  mid grey), the background is nudged slightly lighter or darker.
- **Your own colours** use a colour wheel (click or drag) with a
  brightness slider and a box for a hex code; a chosen text colour that is
  hard to read is shown with a warning, but allowed.
- **Transparency** goes from 0 to 60 %; more would make text hard to read.
- **Top bar designs** change at once, no restart. The bar stays dark in
  every theme (your answer). Panels open under wherever the bar ends.
- **Unlocking Appearance Studio** lasts 30 minutes or until Lock. The
  settings service itself refuses look changes while it is locked, so the
  protection cannot be bypassed with another program.
- **Other apps** (Brave, VLC, the PDF Reader…) get the new colours and
  icon pack the next time they open; open windows keep theirs until then.
  Terminal's own text area keeps its dark colours.
- **Icon packs** made from your pictures are redrawn into fresh copies and
  kept in your home folder; Delete removes them and goes back to Standard
  if the pack was in use.
- Auditors are added and removed by IT with `meridianctl auditor add NAME`
  (Settings → Account comes in Milestone 14). The prompt says "Auditor
  password needed" and names the auditor; the record says whose password
  was used.
