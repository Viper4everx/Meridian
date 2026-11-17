# Putting the system on a USB stick

Plain steps for writing the ISO to a USB stick, starting a computer from it,
and keeping your changes between restarts.

**Before you start**

- Use an **empty USB stick of at least 8 GB**. Writing the ISO **erases
  everything on the stick**.
- Live mode from a USB stick is **slower than an installed system**, especially
  on cheap sticks. Do not judge speed from it.
- File names below use `distro-name-YYYYMMDD-milestone-N-amd64.iso`. Use the
  real name of the file you have.

## 1. Check the download (checksum)

Every ISO comes with a small file ending in `.sha256`. It holds a fingerprint
of the ISO. If your copy gives the same fingerprint, it is complete and
unchanged. Keep both files in the same folder.

**Fedora** (in a terminal, in that folder):

```bash
sha256sum -c distro-name-YYYYMMDD-milestone-N-amd64.iso.sha256
```

**macOS** (in Terminal, in that folder):

```bash
shasum -a 256 -c distro-name-YYYYMMDD-milestone-N-amd64.iso.sha256
```

It must print `OK`. If it prints `FAILED`, download the ISO again and do not
use the broken copy.

## 2. Write the stick from Fedora

### Easiest: Fedora Media Writer

1. Install it if needed: open **Software**, search for "Fedora Media Writer".
2. Open it and choose **Select .iso file**, then **Next**.
3. Pick the ISO file.
4. Under **USB Drive**, pick your stick. Check the name and size carefully.
5. Press **Write** and wait for "Finished".

### Also easy: Disks

1. Open **Disks**.
2. Click your USB stick in the left list. Check the name and size.
3. Open the menu (three dots, top right) and choose **Restore Disk Image…**.
4. Pick the ISO file, press **Start Restoring…**, and confirm.

### Advanced: `dd`

> **Warning.** `dd` writes to whatever device you name, without asking. If you
> name your computer's own disk, **it is erased**. Check the device name twice.

1. Plug in the stick and list the disks:

   ```bash
   lsblk -o NAME,SIZE,MODEL,TRAN
   ```

   Find the line whose size and model match your stick and whose `TRAN` says
   `usb`, for example `sdb`. The device is then `/dev/sdb` (no number at the
   end).

2. Write the ISO, replacing `/dev/sdX` with your device:

   ```bash
   sudo dd if=distro-name-YYYYMMDD-milestone-N-amd64.iso of=/dev/sdX bs=4M status=progress oflag=sync
   ```

3. When it finishes, wait a few seconds, then unplug the stick.

## 3. Write the stick from macOS

### Easiest: balenaEtcher

1. Download balenaEtcher from its website and open it.
2. **Flash from file**: pick the ISO.
3. **Select target**: pick your stick. Check the name and size.
4. **Flash!** and enter your Mac password when asked.
5. When macOS says the disk is "not readable", choose **Eject**. That message
   is normal: macOS cannot read Linux disks.

### Advanced: `dd`

> **Warning.** Same danger as on Fedora: the wrong disk name erases that disk.

1. List the disks:

   ```bash
   diskutil list
   ```

   Find your stick by its size, marked `(external, physical)`, for example
   `/dev/disk4`.

2. Unmount it (replace `diskN`):

   ```bash
   diskutil unmountDisk /dev/diskN
   ```

3. Write the ISO. Note the `r` before `disk`: it makes writing much faster.

   ```bash
   sudo dd if=distro-name-YYYYMMDD-milestone-N-amd64.iso of=/dev/rdiskN bs=4m
   ```

   Nothing is shown while it works. Press Ctrl+T to see progress.

4. Eject it:

   ```bash
   diskutil eject /dev/diskN
   ```

## 4. Start a computer from the stick

### Lenovo ThinkPad

1. Shut the laptop down completely.
2. Plug in the stick.
3. Press the power button, then tap **F12** repeatedly until the **Boot Menu**
   appears. (If the ThinkPad logo shows "Press Enter to interrupt normal
   startup", press Enter, then F12.)
4. Choose the entry for your USB stick and press Enter.

**Checking Secure Boot on a ThinkPad:** at power-on press **F1** (or Enter,
then F1) to open setup. Go to **Security → Secure Boot**. It shows *Enabled*
or *Disabled*. You do not need to change it: the stick is built to start with
Secure Boot on.

### Other brands

The boot menu key differs: **F12** (Dell, many Lenovo), **F9** or **Esc**
(HP), **F8** or **Esc** (ASUS), **F12** or **F2** (Acer). The key is often
shown for a moment at power-on.

### The boot menu

| Choice | What it does |
| :-- | :-- |
| **Try without installing** | Starts from the stick. The computer's own disk is not touched. Starts by itself after a few seconds. |
| **Install** | Starts from the stick and opens the installer. |
| **Try with saved changes** | Like the first choice, but keeps your files and settings on the stick (after the one-time setup below). Needs 4 GB of memory and starts more slowly. |
| **Safe graphics** | For computers whose screen stays black with the first choice. |

Removing the stick and restarting leaves the computer exactly as it was,
unless you used **Install**.

## 5. Keep changes between restarts (persistence)

Normally live mode forgets everything at shutdown. You can add a storage area
to the stick so files and settings survive. This is a one-time setup.

1. Start with **Try without installing**.
2. Press and release the **Super key** (the Windows-logo key) to open a
   Terminal, type `sudo live-persistence-setup` and press Enter. (Until the
   top bar arrives in Milestone 4 there is no button for this.)
3. A window shows which stick will be used and how much space the storage area
   gets. **Read it.** It uses only the empty space at the end of the stick; the
   system on the stick and the computer's own disk are not touched.
4. Type `yes` and press Enter. (Just pressing Enter cancels.)
5. When it says "Done", restart and choose **Try with saved changes**.

From then on, always choose **Try with saved changes** to see your saved
files. Choosing **Try without installing** gives a clean session and leaves
the saved area alone.

Two things to know about **Try with saved changes**:

- It first copies the system from the stick into the computer's memory, so
  start-up takes one to two minutes longer. After that it runs faster than
  normal live mode.
- The computer needs at least **4 GB of memory** for this.

Why: the stick is one single disk image, and Linux cannot open the storage
area on a stick while it is also running the system from that same stick.
Copying the system into memory first frees the stick.

To remove the storage area, write the ISO to the stick again (this erases the
whole stick).

## 6. If it does not start

| What you see | What to do |
| :-- | :-- |
| The computer starts its normal system | The boot menu key was missed. Shut down and try again, tapping the key from the moment you press power. |
| "Secure Boot violation", "Invalid signature", or "Security policy" | Check the checksum (step 1) and write the stick again. If it repeats, open setup and see whether Secure Boot is in a "custom" or "deployed" mode with only the organization's own keys; in that case IT must allow the standard Microsoft third-party key ("Allow Microsoft 3rd Party UEFI CA" on ThinkPads). |
| Boot menu appears, then a black screen | Restart and choose **Safe graphics**. |
| The stick is not listed in the boot menu | Try another USB port (a USB 2 port if there is one). Write the stick again. Try another stick. |
| Very slow | Normal for live mode on cheap sticks. A USB 3 stick in a USB 3 port helps. |

Please note what happened in `docs/testing.md`, with the computer's model.
