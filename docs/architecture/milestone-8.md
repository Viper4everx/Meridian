# Milestone 8 architecture: Shortcuts app

The "Architect phase" record for Milestone 8 (blueprint 7.1), written before
the code. It includes your answers of 2026-11-19 (decision D28).

## What people see

A normal app window, **Shortcuts**, in the All apps drawer under System
(tile colour `#5A7CA0`, a keyboard symbol). Top to bottom:

```
  [ Search shortcuts…                                   ]

  Your shortcuts
    Open all apps              [ Ctrl+Alt+D ]   Reset
    Open the window switcher   [ Ctrl+Alt+W ]   Reset
    Open the Clipboard menu    [ Ctrl+Alt+V ]   Reset
    Next desktop               [ Ctrl+Alt+Right ] Reset
    Previous desktop           [ Ctrl+Alt+Left ]  Reset

  Custom shortcuts
    Open VLC                   [ Ctrl+Alt+P ]   Delete
    + Add a shortcut

  Fixed
    Lock screen                  Super+L

  Set by IT                    (organization computers only)
    Open the intranet            Ctrl+Alt+I     Managed

  In every app                 (for reference)
    Super: open all apps · F2: rename · Ctrl+X / C / V: cut, copy, paste ·
    Ctrl+Z: undo · Ctrl+A: select all · Alt+F4: close window ·
    Alt+arrows: back and forward in Nexus

                                         Reset all shortcuts
```

- **Changing a shortcut:** click its key chip; it reads "Press keys…".
  Press the new combination: it is saved at once and the row says "Saved".
  Reset (greyed when already the default) puts back the default.
- **Your answers (D28):** Search (Ctrl+Space), Messages (Ctrl+Alt+M) and
  Take a screenshot (Ctrl+Shift+S) are **hidden until their features exist**
  (Milestones 9 and 12). Their keys stay reserved meanwhile. The blueprint's
  "Open the app menu" is left out: there is no app menu (D21).
- **Custom shortcuts:** "Add a shortcut" opens a small form: **Opens** (App,
  File or Web page; your answer: Folder and Conversation come with Nexus and
  Messages), **Which one** (a list of apps, a file chooser, or a web
  address), **Keys** (recorded like above). Named automatically: "Open VLC",
  "Open report.pdf", "Open example.org". Each can be re-recorded or deleted.
  **Nothing can run a command or script:** a custom shortcut is only
  "open this app / file / web page", checked again by the compositor.
- **Set by IT** only appears on organization computers, read-only, marked
  Managed.
- Search filters every section as you type.

### Recording rules (blueprint)

- The combination **must include Ctrl or Alt**.
- **Refused if already used**, naming the other use: "Already used for Open
  the window switcher". Hidden shortcuts count ("Already used for Take a
  screenshot, which arrives later").
- **Protected keys** are refused: Ctrl+C, Ctrl+V, Ctrl+X, Ctrl+Z, Ctrl+Y,
  Ctrl+Shift+Z, Ctrl+S, Ctrl+P, Ctrl+F, Ctrl+A, Alt+F4 and Alt+arrows.
  ("Ctrl+C is copy in every app.")
- **Recording always ends cleanly:** a combination, Escape, clicking
  elsewhere, closing the window, or **10 seconds** without a key all end it;
  the old shortcut stays unless a new one was accepted.
- While recording, the compositor **pauses system shortcuts** (otherwise
  pressing Ctrl+Alt+D would open the drawer instead of being recorded). The
  pause ends by itself after 12 seconds, so a crashed app cannot leave
  shortcuts off.

### International keyboards (blueprint)

Shortcuts follow the letter printed on the key (French AZERTY "A" is A).
Every default uses keys reachable **without AltGr** on US, French AZERTY and
German QWERTZ layouts; a test checks this with the real layout files.

## How it fits together

```
Shortcuts app (meridian-shortcuts, new crate crates/apps)
   reads and saves through the settings service (org.meridian.Settings1)
   asks the compositor to pause shortcuts while recording

settings (layers: defaults → IT policy → the person's own)
   [shortcuts]          all_apps = "Ctrl+Alt+D", …        (exists)
   [custom_shortcuts]   list = [ {name, opens, target, keys}, … ]
   [it_shortcuts]       list = [ … ]   IT only (people cannot write it;
                                       read on organization computers only)

meridian-comp
   builds its table from those layers at start and again whenever the
   settings service says shortcuts changed
   PauseShortcuts(on) over D-Bus (ends by itself after 12 s)
   a custom or IT shortcut runs `meridian-shell open app|file|web TARGET`
       app  → the app's own start command from its desktop entry
       file → the file's usual app (xdg-open, from xdg-utils)
       web  → Brave with that address (http and https only)
```

Every change is already recorded by the settings service on organization
computers ("Setting changed: shortcuts.all_apps …", blueprint: "settings
and shortcut changes").

## Pure logic (`meridian-wm/src/shortcuts.rs`, tested)

- The catalogue of system shortcuts: settings key, name, default, whether it
  is shown yet, whether it can be changed.
- Building the table from settings: defaults, the person's changes, custom
  and IT shortcuts; broken entries skipped, never crashing.
- `check(combo, for)` → OK, or why not (no Ctrl/Alt, protected, used by …).
- The recorder: keys, modifiers alone, Escape, focus lost, window closed,
  the 10-second timer.
- Custom shortcuts: reading and writing the settings list, automatic names,
  web addresses only http(s).
- Keyboard layouts: every default key exists without AltGr on us, fr, de.

## My choices, for you to check

- The Super+arrow keys (snap, maximize, restore; blueprint 4.4) are listed
  under **Fixed** with Lock screen, so people can find them.
- The layout of the window (sections in the blueprint's order, one column)
  is mine; the prototype has not arrived.
