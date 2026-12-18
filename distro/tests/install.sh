#!/usr/bin/env bash
# Installation test (lot S-21, docs/installer.md): boots the install key in QEMU beside a target
# disk, with a plan given through fw_cfg, and waits for INSTALL-OK; then boots the installed disk
# and waits for its BOOT-OK, the Wi-Fi network saved on the key in it (wifi-check.sh). Runs in the
# build container, as boot.sh.
#
#   install.sh <iso> [plan]     the plan is distro/tests/install/erase.json by default
#
# Beside Windows or another Linux system (INSTALL_DISK set, ADR 0049, lot S-41), the firmware's
# variables are kept between the boots, as on a real machine: the installed system starts from the
# firmware's « SherlockOS » entry (the disk's fallback path is the other system's), then the other
# system's entry of GRUB's menu, shown since there is another system, starts its loader, which
# writes its marker (WINDOWS-OK).
#
# Environment variables: BOOT_MEMORY and BOOT_TIMEOUT (the boots of the installed disk) as for
# boot.sh, and
#   INSTALL_TIMEOUT    seconds given to the installation, 900 by default
#   INSTALL_DISK       a disk image to install on (windows-disk.sh, linux-disk.sh): it is left
#                      as it is, the test writing on a copy-on-write layer; a blank disk by default
#   INSTALL_OTHER_MARKER  the line the other system of INSTALL_DISK writes once started,
#                      WINDOWS-OK by default; INSTALL_OTHER_FAIL the one it writes when broken
#   INSTALL_OTHER_FALLBACK  1: the other system is also started from the disk's fallback path,
#                      with new firmware variables (lot S-41: SherlockOS never writes that path)
#   INSTALL_OTHER_MENU 0: the other system is not started from GRUB's menu
#   INSTALL_DISK_SIZE  size of the blank disk, 96G by default: room for the swap file, which the
#                      installer makes on a disk with 64 GiB free (lot S-40); sparse, it takes
#                      what is written only
#   INSTALL_PASSPHRASE the passphrase of an encrypted plan (ADR 0050), typed on the keyboard in
#                      the splash that asks it (lowercase letters and -, on the AZERTY keyboard
#                      of the plans)
#   INSTALL_MIRROR     the bench's mirror (distro/tests/upgrade/prepare.sh's drive): a key
#                      without its system's image installs from it, never from the Internet
#                      (ADR 0055); read only, after the target disk
#   INSTALL_OUTPUT     folder of the logs, screenshots and disk, distro/tests/output/install
#   INSTALL_BUS        how the target disk is plugged, during the installation and when it boots
#                      alone (lot S-36): virtio (/dev/vdb, the default), nvme (/dev/nvme0n1), ahci
#                      or usb (/dev/sda); the plan's target is changed to match
#   INSTALL_VGA        the graphics card of both boots: std (the default) or virtio
#   INSTALL_WIFI_CHECK 0: the installed disk's boot does not look for the key's Wi-Fi network
#                      (wifi-check.sh), for a key whose installer came before the copy
#   INSTALL_SWAP_CHECK 0: the installed system on a blank disk is not asked to swap to zram, then
#                      to its swap file (lot S-40), for a key that came before them or a disk
#                      with less than 64 GiB free
set -euo pipefail

here="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"

# QEMU's keys for a text typed on a French AZERTY keyboard: QEMU names the keys where they are on
# a QWERTY one.
azerty_keys() {
    local text="$1" i char keys=()
    for ((i = 0; i < ${#text}; i++)); do
        char="${text:i:1}"
        case "$char" in
            a) keys+=(q) ;;
            q) keys+=(a) ;;
            z) keys+=(w) ;;
            w) keys+=(z) ;;
            m) keys+=(semicolon) ;;
            [b-y]) keys+=("$char") ;;
            -) keys+=(6) ;;
            *) printf 'install: the bench types lowercase letters and - only\n' >&2; exit 2 ;;
        esac
    done
    printf '%s ret' "${keys[*]}"
}

[[ $# -ge 1 && $# -le 2 ]] || { printf 'install: usage: install.sh <iso> [plan]\n' >&2; exit 2; }
iso="$1"
plan="${2:-$here/install/erase.json}"
[[ -f "$iso" && -f "$plan" ]] || { printf 'install: %s or %s not found\n' "$iso" "$plan" >&2; exit 2; }
output="${INSTALL_OUTPUT:-$here/output/install}"
mkdir -p "$output"
disk="$output/disk.qcow2"
rm -f "$disk" "$output/vars.fd" "$output/nothing.qcow2"
if [[ -n "${INSTALL_DISK:-}" ]]; then
    [[ -f "$INSTALL_DISK" ]] || { printf 'install: %s not found\n' "$INSTALL_DISK" >&2; exit 2; }
    qemu-img create -q -f qcow2 -F raw -b "$(realpath "$INSTALL_DISK")" "$disk"
else
    qemu-img create -q -f qcow2 "$disk" "${INSTALL_DISK_SIZE:-96G}"
fi

# The target as the key's kernel names it, written into a copy of the plan.
bus="${INSTALL_BUS:-virtio}"
case "$bus" in
    virtio) target=/dev/vdb ;;
    nvme) target=/dev/nvme0n1 ;;
    ahci | usb) target=/dev/sda ;;
    *) printf 'install: INSTALL_BUS is virtio, nvme, ahci or usb, not %s\n' "$bus" >&2; exit 2 ;;
