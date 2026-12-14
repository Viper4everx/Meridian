# Known gaps

Everything that differs from the blueprint or prototype, and why. Updated at
every milestone.

## D75 (friends anywhere over Tor; categories)

| Gap | Why | Comes in |
| :-- | :-- | :-- |
| Not yet tried on the real Tor network: my build machine can't reach it (its internet is filtered). The exchange itself is tested (three people, rooms, someone pretending to be someone else), over local connections | Needs two computers on the internet | first test on two real computers |
| A message only arrives while both computers are on | Peer to peer, no server to hold it (your answer) | stays |
| ~~Friend codes are long (136 letters and digits), meant to be copied and pasted~~ | Done: friends are added by QR code only, from a picture or read off the screen; the text code is hidden (your answers, D96). A short code would need a server or the friend's computer to be on, so you chose not to | D96 |
| Someone added by code shows as "Someone" until their computer answers once | The code holds no name | stays |
| Categories are kept on the computer they were made on | Nothing is stored anywhere else (your answer) | stays |
| Tor uses a little data in the background while the computer is on | So messages can arrive (your answer) | stays |

## D96–D99 (2026-12-12/13)

| Gap | Why | Comes in |
| :-- | :-- | :-- |
| Plugging a screen in or out while Amana runs is not tested | The test computer's second screen can't send that signal (tested: both screens at start, and Super+M) | your ThinkPad test |
| The "Audit log readers" card is not tested on screen | It only shows on an organization computer | an organization computer |
| The "Not delivered yet" note and adding a friend by QR code between two computers are not tested | Need two computers on the internet (the parts have unit tests; reading a QR code from a picture and from the screen was tested) | two real computers |
| The Calculator window doesn't grow by itself when Scientific or Finance need more room | Amana's window manager decides window sizes; widening it by hand works | stays |
| Network drives' Disconnect and Forget icons are not seen on screen | Needs a network drive to connect to | next test with a network drive |
| The sound icon changing by itself on mute or volume is not seen on screen (D100) | The test computer's pretend speaker has no volume | your ThinkPad test |

## Milestone 19 (roles: Admin and User)

| Gap | Why | Comes in |
| :-- | :-- | :-- |
| Before someone signs in to work chat, their computer doesn't know their role, so Appearance Studio follows IT's lock alone | The role is kept on the organization's chat server | stays |
| ~~If IT later names a different first Admin in its policy, the old first Admin keeps the top level~~ | Done: the new first Admin gets a fresh organization room they own, and everyone moves to it (your answer, D78) | D78 |
| A colleague appears in the directory only after signing in to work chat once | The directory is the organization room, which a computer joins at its first sign-in | stays |
| ~~Remove doesn't ask "Are you sure?"~~ | Done: Remove asks first (your answer, D74) | D74 |
| A removed person's chats already started stay on their computer | Matrix leaves existing chats alone; they can't start new ones | later (IT tool) |
| One click in Appearance Studio can save the organization's look two or three times (one per setting it changes) | Each setting is saved on its own | later |

## Third-party apps (tested 2026-12-05)

| Gap | Why | Comes in |
| :-- | :-- | :-- |
| ~~Flatpak apps can't show notifications~~ | Done (D64): Notification portal | D64 |
| ~~Flatpak apps don't follow light/dark or the accent colour~~ | Done (D64): Settings portal | D64 |
| ~~Flatpak apps can't open links or files in another app~~ | Done (D64): OpenURI with an app chooser | D64 |
| ~~Apps that draw their own window buttons show two sets~~ | Done (D64): they keep their own | D64 |
| ~~Files can't be dragged out of Files into an app~~ | Done (D64) | D64 |
| ~~Qt apps show light~~ | Done (D64): Qt 6 apps from Flathub read the Settings portal | D64 |
| ~~When several apps can open a link or file, Amana picks one without asking~~ | Done: the "Open with" window (your answer, D74) | D74 |
| Files dragged out of Nexus can't be dropped into X11 apps (xterm, older apps) | Only Wayland apps get the drag | your call |
| Apps installed with `apt` (not Flatpak) may not follow light/dark | They don't all read the Settings portal | your call |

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

## Milestone 10

