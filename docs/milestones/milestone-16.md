# Milestone 16 write-up: Hardening (decisions D50, D51)

Date: 2026-11-30. ISO: `amana-20261130-milestone-16-amd64.iso` (in `out/milestone-16-final/`).
SHA-256: `88865db8b4a8c27b4632041cf5932a0d2d65a961a78040cb1cf70b1b717fea6c` (1.29 GB).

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
- **Organization computers: only IT is administrator** (D56; unit-tested,
  not yet in a VM).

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
