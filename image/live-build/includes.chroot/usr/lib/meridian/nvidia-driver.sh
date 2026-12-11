#!/bin/sh
# D68 (your answer): installs NVIDIA's own graphics driver, for people who
# choose it in Settings → About → Graphics. Run as root by meridian-daemon
# after the administrator password (and, on organization computers, only
# when IT allows it). Every NVIDIA computer starts on the open driver; this
# is only for those who want NVIDIA's.
#
# Prints lines for Settings to show:
#   STEP <what is happening>
#   KEY <one-time code>   Secure Boot is on: the person approves the
#                         driver's key once at the next restart, typing
#                         this code on the blue key screen.
#   CHIP                  The disk unlocks with the security chip: after
#                         the key is approved, the disk asks for its
#                         passphrase once and the PIN is set up again (D90).
#   DONE                  Installed; restart to use it.
#   FAIL <why>
#
# How Secure Boot keeps working: the driver is built on this computer, and
# DKMS (Debian's tool for drivers built on the computer) signs it with a
# key made on this computer. The computer's start-up program (shim) only
# trusts that key after the person approves it at the next restart.
set -u
export DEBIAN_FRONTEND=noninteractive
fail() { echo "FAIL $*"; exit 1; }

. /etc/os-release
suite="${VERSION_CODENAME:-trixie}"

echo "STEP Adding NVIDIA's software source"
# NVIDIA's driver is in Debian's "non-free" and "contrib" sections, which
# the system doesn't use otherwise; this file adds only those sections.
cat > /etc/apt/sources.list.d/meridian-nvidia.sources <<EOF
# Added by Settings → About → Graphics (NVIDIA's driver).
Types: deb
URIs: http://deb.debian.org/debian
Suites: $suite $suite-updates
Components: contrib non-free
Signed-By: /usr/share/keyrings/debian-archive-keyring.gpg

Types: deb
URIs: http://security.debian.org/debian-security
Suites: $suite-security
Components: contrib non-free
Signed-By: /usr/share/keyrings/debian-archive-keyring.gpg
EOF

echo "STEP Checking for updates"
apt-get update -q >/dev/null 2>&1 || fail "Couldn't reach Debian's servers. Check the internet connection."

echo "STEP Finding the right driver for this card"
apt-get install -y -q nvidia-detect >/dev/null 2>&1 || fail "Couldn't get NVIDIA's card list."
recommended=$(nvidia-detect 2>/dev/null | sed -n 's/.*install the[[:space:]]*\([a-z0-9-]*\)[[:space:]]*package.*/\1/p' | head -n1)
[ -n "$recommended" ] || fail "NVIDIA's current driver doesn't support this card. The open driver stays."

echo "STEP Downloading and installing NVIDIA's driver (this takes a few minutes)"
# The kernel's build files are needed to build the driver for this kernel.
apt-get install -y -q linux-headers-amd64 dkms "$recommended" >/tmp/meridian-nvidia.log 2>&1 \
    || fail "Installing didn't work. Details are in /tmp/meridian-nvidia.log."

# Wayland (which Meridian uses) needs the driver to set up the screen itself.
cat > /etc/modprobe.d/meridian-nvidia.conf <<EOF
# Added by Settings → About → Graphics (NVIDIA's driver).
options nvidia-drm modeset=1 fbdev=1
EOF
update-initramfs -u >/dev/null 2>&1 || true

if mokutil --sb-state 2>/dev/null | grep -q "SecureBoot enabled"; then
    key=/var/lib/dkms/mok.pub
    [ -f "$key" ] || fail "The driver's signing key is missing."
    if ! mokutil --test-key "$key" 2>/dev/null | grep -q "already enrolled"; then
        echo "STEP Preparing the key approval for the next restart"
        code=$(od -An -N4 -tu4 /dev/urandom | tr -d ' ' | cut -c1-8)
        while [ ${#code} -lt 8 ]; do code="0$code"; done
        printf '%s\n%s\n' "$code" "$code" | mokutil --import "$key" >/dev/null 2>&1 \
            || fail "Couldn't prepare the key approval."
        echo "KEY $code"
        # The security chip checks the start-up program's key list (D90):
        # once this key is approved, the disk asks for its passphrase once
        # and the PIN is set up again. Note it, so a reminder says so.
        dev=$(awk '!/^[[:space:]]*(#|$)/ {print $2; exit}' /etc/crypttab 2>/dev/null)
        case "$dev" in
            UUID=*) dev="/dev/disk/by-uuid/${dev#UUID=}" ;;
            PARTUUID=*) dev="/dev/disk/by-partuuid/${dev#PARTUUID=}" ;;
        esac
        if [ -n "$dev" ] && systemd-cryptenroll "$dev" 2>/dev/null | awk '{print $2}' | grep -qx tpm2; then
            mkdir -p /var/lib/meridian
            touch /var/lib/meridian/chip-pin-again
            echo "CHIP"
        fi
    fi
fi
echo "DONE"
