#!/usr/bin/env bash
# Tests that the install key draws its installer on a machine whose only card is NVIDIA Turing or
# later (issue #985): it carries NVIDIA's open modules of its kernel and their libraries, loads them
# with the screens driven (nvidia-drm.modeset=1), and keeps nouveau for the older NVIDIA cards
# those modules leave. Reads the key's profile and sherlockos-hardware's rules; runs on the host,
# as any user (`just test-key`).
set -euo pipefail

here="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
repo="$here/../../.."
profile="$repo/distro/image/profile"
rules="$repo/distro/packages/sherlockos/hardware/rules.d/20-nvidia.tsv"
modprobe="$profile/airootfs/etc/modprobe.d/nvidia-utils.conf"
failures=0
fail() {
    printf 'FAIL: %s\n' "$*" >&2
    failures=$((failures + 1))
}

# The key's packages, without comments.
packages="$(sed -e 's/#.*//' -e '/^[[:space:]]*$/d' "$profile/packages.x86_64")"
listed() { grep -qx "$1" <<<"$packages"; }

# The key has one kernel, `linux`: of what the rules give a Turing or later card (the device IDs
# from 1e00), the modules of that kernel, and the libraries they need.
modules="$(awk -F'\t' '/^pci 10de:(1e00|2000|2600|2900|3000)-/ {print $2}' "$rules" |
    tr ' ' '\n' | grep -v -- '-lts$' | sort -u)"
[[ -n "$modules" ]] || fail "20-nvidia.tsv gives no modules to NVIDIA's Turing and later cards"
for package in $modules nvidia-utils; do
    listed "$package" || fail "the key does not carry $package (packages.x86_64)"
done

# nouveau not blacklisted, NVIDIA's modules first, and nvidia-utils' other lines kept: the key's
# file has nvidia-utils' name, so that it replaces theirs.
if [[ -f "$modprobe" ]]; then
    config="$(sed 's/#.*//' "$modprobe")"
    grep -qE '^[[:space:]]*blacklist[[:space:]]+nouveau\b' <<<"$config" &&
        fail "the key blacklists nouveau: the NVIDIA cards before Turing would get no driver"
    grep -qE '^[[:space:]]*softdep[[:space:]]+nouveau[[:space:]]+pre:.*\bnvidia\b' <<<"$config" ||
        fail "nouveau is not loaded after NVIDIA's modules: it could take a Turing or later card"
    grep -qE '^[[:space:]]*softdep[[:space:]]+nvidia[[:space:]]+post:.*\bnvidia-drm\b' <<<"$config" ||
        fail "nvidia-drm is not loaded with nvidia (nvidia-utils' softdep is lost)"
else
    fail "the key has no /etc/modprobe.d/nvidia-utils.conf: nvidia-utils' blacklists nouveau"
fi

# The screens driven by NVIDIA's driver, which the compositor needs (card.rs).
grep -q 'nvidia-drm.modeset=1' <<<"$(grep -E '^[[:space:]]*linux[[:space:]]' "$profile/grub/grub.cfg")" ||
    fail "the key's boot line does not set nvidia-drm.modeset=1"

if ((failures)); then
    printf 'test-key-nvidia: %d failure(s)\n' "$failures" >&2
    exit 1
fi
printf 'test-key-nvidia: ok\n'
