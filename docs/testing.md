# Test results

Every milestone is tested in this order (blueprint section 2c):

1. Virtual machine, UEFI and legacy BIOS (and Secure Boot).
2. USB stick on a spare computer, live mode.
3. Lenovo ThinkPad (the target hardware).
4. Installer, only on a computer whose disk can be erased.

Steps 2 to 4 need real hardware, so they are done by you. Fill in the
checklist at the bottom of each milestone and I will fix what fails.

---

## Milestone 1: Foundation

ISO: `distro-name-20261117-milestone-1-amd64.iso` (0.84 GB).
SHA-256 of the final build:
`97da39e3416944125429c2c078a8a179d14cbcf7797b6e8bf6ed42cb4f8ca0e4`
(also in the `.sha256` file beside it).

The tests below ran on the builds made during the day. The final build adds
only fix 10 (installer background), which changes one installer file.

### 1. Virtual machine tests (done by me, 2026-11-17)

Run in QEMU 8.2 with software emulation (no hardware acceleration was
available), 4 processors, 4 GB of memory, 1280×800 screen. Firmware: SeaBIOS
for legacy BIOS; OVMF (edk2) for UEFI, with Microsoft's keys enrolled for the
Secure Boot runs.

| Test | BIOS | UEFI | UEFI + Secure Boot | Screenshot |
| :-- | :-- | :-- | :-- | :-- |
| Boot menu shows the distro name and four choices | ✅ | ✅ | ✅ | `01-boot-menu.png` |
| "Try without installing" starts by itself after the countdown | ✅ | ✅ | ✅ | |
| Boot splash shows the distro name | ✅ | ✅ | ✅ | `02-boot-splash.png` |
| Live session signs in as the demo user with no password | ✅ | ✅ | ✅ | `03-live-desktop.png` |
| Grey wallpaper, lighter in the middle | ✅ | ✅ | ✅ | |
| Right-click menu offers Install and Set up saved changes | ✅ | ✅ | ✅ | `04-live-menu.png` |
| Secure Boot is really on inside the system (`mokutil --sb-state`) | | | ✅ | |
| System reports its name as "Distro Name" (`/etc/os-release`) | ✅ | ✅ | ✅ | |
| "Install" in the boot menu opens the installer by itself | | | ✅ | |
| Started from a USB stick (simulated) | | ✅ | | |
| Set up saved changes, then a file survives a restart | | ✅ | | `05`, `06`, `07` |
| Full install with disk encryption | ✅ | | ✅ | `08` to `12`, `17` |
| Installed system starts and unlocks | ✅ | | ✅ | `13`, `14`, `18`, `19` |
| Installed system has no demo user, installer or live-only menu | | | ✅ | `16` |

Screenshots are in `docs/screenshots/milestone-1/`.

**Install test in detail (UEFI + Secure Boot, empty 20 GB disk):**

- Location, keyboard: defaults (American English, US keyboard).
- Disk: "Erase disk". **"Encrypt system" was already ticked**; both the system
  and the swap partitions became encrypted (LUKS).
- The summary page names the disk (`/dev/vda`) and its size (20 GiB) and says
  it will be erased. Clicking Install asks "Continue with Installation? …
  You will not be able to undo these changes" with Install Now / Go Back.
- The installed system started through Debian's signed boot chain
  (`shimx64.efi`) with Secure Boot on, asked for the disk passphrase once, and
  showed the boot splash, then the sign-in prompt.

**Legacy BIOS install (empty 20 GB disk):** same steps. The installer
offered encryption ticked by default and put the boot loader in the disk's
Master Boot Record. The installed system asked for the disk passphrase on
GRUB's text screen, unlocked, and reached the sign-in prompt showing
"Distro Name".

### Problems found and fixed during these tests

| # | Problem | Cause | Fixed by |
| :-- | :-- | :-- | :-- |
| 1 | ISO build stopped at the last step | A Debian helper package (`apt-utils`) was missing on the build machine | Added to `docs/build.md` and to the build tool's check |
| 2 | ISO build stopped copying installer packages | The BIOS and UEFI boot loader packages cannot be listed together | Split into two lists |
| 3 | System still called itself "Debian" | live-build replaces the name file late in the build | The build now puts our name file back |
| 4 | A black box covered the wallpaper while starting | The boot menu's text area was only part of the screen | Text area now fills the screen |
| 5 | "Set up saved changes" said "not started from a USB stick" | The stick is used whole, not by partition, so the helper looked in the wrong place | Helper now recognises both |
| 6 | Saved changes were not kept | Linux will not open part of a stick that is running the system | "Try with saved changes" now loads the system into memory first; the helper formats through a loop device |
| 7 | Helper failed: "Failed to add #4 partition" | Wrong partition type code for this kind of partition table | Uses `linux`; covered by a test |
| 8 | Installer refused every password ("error loading dictionary") | The password checker's word list was missing | Added `cracklib-runtime` |
| 9 | Installer partly in default colors; partition named "Debian" | The stylesheet alone did not reach every part | Qt color scheme from our tokens; partition and menu entries now use the distro name |
| 10 | White frame around the installer's progress message | Slideshow background was the default white | Background now fills the area. **Not yet re-checked on screen** |

### Not tested yet

- Persistence on a real USB stick (only a simulated one).
- "Safe graphics" (it only adds a start-up option; needs a computer with
  display problems to be meaningful).
- Any real hardware.
- Light theme, right-to-left languages, minimum window sizes and the icon
  sheet: Milestone 1 has no Meridian windows or icons yet.

### 2 to 4. Your hardware checklist

Please copy this, fill it in, and send it back (or edit this file).

```
Computer model:
USB stick (brand, size, USB 2 or 3):
Written with (Fedora Media Writer / Disks / dd / balenaEtcher):
Checksum OK (yes/no):

Spare computer, live mode
  Boot menu appears with the name and four choices:
  Try without installing reaches the grey desktop:
  Secure Boot on or off in setup:

ThinkPad, live mode
  Model:
  Secure Boot on:            reaches the desktop (yes/no):
  Wi-Fi works (Terminal from the right-click menu, then: nmcli device wifi list):
  Sound (not testable yet: no sound controls until Milestone 9):
  Brightness keys change brightness:
  Touchpad moves the pointer:
  Suspend (close the lid) and resume:
  External monitor shows a picture:
  Fingerprint (not testable yet: Milestone 15):

Saved changes (on the USB stick)
  Set up saved changes finished with "Done":
  After restart with "Try with saved changes", a file you made is still there:

Installer (ONLY on a computer whose disk may be erased)
  Installed with encryption:
  Restarted, asked for the passphrase, reached the sign-in prompt:

Anything else that looked wrong:
```
