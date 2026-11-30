# Milestone 16 architecture: Hardening (decisions D50, D51)

Built in six saved parts, so work can stop and continue at any point.

| Part | What | Status |
| :-- | :-- | :-- |
| 1 | Firewall | Built (tested in the VM in part 6) |
| 2 | Automatic security updates; restarts only when you say | Next |
| 3 | Accounts: the first account is the admin, later ones are regular users | |
| 4 | Fingerprint: sign-in, admin prompts on personal computers, setup in first start and Settings | |
| 5 | Disk encryption: a choice in the installer; unlocks with the security chip (TPM) + a short PIN | |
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
