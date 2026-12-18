#!/usr/bin/env bash
# Makes the disk of a fake Pop!_OS for the installation test beside another Linux system (lot
# S-41, docs/installer.md), laid out as Pop!_OS's installer lays a disk out: an EFI partition of
# 1 GiB with systemd-boot's folder and entries and Pop!_OS's kernels, the recovery partition (FAT,
# « RECOVERY »), the root in ext4, the swap at the end. Its « systemd-boot » is a small GRUB image
# that reads the root and checks every file of it against its SHA256SUMS, then writes POPOS-OK on
# the serial port (POPOS-BROKEN otherwise): it proves, after SherlockOS shrank the root, that
# Pop!_OS still starts and that none of its files changed. Runs in the Arch container
# (distro/arch/container.sh), mounts nothing.
#
#   linux-disk.sh [output]    distro/tests/output/install-beside-linux/pop.img by default
set -euo pipefail

repo=/repo
output="${1:-$repo/distro/tests/output/install-beside-linux/pop.img}"
work=/var/tmp/sherlockos-linux-disk

# shellcheck source=distro/arch/setup.sh
. "$repo/distro/arch/setup.sh"
arch_setup dosfstools mtools grub util-linux e2fsprogs

give_back() {
    chown -R "${HOST_UID:-1000}:${HOST_GID:-1000}" "$(dirname "$output")" 2>/dev/null || true
}
trap give_back EXIT

rm -rf "$work"
install -d "$work" "$(dirname "$output")"

uuid=6a1f5c2e-3b4d-4e5f-8a9b-0c1d2e3f4a5b
recovery=1234-ABCD

# Pop!_OS's root: its os-release, a user's files and their checksums.
root="$work/root"
install -d "$root/etc" "$root/home/alex/Documents"
cat >"$root/etc/os-release" <<'RELEASE'
NAME="Pop!_OS"
VERSION="22.04 LTS"
ID=pop
ID_LIKE="ubuntu debian"
PRETTY_NAME="Pop!_OS 22.04 LTS"
VERSION_ID="22.04"
RELEASE
printf 'RECOVERY_UUID=%s\n' "$recovery" >"$root/recovery.conf"
for name in photo.raw notes.bin backup.tar; do
    head -c 8M /dev/urandom >"$root/home/alex/Documents/$name"
done
(cd "$root" && sha256sum etc/os-release home/alex/Documents/* >SHA256SUMS)

# Pop!_OS's systemd-boot, faked: it says whether the root is whole, then stops the machine.
cat >"$work/fake.cfg" <<CFG
serial --unit=0 --speed=115200
terminal_output serial
echo ""
insmod part_gpt
insmod ext2
insmod search_fs_uuid
insmod hashsum
set result=POPOS-BROKEN
if search --no-floppy --fs-uuid --set=pop $uuid; then
    if sha256sum -c (\$pop)/SHA256SUMS -p (\$pop); then
        set result=POPOS-OK
    fi
fi
echo \$result
sleep 2
halt
CFG
grub-mkstandalone -O x86_64-efi -o "$work/systemd-bootx64.efi" "boot/grub/grub.cfg=$work/fake.cfg"

# Sizes in MiB: 48 GiB, the root taking what the others leave.
disk_mib=49152 efi_mib=1024 recovery_mib=4096 swap_mib=4096
root_mib=$((disk_mib - 1 - efi_mib - recovery_mib - swap_mib - 1))

mkfs.fat -F 32 -n EFI -C "$work/efi.img" $((efi_mib * 1024)) >/dev/null
mmd -i "$work/efi.img" ::/EFI ::/EFI/systemd ::/EFI/BOOT "::/EFI/Pop_OS-$uuid" \
    "::/EFI/Recovery-$recovery" ::/loader ::/loader/entries
mcopy -i "$work/efi.img" "$work/systemd-bootx64.efi" ::/EFI/systemd/systemd-bootx64.efi
mcopy -i "$work/efi.img" "$work/systemd-bootx64.efi" ::/EFI/BOOT/BOOTX64.EFI
printf 'MZ kernel\n' >"$work/vmlinuz.efi"
mcopy -i "$work/efi.img" "$work/vmlinuz.efi" "::/EFI/Pop_OS-$uuid/vmlinuz.efi"
mcopy -i "$work/efi.img" "$work/vmlinuz.efi" "::/EFI/Recovery-$recovery/vmlinuz.efi"
printf 'default Pop_OS-current\ntimeout 0\n' >"$work/loader.conf"
mcopy -i "$work/efi.img" "$work/loader.conf" ::/loader/loader.conf
printf 'title Pop!_OS\nlinux /EFI/Pop_OS-%s/vmlinuz.efi\ninitrd /EFI/Pop_OS-%s/initrd.img\noptions root=UUID=%s ro quiet splash\n' \
    "$uuid" "$uuid" "$uuid" >"$work/current.conf"
mcopy -i "$work/efi.img" "$work/current.conf" ::/loader/entries/Pop_OS-current.conf
printf 'title Pop!_OS recovery\nlinux /EFI/Recovery-%s/vmlinuz.efi\noptions boot=casper\n' \
    "$recovery" >"$work/recovery.conf"
mcopy -i "$work/efi.img" "$work/recovery.conf" "::/loader/entries/Recovery-$recovery.conf"

mkfs.fat -F 32 -n RECOVERY -C "$work/recovery.img" $((recovery_mib * 1024)) >/dev/null
printf 'Pop!_OS 22.04 LTS "Jammy" - Release amd64\n' >"$work/info"
mmd -i "$work/recovery.img" ::/.disk
mcopy -i "$work/recovery.img" "$work/info" ::/.disk/info

truncate -s "${root_mib}M" "$work/root.img"
mkfs.ext4 -q -F -U "$uuid" -L "" -d "$root" "$work/root.img"
truncate -s "${swap_mib}M" "$work/swap.img"
mkswap "$work/swap.img" >/dev/null 2>&1

rm -f "$output"
truncate -s "${disk_mib}M" "$output"
sfdisk --quiet "$output" <<TABLE
label: gpt
start=1MiB, size=${efi_mib}MiB, type=uefi
size=${recovery_mib}MiB, type=EBD0A0A2-B9E5-4433-87C0-68B6B72699C7, name="recovery"
size=${root_mib}MiB, type=linux
size=${swap_mib}MiB, type=swap
TABLE
dd if="$work/efi.img" of="$output" bs=1M seek=1 conv=notrunc,sparse status=none
dd if="$work/recovery.img" of="$output" bs=1M seek=$((1 + efi_mib)) conv=notrunc,sparse status=none
dd if="$work/root.img" of="$output" bs=1M seek=$((1 + efi_mib + recovery_mib)) conv=notrunc,sparse status=none
dd if="$work/swap.img" of="$output" bs=1M seek=$((1 + efi_mib + recovery_mib + root_mib)) conv=notrunc,sparse status=none

rm -rf "$work"
printf 'linux-disk: %s\n' "$output"
