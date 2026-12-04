# Milestone 18 architecture: work chat through the organization's server (D58)

Organization computers chat through **the organization's own Matrix
server** (an open chat standard), so people can chat from anywhere: the
office, home, another country. Same Messages and Contacts features as home
chat (D57): contacts with requests (Add / Reject / Block), blocking, rooms
by invitation only, messages waiting while a computer is off, encrypted.

| Part | What | Status |
| :-- | :-- | :-- |
| 1 | A pretend organization server for testing (Tuwunel, a Matrix server in Rust) | Done |
| 2 | Amana's Matrix side: sign in, encrypted messages, rooms, invitations, contact requests, blocking (`matrix-sdk`, the official Rust toolkit) | Done; live check passes |
| 3 | Messages and Contacts on organization computers use it instead of made-up data | Done |
| 4 | Signing in: the server's address comes from IT; the person signs in once with their work account | Done |
| 5 | Test: "Ada at the office" and "Ben working from home" on different networks, only reaching each other through the server; ISO; write-up | In progress |

## How it fits together

```
 Messages / Contacts (the screens)
        │  same "book" as home chat: contacts, rooms, invitations, messages
        ▼
 meridian-daemon user  ── org.meridian.WorkChat1 (session bus, /org/meridian/WorkChat)
        │  Status · SignIn · Recover · NewKey · KeySaved · SignOut · Book · Search · Act · Changed signal
        ▼
 crates/workchat  (matrix-sdk: encryption keys and the session kept in
        │          ~/.local/state/meridian/workchat/, readable only by you)
        ▼
 the organization's chat server (address from IT: [messages] chat_server)
```

- **Where the server comes from:** IT's policy, `[messages] chat_server =
  "https://chat.example.org"`. Empty (the default): organization computers
  keep the made-up conversations from Milestone 12 so nothing breaks.
- **Signing in:** Messages shows "Sign in to work chat" (work account and
  password) once; after that the session is remembered.
- **Finding people:** Contacts' search asks the organization's directory
  ("In your organization"), then Add sends a request.
- **News:** the user daemon keeps a connection to the server and tells the
  screens when something changed.
- **Audit log:** signing in and out, contact requests and answers, blocking,
  rooms created, joined, left and invitations are recorded (who and what);
  sending records the conversation only (as before). Message text never.
- **Key backup (your answer: yes):** the first time someone signs in, a
  copy of their message keys is stored on the server, locked with a
  recovery key that only they see ("write it down"). Messages keeps
  showing it until they click "I've saved it", even after closing Messages
  or restarting: until then it waits in a file only they can read
  (`~/.local/state/meridian/workchat/recovery-key-unsaved`, next to the
  chat's own keys), which is deleted on "I've saved it" or signing out. On a new
  computer Messages asks for that key ("Unlock earlier messages"); with it,
  earlier messages can be read there too. "Not now" leaves a card at the
  top of the sidebar until the key is typed. The server and IT can't use
  the backup without the key. A lost key: "Lost your recovery key?" on the unlock page
  makes a new one after a warning and the work password (checked first, so
  a typing mistake loses nothing). The old backup is replaced: earlier
  messages stay locked on new computers for good; new ones are backed up
  with the new key. Recorded: "made a new recovery key (the old one was
  lost)". Recorded in the audit log: "set up the key
  backup" and "unlocked earlier messages with the recovery key".
- **SQLite** (the small database matrix-sdk keeps its keys in) is built into
  the program, so no extra package is needed.

## How your rules map onto Matrix (my choices, please check)

| Your rule | In Matrix |
| :-- | :-- |
| Adding a contact sends a request | An invitation to a private two-person conversation |
| Add / Reject / Block | Join it / leave it / Matrix's own "ignore this person" list (nothing from them arrives) |
| Contacts list | Your accepted two-person conversations, kept in your account (so it follows you to another computer) |
| Rooms by invitation only | Matrix rooms set to "invite only"; nobody is in a room until they accept |
| Messages wait while a computer is off | The server keeps them; they arrive when the computer is back on |
| Encrypted | Matrix's end-to-end encryption, always on: even the server can't read messages |
| Reading old messages on a new computer | Matrix's key backup, locked with a recovery key only the person has |
| IT's audit log | Joining / leaving rooms and adding contacts are recorded; message text never is |

Not in this milestone: files and pictures (text only, as for home chat),
calls, the organization-wide Announcements channel from Milestone 12 (it
stays with IT's tools for now).
