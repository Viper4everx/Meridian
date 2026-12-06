# How IT manages settings

This applies only to computers connected to an organization. **On a
personal computer policy files are ignored**, even if some are present, and
nothing is locked.

## Personal or organization: the computer's purpose

The installer asks "What is this computer for?" and stores the answer in
`/etc/meridian/purpose.toml`:

```toml
purpose = "organization"
```

No file means personal. To change it later, an administrator runs
`meridianctl purpose organization` (or `personal`); it asks for the
administrator password, and the change is recorded in the audit log. From
Milestone 14 the same is in Settings → Account → Work or school.

## The three layers

| Layer | Folder | Who writes it |
| :-- | :-- | :-- |
| Defaults | `/etc/meridian/defaults/*.toml` | Ships with the system |
| IT policy | `/etc/meridian/policy/*.toml` | The organization's IT |
| Personal choices | `~/.config/meridian/` | Each person, through Settings |

For each setting the system uses the IT policy value if there is one,
otherwise the person's choice, otherwise the default.

## Locking a setting

**Every setting written in a policy file is locked.** People see it marked
"Managed" with a lock icon and cannot change it. Settings that are not written
in any policy file stay free.

A policy file has one section per defaults file. To lock the firewall on and
limit USB sticks to reading:

```toml
[security]
firewall = true
usb_storage = "read-only"
```

Save it as any `.toml` file in `/etc/meridian/policy/`, for example
`/etc/meridian/policy/10-security.toml`. Files are read in name order; if two
files set the same setting, the later file wins.

A complete example for a government deployment is in
`system/policy-examples/government.toml`.

## What can be managed today

| Setting | Section and key | Values |
| :-- | :-- | :-- |
| Accent color | `[appearance] accent` | a color like `"#8F86FF"` |
| Wallpaper | `[appearance] wallpaper` | path to a picture |
| Firewall | `[security] firewall` | `true` / `false` |
| NVIDIA's graphics driver may be installed (D68) | `[drivers] nvidia_driver` | `true` / `false` (default `false`: not offered) |
| Lock screen time limit | `[security] lock_screen_timeout_minutes` | minutes; people may choose shorter, never longer |
| USB storage, for every program (D72) | `[security] usb_storage` | `"allow"`, `"read-only"`, `"block"` |
| Bluetooth device kinds: others are blocked in the Bluetooth service (D72). Setting the list in a policy file turns the limit on | `[security] bluetooth_device_classes` | list of `"audio"`, `"mouse"`, `"keyboard"`, `"hearing-aid"` |
| Password for Terminal | `[security.protected_apps] terminal` | `true` / `false` |
| Password for Appearance Studio (it can't be hidden, D43) | `[security.protected_apps] appearance_studio` | `true` / `false` |
| Central log server: Syslog over TLS, RFC 5424 messages framed as in RFC 5425 (D72); usual port 6514 | `[audit] server` | `"host:port"`; default: the stand-in server on the computer, `127.0.0.1:5140` |
| The certificate authority that signed the log server's certificate | `[audit] ca_file` | path to a PEM file; `""` = the computer's trusted authorities |
| How long the computer keeps audit records | `[audit] retention_days` | days; default 1825 (5 years) |

The `[audit]` settings belong to the system: people cannot change them, only
a policy file can. The audit service reads them when it starts, so restart
it after changing them: `systemctl restart meridian-daemon`. The USB and
Bluetooth rules are also applied when the computer starts (or right away,
when it becomes an organization's); after changing them, restart the
computer or run `systemctl restart meridian-device-rules meridian-daemon`.

## Checking what applies

On the computer, as the person:

```bash
meridianctl settings list
```

Each setting shows its value and where it comes from (`default`, `policy`,
`user`); IT-locked ones are marked `[Managed]`, and limits `[at most N]`.

## Status

Since Milestone 3, `meridian-daemon` reads these files and refuses changes to
locked settings, and the screen lock follows them. The Settings app that shows
"Managed" arrives in Milestone 14.
