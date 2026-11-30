# Milestone 16 architecture: Hardening (decisions D50, D51)

Built in six saved parts, so work can stop and continue at any point.

| Part | What | Status |
| :-- | :-- | :-- |
| 1 | Firewall | Built (tested in the VM in part 6) |
| 2 | Automatic security updates; restarts only when you say | Built (tested in the VM in part 6) |
| 3 | Accounts: the first account is the admin, later ones are regular users | Checked (already so); one question for you |
| 4 | Fingerprint: sign-in, admin prompts on personal computers, setup in first start and Settings | Built with the "Use fingerprint" button (tested in part 6; the reader itself only on real hardware) |
| 5 | Disk encryption: a choice in the installer; unlocks with the security chip (TPM) + a short PIN | Next |
| 6 | ISO, tests in virtual machines, write-up | |

## 1. Firewall (D50)

| Piece | Where | What it does |
| :-- | :-- | :-- |
| Rules | `system/firewall/nftables.conf` → `/etc/nftables.conf` | Blocks every connection started from outside; lets in replies, loopback, the ICMP/ICMPv6 messages networks need (ping limited to 5 a second), DHCP answers. Outgoing is allowed. Not a router (forwarding blocked). |
| IT rules | `/etc/meridian/firewall.d/*.nft` | Read last, into the `it_policy` chain. Example: `example-it-rule.nft.example`. |
| Start-up | `nftables.service` (Debian's), enabled in the image | Loads the rules at every start, before the network comes up. |
| Switch | `meridian-daemon`, `org.meridian.Firewall1` at `/org/meridian/Firewall` | `Enabled` and `CanTurnOff` properties, `SetEnabled(bool)`. Turning on: always allowed. Turning off: the administrator password every time (polkit `org.meridian.firewall.manage`, `auth_admin`); refused on organization computers, where the daemon also turns it back on at start. Changes are made by systemd over D-Bus (the daemon's sandbox can't write to `/etc`). |
| Settings → Security | apps crate | The Firewall line shows On / Off for real; on organization computers "Managed". |

Note: the old `security.firewall` setting in the settings files is no longer
what Settings shows; the firewall's real state comes from the service.
Milestone 17 (home-network chat) will open only what it needs, on the local
network only, when it is turned on.

## 2. Automatic security updates (D50)

| Piece | Where | What it does |
| :-- | :-- | :-- |
| Updates | Debian's `unattended-upgrades`, set up by `system/apt/` → `/etc/apt/apt.conf.d/` | Every day: fetch the update lists, install **security updates only**, remove old kernels. `Automatic-Reboot "false"`: never restarts. |
| Live system | drop-ins for `apt-daily(-upgrade).service` | No updates while trying Amana without installing. |
| Restart notice | user part of `meridian-daemon` (`restart_notice.rs`) | Two minutes after sign-in, then hourly: is a restart needed (`/run/reboot-required`, or a kernel in `/boot` newer than the start-up)? If so, a card **"Restart to finish security updates"** with **Later** and **Restart now**. It stays until answered; after Later it asks again 8 hours later. |
| Card buttons | notifications service + cards | Cards can now have up to two buttons (the app's actions other than "default"); the last one is the main (accent) button. A card with buttons waits for an answer. Used by the restart notice; any app can use it. |

## 3. Accounts (D51)

- **First account = administrator:** already so. The installer (Calamares,
  `users` module, Debian's settings) puts the account it creates in the
  `sudo` group, and polkit counts `sudo` members as administrators.
- **Later accounts = regular users:** already so: `adduser` and similar
  tools don't add new accounts to `sudo`.
- **Not built:** Meridian has no screen for adding people yet (that would
  be a new Settings page; waiting for your answer).
- **Question for you:** on **organization** computers, should the person's
  own account also be an administrator, or should only IT be (the
  blueprint's "no admin rights for regular users")?

## 4. Fingerprint (D50, D51): the design question

Linux checks passwords and fingerprints through PAM, one step after the
other. If the fingerprint step comes first, every password box waits up to
10 seconds for a finger before the password counts; if it comes second,
it only starts after a wrong or empty password. Desktops solve this in
different ways. My suggestion:

- A **"Use fingerprint"** button on the sign-in screen, the lock screen
  and admin password prompts (only when a finger is enrolled and a reader
  is present). Press it, touch the reader, done. Typing a password works
  as always, without any wait.
- On organization computers the button is not offered in admin prompts
  (D50).
- Behind it: the password step first, then the fingerprint step;
  the button sends an empty password so the fingerprint step starts.
- Setup: Settings → Account → Fingerprint (add / remove), and the same
  step in first-start setup (D51).
- Testing: virtual machines have no fingerprint readers, so the reader part
  can only be tested on your computer.

## 5. Disk encryption with the security chip + PIN (D51): technical note

Debian's standard start-up program (initramfs-tools) can't unlock a disk
with the security chip. Unlocking with chip + PIN needs `systemd-cryptenroll`
plus a start-up image that understands it (dracut, or systemd's own). That
change touches start-up and Secure Boot, so it gets its own careful step
with VM tests (QEMU can emulate a security chip with swtpm).

### Built (part 4)

| Piece | Where | What it does |
| :-- | :-- | :-- |
| Marker | `crates/config/src/fingerprint.rs` | What the button sends instead of a password (starts with a control character nobody can type). |
| PAM rules | `system/pam.d/meridian-auth` (sign-in, lock screen), `meridian-admin-auth` (polkit), `greetd`, `meridian-lock`, `polkit-1` | Marker → fingerprint reader (pam_fprintd, 3 tries, 30 s); anything else → the password check, no waiting. |
| PAM helper | `meridian-daemon pam-fingerprint [--admin]` (run by `pam_exec`) | Says "fingerprint" only for the marker, and never for administrator prompts on organization computers. |
| Buttons | sign-in screen, lock screen, administrator prompt (`crates/greeter`) | "Use fingerprint" when a reader is present (and, for administrator prompts, not on organization computers). |
| Setup | Settings → Account → Fingerprint (`crates/apps/src/fprint.rs`) | Add fingerprint (step by step: touch, lift, touch again), Add another, Remove all. |
| Image | packages `fprintd`, `libpam-fprintd`; hook `9020-fingerprint-pam` | Debian's own fingerprint step in every password check is switched off, so typed passwords in the terminal (`sudo`) never wait for a finger. |

**Not built:** the fingerprint step in a **first-start setup**: Amana has no
first-start setup yet (the installer does the setting up). `sudo` in the
terminal stays password-only.
