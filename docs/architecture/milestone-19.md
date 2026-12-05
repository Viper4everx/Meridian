# Milestone 19 plan: roles in an organization (Admin and User) — D60

Written 2026-12-04 from your answers. You approved it the same day (D61).

## Your answers

- Two roles only: **Admin** and **User**.
- At home everyone has full access, and Contacts shows no role.
- In an organization:
  - IT's first account starts as Admin. An Admin can make any colleague
    Admin (or back to User) in Contacts, and it counts on every
    organization computer.
  - Only Admins add contacts. A User can't send contact requests; an Admin
    puts colleagues in each other's contacts.
  - Only Admins change the look. A User sees Appearance Studio but can't
    change anything; the Admin's look applies to every organization
    computer.
  - Admins set the network settings and the rest.

## How it would work (my choices, please check)

### Where the roles are kept
- On the organization's own chat server (the Matrix server from
  Milestone 18), in a private **organization room** that only Amana uses.
  It holds:
  - the list of Admins;
  - the organization's look (theme, wallpaper, top bar and so on).
- Matrix's own permission levels protect it: only Admins can change it. The
  server enforces this, so a User can't make themselves Admin by changing
  their own computer.
- **The first Admin:** IT names the account in its policy
  (`[messages] first_admin = "@it-admin:example.org"`). When that account
  first signs in to work chat, it creates the organization room. From then
  on, Admins are given and taken away in Contacts.
- **Taking the role away (D62, your answer):** Matrix never lets someone
  lower a person with the same level as themselves, so: any Admin can make
  a User an Admin; only the first Admin can make another Admin a User;
  any Admin can go back to User themselves; the first Admin always stays
  Admin, so there is always one. On the server: first Admin 100 (in room
  version 12, the room's maker, above everyone), other Admins 50, Users 0.

### Contacts in an organization
- **Admin:**
  - Search "In your organization" → **Add to someone's contacts**: choose
    two colleagues, and they become each other's contacts. Behind the
    scenes: a private two-person conversation, made by the Admin, who then
    leaves it.
  - On each colleague: **Role: Admin / User**.
- **User:** no Add button and no requests. Contacts an Admin added appear
  by themselves, because invitations from an Admin are accepted
  automatically. The role is shown as a label.
- Kept as today for everyone: messages, rooms (create them and invite your
  contacts), and Block (for safety).
- The audit log records roles given or taken away and contacts added by
  an Admin.

### The look in an organization
- An Admin's changes in Appearance Studio are saved to the organization
  room. Every organization computer applies them on top of the defaults.
  IT's policy still wins over everything, as today.
- A User's Appearance Studio shows the current look with the message:
  "Your organization's admin chooses the look."

### Network and other system settings
- Your answer: as today, an Admin types an IT administrator password on
  that computer (D56). The chat server can never make anyone a system
  administrator of a computer.

### Home computers
- No change: no roles, full access (Milestone 17 as it is).

## Tests
- Live test with the test server: first Admin from the policy; an Admin
  makes a User Admin and back; a User's attempt to change roles or the
  look is refused by the server; an Admin adds two colleagues to each
  other's contacts.
- Two test computers: Admin and User, with screenshots of Contacts and
  Appearance Studio on each.

## How it was built

- **Library** (`crates/workchat/src/org.rs`): the organization room
  `#amana-organization:<server>` (made by the first Admin, joined by
  everyone); roles as Matrix levels; the look in an `org.amana.look` entry;
  everything read straight from the server, not from the computer's copy.
  An Admin's contact chat is named `Amana contacts: @a @b`; each colleague's
  computer joins it only when an Admin sent it, and the Admin leaves once
  one of them is in.
- **Daemon** (`crates/daemon/src/workchat.rs`, `user.rs`): work chat's
  status has the role and the Admins; `SetRole`; a User's appearance
  changes are refused; an Admin's are saved to the organization room; a
  new look is written into each person's settings, skipping what IT's
  policy locks.
- **Screens:** Contacts (roles, Add, Add to someone's contacts, Make Admin /
  Make User / Make me a User) and Appearance Studio (view-only for Users).
- **IT's policy:** `[messages] first_admin = "@it-admin:example.org"`.

## Changed after Milestone 19 (D63, your answers)

- **Directory:** Contacts at work lists everyone who has joined the
  organization room (`directory()`), so everyone sees everyone. **Message**
  makes a private chat named `Amana contacts: @me @other` and invites the
  colleague (`start_chat`); their computer joins it by itself only when the
  inviter is the other person in its name and is in the directory
  (`tidy`). Messages lists only chats that have been started.
- **Remove** (Admins only, `remove_member`): bans the person from the
  organization room, so they leave the directory and can't join again.
  Not yourself, not the first Admin, another Admin only by the first Admin.
- **Wallpaper:** never part of the organization's look. Users can change
  it in Appearance Studio; everything else stays view-only.
- Removed: the Admin's Add, Add to someone's contacts, and contact search
  on the server.
