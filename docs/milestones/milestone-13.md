# Milestone 13 write-up: Remote help (organization mode)

Date: 2026-11-24. ISO: `distro-name-20261124-milestone-13-amd64.iso`.
SHA-256: `9a1db39cffe5f13ba5889143d48c0cdb1371ce34f5276268b4058b205f8eab0c` (1.24 GB).

## What works

The whole consent flow from the blueprint, on organization computers only:

- **Request dialog:** "[Name] from your IT department wants to see your
  screen", a green **Verified IT staff** badge, team, ticket and problem, a
  plain explanation, **Decline / Allow viewing**, and a countdown; it
  declines itself after **60 seconds**.
- **While IT is viewing:** an orange **"IT is viewing"** pill on the top bar
  and a thin orange frame round the screen.
- **Control needs a separate request** ("asks to control your mouse and
  keyboard"); if allowed, pill and frame turn **red** ("IT is controlling").
- **The pill opens a panel:** who is connected, what they can do now, a
  timer, **Take back control**, **Pause: hide my screen** (grey dashed
  frame) / Resume, and **End session**.
- **After:** a summary (how long IT viewed and controlled, ticket, who
  ended it); the session is kept for Settings → Security.
- **Only the management system can ask** (never codes read over the phone),
  only the person at the screen can answer, and **every step is in the
  audit log**. Personal computers refuse requests.

## What doesn't exist yet

- **The picture and input don't actually travel to IT.** D41 chose
  RustDesk (self-hosted, open source, in Rust) for that; it needs the IT
  management system, which is out of scope for this build. Until then the
  "management system" is `sudo meridianctl remote-help request | control |
  end`. The place where the connection starts, pauses and stops is marked in
  the code.
- The history appears in Settings → Security once Settings exists (14).

## Tested

In virtual machines (BIOS, UEFI and Secure Boot), with 14 screenshots; one
problem found and fixed. Details in `docs/testing.md`, Milestone 13.

## Please check (my choices, D41)

- RustDesk for the future connection, our own screens for everything you see.
- After **Pause**, Resume goes back to viewing only; IT must ask again to
  control.
- The pretend IT person: "Sam Patel, IT Service Desk", ticket IT-2041.
- No dimmed background behind the request dialog (see known gaps).
