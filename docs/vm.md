# Trying the ISO in a virtual machine

A virtual machine (VM) is a pretend computer in a window. Starting the ISO in
one cannot change your real computer.

Each ISO should be started three ways: **UEFI**, **UEFI with Secure Boot**,
and **legacy BIOS**.

## Fedora, with GNOME Boxes or virt-manager

Both need installing if you do not have them. Ask me first if you want help;
nothing is installed without your say.

### virt-manager (recommended: it can switch between UEFI and BIOS)

1. Open **Virtual Machine Manager** and choose **File → New Virtual Machine**.
2. **Local install media**, then browse to the ISO.
3. If it cannot detect the system, untick "Automatically detect" and type
   **Debian 13**.
4. Memory **4096 MB**, CPUs **2**.
5. Create a disk of **25 GB** (needed only to test the installer).
6. Tick **Customize configuration before install**, then **Finish**.
7. In **Overview → Firmware** choose:
   - `BIOS` for the legacy test,
   - `UEFI x86_64: …OVMF_CODE_4M.qcow2` (or `.fd`) for the UEFI test,
   - `UEFI x86_64: …OVMF_CODE_4M.secboot…` for the Secure Boot test.
8. **Begin Installation**. The boot menu appears.

The firmware cannot be changed afterwards, so make one VM for each of the
three.

### Plain QEMU (if you prefer the terminal)

Legacy BIOS:

```bash
qemu-system-x86_64 -enable-kvm -m 4096 -smp 2 -cdrom out/distro-name-YYYYMMDD-milestone-1-amd64.iso
```

UEFI (paths are Fedora's `edk2-ovmf` package):

```bash
qemu-system-x86_64 -enable-kvm -m 4096 -smp 2 -machine q35 -drive if=pflash,format=raw,readonly=on,file=/usr/share/edk2/ovmf/OVMF_CODE.fd -cdrom out/distro-name-YYYYMMDD-milestone-1-amd64.iso
```

## A note on speed and processor settings

Use hardware acceleration (KVM; virt-manager does this by default on
Fedora). Without it the whole computer is emulated, which is very slow. While
testing in such an emulated machine, Mesa's software graphics crashed when
the emulated processor was set to "max" (all features); a plain model such as
"Nehalem" worked. With KVM the real processor is used and this does not
apply.

The default "Virtio" video in virt-manager works. Meridian then draws in
software inside the VM (no 3D acceleration), which is slower than on real
hardware but fully usable.

In my emulated (non-KVM) runs, QEMU 8.2 itself crashed twice while a VM was
starting (a fault inside QEMU, not inside the system being tested); starting
the same VM again worked. If your VM window simply vanishes, start it again.

## macOS

- **Intel Mac:** UTM or VirtualBox run the ISO at good speed.
- **Apple Silicon Mac:** the ISO is built for Intel/AMD processors, so UTM has
  to *emulate* one. It works but is very slow. Use it only for a quick look;
  do real testing on Fedora or from the USB stick.

In UTM: **Create a New Virtual Machine → Emulate → Other**, pick the ISO,
architecture **x86_64**, memory 4096 MB. UEFI is on by default; untick "UEFI
Boot" under **QEMU** settings for the legacy BIOS test.

## What to check

1. The boot menu shows the system's name and four choices.
2. **Try without installing** reaches the grey desktop without asking for a
   password.
3. Right-click the background: the menu has **Install …**.
4. Record what you saw in `docs/testing.md`.
