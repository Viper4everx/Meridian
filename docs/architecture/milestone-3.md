# Milestone 3 architecture: Audit logging foundation

The "Architect phase" record for Milestone 3: the pieces, their interfaces,
and the rules they follow, written before the code.

## What changes for people

Almost nothing visible, as the plan says. What exists afterwards:

- The **installer asks what the computer is for**: personal use or
  organization use (your answer, decision D15).
- On an **organization** computer, important actions are written to a
  tamper-evident log, and each record is sent at once to a central log
  server (a stand-in server for now).
- On a **personal** computer nothing is recorded at all (your answer to B4).
- A command, `meridianctl`, shows the computer's purpose, the most recent
  records, and whether the log is intact. Reading the log needs the
  administrator password.
- A personal computer can be connected to an organization later, and
  disconnected again, by an administrator (`meridianctl purpose ...` now;
  the Settings button "Work or school → Connect" in Milestone 14).
- Settings now have one owner: defaults, then IT policy, then the person's
  own choices, with IT-locked settings refusing changes.

## The pieces

```
installer (Calamares)
  └─ "What is this computer for?"  →  meridian-daemon set-purpose --install
                                        writes /etc/meridian/purpose.toml

computer starts
  └─ meridian-daemon system             system service, runs as root
       ├─ D-Bus (system bus): org.meridian.Audit
       ├─ log files: /var/lib/meridian/audit/
       └─ forwards each record to the central log server
  └─ meridian-mock-logserver           the stand-in central server
       └─ keeps its own copy: /var/lib/meridian-mock-logserver/

person signs in
  └─ meridian-daemon user               user service, runs as the person
       └─ D-Bus (session bus): org.meridian.Settings
            reads  /etc/meridian/defaults/*.toml
                   /etc/meridian/policy/*.toml   (organization only)
                   ~/.config/meridian/*.toml
            writes ~/.config/meridian/*.toml

events come from
  meridian-session   sign-in, sign-out
  meridian-comp      lock, unlock, apps opened and closed, desktop
                     switches, windows moved / snapped / maximized
  meridian-greeter   administrator access granted (password prompt)
  meridian-daemon    settings changed, purpose changed, log viewed,
                     integrity checked
```

### Why two daemon modes in one program

The blueprint gives `meridian-daemon` both settings and audit logging. They
need different powers:

- The **audit log** must be out of reach of the person being recorded, so it
  is written by a system service running as root, in a folder only root can
  read.
- **Settings** belong to the signed-in person and live in their home folder,
  so that part runs as the person.

One program, two modes (`meridian-daemon system` and `meridian-daemon user`)
keeps one crate as the blueprint lists, without giving the person's settings
code root powers. Decision D16.

## Crates

| Crate | Folder | Job |
| :-- | :-- | :-- |
| `meridian-config` (extended) | `crates/config/` | Settings layers and locks; the computer's purpose. Pure logic, used by the daemon and the compositor. |
| `meridian-audit` (new) | `crates/audit/` | **The rules of the log:** what an event may contain, records, the hash chain, the log files, checking integrity, retention. Pure logic plus file handling, so `cargo test` can check it all. Also a small client other programs use to send events. |
| `meridian-daemon` (new) | `crates/daemon/` | The two services, the `meridianctl` command, and the stand-in log server. Thin: it carries out what the two libraries decide. |

## The computer's purpose

```rust
// meridian-config: purpose.rs
pub enum Purpose { Personal, Organization }   // default: Personal

/// /etc/meridian/purpose.toml:  purpose = "organization"
pub fn read_purpose(path: &Path) -> Purpose;  // missing or unreadable file:
                                              // Personal (and a warning)
```

- No file means personal: live sessions and computers installed before this
  milestone are personal.
- Only root can write the file. `meridian-daemon system` is the only program
  that changes it after installation, through `SetPurpose` (administrator
  password) so the change itself is recorded.
- Switching personal → organization: the first record says so. Switching
  organization → personal: a last record says so, then recording stops. The
  old log is kept, never deleted.

## Settings

```rust
// meridian-config: settings.rs
pub type Section = String;                  // "security", "appearance", ...
pub type Key = String;                      // "firewall", "protected_apps.terminal"

pub struct Layers {
    pub defaults: toml::Table,              // all /etc/meridian/defaults/*.toml
    pub policy: toml::Table,                // /etc/meridian/policy/*.toml, in name order
    pub user: toml::Table,                  // ~/.config/meridian/*.toml
}

pub enum Source { Default, Policy, User }

pub struct Effective {
    pub value: toml::Value,
    pub source: Source,
    pub locked: bool,                       // IT locked it: show "Managed"
    pub limit: Option<Limit>,               // IT set a maximum (see below)
}

pub enum SettingsError {
    Locked { section, key },                // "IT manages this setting"
    AboveLimit { section, key, max },       // "IT allows at most ..."
    SystemOnly { section },                 // e.g. [audit]: not a personal choice
    UnknownKey { section, key },            // not in the defaults
    WrongType { section, key, expected },   // e.g. text where a number belongs
}

impl Layers {
    pub fn load(dirs: &SettingsDirs, purpose: Purpose) -> Layers;
    pub fn get(&self, section, key) -> Option<Effective>;
    pub fn check_change(&self, section, key, value) -> Result<(), SettingsError>;
}
```

