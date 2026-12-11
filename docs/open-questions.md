# Open questions

Things that are unclear in the blueprint, or that I need you to decide.
Written 2026-11-17. Where I have a suggestion, it is marked **Suggest**.

**Blueprint versus prototype:** not checked yet, because the prototype file did
not arrive. That section will be filled in once I have it.

## Choices I made to start building (2026-11-17)

You said "build it" without answering the questions below, so I used my own
suggestions where I had one. Each is easy to reverse; tell me if any is wrong.

| Question | What I did |
| :-- | :-- |
| A3 | Milestone 1 uses `labwc`, a small window manager that is not a desktop environment, to show the wallpaper and installer. It is removed in Milestone 2. |
| A5 | Calamares is used, with its Qt and KDE libraries. |
| A6 | Brave is **not** in the Milestone 1 ISO. It arrives with the other apps in Milestone 5. |
| A7 | "Saladin" is used nowhere. |
| A8 | Demo data is live-only; an installed system starts empty. |
| A9 | Not solved: Milestone 1 has no live-session notice (see `known-gaps.md`). |
| B11 | I follow the four phases in order, without separate helper agents. |
| D1 toolkit | Not needed until Milestone 2. Still waiting for your choice. |

## E. Found while building

**E1. One color pair in the blueprint fails its own contrast rule.** Hint text
(Text 3, `#9C9FA6`) on chips and tags (Surface 3, `#36383E`) measures
**4.42:1**. The blueprint requires at least 4.5:1. On the other three
backgrounds it passes. I changed no colors. Options: lighten Text 3 slightly
(`#9FA2A9` reaches 4.58:1 on chips), or rule that hint text is never placed on
chips. A test in `crates/config` records this so it cannot be forgotten.
**Settled by D88:** every one of the new themes passes on chips too, so the
exception and its test are gone.

**E2. Firmware that is not open source.** Wi-Fi, graphics and sound on most
laptops, ThinkPads included, need small programs from the hardware makers
("non-free firmware"). Debian ships them in its own installer for this reason
and the ISO includes them. For a sovereign system this deserves a deliberate
yes from you.

**E3. The installed system's boot folder is named "debian".** Debian's
Secure Boot-signed boot loader only reads its settings from a folder with that
name, so the installer keeps it. The boot menu shows the distro name; only the
computer's own firmware boot list (F12 on a ThinkPad) shows "debian". Showing the
distro name there would mean signing our own boot loader, a larger step for
the hardening milestone.

## A. Needed before Milestone 1

**A1. The prototype is missing.** Only the blueprint was attached. Please send
`test-desktop.html` again.

**A2. Where do these files live?** I am working in a temporary cloud workspace
with no Git repository attached. It is erased when the session ends. Do you
have a GitHub repository for this project, or shall I help you create one?

**A3. What shows the screen in Milestone 1?** The Milestone 1 ISO must boot to a
live session and run a graphical installer, but Meridian's compositor arrives
in Milestone 2, and the blueprint forbids installing another desktop.
**Suggest:** a tiny temporary compositor that is not a desktop environment
(for example `labwc` or `cage`) showing only the wallpaper and the installer,
removed in Milestone 2.

**A4. Where are ISOs built?** Debian's live-build needs a Debian system with
administrator rights. On Fedora that means building inside a Debian container
or VM. On a Mac it depends on the chip: is yours Intel or Apple Silicon? On
Apple Silicon, running this amd64 system means slow emulation. I have not yet
checked whether this cloud workspace can build ISOs.

**A5. Calamares brings Qt and some KDE libraries** (not the KDE desktop). The
blueprint expects Calamares, so I assume that is fine. Confirm?

**A6. Brave inside the ISO.** Installing from Brave's own repository means the
ISO contains software Debian does not check, updates come from Brave's servers,
and Brave's terms for redistribution apply. Fine for testing. Do you want this
looked at before any public release?

