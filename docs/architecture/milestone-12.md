# Milestone 12 architecture: Messages

The "Architect phase" record for Milestone 12 (blueprint section 5),
written before the code, with your answers of 2026-11-24 (decision D40).
Built in four parts, each tested before the next.

Everything in this milestone runs against **made-up (mock) data**, as the
blueprint asks: the organization, people and conversations from the mock
directory Nexus's share sheet already uses (Northwind City Council). Real
chat comes later: Matrix for organizations, and chat between computers on a
home network (your answer: its own milestone, 16).

## Part 1: the message source and its rules

- **A new library, `meridian-messages`,** with the model (conversations,
  messages, file cards, people's presence) and one **interface (a Rust
  trait) for where messages come from**. The panel and the window only talk
  to this interface, so a Matrix client, or the home-network chat, can
  replace the mock later without touching them.
- **The mock source** keeps its data in `~/.local/share/meridian/messages/`
  (private to the person, as the share sheet's cards already are): the
  conversations come from the mock directory, with a few starting messages;
  what you send and what you have read are saved there, so the drop-down
  panel and the expanded window always agree.
- **Conversation kinds:** Announcements (organization-wide, read-only for
  most), Channels (`#`, each sender's name shown), Shared channels (between
  two teams or organizations, a blue "Shared with …" badge) and Direct
  messages (one-to-one, with a presence dot).
- **Rules, in one place, with tests:**
  - **Unread:** every conversation keeps its own unread count, but
    **announcements never count**, and **the red badge on the top bar
    counts unread direct messages only** (your answer).
  - **Posting:** in Announcements only the leadership office and
    Communications can post; everyone else sees "Only the leadership office
    and Communications can post here" in place of the composer.
    Announcements can't receive files (the share sheet's rule, reused).
  - **Presence:** Active or Away: one button at the bottom of the sidebar
  that switches between them (your request after testing).
- **Pretend replies for testing (your answer):** while testing the live
  system, a made-up person answers a few seconds after you send something
  (a short line, clearly test data), so the badge and the channel sound can
  be seen and heard. This is part of the mock only and goes away with real
  chat.
- **Audit (organization computers):** "Sent a message in Budget team":
  the conversation only, **never the text** (blueprint).

## Part 2: the drop-down panel (compact)

- Opens from the **Messages icon** on the top bar and with **Ctrl+Alt+M**
  (the shortcut now appears in the Shortcuts app).
- **Sidebar: Channels and Direct messages only** (announcements are left out
  here so they never interrupt), and the **Active/Away** choice at its
  bottom.
- **Header:** the conversation's name, the person's presence, "Encrypted",
  and an **Expand** button that opens the expanded window.
- The conversation itself, with file cards from Nexus's share sheet
  (clicking a card opens the original file, not a copy), and a box to type
  in.
- **A resize corner at the bottom left:** drag to resize, double-click to
  switch between compact and large. Text is never cut off and the corner is
  never covered.
- **The red badge** on the Messages icon: unread direct messages (your
  answer); no pop-up cards for messages (your answer).

## Part 3: the expanded window

- **A normal window** you can move and resize, with Meridian's title bar,
  but (your answer) its title bar has **only a minimize button**, it
  **never appears in the window switcher**, and minimizing it **closes the
  window and opens the top-bar drop-down** so you can keep chatting there.
  Send to desktop stays in the middle of its title bar (your request after
  testing).
- **Sidebar: Announcements, Channels (shared channels among them, with
  their badge) and Direct messages.**
- **Sound (your answer):** while the expanded window is open, a soft sound
  plays when a channel member posts. One sound for now; choosing the sound
  goes into Settings in Milestone 14.

## Part 4: home computers, image, tests

- **Home computers (your answer):** Messages stays in the top bar. Until
  home-network chat exists (Milestone 16) the panel says that chatting with
  other computers on your network comes later; nothing else is shown.
- The image: `meridian-messages` and its sound, the mock data, the pretend
  replies switched on for the live system.
- VM tests: badge counts, panel and window, minimize back to the panel,
  not in the switcher, sound, file cards, announcements read-only, audit;
  BIOS, UEFI and Secure Boot.

## Tests

- Unread counting (announcements never count; the badge counts direct
  messages only; reading a conversation clears its count).
- Posting permissions (announcements, shared channels).
- The mock source: sending, reading back, file cards appearing, pretend
  replies, two programs seeing the same messages.
- Window sizes: the panel's compact and large sizes and the window's
  minimum size never cut text off (`docs/window-sizes.md`).
