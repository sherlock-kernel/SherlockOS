#!/usr/bin/env bash
# Checks that what the installed system needs from Arch is reachable by an update: the packages
# the installed system must have (REQUIRED) come from a dependency of sherlockos-base or
# sherlockos-hardware, not only from the key's or the disk's list, because a line added to
# distro/disk/packages.x86_64 never reaches the systems already installed (ADR 0060, #839).
# No Arch container needed: reads the PKGBUILD and the lists.
set -euo pipefail

root="$(cd "$(dirname "${BASH_SOURCE[0]}")/../../.." && pwd)"
pkgbuild="$root/distro/packages/sherlockos/PKGBUILD"
disk_list="$root/distro/disk/packages.x86_64"

# The package whose function is named, with its depends=( ... ) block, comments removed.
depends_of() {
    awk -v fn="package_$1() {" '
        index($0, fn) == 1 { in_fn = 1; next }
        in_fn && /^}/ { exit }
        in_fn && /^  depends=\(/ { in_deps = 1 }
        in_fn && in_deps { sub(/#.*/, ""); print }
        in_fn && in_deps && /\)/ { exit }
    ' "$pkgbuild" | tr -s ' ()=' '\n' | grep -vx 'depends' | grep -v '^$' || true
}

# wireless-regdb: the Wi-Fi of the country; nano: a text editor in a console (lot G-05);
# archlinux-appstream-data: the store's catalog of Arch's applications (ADR 0065, lot ST-01);
# zram-generator: memory swap compressed in memory (lot S-40, ADR 0071).
REQUIRED=(wireless-regdb nano archlinux-appstream-data zram-generator)
status=0
for package in "${REQUIRED[@]}"; do
    found=no
    for meta in sherlockos-base sherlockos-hardware; do
        if grep -qx "$package" < <(depends_of "$meta"); then
            found="$meta"
        fi
    done
    if [[ "$found" == no ]]; then
        printf 'FAIL: %s is in no dependency of sherlockos-base or sherlockos-hardware\n' "$package" >&2
        if grep -qx "$package" "$disk_list"; then
            printf '  (only in the disk list: it would never reach installed systems)\n' >&2
        fi
        status=1
    else
        printf 'ok: %s comes from the dependencies of %s\n' "$package" "$found"
    fi
done
exit "$status"