**A7. Is "Saladin" (in the blueprint's file name) a project code name?** I will
not use it anywhere unless you say so.

**A8. Sample data after installing.** The installed system must "match the live
system exactly, minus the demo-only notices". Does an installed system also
drop the demo user "Amina" and the sample files and conversations?
**Suggest:** yes, a fresh install starts empty.

**A9. Where does the live-session notice go?** *Answered 2026-11-18: a card in the bottom-right corner (decision D19).* The top bar has a fixed layout
and nothing may sit on the desktop. The blueprint does not say where the notice
and its Install shortcut appear.

## B. Gaps in the blueprint

**B1. Fonts are never named.** I will take them from the prototype. If it uses
a font that cannot be legally shipped in an operating system, we need another.

**B2. Light theme colors are not given,** nor the colors for Midnight, Forest,
Daylight, and Sand. I will take them from the prototype if they are there.

**B3. Two theme systems.** Settings offers Light / Dark / Auto; Appearance
Studio offers five named themes. How do they relate? For example, does "Dark"
mean Graphite and "Light" mean Daylight?

**B4. Does audit logging run in personal mode?** *Answered 2026-11-18: no, nothing is recorded (decision D15).* Milestone 3 says every later
milestone logs its events. Section 7.4 says the Audit Log app does not exist in
personal mode. **Suggest:** in personal mode nothing is recorded at all, since
recording a home user's activity with no way to see it would be a privacy
problem.

**B5. Switching modes before Settings exists.** *Answered 2026-11-18: the installer asks; an administrator can change it later (decision D15).* The mode switch arrives in
Milestone 3 but the Connect button is in Milestone 14. **Suggest:** a small
developer command until then.

**B6.** *Answered: Milestone 5 (decision D20).* **No milestone says when third-party apps, the GTK/Qt themes, and the
"Meridian" icon theme are added.** **Suggest:** Milestone 5, when the drawer
first lists them.

**B7. The file picker.** `meridian-portal` should let apps pick files, but only
screenshots appear in the milestones. **Suggest:** with Nexus in Milestone 11.

**B8. Older apps (XWayland).** *Answered 2026-11-18: added in Milestone 5 (decision D22).* Some Linux apps still need the older X11 system.
The blueprint does not mention it. Include support so user-installed apps work?
**Suggest:** yes, added in Milestone 2 or 6.

**B9.** *Answered 2026-11-18: they act on the last window (decision D23).* **What do Cut / Copy / Paste do in the desktop right-click menu,** given
that nothing can be on the desktop? I expect the prototype answers this.

**B10. Where does the app menu appear on screen?** *Answered 2026-11-18: there is no app menu (decision D21).* It has no button. Prototype
should answer.

**B11. "Multi-agent" roles in section 2b.** I will follow the four phases
(Architect, Coder, Repair, Test) strictly in order. Do you want them literally
run as separate helper agents, which is slower and costs more, or is following
the discipline enough? **Suggest:** the discipline.

## C. Things that cannot work exactly as written

**C1. "Send to desktop" in every title bar.** Some apps, Brave included, draw
their own title bar. We can ask them to use ours, and most agree, but a few
ignore the request. Those would lack the button; the window switcher's
right-click menu still offers "Move to desktop".

**C2. Minimum sizes inside third-party apps.** We enforce each app's own stated
minimum, but cannot fix a third-party app whose layout breaks above it.

**C3. "No one can open Terminal without the password."** We can gate the
Terminal app. A determined user has other routes to a command line (text
consoles, apps that can start a shell). Closing those is real hardening work.
**Suggest:** gate the app in Milestone 10 and close the other routes in
Milestone 15.

**C4. "Every Terminal command" in the audit log.** With an existing terminal
app, commands are captured through the system's audit service. It records
programs that run, not every keystroke, and not what happens inside a remote
connection to another computer.

**C5. Unsigned kernel modules are forbidden,** so proprietary NVIDIA graphics
drivers are out. Such computers use the open driver, which can be slower. Fine
for ThinkPads with Intel or AMD graphics.

## D. Shortcut defaults that may annoy users

System shortcuts win over the focused app, so these defaults take keys away
from apps:

- **Ctrl+Shift+S** (screenshot) is "Save As" in many apps.
- **Ctrl+K** (fixed search backup) is "insert link" in mail and document apps,
  and cannot be changed.
- **Ctrl+Space** (search) is the usual key for switching input methods for
  Chinese, Japanese, and Korean.

Good news on the AltGr worry: on Linux, AltGr is its own key and is not treated
as Ctrl+Alt, so the Ctrl+Alt defaults should be safe on French and German
keyboards. I will still test it.

I am not changing any of these. Tell me if you want alternatives proposed.
