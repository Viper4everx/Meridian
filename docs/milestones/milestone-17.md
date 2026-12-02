# Milestone 17 write-up: home-network chat and Contacts (D57, D58)

Date: 2026-12-02. ISO: `amana-20261202-milestone-17-amd64.iso` (in `out/milestone-17/`).
SHA-256: `c8ca5030100458c4f357428462549a737950bc1016fe25a4e8346fcb84fb8f31` (1.30 GB).
Two fixes found in testing came after this ISO (Settings' time limit for
system tools; Messages fetching news in the background); they were checked
by putting the rebuilt programs into the test machines, and go into the next
ISO.

## What works (tested with two computers)

- **Settings → Network & Bluetooth → Home network:** start a network with a
  name, or join one with the 6-digit code shown on a member (Add a
  computer). Computers find each other on their own; nothing to set up on
  the router.
- **Contacts:** everyone on the home network is listed; **Add** sends a
  request; the other person answers in **Messages** with **Add, Reject or
  Block**. Contacts have **Message, Block, Remove**; blocked people
  **Unblock**.
- **Messages on home computers:** Everyone room, your rooms, your contacts;
  **Search contacts**; requests and invitations at the top.
- **Rooms:** anyone can create one and invite contacts; nobody is in a room
  until they **accept**.
- **Blocking:** nothing from a blocked person reaches you.
- **Private:** messages travel encrypted, only between computers that hold
  the network's key; the firewall opens only for the local network; nothing
  goes to the internet. Messages wait on the sender's computer until the
  other one is on.

## Please check (my choices)

- The code works once, for 5 minutes.
- Rejecting a request doesn't tell the person who asked.
- Everyone on the network shows in the Everyone room, contacts or not.
- No Active / Away between computers yet (everyone shows as Active).

## Known gaps

Settings' Home network section doesn't refresh by itself; no files or
pictures in home chat (text only, your answer); work chat comes later
(D58). Details: `testing.md`, Milestone 17.
