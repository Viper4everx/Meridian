# Where we left off (2026-11-25)

Everything below is saved on GitHub (branch `main`).

## Last finished
- Top bar network icon: Wi-Fi icon on Wi-Fi, cable icon only on a real
  cable, crossed-out Wi-Fi icon with no connection. Wi-Fi is the default
  for any other connection type. Screenshot: `screenshots/top-bar/network-icons.png`.
- Battery: the plug stays (it only shows on computers without a battery).

## Open questions for you
1. Should apps installed from Flathub show their own icons in the app
   drawer, instead of Meridian's tile?
2. Should the window switcher's default shortcut change from Ctrl+Alt+W?
   (People can already choose their own in Shortcuts.)

## Hardening answers already given (D50, D51)
- Fingerprint works as the admin password on personal computers; organization
  computers need the password for admin prompts.
- Restarts after updates: always ask.
- Firewall: best practices (details in D50 for you to check).
- Disk encryption is a choice in the installer; unlocking uses the chip + a
  short PIN (D51).
- First account on a home computer is the admin (D51).
- Fingerprint setup: in first-start setup and Settings → Account (D51).
- Ready to build Milestone 16.
- D51: encryption is a choice at install, unlocked by security chip + short
  PIN; first account on a home computer is admin; fingerprint setup in
  first-start setup and Settings → Account.
- Milestone 16 is ready to build.

## Contacts and roles (D52)
- Roles for people are given in the Contacts app, on home and organization
  networks. Still to ask: which roles, and what each one allows.

## New look (D53)
- Whole-system themes, window gaps + thin accent border, matched
  wallpapers, soft colourful "anime palette" feel. DO NOT touch the top bar or any top bar design
  ("Those are perfect").
  Open questions are listed at the end of D53.
- Palettes: five from you, in `architecture/palettes-d54.md` (D54).
- Names Ember, Dusk, Mist (light), Cipher, Jade; old themes stay; top bar
  follows the theme, with an Appearance Studio choice for its own colour (D55).

## Milestone 16 progress (see architecture/milestone-16.md)
- All six parts built; firewall, updates, sign-in rules tested in VMs
  (milestones/milestone-16.md). Not yet tested: fingerprint reader
  (needs real hardware), chip + PIN and encrypted install (needs swtpm on
  the build machine: ask the user).
- Waiting: the "Use fingerprint" button question; whether people's own
  accounts on organization computers are administrators.

## Next in the plan
- Milestone 16, Hardening: TPM disk unlocking, fingerprint sign-in,
  firewall, automatic security updates, no admin rights for regular users.
- Then Milestone 17, home-network chat.

## Notes for testing in a virtual machine
- Start test machines with `CPU=Nehalem VGA=virtio`; other settings make
  the software graphics driver crash in the test machine (not a Meridian bug).