Rules:

1. **Order:** IT policy, else the person's choice, else the default.
2. **Policy only counts on organization computers.** On a personal computer
   policy files are ignored, so nothing is ever "Managed" (blueprint
   section 1: no IT features in personal mode).
3. **Every key written in a policy file is locked**, with one kind of
   exception: keys that are *limits*. Today that is only
   `security.lock_screen_timeout_minutes`: IT sets the longest time allowed,
   and people may choose a shorter one (as `docs/it-policy.md` already says).
4. **System-only sections** (`[audit]`) cannot be set by the person at all.
5. **Only known keys** (those in the defaults files) can be set, and only
   with the same type as the default.

The compositor's idle lock now asks `meridian-config` for the lock time,
instead of reading the files itself, so the person's own shorter time also
counts.

## Events: content can never get in

The blueprint's rule: never message text, clipboard contents or passwords in
any record. Rather than filtering text afterwards, **events are a fixed list
of kinds, and each kind only has room for what may be recorded.** A message
event has a field for the conversation and no field for text; a clipboard
event has the kind of content and where it came from, nothing else.

```rust
// meridian-audit: event.rs
#[serde(tag = "kind", deny_unknown_fields)]
pub enum Event {
    // Milestone 3 sources
    SignedIn, SignedOut, Locked, Unlocked,
    AppOpened { app: String }, AppClosed { app: String },
    DesktopSwitched { to: u8 },
    WindowMoved { app: String, how: WindowMove },   // Moved, SnappedLeft, ...
    AdminAccess { action: String },                 // password accepted
    SettingChanged { section: String, key: String, from: String, to: String },
    PurposeChanged { from: Purpose, to: Purpose },
    LogViewed, IntegrityChecked { result: String },
    // Kinds later milestones fill in (names fixed now, so the list is
    // complete and reviewed once):
    FileCreated { path }, FileRenamed { from, to }, FileTrashed { path },
    FileDeleted { path }, FileShared { path, recipient, label, access },
    MessageSent { conversation },                 // never the text
    ClipboardCopied { content_type, source_app }, // never the content
    ShortcutChanged { action, from, to },
    TerminalCommand { command },
    AppearanceChanged { what, from, to },
    RemoteHelp { stage }, Screenshot { area },
}

impl Event {
    pub fn category(&self) -> Category;     // for the Audit Log app's filters
    pub fn is_admin_action(&self) -> bool;   // shown amber in Milestone 10
    pub fn is_permanent_deletion(&self) -> bool; // shown red
    pub fn validate(&self) -> Result<(), EventError>;
}
```

`validate` adds two safety nets for the free-text fields that do exist
(paths, app names, setting values):

- **Length limit** (512 characters per field), so nothing can smuggle a
  document into a "file name".
- **Secret settings are never written out:** a `SettingChanged` whose key
  mentions `password`, `secret`, `token` or `key` records `"(hidden)"` as
  the old and new value.

Window titles are **not** recorded, because a title can contain message
text or a document's first line.

## Records and the hash chain

```rust
// meridian-audit: record.rs
pub struct Record {
    pub seq: u64,              // 1, 2, 3, ... never reused
    pub time: String,          // "2026-11-18T09:14:03Z" (UTC)
    pub user: String,          // "samt" (from the sender's user id)
    pub uid: u32,
    pub source: String,        // program that sent it: "meridian-comp"
    pub event: Event,
    pub prev: String,          // hash of the record before (64 hex digits)
    pub hash: String,          // SHA-256 of all fields above, in this order
}
```

- The first record's `prev` is 64 zeros.
- `hash` = SHA-256 of the record written as JSON *without* the `hash` field.
  Changing any letter of any record changes its hash, which no longer
  matches the next record's `prev`.
