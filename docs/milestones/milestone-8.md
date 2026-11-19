# Milestone 8 write-up: Shortcuts app

Date: 2026-11-19. ISO: `distro-name-20261119-milestone-8-amd64.iso`, 1.1G.
SHA-256: `2ecfd268ae8e3d12b30c7325b0810df40739dbdf945d668f710b2c3ffdc3a046`.

## What works

- **Shortcuts**, a new app in the drawer (System, keyboard tile).
- **Your shortcuts:** each with its keys on a button. Click it, press the new
  keys: saved at once, with "Saved". Reset puts back the default;
  "Reset all shortcuts" at the bottom.
- **The rules:** Ctrl or Alt required; copy, paste, undo, save, print,
  find, select all, Alt+F4 and Alt+arrows are protected; clashes name the
  other shortcut ("Already used for Open the window switcher").
  Recording always ends: after 10 seconds, Escape, or a click elsewhere.
  System shortcuts pause while recording, so they can be recorded.
- **Custom shortcuts:** "Add a shortcut" opens an App, a File or a Web page,
  named automatically ("Open VLC"). Re-record or delete each. Nothing can
  run a command.
- **Fixed** (Lock screen, Super+arrows) and **In every app** listed for
  reference; **Set by IT** on organization computers (Managed), and IT can
  lock any shortcut.
- Search filters everything.
- On organization computers each change is in the audit log.
- **Keyboards:** tested with French AZERTY and German QWERTZ: the shortcuts
  work and need no AltGr; AltGr characters are untouched. A test checks this
  for every default.
- **Fixed along the way:** every session used the US keyboard layout,
  whatever had been chosen. It now follows the choice.

## Your answers this milestone (D28)

Search, Messages and Take a screenshot stay hidden until they exist; custom
shortcuts open Apps, Files and Web pages (Folder and Conversation later).

## Please check (my choices)

The Super+arrow keys are listed under Fixed; the window layout is mine (the
prototype has not arrived). See the end of `architecture/milestone-8.md`.

## What does not exist yet

See `docs/known-gaps.md`, Milestone 8.

## Waiting for your answer

Still open: the prototype file and the questions in `docs/open-questions.md`.
