# Milestone 12 write-up: Messages

Date: 2026-11-24. ISO: `distro-name-20261124-milestone-12-amd64.iso`.
SHA-256: `da1bda697484611f873ec88f78df1cc3bb8ab0a13578f927417ab85214f56345` (1.24 GB).

## What works

- **Messages in the top bar**, with a **red badge for unread direct
  messages** (your answer, D40); no pop-up cards.
- **The drop-down** (the Messages icon, or **Ctrl+Alt+M**, now listed in the
  Shortcuts app): Channels and Direct messages only; the conversation with
  file cards, a box to type in, Active/Away, "Encrypted", and **Expand**.
  **Resize corner** at the bottom left: drag it, or double-click it for
  compact or large; the size is remembered and text is never cut off.
- **The expanded window** (your answers): moves and resizes, but its title
  bar has **only a minimize button**, it is **never in the window switcher**,
  and minimizing it goes back to the drop-down on the same conversation.
  Sidebar: Announcements, Channels (shared channels with a blue "Shared
  with …" badge) and Direct messages. A **soft chime** plays when a channel
  member posts while it is open.
- **Announcements** are read-only for most people: "Only the leadership
  office and Communications can post here".
- **File cards** from Nexus's Share in Messages appear in the conversation
  and open the original file.
- **Audit (organization computers):** "Sent a message in …": the
  conversation only, never the text.
- **Home computers** keep Messages; until home-network chat (Milestone 16)
  it says that chat with your network's computers comes later.
- Everything runs against **made-up data** through one interface (the
  `meridian-messages` library), so Matrix and home-network chat can plug in
  without changing the panel or the window. **Pretend replies** on the live
  system let you see the badge and hear the chime.

## Tested

In virtual machines (BIOS, UEFI and Secure Boot), with 17 screenshots; five
problems found and fixed. Details in `docs/testing.md`, Milestone 12.

## Your answers this milestone

- D40: Messages stays on home computers (home-network chat is Milestone
  16); the expanded window has only minimize and is not in the switcher; the
  badge counts direct messages only, no pop-ups; one chime now, choosing it
  in Settings (14); pretend replies while testing.

## Please check (my choices)

- The made-up organization's messages, people and their Active/Away.
- The chime (two soft notes).
- The drop-down's sizes: compact 640 × 460, large 900 × 640, smallest
  560 × 360.

## What does not exist yet

See `docs/known-gaps.md`, Milestone 12.
