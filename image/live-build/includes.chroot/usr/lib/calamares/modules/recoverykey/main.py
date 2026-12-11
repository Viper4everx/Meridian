# D93: the disk's recovery key, made by the installer.
#
# When the disk is encrypted, this adds a second way in: a long recovery key
# (64 letters, like systemd's own recovery keys), for when the disk password
# or the start-up PIN is forgotten. It is added to every encrypted part, so
# one key opens them all.
#
# Nobody sees it here. It is kept, readable only by the system, in
# /var/lib/meridian/disk-recovery-key; at the first sign-in a card asks the
# person to write it down (Settings -> Security), and once they press
# "I've saved it" the file is deleted. Which key slots it uses is noted in
# /var/lib/meridian/disk-recovery-slots, so a new key can replace it later.
#
# If anything goes wrong, the installation carries on without a key
# (Settings can make one later).

import os
import re
import secrets
import subprocess

import libcalamares

# The letters systemd uses for recovery keys ("modhex"): they are in the
# same place on most keyboard layouts.
MODHEX = "cbdefghijklnrtuv"

KEY_FILE = "var/lib/meridian/disk-recovery-key"
SLOTS_FILE = "var/lib/meridian/disk-recovery-slots"


def pretty_name():
    return "Making the disk's recovery key"


def new_key():
    """64 letters in 8 groups of 8: 256 random bits."""
    letters = "".join(
        MODHEX[b >> 4] + MODHEX[b & 15] for b in secrets.token_bytes(32)
    )
    return "-".join(letters[i : i + 8] for i in range(0, 64, 8))


def write_private(path, text):
    os.makedirs(os.path.dirname(path), mode=0o755, exist_ok=True)
    fd = os.open(path, os.O_WRONLY | os.O_CREAT | os.O_TRUNC, 0o600)
    with os.fdopen(fd, "w") as f:
        f.write(text)
    os.chmod(path, 0o600)


def run():
    gs = libcalamares.globalstorage
    root = gs.value("rootMountPoint")
    parts = [
        p
        for p in (gs.value("partitions") or [])
        if p.get("luksPassphrase") and p.get("device")
    ]
    if not root or not parts:
        libcalamares.utils.debug("recoverykey: disk not encrypted, nothing to do")
        return None
    key = new_key()
    slots = []
    for p in parts:
        device = p["device"]
        # The passwords go through the environment, never the command
        # line (others could read it).
        env = dict(os.environ)
        env["PASSWORD"] = p["luksPassphrase"]
        env["NEWPASSWORD"] = key
        result = subprocess.run(
            ["chroot", root, "systemd-cryptenroll", "--password", device],
            env=env,
            stdin=subprocess.DEVNULL,
            capture_output=True,
            text=True,
        )
        said = (result.stdout or "") + (result.stderr or "")
        found = re.search(r"key slot (\d+)", said)
        if result.returncode != 0 or not found:
            libcalamares.utils.warning(
                "recoverykey: no recovery key for {}: {}".format(device, said.strip())
            )
            return None
        # The encrypted part's own id (as in /etc/crypttab), which stays the
        # same when disks are renamed; its name now otherwise.
        uuid = p.get("luksUuid") or ""
        slots.append("{} {}".format("UUID=" + uuid if uuid else device, found.group(1)))
    write_private(os.path.join(root, KEY_FILE), key + "\n")
    write_private(os.path.join(root, SLOTS_FILE), "\n".join(slots) + "\n")
    libcalamares.utils.debug("recoverykey: recovery key added to {} part(s)".format(len(slots)))
    return None
