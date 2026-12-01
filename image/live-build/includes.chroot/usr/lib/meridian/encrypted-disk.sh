#!/bin/sh
# Milestone 16 (D51), run by the installer inside the new system.
#
# When the disk was encrypted, the new system gets a start-up program that
# can unlock it with the security chip (TPM) and a PIN: dracut with
# systemd-cryptsetup (Debian's usual initramfs-tools can't). Until a PIN is
# set up (Settings → Security → Disk encryption), the disk unlocks with the
# passphrase chosen in the installer, as before.
#
# Does nothing when the disk is not encrypted.
set -e

if ! grep -q '^[^#[:space:]]' /etc/crypttab 2>/dev/null; then
    echo "encrypted-disk: disk not encrypted, nothing to do"
    exit 0
fi

export DEBIAN_FRONTEND=noninteractive
# From the installer's own package collection on the USB stick.
apt-get install -y --no-install-recommends dracut dracut-core systemd-cryptsetup tpm2-tools

# Each encrypted part: no key file (the start-up program must never carry a
# key), and "use the security chip if one is set up".
tmp=$(mktemp)
while read -r name device key options rest; do
    case "$name" in
        ''|\#*) printf '%s %s %s %s %s\n' "$name" "$device" "$key" "$options" "$rest" ;;
        *)
            options=${options:-luks}
            case ",$options," in *,tpm2-device=*) ;; *) options="$options,tpm2-device=auto" ;; esac
            printf '%s %s none %s\n' "$name" "$device" "$options"
            ;;
    esac
done < /etc/crypttab > "$tmp"
cat "$tmp" > /etc/crypttab
rm -f "$tmp" /crypto_keyfile.bin

# Debian's dracut builds a general start-up image that doesn't read
# /etc/crypttab, so it is told about the disk on the kernel's command line
# (systemd's rd.luks options), and the modules that unlock it are named.
cat > /etc/dracut.conf.d/90-meridian-encrypted-disk.conf <<'CONF'
# Milestone 16: unlock the encrypted disk at start-up (passphrase, or the
# security chip + PIN once set up).
add_dracutmodules+=" crypt systemd-cryptsetup tpm2-tss "
CONF
args=""
for uuid in $(awk '!/^#/ && NF && $2 ~ /^UUID=/ {sub("UUID=", "", $2); print $2}' /etc/crypttab); do
    args="$args rd.luks.name=$uuid=luks-$uuid rd.luks.options=$uuid=tpm2-device=auto"
done
if [ -n "$args" ] && ! grep -q 'rd.luks.name=' /etc/default/grub; then
    sed -i "s|^GRUB_CMDLINE_LINUX=\"\(.*\)\"|GRUB_CMDLINE_LINUX=\"\1$args\"|" /etc/default/grub
fi
update-grub

# Build the start-up images for every installed kernel.
dracut --force --regenerate-all
echo "encrypted-disk: start-up program ready for the security chip"