| Gap | Why | Fixed in |
| :-- | :-- | :-- |
| Auditors are chosen with `meridianctl auditor` only | Settings → Account now lists them (Milestone 14); choosing them stays IT's job until the management system exists | later |
| Theme colours are my proposal (approved), not the prototype's | The prototype has not arrived; fine-tuned in the visual pass (D29) | after 14 |
| Other apps pick up a new theme or icon pack only when they next open | GTK and Qt apps read their colours at start | — |
| Terminal's own text area stays dark in light themes | foot's colours are its own; theming it is part of the visual pass | after 14 |
| ~~Terminal commands are recorded through Meridian's shell settings; a person can turn that off inside their own Terminal session~~ | Done (D72): recording is set up before the person's own settings, can't be changed or switched off, and every command counts | D72 |
| ~~Uploaded icon packs are chosen by typing a folder path~~ | Done in Milestone 11: "Choose…" opens Nexus's Open window | 11 |
| The Audit Log shows the newest 5,000 records at once (all are kept, checked and exported) | Keeps the window fast; paging older records can come later | — |
| ~~The sign-in and lock screens keep the plain grey, not the chosen wallpaper~~ | Done after Milestone 10 (your request): they show the person's chosen wallpaper, with Navy cards. Note: a person's own picture is visible on the sign-in screen to anyone at the computer | 10 |
| ~~"Use my own picture" takes a typed path~~ | Done in Milestone 11: "Choose…" opens Nexus's Open window | 11 |
| The Custom theme sets only colours, not shapes or sizes | Shapes belong to the visual pass | after 14 |

## Milestone 9

| Gap | Why | Fixed in |
| :-- | :-- | :-- |
| ~~The Clock panel's expand button (full Calendar) is hidden, and the mini calendar shows no events~~ | Done in Milestone 14 | 14 |
| ~~Messages notifications have no panel of their own yet~~ | Done in Milestone 12 your way (D40): no pop-up cards; a red badge for direct messages; a sound for channel messages while the expanded window is open | 12 |
| Search finds apps, files and Settings pages; not people | Contacts does not exist yet (Settings pages were added in Milestone 14) | later |
| ~~Search lists files, not folders~~ | Done in Milestone 11: folders are listed and open in Nexus | 11 |
| The portal does not offer screen sharing (Open and Save windows came with Nexus in Milestone 11) | Screen sharing comes with remote help | 13 |
| ~~An app that asks for full screen before its window first appears opens in a normal window (F11 afterwards works)~~ | Done (D72): the window opens full screen | D72 |
| ~~Bluetooth limiting (IT setting) hides other devices in the panel but the Bluetooth service itself does not block them~~ | Done (D72): meridian-daemon blocks other kinds in the Bluetooth service | D72 |
| ~~The look is unchanged (Inter, motion, depth, richer highlights approved)~~ | Done in the visual pass (D29, D49) | visual pass |

## Milestone 8

| Gap | Why | Fixed in |
| :-- | :-- | :-- |
| Custom shortcuts cannot open a Folder or a Conversation | Not built in Milestones 11 and 12 (Nexus opens folders from Search and the desktop menu; Messages opens from its icon and Ctrl+Alt+M) | 14 |
| ~~Search, Take a screenshot and Open Messages are not listed~~ | Done: Search and the screenshot tool in Milestone 9, Messages (Ctrl+Alt+M) in Milestone 12 | 12 |
| The Shortcuts app's File choice lists files in Documents, Downloads, Pictures, Music and Videos (two folders deep, 400 at most), not Nexus's Open window | Not changed in Milestones 11 and 12 | 14 |
| The Shortcuts window's layout and keyboard tile are mine | The prototype has not arrived | when the prototype arrives |
| ~~Settings → Keyboard → "Keyboard shortcuts — Open Shortcuts"~~ | Done in Milestone 14 | 14 |

## Milestone 7

| Gap | Why | Fixed in |
| :-- | :-- | :-- |
| ~~Style and colours can only be changed by editing the settings file~~ | Done in Milestone 14: the style is in Settings → Keyboard, the colours in Appearance Studio (your answer, D42) | 14 |
| The button, symbol, arc and label shapes are drawn by me | The prototype has not arrived | when the prototype arrives |
| One button, on the screen where the session started | Same as the top bar: one per monitor needs a change to how shell programs start | 9 |
| Titles are shortened at about 36 characters in the list | Exact measuring of text width is not available in the toolkit we use | if needed |
| In live mode the button's place is forgotten at restart | Live mode keeps nothing (by design) | stays |

## Milestone 6

