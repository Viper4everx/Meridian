# Milestone 16 write-up: Hardening (decisions D50, D51)

Date: 2026-12-01. ISO: `amana-20261201-milestone-16-amd64.iso` (in `out/milestone-16-v3/`).
SHA-256: `c7bd92eb3792f7536f86b6886ca3f08bde79cf4ce5c036d9cc9d28ec4b3ff86e` (1.29 GB). **Milestone 16 is finished** (the fingerprint reader waits for a real-hardware test).

## What works (tested in VMs)

- **Firewall:** on from start-up. Nothing from outside can start a
  connection; outgoing is allowed. Settings → Security: Off needs the
  administrator password every time; on organization computers it stays on
  and IT can add rules.
- **Automatic security updates:** daily, security only, never a restart by
  itself. When one needs a restart, a card with **Later** and **Restart
  now**. Cards can now have buttons.
- **Accounts:** the first account is the administrator; later ones are
  regular users (already so; checked).
- **Sign-in, lock screen and administrator prompts** use the new
  password-or-fingerprint rules; typed passwords work as before.

- **Disk encryption with the security chip + PIN** (tested 2026-12-01 in
  a VM with a pretend chip): installed onto an encrypted disk, unlocked
  with the passphrase, set up PIN 2468 in Settings → Security, restarted,
  the PIN unlocked the disk.
- **Organization computers: only IT is administrator** (D56): tested with
  an organization install; a regular person in the `sudo` group is refused
  by `sudo`, and administrator prompts ask for IT's password.
- **Start-up wording:** "Enter your PIN" and "Enter your disk passphrase".
- **Reminders start at sign-in** (fixed during these tests).

## Built, not yet tested

- **Fingerprint:** "Use fingerprint" buttons and Settings → Account →
  Fingerprint. Needs a real reader (your laptop).
(Disk encryption with the security chip + PIN is now tested: see below.)

Details: `architecture/milestone-16.md`; tests: `testing.md`; gaps:
`known-gaps.md`, Milestone 16.

## Please check (my choices)

- The "Use fingerprint" button (you said continue).
- The PIN is set up after the first sign-in (Settings → Security), not in
  the installer; at least 4 characters.
- "Erase disk" now makes a separate `/boot` and uses a swap file.
- After "Later", the restart card comes back 8 hours later.
