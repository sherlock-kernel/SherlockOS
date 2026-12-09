#!/usr/bin/env bash
# Tests the command line the install key's GRUB entry gives the kernel (distro/image/profile/grub/
# grub.cfg, lot Q-205): a quiet start, where the kernel prints no error on the screen (its message
# `virt/tdx: TDX not supported by the host platform` has the level 3, err, and comes on every
# machine without TDX), and the consoles the bench reads kept. Runs on the host, as any user
# (`just test-key-boot`). The bench checks the booted key the same way (sherlockos-boot-marker).
set -euo pipefail

here="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
grub="${1:-$here/../profile/grub/grub.cfg}"
failures=0

check() {
    local what="$1"
    shift
    if "$@" >/dev/null 2>&1; then
        printf 'ok   %s\n' "$what"
    else
        printf 'FAIL %s\n' "$what"
        failures=$((failures + 1))
    fi
}

# The words of the `linux` line of the « Install SherlockOS » entry.
line="$(awk '/^menuentry "Install SherlockOS"/ { inside = 1 } inside && $1 == "linux" { print; exit }' "$grub")"
read -r -a words <<<"$line"
check "the key's entry starts a kernel" test "${#words[@]}" -gt 2

# The console level the kernel ends with: `quiet` sets 4, `loglevel=N` sets N, the later wins.
# Without either, Arch's kernel keeps its default, 4, which prints err (3).
level=""
quiet=no
for word in "${words[@]}"; do
    case "$word" in
    quiet)
        quiet=yes
        level=4
        ;;
    loglevel=*) level="${word#loglevel=}" ;;
    esac
done
printf '     console level %s, quiet %s\n' "${level:-default}" "$quiet"
check "the kernel's start is quiet" test "$quiet" = yes
# A message is printed when its level is below the console's: err (3) is not at 3.
check "the kernel prints no error on the consoles (console level 3 at most)" \
    test -n "$level" -a "${level:-9}" -le 3
in_line() {
    local wanted="$1" word
    for word in "${words[@]}"; do
        [[ "$word" == "$wanted" ]] && return 0
    done
    return 1
}
check "udev's own steps are quiet in the initramfs" in_line rd.udev.log_level=3
check "the screen is a console" in_line console=tty0
check "the serial port the bench reads is a console" in_line console=ttyS0,115200

if ((failures > 0)); then
    printf '%s check(s) failed\n' "$failures"
    exit 1
fi
printf 'all checks passed\n'
