# Milestone 13 architecture: Remote help (organization mode)

The "Architect phase" record for Milestone 13 (blueprint section 8,
"Remote help (consent-first)"), written before the code. The blueprint asks
me to choose between RustDesk and our own implementation and explain why:
decision D41. Built in four parts, each tested before the next.

Remote help exists **only on organization computers**; on personal
computers no request is ever accepted and nothing about it is shown
(blueprint section 1).

## What this milestone builds, and what it doesn't

- **Built:** the whole consent flow on your side of the screen, exactly as
  the blueprint describes, against a **pretend IT request** (the IT
  management system is out of scope, blueprint section 1): the request
  dialog, the orange and red states, the separate control request, the
  panel with Pause and End, the summary, the history for
  Settings → Security, and the audit log.
- **Not built yet:** the picture and the mouse and keyboard actually
  travelling to IT. That needs the management server and the RustDesk
  connection (D41). This milestone leaves one clearly marked place where
  the connection starts, pauses and stops, so it plugs in without changing
  anything you see.

## Part 1: the session rules (a small library with tests)

A new library, `meridian-remote`, holds the rules as a **state machine**
(a list of situations and the only allowed ways to move between them):

- **Nothing happening** → IT asks to **view** → you see the request.
- **Asking to view:** Allow viewing → **IT is viewing**; Decline, or **60
  seconds** without an answer → back to nothing (recorded as declined or
  declined automatically).
- **IT is viewing:** IT asks to **control** (a separate request) → **asking
  to control** while viewing goes on; Allow → **IT is controlling**;
  Decline or 60 seconds → back to viewing.
- **IT is controlling:** Take back control → viewing.
- **Pause: hide my screen** (while viewing or controlling) → **paused**: IT
  sees nothing and can do nothing; Resume → **viewing** (my choice: after a
  pause, IT has to ask again for control; please check).
- **End session** (you or IT), from any of these → the **summary**: who,
  ticket, how long IT viewed and controlled, who ended it.
- Every move is **recorded in the audit log** ("Remote help: Sam Patel (IT)
  started viewing, ticket IT-2041"), and finished sessions are kept for
  Settings → Security (Milestone 14).
- Anything else is refused (for example, a control request when IT isn't
  viewing, or a request from someone other than the management system).

## Part 2: the service

- The **system part of meridian-daemon** (it runs for the whole computer)
  keeps the one session, its timers and its history
  (`/var/lib/meridian/remote-help.jsonl`), and tells the desktop about every
  change.
- **Only the management system can ask** (blueprint: "connections only from
  verified IT staff through the management system, never from codes read
  over the phone"). Until it exists, the pretend management system is an
  administrator command:
  `sudo meridianctl remote-help request` (then `control`, `end`).
- **Only the person signed in at the screen can answer** (allow, decline,
  take back, pause, resume, end).

## Part 3: what you see

- **Request dialog** in the middle of the screen: "Sam Patel from your IT
  department wants to see your screen", a green **Verified IT staff**
  badge, the ticket number and problem, a plain explanation of what IT will
  and won't be able to do, **Decline** / **Allow viewing**, and a countdown
  ("Declines automatically in 45 seconds"). The control request uses the
  same dialog: "asks to control your mouse and keyboard", **Decline** /
  **Allow control**.
- **Top bar pill** (left of the Messages icon): orange **"IT is viewing"**,
  red **"IT is controlling"**, grey **"Screen hidden"** while paused.
- **Frame around the whole screen**, drawn by the compositor: thin orange,
  red, or grey dashed while paused.
- **The pill opens a panel:** who is connected (name, Verified badge,
  ticket), what they can do right now, a timer (no Take back control: your
  answer after testing; your own mouse and keyboard always work),
  **Pause: hide my screen** / **Resume**, and **End session**.
- **After:** a summary card (how long viewed and controlled, ticket), and
  the entry kept for Settings → Security.

## Part 4: image, tests, docs

- VM tests of every path (allow, decline, 60-second decline, control
  allowed and declined, take back, pause and resume, end by you and by IT,
  personal computers refusing), audit records, BIOS, UEFI and Secure Boot.

## Tests

- The state machine: every allowed move, every refused one, both 60-second
  timeouts, durations in the summary (viewing, controlling, paused), the
  record written for every move.
- Who may ask and who may answer.
- Window sizes: the dialog and panel at their smallest, and right-to-left.