- **Who is the user?** The daemon finds out from the system (D-Bus tells it
  the sender's user id and process). Programs cannot claim to be someone
  else.

```rust
// meridian-audit: verify.rs
pub enum Integrity {
    Intact { records: u64 },
    Altered { seq: u64, problem: Problem },
}
pub enum Problem {
    HashMismatch,              // the record was edited
    BrokenLink,                // a record before it was edited, removed or added
    OutOfOrder,                // seq numbers skip or repeat
    Unreadable,                // not valid JSON
    MissingAtEnd { last: u64, confirmed: u64 },
                               // the central server confirmed more records
                               // than the computer still has: the end was cut off
}
```

Honest limit, written down in `known-gaps.md`: someone with administrator
rights on the computer could rewrite the *whole* chain with new hashes. The
chain alone cannot catch that; **the copy on the central server can**, which
is why the blueprint forwards every record immediately.

## Log files and retention

```
/var/lib/meridian/audit/            folder readable by root only (0700)
    2026-11.jsonl                    one record per line, one file per month
    2026-12.jsonl
    anchor.json                      the last record removed by retention:
                                     { "seq": 812, "hash": "…" }
    forwarded.json                   highest record the server confirmed
```

- **Append only:** the daemon only ever adds lines, and calls `fsync` after
  each, so a record is on disk before the caller is told "recorded".
- **Retention** (`[audit] retention_days`, default 1825 = 5 years): whole
  months older than that are removed; `anchor.json` remembers the last
  removed record so the remaining chain still verifies.

## Forwarding to the central server

- Address from `[audit] server` (default: the stand-in at `127.0.0.1:5140`).
- The daemon keeps one connection open and sends each record as one JSON
  line as soon as it is written. The server answers `ok <seq>`.
- If the server cannot be reached, nothing is lost: records stay in the
  log, `forwarded.json` says how far the server got, and the daemon resends
  from there when it reconnects (retrying every 30 seconds).
- The **stand-in server** (`meridian-mock-logserver`) stores what it
  receives in its own chained copy and checks each record follows the last,
  so a gap or a rewritten chain shows up there. It is a stand-in: plain
  text, no encryption, on the same computer. A real server needs
  encryption and a different machine (known gap).

## D-Bus interfaces

System bus, `org.meridian.Daemon`, object `/org/meridian/Audit`,
interface `org.meridian.Audit1`:

| Member | Who may call | What it does |
| :-- | :-- | :-- |
| `Record(event: s)` | any signed-in program | Adds one event (JSON). Rejected if invalid. Dropped silently on personal computers. |
| `Purpose` property | anyone | `"personal"` or `"organization"` |
| `SetPurpose(purpose: s)` | administrator password | Changes the purpose; recorded. |
| `Recent(count: u)` → JSON | administrator password | Newest records first; recorded as "log viewed". |
| `Verify()` → JSON | administrator password | Checks the chain; recorded. |
| `Status()` → JSON | anyone | Purpose, number of records, server address, how many are not yet confirmed by the server. No record contents. |

The password checks use polkit (the same administrator prompt as
Milestone 2), with two new actions: `org.meridian.audit.read` and
`org.meridian.purpose.change`. In Milestone 10 reading moves behind a
separate auditor password.

Session bus, `org.meridian.Settings`, object `/org/meridian/Settings`,
interface `org.meridian.Settings1`:

| Member | What it does |
| :-- | :-- |
| `Get(section, key)` → (value, source, locked, limit) | Effective value |
| `Set(section, key, value)` | Saves the person's choice, or refuses with the reason; recorded |
| `Reset(section, key)` | Removes the person's choice |
| `Changed(section, key)` signal | So open apps update |

## Sending events from other programs

```rust
// meridian-audit: client.rs
pub struct AuditClient { /* system-bus connection, opened lazily */ }
impl AuditClient {
    pub async fn record(&self, event: &Event) -> Result<(), ClientError>;
}
```

The compositor must never wait on D-Bus, so it hands events to its existing
background thread (the one added for sleep in Milestone 2), which sends
them. If the daemon is not running, events are dropped with a warning in the
system journal rather than blocking the screen.

## `meridianctl`

```
meridianctl status                  purpose, record count, server, waiting
meridianctl log [--last N]          newest records (administrator password)
meridianctl verify                  check the chain (administrator password)
meridianctl purpose                 show the computer's purpose
meridianctl purpose organization    connect to an organization (admin)
meridianctl purpose personal        disconnect (admin)
meridianctl settings get SECTION KEY
meridianctl settings set SECTION KEY VALUE
```

## Installer step

Two ready-made Calamares modules, no new scripting language:

- `packagechooser` (instance `purpose`): the page "What is this computer
  for?" with two choices, after Users and before Summary.
- `contextualprocess` (instance `purpose-apply`): runs
  `meridian-daemon set-purpose --install personal|organization` inside the
  new system, which writes `/etc/meridian/purpose.toml`.

## Tests (Test phase)

- Hash chain: intact; one field edited; a record removed; a record inserted;
  two swapped; a line of garbage; end cut off (versus server confirmation);
  retention removing old months still verifies; the anchor edited.
- Events: unknown fields rejected; every kind's category; secret settings
  hidden; overlong fields rejected; message and clipboard events have no
  room for content (checked against the JSON they produce).
- Settings: order of layers; policy ignored on personal computers; locked
  keys refused; limit keys accept shorter and refuse longer; system-only
  sections refused; unknown keys and wrong types refused; policy files read
  in name order.
- Purpose file: missing, personal, organization, garbage.
- Forwarding: resend after the server was down; server detects a gap.
- Dates: UTC formatting across month, year and leap-day boundaries.
