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
- **Contacts:**
  - **Admin:** **Add** puts a colleague in your contacts at once. **Add
    to someone's contacts**: choose one colleague, search for the other,
    press **Choose**, and they are in each other's contacts with no
    request or answer.
  - **User:** no Add buttons; contacts an Admin added appear by
    themselves. A look-alike made by a User is turned down.
  - Everyone sees each colleague's role. Messages, rooms and Block work as
    before.
- **The look:** an Admin's changes in Appearance Studio go to every
  organization computer within about a minute. IT's policy still wins:
  settings IT locked are left alone. A User's Appearance Studio shows the
  look with every control off and "Your organization's admin chooses the
  look."
- **System settings** (network, firewall, disks, apps) still need an IT
  administrator password on the computer (D56).
- **IT's audit log:** roles given and taken away, contacts added, and two
  colleagues added to each other's contacts by an Admin.

How it is built: `architecture/milestone-19.md`. Tests: `testing.md`,
Milestone 19 (12 checks, 2 problems found and fixed). Screenshots:
`screenshots/milestone-19/`.

## Please check (my choices)

- The words on the screens: "Add to someone's contacts", "Make Admin",
  "Make User", "Make me a User", "You're your organization's first Admin."
- Before the first Admin has signed in, nobody can add contacts, and
  Contacts says "Your organization has no Admin yet. Ask IT."
- An Admin's own photo as wallpaper isn't shared (it is only on their
  computer); Amana's own wallpapers are.

## Known gaps

See `known-gaps.md`, Milestone 19.
