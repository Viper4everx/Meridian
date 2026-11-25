# Milestone 15 write-up: App Center (decision D46)

Date: 2026-11-25. ISO: `amana-20261125-milestone-15-amd64.iso`.
SHA-256: `8efbd3ab9196ef84806431241e2152dd750feea1aeb20f3d1ba2ea9031098303` (1.27 GB).

## What works

- **App Center**, our own Rust app store, **Flathub apps only**:
  Discover (Featured, Popular, New, Recently updated), Categories, Search,
  each app's page (screenshots, description, **permissions in plain
  words**, sizes and the shared runtime it needs, licence, website), and
  **Install / Open / Remove / Update**, Installed and Updates tabs with
  **Update all**.
- Apps are installed **for the whole computer** by meridian-daemon and
  appear in the All apps drawer straight away.
- **Personal computers** install freely; **organization computers** ask for
  the **administrator password** and record every install, removal and
  update in the audit log.
- A **quiet notice** when updates are waiting (three minutes after sign-in,
  then every 6 hours); clicking it opens App Center on Updates.
- In the drawer and Search like any app (a shopping-bag tile).

## What doesn't exist yet

See `known-gaps.md`, Milestone 15: Flathub apps show Meridian's plain tile
in the drawer (your call), installs can't be cancelled, "Also needs" can't
tell whether the runtime is already installed.

## Tested

In virtual machines (BIOS, UEFI and Secure Boot) with a real Flathub app
(Luanti): installed, opened from the drawer, removed, on personal and
organization computers. Four problems found and fixed. 477 automated tests.
Details in `docs/testing.md`, Milestone 15.

## Please check (my choices, D46)

- Apps installed for the whole computer.
- The update check timing (3 minutes after sign-in, then every 6 hours).
- The tile: a shopping bag on deep teal.
