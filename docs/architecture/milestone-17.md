# Milestone 17 architecture: home-network chat and Contacts (D40, D57, D58)

Built in saved parts, so work can stop and continue at any point.

| Part | What | Status |
| :-- | :-- | :-- |
| 1 | The rules, in a library: people, contacts and requests (Add / Reject / Block), blocking, rooms and invitations, the Everyone room, messages waiting for delivery | Next |
| 2 | The network: create a network with a name, join with a 6-digit code, computers finding each other, encrypted connections, the firewall opening only on the home network | |
| 3 | Messages on home computers uses the home network instead of made-up data: requests, invitations, creating rooms, searching contacts | |
| 4 | The Contacts app: your contacts, Add, Message, Block / Unblock, Remove | |
| 5 | Setting up: in Messages and in Settings (create, join, show a code, leave) | |
| 6 | Two test machines talking to each other, ISO, write-up | |

## How it works (my choices, please check)

- **One service per computer** (part of `meridian-daemon`, system side)
  talks to the other computers. Each person's contacts, rooms and messages
  are kept by that service in their own folder, and only that person can
  read them (the service checks who is asking).
- **People, not computers:** every account on a computer that uses
  Messages is a person on the network, with a name.
- **Joining:** the first computer makes a random network key. A computer
  joins by typing the 6-digit code shown on a member; the code is used
  once, for a few minutes, with a password-agreement method (SPAKE2) so the
  key can't be learned by someone listening. After that, computers talk
  only to computers that hold the key (Noise protocol, encrypted).
- **Finding each other:** the standard local-network announcement (mDNS),
  so nothing needs setting up on the router.
- **Firewall (D50):** the chat port and mDNS are opened only for local
  network addresses, and only while the computer is part of a home
  network.
- **Delivery:** a message is kept on the sender's computer until each
  recipient's computer has confirmed it, then stays in both histories.