esac
if [[ "$bus" != virtio ]]; then
    python3 -I -c 'import json, sys
plan = json.load(open(sys.argv[1]))
plan["target"]["device"] = sys.argv[2]
json.dump(plan, open(sys.argv[3], "w"), indent=2)' "$plan" "$target" "$output/plan.json"
    plan="$output/plan.json"
fi
export BOOT_DRIVE_BUS="$bus" BOOT_IMAGE_BUS=virtio BOOT_VGA="${INSTALL_VGA:-std}"

printf 'install: the key installs SherlockOS (%s, a disk on %s)\n' "$plan" "$bus"
BOOT_MARKER=INSTALL-OK BOOT_FAIL_MARKER=INSTALL-FAILED BOOT_DRIVE="$disk" BOOT_MIRROR="${INSTALL_MIRROR:-}" \
    BOOT_FW_CFG="$plan" BOOT_VARS="$output/vars.fd" \
    BOOT_TIMEOUT="${INSTALL_TIMEOUT:-900}" BOOT_OUTPUT="$output/key" "$here/boot.sh" "$iso"

# From the mirror, the key brought its installer up to date first (ADR 0055).
if [[ -n "${INSTALL_MIRROR:-}" ]] &&
    ! grep -q 'the installer was brought up to date from the mirror' "$output/key/serial.log"; then
    printf "install: FAILED, the key installed without bringing its installer up to date from the mirror\n"
    exit 1
fi

# The installed system's boot runs this check (issue #832): the Wi-Fi network the key saved,
# made up by sherlockos-install-auto, is in the installed system, root's only. Not for a key made
# before the copy (INSTALL_WIFI_CHECK=0: upgrade.sh's last preview), whose installer drops it.
wifi_check="$here/install/wifi-check.sh"
[[ "${INSTALL_WIFI_CHECK:-1}" == 0 ]] && wifi_check=

if [[ -z "${INSTALL_DISK:-}" ]]; then
    printf 'install: the installed disk boots alone\n'
    keys=()
    if [[ -n "${INSTALL_PASSPHRASE:-}" ]]; then
        # The splash asks the passphrase: typed once GRUB's menu has gone and the initramfs runs,
        # and again until the system is up, the splash perhaps not listening yet.
        keys=(BOOT_KEYS="$(azerty_keys "$INSTALL_PASSPHRASE")" BOOT_KEYS_AFTER="GNU GRUB"
            BOOT_KEYS_DELAY=25 BOOT_KEYS_EVERY=20)
    fi
    env "${keys[@]}" BOOT_IMAGE_BUS="$bus" BOOT_OUTPUT="$output/installed" \
        BOOT_FW_CFG_SCRIPT="$wifi_check" "$here/boot.sh" "$disk"
    # It swaps to zram first, then to the swap file the installer made in @swap (lot S-40): the
    # boot marker's line, whose BOOT-OK says the priorities are right.
    if [[ "${INSTALL_SWAP_CHECK:-1}" != 0 ]]; then
        swaps="$(tr -d '\r' <"$output/installed/serial.log" | sed -n 's/^.*sherlockos: swap //p' | tail -n 1)"
        printf 'install: the installed system swaps to: %s\n' "${swaps:-nothing}"
        if [[ "$swaps" != *"/dev/zram0 partition "* || "$swaps" != *"/swap/swapfile file "* ]]; then
            printf 'install: FAILED, the installed system does not swap to zram, then to /swap/swapfile\n'
            exit 1
        fi
    fi
    exit 0
fi

# The disk where it was during the installation, behind an empty one, and the same firmware
# variables: the firmware starts the entry the installer registered.
qemu-img create -q -f qcow2 "$output/nothing.qcow2" 1G
printf 'install: SherlockOS starts from the firmware entry\n'
BOOT_DRIVE="$disk" BOOT_VARS="$output/vars.fd" BOOT_OUTPUT="$output/installed" \
    BOOT_FW_CFG_SCRIPT="$wifi_check" "$here/boot.sh" "$output/nothing.qcow2"
other_marker="${INSTALL_OTHER_MARKER:-WINDOWS-OK}"
# The other system's own way, its fallback path, kept as it was: new firmware variables, so that
# the firmware has no entry of SherlockOS's and starts EFI/BOOT/BOOTX64.EFI.
if [[ "${INSTALL_OTHER_FALLBACK:-0}" == 1 ]]; then
    printf "install: the other system starts from the disk's fallback path\n"
    BOOT_DRIVE="$disk" BOOT_OUTPUT="$output/fallback" BOOT_MARKER="$other_marker" \
        BOOT_FAIL_MARKER="${INSTALL_OTHER_FAIL:-}" "$here/boot.sh" "$output/nothing.qcow2"
fi
# The menu shows, there being another system (lot S-19): the other system is the entry before the
# last, the firmware's settings, which OVMF supports.
if [[ "${INSTALL_OTHER_MENU:-1}" == 1 ]]; then
    printf "install: the other system's entry of GRUB's menu starts it\n"
    BOOT_DRIVE="$disk" BOOT_VARS="$output/vars.fd" BOOT_OUTPUT="$output/other" \
        BOOT_MARKER="$other_marker" BOOT_FAIL_MARKER="${INSTALL_OTHER_FAIL:-}" \
        BOOT_KEYS="end up ret" BOOT_KEYS_AFTER="GNU GRUB" "$here/boot.sh" "$output/nothing.qcow2"
fi
