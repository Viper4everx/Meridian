# Milestone 18 write-up: work chat through the organization's server (D58)

Date: 2026-12-03. ISO: `amana-20261203-milestone-18-amd64.iso` (in `out/milestone-18-final/`).
SHA-256: `80f8af18d9e19d999b4eefa16acb29752acdabaa0b243f4664140b362fd777bb` (1.32 GB). Starts with UEFI Secure Boot (checked).

Newer ISO (2026-12-04), with your changes after the milestone (no name in
the sidebar corner, "+ New room" only when expanded) and the key backup:
`amana-20261204-milestone-18-amd64.iso` (in `out/milestone-18-keybackup/`).
SHA-256: `5a551f291a47b99879807dbb031c8e0439f980d2573cada5b254daede4baa114`
(1.32 GB). Starts with UEFI Secure Boot (checked); a new work account is
shown its recovery key straight from this ISO.

## What works (tested with two computers on separate networks)

- **The server comes from IT:** IT's policy sets
  `[messages] chat_server = "https://chat.example.org"`. Messages then says
  **Sign in to work chat** (work account and password) once; the computer
  stays signed in, also after a restart. A wrong password says
  "Incorrect Password, Try Again".
- **Contacts (work):** search finds people in the organization's directory
  ("In your organization"); **Add** sends a request; the other person
  answers in Messages with **Add, Reject or Block**. Contacts have
  **Message, Block, Remove**; blocked people **Unblock**.
- **Messages (work):** your rooms and your contacts, requests and
  invitations at the top, **+ New room**. The top bar's red badge counts
  unread direct messages.
- **Rooms:** invite-only; nobody is in one until they accept.
- **Blocking:** nothing a blocked person sends reaches you, not even after
  you unblock them.
- **Encrypted end to end** (Matrix's encryption, always on): the
  organization's server passes messages on and keeps them while a computer
  is off, but can't read them.
- **IT's audit log:** signing in and out, contact requests and answers,
  blocking, rooms created, joined, left and invitations (who and what).
  Never message text; sending records only the conversation, as before.
- **Light on the server:** the computer keeps a ready copy of your chats
  and asks the server again only when it says something new arrived.

How it is built: `architecture/milestone-18.md`. Tests: `testing.md`,
Milestone 18 (14 checks, 5 problems found and fixed).

## Please check (my choices)

- The Matrix mapping in `architecture/milestone-18.md` (a contact request is
  an invitation to a private two-person chat; Block uses Matrix's "ignore"
  list).
- Without a chat server from IT, organization computers keep the made-up
  conversations from Milestone 12, so nothing looks broken before IT sets
  it up.
- The person blocked isn't told (as in home chat).

## Known gaps

Text only (no files, pictures or calls), no Active / Away, Announcements
stays made-up (as agreed in the design note). In the test machines, quickly
typed keys were sometimes dropped or repeated; Tab between the sign-in
boxes should be checked on a real computer.
