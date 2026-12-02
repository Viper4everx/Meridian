# Milestone 17 architecture: home-network chat and Contacts (D40, D57, D58)

Built in saved parts, so work can stop and continue at any point.

| Part | What | Status |
| :-- | :-- | :-- |
| 1 | The rules, in a library: people, contacts and requests (Add / Reject / Block), blocking, rooms and invitations, the Everyone room, messages waiting for delivery | Built (`crates/homenet`, 9 tests) |
| 2 | The network: create a network with a name, join with a 6-digit code, computers finding each other, encrypted connections, the firewall opening only on the home network | Built (tested over local connections; two machines in part 6) |
| 3 | Messages on home computers uses the home network instead of made-up data: requests, invitations, creating rooms, searching contacts | Built (checked on screen in part 6) |
| 4 | The Contacts app: your contacts, Add, Message, Block / Unblock, Remove | Built (checked on screen in part 6) |
| 5 | Setting up: in Messages and in Settings (create, join, show a code, leave) | Built (Settings; Messages points there) |
| 6 | Two test machines talking to each other, ISO, write-up | Done (see `testing.md`, Milestone 17) |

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

## Part 1: the rules (`crates/homenet`, `Book`)

- **Contacts:** Requested (I asked) → the other person sees Incoming → Add
  (both Accepted), Reject (removed; the asker is not told, their request
  just waits) or Block. Both asking at once makes contacts.
- **Blocking:** works on anyone; nothing from a blocked person is taken in
  (requests, invitations, messages, also in rooms and Everyone). Unblock
  restores a former contact; anyone else is forgotten.
- **Direct messages:** only between contacts.
- **Rooms:** created with a name; contacts are invited; an invited person
  is not a member and gets no messages until they accept; declining tells
  the person who invited; leaving tells the members. Invitations only come
  from contacts.
- **Everyone room:** everybody on the network, contacts or not; can't be
  left.
- **Delivery:** each event waits in the outbox, numbered, until the
  recipient's computer confirms it; a message delivered twice is kept once.

## Part 2: the network

| Piece | Where | What it does |
| :-- | :-- | :-- |
| Key, code, joining | `crates/homenet/src/network.rs` | Random 32-byte network key; 6-digit codes; SPAKE2 turns the code into a strong key on both sides (a wrong code fails, a listener learns nothing); over that, the member sends the network's name and key. |
| Encrypted connections | `wire.rs` | Noise `NNpsk0` with the network key: only computers holding it can connect; frames as JSON. |
| A computer on the network | `node.rs` | Each person's book (`people/UID.json`, mode 0600), the other computers (`peers.json`), hello both ways, delivering what waits, confirmations. Tested with two nodes over a real encrypted connection: request, accept, message, confirmation. |
| Finding each other | `discovery.rs` | mDNS `_amana-chat._tcp` with the network's short id; `pairing=1` while a code is shown. |
| The service | `crates/daemon/src/homenet.rs`, `org.meridian.HomeNet1` | `Status`, `Book` (the caller's own only), `Create`, `ShowCode`, `Join`, `Leave`, `Act` (contacts, rooms, sending), `Changed` signal. Listens on port 47200; tries waiting messages every 15 s and right after sending. Home computers only. |
| Firewall (D50) | chain `homenet` in `nftables.conf`, filled by the service | Opens mDNS (5353/udp) and chat (47200/tcp) for local addresses only (10/8, 172.16/12, 192.168/16, 169.254/16, fe80::/10, fc00::/7), only while in a network; the pairing port (47201) only while a code is shown. |

## Part 3: Messages on home computers

- `crates/shell/src/home_source.rs`: home chat behind the same
  `MessageSource` interface as the made-up source. Conversations:
  **Everyone**, then **Rooms** I'm in, then **Contacts** (one direct
  conversation per accepted contact, A to Z). Unread counts are kept per
  person in `~/.local/state/meridian/home-chat-read.json`.
- The sidebar on home computers: **Search contacts** at the top (searches
  rooms and contacts by name), **Requests** (contact requests: Add / Reject
  / Block; room invitations: Join / Decline), **+ New room** under Rooms
  (name, tick contacts to invite, Create).
- No Active / Away between computers yet: the sidebar shows just my name.
- The top bar's badge counts unread messages from contacts.
- Not in a home network: Messages says how to set one up (part 5).

## Part 4: Contacts (`meridian-contacts`, apps crate)

- Sections: **Contacts** (Message, Block, Remove), **Asked to add you**
  (answered in Messages; an Open Messages button), **Waiting for their
  answer** (Cancel), **On your home network** (Add sends a request),
  **Blocked** (Unblock). A search box filters every section by name.
- Message opens the Messages window on that person (`meridian-messages
  dm:ID`).
- Not in a home network: says where to set one up. Organization computers:
  work contacts come with the organization's chat server (D58).
- Tile: the Contacts colour from the blueprint (#12968A) with a new symbol,
  an address card with a person.

## Part 5: setting up (Settings → Network & Bluetooth → Home network)

Home computers only. Not in a network: **Start a home network** (a name,
Create) and **Join the home network** (the 6-digit code shown on a member,
Join; it looks for the computer showing the code for up to 20 seconds).
In a network: its name, this computer's name, how many other computers have
been seen, **Add a computer** (shows the code for 5 minutes, usable once)
and **Leave home network** (contacts and messages stay on this computer).
Messages and Contacts point here when the computer isn't in a network.
