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

## Milestone 4

| Gap | Why | Fixed in |
| :-- | :-- | :-- |
| The bar's symbols are drawn by me, not exported from the prototype | The prototype has not arrived; they follow the blueprint's rules (24 × 24 grid, 1.7 px stroke, rounded) | when the prototype arrives |
| Clicking Messages, Search, Screenshot, Wi-Fi, Sound, Battery or the clock does nothing | Their panels and tools are Milestones 9 and 12 | 9, 12 |
| No red unread badge on Messages | Messages has no backend yet | 12 |
| No background blur behind the bar | Only the wallpaper is ever behind it (windows stop below the bar), and blurring a soft gradient changes nothing visible. Needed once full-screen apps can reveal the bar | 9 |
| Pills never pulse yet | They pulse when a window is sent to another desktop; the Send to desktop button arrives in Milestone 6. The bar side is built and tested | 6 |
| One top bar, on the screen that was active when the session started | A bar on every monitor needs a change in how the bar program starts | 9 |
| Choices the blueprint leaves open: battery hidden on computers without one; a cable symbol when connected by cable; clock reads `Tue 18 Nov 14:05` | Not in the blueprint; the prototype may show otherwise (decision D18) | when the prototype arrives |
| Screen readers cannot read the bar | iced has no accessibility support yet (noted in decision D1) | when iced gains it |
| Changing the number of desktops needs a new sign-in | The compositor reads `desktops.count` at start; live changes come with Settings | 14 |

## Milestone 3

| Gap | Why | Fixed in |
| :-- | :-- | :-- |
| The central log server is a stand-in running on the same computer, with no encryption | By your decision (D17) each organization runs its own server; Meridian must speak an open standard (Syslog over TLS or OpenTelemetry) to it. Not built yet; until then someone with administrator rights on the computer could erase both copies | before release |
| The stand-in server runs on personal computers too (it stays empty there) | Starting it only for organization computers needs a little more plumbing; it listens on the computer itself only | before release |
| Someone with administrator rights could rewrite the *whole* local log with fresh hashes | A hash chain cannot catch a complete rewrite; the copy on the central server can. That is why every record is forwarded at once | stays (by design) |
| Not yet recorded: files, sharing, messages, clipboard, shortcuts, appearance, remote help, screenshots, Terminal commands | The features that produce them come later; their event kinds are already defined | 6 to 13 |
| Apps opened are recorded by app name only, not with the file name | The blueprint wants the file name; it has to come from the app (Hub, Milestone 11), not the window title, which can contain message text | 11 |
| Reading the log asks for the administrator password, not a separate auditor password | The auditor role comes with the Audit Log app | 10 |
| The installer's summary page does not repeat the Purpose choice | Calamares only lists software choices there | before release |
| The installer's "Purpose" page uses Calamares' standard look, with no pictures | Pictures would have to be designed; waiting for the prototype | when the prototype arrives |
| Changing IT policy for the audit settings needs a restart of the audit service | It reads `[audit]` at start; other settings are read fresh each time | 10 |

## Milestone 2

| Gap | Why | Fixed in |
| :-- | :-- | :-- |
| Tapping Super opens the Terminal, not the All apps drawer | The drawer is Milestone 5 (decision D11) | 5 |
| ~~No top bar, so no clock, desktop numbers or way to see which desktop is shown~~ | Done in Milestone 4 | 4 |
| No minimize button | Minimized windows come back through the window switcher (Milestone 7) | 7 |
| ~~Live mode: no way to start the installer or saved-changes helper from the desktop~~ | Done in Milestone 4: the live notice card has an Install button | 4 |
| No lock screen in live mode, also not on sleep or lid close | The demo user's password is unknown to visitors (decision D12) | stays |
| Window corners: the app's own picture is square at the bottom corners | Clipping apps to the 6 px radius is possible in Smithay but not done yet | 6 |
| Only the main graphics card is used | Laptops with two GPUs may wire external monitor ports to the second one; those ports would stay dark | 9 |
| Title bar and sign-in text use the system's default sans-serif font | The prototype's font is not known yet | when the prototype arrives |
| Screen scaling (125%, 150%) is fixed at 100% | Scaling comes with Settings | 14 |
| Older X11 apps do not run | XWayland is not enabled (question B8) | to decide |
| Dialogs (for example the installer's "are you sure?" box) also get a maximize button | Apps tell the compositor which windows are dialogs; Meridian does not treat them differently yet | 6 |
| The nested development mode crashed in the VM | Only matters for development; real sessions are unaffected | — |
| Text consoles still greet with "Debian GNU/Linux comes with ABSOLUTELY NO WARRANTY" | That message is Debian's /etc/motd | 15 |

## Milestone 1

| Gap | Why | Fixed in |
| :-- | :-- | :-- |
| ~~The session is a stand-in window manager (labwc)~~ | Done in Milestone 2 | 2 |
| ~~No live-session notice with an Install shortcut~~ | Done in Milestone 4 (decision D19) | 4 |
| ~~Installed system signs in at a text prompt~~ | Done in Milestone 2 | 2 |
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
