# How IT manages settings

This applies only to computers connected to an organization. A personal
computer has no policy files and nothing is locked.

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
| Lock screen time limit | `[security] lock_screen_timeout_minutes` | minutes; people may choose shorter, never longer |
| USB storage | `[security] usb_storage` | `"allow"`, `"read-only"`, `"block"` |
| Bluetooth device kinds | `[security] bluetooth_device_classes` | list of `"audio"`, `"mouse"`, `"keyboard"`, `"hearing-aid"` |
| Password for Terminal | `[security.protected_apps] terminal` | `true` / `false` |
| Password for Appearance Studio | `[security.protected_apps] appearance_studio` | `true` / `false` |

## Status

Milestone 1 ships these files and this format. The service that reads them and
enforces locks (`meridian-daemon`) is built in Milestone 3, so until then the
files have no effect. The format may still change when that service is
designed; any change will be recorded in `docs/decisions.md`.
