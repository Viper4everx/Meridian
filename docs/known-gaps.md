# Known gaps

Everything that differs from the blueprint or prototype, and why. Updated at
every milestone.

## Blocking: the prototype has not arrived

`reference/test-desktop.html` is missing. Until it arrives:

- Nothing has been compared with the prototype, so no screenshot comparison
  exists yet.
- **Fonts** are unknown. The boot menu uses GRUB's built-in font and the boot
  splash and installer use DejaVu Sans. Both are stand-ins.
- **Light theme colors** and the four other Appearance Studio themes are not
  in `theme/tokens.toml`.
- **Icons:** no Meridian icons exist yet, so there is no icon sheet for this
  milestone. Milestone 1 shows no icons of ours.
- **Demo files and conversations** for the live user are not included, because
  they must match the prototype.

## Milestone 1

| Gap | Why | Fixed in |
| :-- | :-- | :-- |
| The session is a stand-in window manager (labwc), not Meridian | Meridian's compositor is Milestone 2 | 2 |
| No live-session notice with an Install shortcut | It needs a Meridian surface, and the blueprint does not say where it goes (question A9). For now: right-click the background and choose "Install …" | 4 |
| Installed system signs in at a text prompt | Meridian's greeter is Milestone 2 | 2 |
| The installer has no distro logo; it shows a plain accent-colored square | No logo has been designed. I did not invent one | when you supply one |
| Installer is styled with our colors but is Calamares' own layout | Third-party app; we theme it, we do not redraw it | stays |
| TPM unlock of the encrypted disk is not offered yet | Planned for the hardening milestone | 15 |
| Firmware boot list shows the installed system as "debian" (the boot menu itself shows the distro name) | Needed for Secure Boot with Debian's signed boot loader (question E3) | 15, if wanted |
| Sound, brightness keys, touchpad gestures, fingerprint, and external monitors have no controls | Their panels and settings come later; the hardware drivers and firmware are on the ISO | 9, 14, 15 |
| Brave and the other apps are not on the ISO | Apps arrive with the drawer | 5 |
| Default settings and policy files are on the ISO but nothing reads them | `meridian-daemon` is Milestone 3 | 3 |
| Proprietary NVIDIA drivers are not included | The blueprint forbids unsigned kernel modules | stays |
| The installed system still contains the installer's Qt libraries | Removing the installer package leaves its libraries behind; harmless, costs disk space | 5 |
| The installer's final "are you sure?" box does not repeat the disk's name and size | Calamares' box has fixed wording. The disk and size are on the summary page directly behind it. A box of our own needs a small change to Calamares or our own installer step | before release |
| On an installed computer the encryption passphrase is asked on a plain text screen with a technical disk ID | The boot loader (GRUB) unlocks the disk itself, before our splash can start. Moving to an unencrypted boot area and LUKS2 lets our splash ask instead, and is also needed for TPM unlock | 15 |
| The first account created by the installer can act as administrator | Normal for a personal computer. The blueprint's "no admin rights for regular users" is part of hardening and organization mode | 15 |
| "Try with saved changes" starts more slowly and needs 4 GB of memory | It loads the system into memory first, which is what lets the stick's storage area be used | stays |

## Open design questions the blueprint asks me to list

### Desktop widgets (section 4.5b)

Widgets are not designed. Nothing has been invented. Open questions:

- Which widgets exist?
- How do people add, move, and remove them?
- Can IT set or lock widgets on organization computers?
- How do widgets behave across multiple desktops: the same on each, or
  different per desktop?

### Read-only, image-based system with rollback (section 8)

Not decided, not designed, not built. The question is whether the system
should later become an image-based one where updates replace the whole system
and can be rolled back.
