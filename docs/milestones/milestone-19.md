# Milestone 19 write-up: roles in an organization, Admin and User (D60–D62)

Date: 2026-12-04. ISO: `amana-20261204-milestone-19-amd64.iso` (in `out/milestone-19-final/`).
SHA-256: `7e74527edb4c4e9fbaad26759fa3090a9fe84556e7af3661c3ee649b1d70f306` (1.32 GB). Starts with UEFI Secure Boot (checked).

It also has the changes since the Milestone 18 ISO: "Make a new recovery
key", Expand always in the Messages panel, the Flathub icons choice in
Appearance Studio, and Super+M for the window switcher (checked).

## What works (tested with an Admin and a User computer)

- **Two roles: Admin and User**, on organization computers only. Home
  computers have no roles, and Contacts shows none.
- **The first Admin comes from IT:** IT's policy names it
  (`[messages] first_admin = "@it-admin:example.org"`). When that account
  first signs in to work chat, it makes the organization room on the chat
  server, which holds the roles and the look. The server enforces the
  roles, so nobody becomes an Admin by changing their own computer.
- **Giving and taking the role (D62, your answer):** any Admin can make a
  User an Admin (**Make Admin** in Contacts); only the first Admin can
  make another Admin a User (**Make User**); any Admin can step down
  (**Make me a User**); the first Admin always stays Admin.
- **Contacts (changed after the milestone, D63):** a directory of everyone
  in the organization. Everyone sees everyone, with each colleague's role.
  **Message** starts a chat at once. Only an Admin has **Remove**, which
  removes the person from the whole organization. Block works as before.
- **The look:** an Admin's changes in Appearance Studio go to every
  organization computer within about a minute. IT's policy still wins:
  settings IT locked are left alone. A User's Appearance Studio shows the
  look with every control off except the wallpaper: "Your organization's
  admin chooses the look. You choose your own wallpaper." (D63)
- **System settings** (network, firewall, disks, apps) still need an IT
  administrator password on the computer (D56).
- **IT's audit log:** roles given and taken away, chats started, and people
  removed from the organization.

How it is built: `architecture/milestone-19.md`. Tests: `testing.md`,
Milestone 19 (12 checks, 2 problems found and fixed). Screenshots:
`screenshots/milestone-19/`.

## Please check (my choices)

- The words on the screens: "Your organization", "Remove", "Make Admin",
  "Make User", "Make me a User", "You're your organization's first Admin."
- Before the first Admin has signed in, Contacts says "Your organization
  has no Admin yet. Ask IT."
- **Remove** works with one click, with no "Are you sure?" question.
  Should it ask first?

## Known gaps

See `known-gaps.md`, Milestone 19.
