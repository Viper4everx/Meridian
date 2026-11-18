# Milestone 3 write-up: Audit logging foundation

Date: 2026-11-18. ISO: `distro-name-20261118-milestone-3-amd64.iso`.
SHA-256: `854e8c1b7dffcc2a9ecbefc0fed7fc2722df6bde4d06441cc03e223dfbe3a122`.

## What this ISO is, honestly

As the plan said, there is little new to see. The desktop looks the same
as Milestone 2. What changed is underneath: the computer now knows what it
is for, and on organization computers important actions are recorded in a
log that shows if anyone tampered with it.

## What works

- **The installer asks "What is this computer for?"**: Personal use or
  Organization use, with a plain explanation of each. Personal use is
  pre-selected. (Your decision, D15.)
- **Personal computers record nothing.** Not locally, not anywhere.
- **Organization computers record**, from sign-in onward: sign-in and
  sign-out, lock and unlock, apps opened and closed, desktop switches,
  windows snapped, maximized, restored, moved and resized, setting changes,
  administrator passwords accepted, the computer's purpose changing, and
  anyone reading or checking the log.
- **Nothing private can get in.** Each kind of event only has room for what
  may be recorded: a message event has a place for the conversation and none
  for the text; a clipboard event has the kind of content and the app, never
  the content. Anything extra is refused. Window titles are not recorded
  (they can contain message text). Secret settings show as "(hidden)".
- **Tampering shows.** Each record carries a fingerprint of the one before.
  `meridianctl verify` checks the whole chain and names the first record
  that was changed, removed, added or reordered, or says the end was cut
  off.
- **Each record goes to a central log server at once**, so an administrator
  of one computer cannot erase history. If the server is unreachable, nothing
  is lost: records are sent when it comes back. For now this is a stand-in
  server on the same computer (see below).
- **Records are kept 5 years** by default, then removed month by month, and
  never before the server has them.
- **Reading the log needs the administrator password** (the auditor's own
  password comes with the Audit Log app in Milestone 10).
- **Connecting or disconnecting later:** `meridianctl purpose organization`
  or `personal`, with the administrator password. Recorded. (Your answer:
  personal users may want this too. The Settings button comes in
  Milestone 14.)
- **Settings have one owner now:** defaults, then IT policy, then the
  person's own choices. IT-locked settings refuse changes; the screen-lock
  time is a maximum people can go under. On personal computers IT policy
  files are ignored. `meridianctl settings list` shows each setting and
  where it comes from.
- **Also fixed:** new windows sometimes opened partly below the screen.

## Try it

On an organization install, in the Terminal (Super):

```bash
meridianctl status
```

```bash
meridianctl log
```

```bash
meridianctl verify
```

## What does not exist yet

See `docs/known-gaps.md`, Milestone 3. The main ones:

- **The central server is a stand-in** on the same computer, without
  encryption. A real one has to run elsewhere; that needs a decision on
  where (your organization's server, or one we provide).
- Files, sharing, messages, clipboard, shortcuts, appearance, remote help,
  screenshots and Terminal commands are not recorded yet: those features
  come in later milestones, and their event kinds are ready.
- No Audit Log app (Milestone 10); `meridianctl` stands in.
- The installer's summary page does not repeat the Purpose choice.

## Waiting for your answer

1. **Where will the real central log server run?** Your organization's own
   server, a service we build, or an existing product (for example a syslog
   server)? This decides the connection format. No rush: the stand-in works
   until then.
2. Still open: the prototype file, a GitHub repository to push to, and the
   questions in `docs/open-questions.md`.