| Gap | Why | Fixed in |
| :-- | :-- | :-- |
| ~~Nexus is greyed out in the desktop menu~~ | Done in Milestone 11 | 11 |
| The desktop menu's symbols are drawn by me | The prototype has not arrived (D24) | when the prototype arrives |
| ~~Cut / Copy / Paste press Ctrl+X / C / V for the last window; in the Terminal those keys mean something else (Ctrl+C stops a program)~~ | Done: in a terminal the menu presses Ctrl+Shift+C / V; Cut copies there (your answer, D74) | D74 |
| Copies are kept out of the history only when the app marks them as passwords | Many apps do not mark them (browsers and password managers do). Text copied by hand from a password field of an unmarked app could be kept | stays (apps) |
| Copies made in X11 apps (VLC) are pasted everywhere but not added to the history | The history reads copies from Wayland apps | 9 |
| The history is gone after signing out | Kept in memory only on purpose (D23) | stays |
| Arranged windows cannot be put back as they were in one step | Each window's Restore brings back its size | when the window switcher (7) is built, if wanted |
| The Send to desktop button shows the other desktops as a list, without their names or contents | The blueprint only asks for "a menu of desktops" | stays unless the prototype differs |
| Dialogs open in the middle of the screen, not over their own window | Placement of dialogs is not in the blueprint; they are kept above their window (D23) | when the prototype arrives |
| The greyed-out Cut / Copy / Paste icons differ only slightly from active ones | They use the theme's secondary text colour; the prototype may show a different disabled look | when the prototype arrives |
| The status panel's brightness slider is not seen on screen (D102) | The test computer's screen can't be dimmed | your laptop |
| The 14 translations are first drafts by Claude | Nobody who speaks them has checked them yet | a native speaker per language |
| Messages from the background service and number formats (1,5 / 1.5) are still English-only | Not part of the first translation step (D101) | a later step |
| Widgets: a widget layer exists (layer-shell, `bottom` layer, namespace `meridian-widget…`), but no widgets | Not designed (blueprint 4.5b); open questions below | when designed |

## Milestone 5

