# Milestone 18 architecture: work chat through the organization's server (D58)

Organization computers chat through **the organization's own Matrix
server** (an open chat standard), so people can chat from anywhere: the
office, home, another country. Same Messages and Contacts features as home
chat (D57): contacts with requests (Add / Reject / Block), blocking, rooms
by invitation only, messages waiting while a computer is off, encrypted.

| Part | What | Status |
| :-- | :-- | :-- |
| 1 | A pretend organization server for testing (Tuwunel, a Matrix server in Rust) in a test machine | Next |
| 2 | Amana's Matrix side: sign in, encrypted messages, rooms, invitations, contact requests, blocking (`matrix-sdk`, the official Rust toolkit) | |
| 3 | Messages and Contacts on organization computers use it instead of made-up data | |
| 4 | Signing in: the server's address comes from IT; the person signs in once with their work account | |
| 5 | Test: "Ada at the office" and "Ben working from home" on different networks, only reaching each other through the server; ISO; write-up | |

## How your rules map onto Matrix (my choices, please check)

| Your rule | In Matrix |
| :-- | :-- |
| Adding a contact sends a request | An invitation to a private two-person conversation |
| Add / Reject / Block | Join it / leave it / Matrix's own "ignore this person" list (nothing from them arrives) |
| Contacts list | Your accepted two-person conversations, kept in your account (so it follows you to another computer) |
| Rooms by invitation only | Matrix rooms set to "invite only"; nobody is in a room until they accept |
| Messages wait while a computer is off | The server keeps them; they arrive when the computer is back on |
| Encrypted | Matrix's end-to-end encryption, always on: even the server can't read messages |
| IT's audit log | Joining / leaving rooms and adding contacts are recorded; message text never is |

Not in this milestone: files and pictures (text only, as for home chat),
calls, the organization-wide Announcements channel from Milestone 12 (it
stays with IT's tools for now).