| Gap | Why | Fixed in |
| :-- | :-- | :-- |
| No app menu, no pinning; Power, Lock and Settings in the battery indicator | Your decision D21 (differs from blueprint sections 4.2 and 4.3) | stays |
| ~~Settings is missing from the battery indicator's menu~~ | Done in Milestone 14 | 14 |
| Our own apps (Calculator, Calendar, Settings, Shortcuts, Appearance Studio, Audit Log) and Notes, Contacts, Image Viewer are not in the drawer | Not built yet (Notes, Contacts and Image Viewer in Rust, your choice) | 8, 10, 14, later |
| App tile symbols are drawn by me | The prototype has not arrived; they deliberately do not copy the apps' logos | when the prototype arrives |
| Inside Brave, VLC, qpdfview and qps, toolbar icons and some colours are the apps' own | We theme apps, we do not change their code (blueprint); the Meridian icon theme covers app icons only so far | file and toolbar icons with Nexus (11) |
| The drawer's outline uses the accent colour, not yet the separate "Window highlight" setting | Nothing reads that setting until Appearance Studio | 10 |
| ~~"Open on desktop": if another app opens a window within 15 seconds, that window may land on the chosen desktop instead~~ | Done in Milestone 5 (matched by the app's own process) | 6 |
| The battery menu lines up with the indicator by an estimate | The bar cannot yet ask exactly where its indicator is drawn | 9 |
| ~~Menus and the drawer have no drop shadow~~ | Done in the visual pass: the compositor finds each panel's box and draws the window shadow under it | visual pass |
| Opening the drawer starts a small program each time (a brief delay on slow computers) | Simplest reliable design; can become always-running later | if needed |
| ~~An X11 app (VLC) started in the first few seconds after sign-in does not open~~ | Done in Milestone 6: apps asked for while XWayland starts wait for it (at most 10 seconds) | 6 |
| Apps whose toolkit cannot hand the title bar to Meridian (GTK 3 apps) show their own title bar and buttons | They do not support the Wayland title-bar arrangement; we theme apps, we do not change them (question C1) | stays |
| ~~X11 apps may only receive typing when the pointer is over them~~ | Done in Milestone 6: the X11 side is told which window has the keyboard | 6 |
| No light theme for Brave | Meridian's light theme is not defined yet (prototype) | 10 |

## Milestone 4

| Gap | Why | Fixed in |
| :-- | :-- | :-- |
| The bar's symbols are drawn by me, not exported from the prototype | The prototype has not arrived; they follow the blueprint's rules (24 × 24 grid, 1.7 px stroke, rounded) | when the prototype arrives |
| ~~Clicking Messages, Search, Screenshot, Wi-Fi, Sound, Battery or the clock does nothing~~ | Done in Milestones 9 and 12 | 9, 12 |
| ~~No red unread badge on Messages~~ | Done in Milestone 12: unread direct messages (D40) | 12 |
| No background blur behind the bar | Only the wallpaper is ever behind it (windows stop below the bar), and blurring a soft gradient changes nothing visible. Needed once full-screen apps can reveal the bar | 9 |
| ~~Pills never pulse yet~~ | Done in Milestone 6 (Send to desktop) | 6 |
| One top bar, on the screen that was active when the session started | A bar on every monitor needs a change in how the bar program starts | 9 |
| Choices the blueprint leaves open: battery hidden on computers without one; a cable symbol when connected by cable; clock reads `Tue 18 Nov 14:05` | Not in the blueprint; the prototype may show otherwise (decision D18) | when the prototype arrives |
| Screen readers cannot read the bar | iced has no accessibility support yet (noted in decision D1) | when iced gains it |
| ~~Changing the number of desktops needs a new sign-in~~ | Done in Milestone 14: applied at once | 14 |

## Milestone 3

| Gap | Why | Fixed in |
| :-- | :-- | :-- |
| ~~The central log server is a stand-in running on the same computer, with no encryption~~ | Done (D72): records go to IT's server as standard Syslog over TLS (RFC 5424/5425); the stand-in now speaks it too | D72 |
| ~~The stand-in server runs on personal computers too (it stays empty there)~~ | Done (D71): it starts only on organization computers | D71 |
| Someone with administrator rights could rewrite the *whole* local log with fresh hashes | A hash chain cannot catch a complete rewrite; the copy on the central server can. That is why every record is forwarded at once | stays (by design) |
| Not yet recorded: files, sharing, messages, clipboard, shortcuts, appearance, remote help, screenshots, Terminal commands | The features that produce them come later; their event kinds are already defined | 6 to 13 |
| ~~Apps opened are recorded by app name only, not with the file name~~ | Done (D72): opening a file from Nexus records the file name and the app | D72 |
| Reading the log asks for the administrator password, not a separate auditor password | The auditor role comes with the Audit Log app | 10 |
| The installer's summary page does not repeat the Purpose choice | Calamares only lists software choices there | before release |
| The installer's "Purpose" page uses Calamares' standard look, with no pictures | Pictures would have to be designed; waiting for the prototype | when the prototype arrives |
| Changing IT policy for the audit settings needs a restart of the audit service | It reads `[audit]` at start; other settings are read fresh each time | 10 |

## Milestone 2

| Gap | Why | Fixed in |
| :-- | :-- | :-- |
| ~~Tapping Super opens the Terminal, not the All apps drawer~~ | Done in Milestone 5 | 5 |
| ~~No top bar, so no clock, desktop numbers or way to see which desktop is shown~~ | Done in Milestone 4 | 4 |
| ~~No minimize button~~ | Done in Milestone 7 | 7 |
| ~~Live mode: no way to start the installer or saved-changes helper from the desktop~~ | Done in Milestone 4: the live notice card has an Install button | 4 |
| No lock screen in live mode, also not on sleep or lid close | The demo user's password is unknown to visitors (decision D12) | stays |
| Window corners: the app's own picture is square at the bottom corners | Clipping apps to the 6 px radius is possible in Smithay but not done yet | 6 |
| Only the main graphics card is used | Laptops with two GPUs may wire external monitor ports to the second one; those ports would stay dark | 9 |
| Title bar and sign-in text use the system's default sans-serif font | The prototype's font is not known yet | when the prototype arrives |
| ~~Screen scaling (125%, 150%) is fixed at 100%~~ | Done in Milestone 14 (Settings → Display) | 14 |
| ~~Older X11 apps do not run~~ | Done in Milestone 5 (decision D22) | 5 |
| Dialogs (for example the installer's "are you sure?" box) also get a maximize button | Apps tell the compositor which windows are dialogs; Meridian does not treat them differently yet | 6 |
| The nested development mode crashed in the VM | Only matters for development; real sessions are unaffected | — |
| ~~Text consoles still greet with "Debian GNU/Linux comes with ABSOLUTELY NO WARRANTY"~~ | Done (D72): the Debian welcome text is gone | D72 |

## Milestone 1

| Gap | Why | Fixed in |
| :-- | :-- | :-- |
| ~~The session is a stand-in window manager (labwc)~~ | Done in Milestone 2 | 2 |
| ~~No live-session notice with an Install shortcut~~ | Done in Milestone 4 (decision D19) | 4 |
| ~~Installed system signs in at a text prompt~~ | Done in Milestone 2 | 2 |
| ~~The installer has no distro logo; it shows a plain accent-colored square~~ | Done after Milestone 14: your Amana logo (D44) | 14 |
| Installer is styled with our colors but is Calamares' own layout | Third-party app; we theme it, we do not redraw it | stays |
| ~~TPM unlock of the encrypted disk is not offered yet~~ | Done in Milestone 16 | 16 |
| Firmware boot list shows the installed system as "debian" (the boot menu itself shows the distro name) | Needed for Secure Boot with Debian's signed boot loader (question E3) | 15, if wanted |
| Brightness keys, fingerprint and external-monitor arrangement have no controls (sound came in 9, touchpad gestures and settings after 15) | The hardware drivers and firmware are on the ISO; fingerprint comes with Hardening | 16 (Hardening) / later |
| ~~Brave and the other apps are not on the ISO~~ | Done in Milestone 5 (decision D20) | 5 |
| Default settings and policy files are on the ISO but nothing reads them | `meridian-daemon` is Milestone 3 | 3 |
| Proprietary NVIDIA drivers are not included | The blueprint forbids unsigned kernel modules | stays |
| The installed system still contains the installer's Qt libraries | Removing the installer package leaves its libraries behind; harmless, costs disk space | 5 |
| The installer's final "are you sure?" box does not repeat the disk's name and size | Calamares' box has fixed wording. The disk and size are on the summary page directly behind it. A box of our own needs a small change to Calamares or our own installer step | before release |
| ~~On an installed computer the encryption passphrase is asked on a plain text screen with a technical disk ID~~ | Done in Milestone 16 | 16 |
| ~~The first account created by the installer can act as administrator~~ | Done in Milestone 16 (organization computers: IT's accounts only) | 16 |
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

## Milestone 11

| Gap | Why | When |
| :-- | :-- | :-- |
| ~~The folder's exact shape is ours, not the prototype's~~ | Done after Milestone 11: drawn from your reference picture (D37) | 11 |
| Folder and file icons for other programs (the Meridian icon theme) have a coloured badge but no type written on it; Nexus writes the type | Writing text needs a font in the image build; left for later (only other programs' file dialogs show these) | later |
| Share in Messages works on organization computers only, against a made-up (mock) directory | Settings → Account → Work or school → Connect now turns organization mode on (Milestone 14); the organization behind it is still made up until a real management system exists | later |
| Google Drive, Box and Dropbox don't connect yet | Settings → Online accounts lists them (Nexus shows them only once connected, D76); sign-ins come after Hardening (your answer, D42) | after 16 |
| ~~IT's USB rule (read-only or blocked) is followed by Nexus, but other tools could still open a device~~ | Done (D72): enforced for the whole computer by the kernel's device rules | D72 |
| ~~Remembered NAS passwords are kept in a file only you can read, not in an encrypted keyring~~ | Done (D72): kept in Meridian's keyring (oo7, Rust); old ones are moved there | D72 |
| ~~Image Viewer shows the first frame of animated GIFs~~ | Done in the visual pass: GIFs play, each frame for its own time | visual pass |

## Milestone 12: Messages

| Gap | Why | Planned |
| :-- | :-- | :-- |
| Organization computers whose IT hasn't set a chat server still show the made-up (mock) conversations | Work chat (Milestone 18) needs the organization's server address from IT | When IT sets `[messages] chat_server` |
| Work chat: text only (no files, pictures or calls); no Active / Away; Announcements stays made-up | Same scope as home chat (your answer) | Later |
| Work chat: making a new recovery key needs the work password; organizations whose server signs in another way (single sign-on) are told to ask IT | Meridian only knows password sign-in so far | When an organization needs it |
| On home computers Messages only says that home-network chat comes later | Home-network chat is its own milestone (D40) | 16 |
| Pretend replies (a made-up person answers a few seconds after you send) happen on the live system only | Test data, so the badge and the sound can be seen and heard (D40) | removed with real chat |
| ~~One chime for channel messages; it can't be changed yet~~ | Done in Milestone 14: Chime, Bell, Pop, Rising or Off in Settings → Sound | 14 |
| No calls, no message editing or deleting, no reactions, no attachments other than Nexus's file cards | Calling is out of scope (blueprint); the rest is not in the blueprint | not planned |
| Presence of other people is fixed in the mock (some Active, some Away) | The mock has no live presence; home and work chat now share Active / Away / Do not disturb (D77) | with real chat |

## Milestone 13: Remote help

| Gap | Why | Planned |
| :-- | :-- | :-- |
| No picture or input actually reaches IT: the consent flow, pill, frame, panel, summary and log are real, the connection isn't | The IT management system and the RustDesk server are out of scope for this build (blueprint section 1, D41); the place where the connection starts, pauses and stops is marked in the code | with the management system |
| The pretend IT request comes from `sudo meridianctl remote-help` | Same reason | with the management system |
| ~~The past sessions aren't shown anywhere on screen yet~~ | Done in Milestone 14 (Settings → Security) | 14 |
| ~~No dimmed background or shadow behind the request dialog~~ | Done in the visual pass: the compositor dims the screen and draws the shadow, so nothing darkens as the countdown redraws | visual pass |

## Milestone 14

| Gap | Why | Comes in |
| :-- | :-- | :-- |
| ~~The firewall switch is saved but no firewall rules exist yet~~ | Done in Milestone 16 | 16 |
| ~~Malware protection, Safe browsing and Phishing warnings show "Comes with Hardening" (personal) or "Managed" (organization)~~ | Done (D72): ClamAV checks downloads and USB sticks; Brave gives safe browsing and phishing warnings | D72 |
| ~~Fingerprint sign-in shows "Comes with Hardening"~~ | Done in Milestone 16 | 16 |
| ~~Language, formats and keyboard layouts change at the next sign-in, not at once~~ | Done (your request): keyboard layouts switch at once; apps opened afterwards, the top bar and the window switcher use the new language; apps already open switch when opened again. Found while testing: Debian blocks saving these through the system locale service, so Settings could never save them; Meridian's daemon now saves them | 2026-12-06 |
| Settings → Language lists only the languages installed on the computer (the live system has English) | Installing more languages is the installer's job | later |
| The VPN list (organization computers) shows VPNs already set up on the computer; IT can't send one yet | There is no management system yet | later |
| "Report to IT" and "Connect" use a made-up organization: the report is kept in the audit log, nobody is told | There is no management system yet | later |
| Lost device: Settings shows the details that identify the computer; there is no "find my computer" | Needs the management system | later |
| Auto (Light/Dark) switches at 7:00 and 19:00, not at sunrise and sunset | Sunrise needs the computer's location (my choice; tell me if you prefer otherwise) | — |
| ~~After changing the scaling, windows already open keep their size and can hang over the screen's edge~~ | Done in the visual pass: open windows shrink and move to fit (`testing.md`, Visual pass) | visual pass |
| Custom shortcuts still can't open a Folder or a Conversation, and the File choice is still a list | Not part of the Milestone 14 plan; listed for 14 by mistake earlier | your call |
| Three-finger swipes and the Mouse & touchpad settings haven't been tried on a real touchpad | The test VM has no touchpad; they are on your ThinkPad checklist (testing.md) | your hardware test |

## Milestone 15 (App Center)

| Gap | Why | Comes in |
| :-- | :-- | :-- |
| ~~Flathub apps show Meridian's plain window tile in the All apps drawer, not their own icon~~ | Done: a choice in Appearance Studio, Amana tiles or the apps' own icons (your answer, D60) | 19 |
| "Also needs" on an app page shows the shared runtime even when it is already installed | Flathub's information doesn't know what is on this computer | later |
| In live mode, installing on an organization computer doesn't ask for the password | The live system's rules allow everything for its demo user; an installed system asks (the Meridian rule now asks first) | installed system test |
| ~~Installing can't be cancelled once started~~ | Done (your request): Cancel next to the progress bar; shared parts already brought are removed again. Removing and updating can't be cancelled (they'd be left half done) | 2026-12-06 |
| Apps are listed in English | Flathub's own descriptions; translations come with the visual pass's language work | later |

## Visual pass

| Gap | Why | Comes in |
| :-- | :-- | :-- |
| ~~Menus and panels fade in but don't fade out when closing~~ | Done (your request): the compositor keeps each panel's last picture and fades it out, sliding up | 2026-12-06 |
| ~~Windows don't fade in when they open~~ | Done (your request): the window, its title bar, frame and shadow fade in together | 2026-12-06 |
| In the test VM the 0.15 s motion looks like a single step | The VM's software drawing manages about four frames a second; checked with a slowed-down test build | real hardware test |


## Milestone 16 (Hardening)

| Gap | Why | Comes in |
| :-- | :-- | :-- |
| The fingerprint reader itself is untested | Virtual machines have no fingerprint readers; the buttons, PAM rules and helper were tested without one | real hardware test (your laptop) |
| On organization computers, `sudo` refused for a regular person says "PAM authentication error" | The refusal works; the wording comes from `sudo` | later |
| No fingerprint step in a first-start setup | Amana has no first-start setup yet (the installer sets things up) | your call |
| `sudo` in the terminal is password-only | A terminal can't show a "Use fingerprint" button | stays |
| ~~No screen for adding people (accounts)~~ | Done: Settings → Account → People on this computer (D74). Removing a person or changing their role is not built | D74 |
| A personal computer switched to organization later: the person's account stops being an administrator, so IT must add its own account first (`meridianctl it-admin add NAME`) | There is no real IT management system yet to do this for them | later |
| ~~Malware protection, safe browsing and phishing warnings say "Not available yet"~~ | Done (D72) | D72 |
| The PIN is set up after the first sign-in, not in the installer | The installer (Calamares) has no page that can ask for a PIN | stays |

## Hardening batch (D72, 2026-12-06)

| Gap | Why | Comes in |
| :-- | :-- | :-- |
| ~~After a fingerprint sign-in the keyring stays locked, and apps can't unlock it~~ | Done (D73): a window asks for the password when an app needs the keyring | D73 |
| If an administrator resets someone's password (instead of the person changing it), their keyring keeps the old password | Only the person's own password change carries over to the keyring; that is how keyrings work | stays |
| Files opened from inside an app (File → Open) or from the Terminal are not recorded with their name; files opened from Nexus are | Only Nexus knows a file is being opened; apps read files directly | stays |
| ClamAV needs internet once after installing to fetch its list of threats (about 200 MB); until then nothing is checked | The list changes daily, so it isn't put on the ISO | stays |
| A USB stick is checked when it is plugged in; files copied onto it later are not | Checking every change on a stick needs a different kind of watching | later |
| Checking uses about 1 GB of memory for a few seconds each time | That is the size of ClamAV's threat list | stays |
| The Bluetooth limit and USB rule are read when the services start; a new IT policy takes effect at the next start-up (or when the computer becomes an organization's) | Same as the other system settings | stays |
| Log server: messages are sent once the TLS connection takes them; standard Syslog over TLS has no receipts | That is the standard (RFC 5425) | stays |
| Commands typed inside another program started from the Terminal (another shell, Python) are not recorded; starting that program is | The recording is part of the Terminal's own shell | stays |

## Drivers and app compatibility (D68)

| Gap | Why | Comes in |
| :-- | :-- | :-- |
| Installing NVIDIA's driver is untested on a real NVIDIA card (with and without Secure Boot) | Test computers have no NVIDIA card | real hardware test |
| The camera question and real cameras are untested with a camera | Test computers have no camera | real hardware test |
| Printing is untested with a real printer | Test computers have no printer | real hardware test |
| Screen sharing in the test computer sends about 1 picture a second | With no graphics card, the screen, Brave and the shared picture are all drawn by the processor, which is fully busy; speed with a graphics card is untested | real hardware test |
| ~~No Chinese, Japanese or Korean fonts (those letters show as boxes)~~ | Done: `fonts-noto-cjk` is on the ISO (your answer, D74) | D74 |
| Old network drives that only speak NFS version 3 don't connect | rpcbind, which they need, is switched off for security (D71); NFS version 4 and Windows (SMB) shares work | stays |
| No 32-bit graphics drivers (old 32-bit Windows games in Steam installed with apt) | Your choice (2026-12-05): keeps the ISO smaller; Steam from Flathub brings its own | stays |
| The sharing label and the activity log name Brave "Chromium" / `org.chromium.Chromium` | That is the name Brave gives the system | stays |
