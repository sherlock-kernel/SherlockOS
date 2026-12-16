#!/usr/bin/env bash
# Tests the migration 0019-swapfile (lot Q-310) on a throwaway folder standing for /, with
# findmnt, mount, df, btrfs and swapon stood in for, on any machine with bash and the coreutils,
# and the real sherlockos-swapfile. The owner's laptop: fstab names /swap/swapfile and @swap on
# /swap, /swap is @swap, mounted and empty, and the file's swap unit failed at every start: the
# file is made again under its line and turned on; run twice, nothing more. /swap not mounted yet:
# mounted first. No room: its line removed. A system whose fstab names no swap file, or whose file
# is there: not touched. `just test-update`, and the `scripts` job of the CI.
set -euo pipefail

here="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
# shellcheck source=distro/packages/tests/fake-repo.sh
. "$here/../../packages/tests/fake-repo.sh"
migration="$here/../migrations/0019-swapfile"
work="$(mktemp -d)"
trap 'rm -rf "$work"' EXIT
not() {
    ! "$@" >/dev/null 2>&1
}

# The stand-ins: findmnt says @swap once /swap is mounted ($FAKE_STATE/swap-mounted); mount
# mounts /swap (FAKE_MOUNT_FAIL=1: it fails); df says $FAKE_FREE bytes; btrfs makes the file with a
# swap's signature; swapon lists the swaps of $FAKE_STATE/active and turns a file on.
install -d "$work/bin"
stub() {
    printf '#!/bin/sh\n%s\n' "$2" >"$work/bin/$1"
    chmod 755 "$work/bin/$1"
}
# shellcheck disable=SC2016 # expanded by the stand-ins.
{
    stub findmnt 'case "$*" in
*"--mountpoint /swap"*) [ -e "$FAKE_STATE/swap-mounted" ] && echo "btrfs rw,noatime,compress=zstd:3,subvolid=418,subvol=/@swap" ;;
esac'
    stub mount 'echo "mount $*" >>"$FAKE_CALLS"
[ "${FAKE_MOUNT_FAIL:-0}" = 0 ] || exit 32
[ "$1" = /swap ] && : >"$FAKE_STATE/swap-mounted"'
    stub df 'printf "Avail\n%s\n" "$FAKE_FREE"'
    stub btrfs 'echo "btrfs $*" >>"$FAKE_CALLS"
[ "$1 $2" = "filesystem mkswapfile" ] || exit 2
head -c $(($(getconf PAGESIZE) - 10)) /dev/zero >"$7"
printf SWAPSPACE2 >>"$7"'
    stub swapon 'echo "swapon $*" >>"$FAKE_CALLS"
if [ "$1" = --show=NAME ]; then cat "$FAKE_STATE/active"; exit 0; fi
echo "$3" >>"$FAKE_STATE/active"'
}
export PATH="$work/bin:$PATH" FAKE_CALLS="$work/calls" SHERLOCKOS_SWAPFILE="$here/../../packages/sherlockos/swap/sherlockos-swapfile"

swap_line='/swap/swapfile none swap defaults,pri=10 0 0'
# system NAME: the owner's laptop after its update to S-40: fstab with @swap on /swap and the swap
# file's line, /swap mounted from @swap and empty, zram on, 16 GiB of memory, 200 GiB free.
system() {
    root="$work/$1"
    export SHERLOCKOS_ROOT="$root" FAKE_STATE="$work/$1-state" FAKE_FREE=$((200 << 30)) FAKE_MOUNT_FAIL=0
    install -d "$root/etc" "$root/proc" "$root/swap" "$FAKE_STATE"
    echo /dev/zram0 >"$FAKE_STATE/active"
    : >"$FAKE_STATE/swap-mounted"
    printf 'MemTotal:       16303428 kB\n' >"$root/proc/meminfo"
    cat >"$root/etc/fstab" <<'FSTAB'
# The file systems of SherlockOS: btrfs in subvolumes, the EFI partition on /efi.
UUID=0f0e0d0c-0b0a-4908-8706-050403020100 / btrfs rw,noatime,compress=zstd:3 0 0
UUID=0f0e0d0c-0b0a-4908-8706-050403020100 /var/log btrfs rw,noatime,compress=zstd:3,subvol=/@log 0 0
UUID=ABCD-1234 /efi vfat umask=0077 0 2
UUID=0f0e0d0c-0b0a-4908-8706-050403020100 /swap btrfs rw,noatime,compress=zstd:3,subvol=/@swap 0 0
# The swap file, after zram (sherlockos-swapfile, docs/disk.md).
/swap/swapfile none swap defaults,pri=10 0 0
FSTAB
    cp "$root/etc/fstab" "$work/$1.fstab"
    rm -f "$FAKE_CALLS"
}
run() {
    code=0
    sh "$migration" >"$work/out" 2>&1 || code=$?
}

# The owner's laptop: listed, mounted, empty.
system laptop
run
check "status 0" test "$code" == 0
check "the file made again in /swap, 8 GiB" grep -qx \
    "btrfs filesystem mkswapfile --size 8g --uuid clear $root/swap/swapfile" "$FAKE_CALLS"
check "  a swap file" test "$(tail -c 10 "$root/swap/swapfile")" == SWAPSPACE2
check "  its line kept, once" cmp -s "$root/etc/fstab" "$work/laptop.fstab"
check "  turned on at priority 10" grep -qx 'swapon --priority 10 /swap/swapfile' "$FAKE_CALLS"
check "zram first, then the file" test "$(tr '\n' ' ' <"$FAKE_STATE/active")" == "/dev/zram0 /swap/swapfile "
check "/swap not mounted again" not grep -q '^mount' "$FAKE_CALLS"
check "said" grep -q 'is not there' "$work/out"
rm -f "$FAKE_CALLS"
run
check "a second run: status 0" test "$code" == 0
check "  nothing made, nothing turned on" not grep -qE 'mkswapfile|swapon --priority' "$FAKE_CALLS"
check "  fstab unchanged" cmp -s "$root/etc/fstab" "$work/laptop.fstab"

# /swap not mounted yet: mounted first, so that the file goes into @swap.
system unmounted
rm "$FAKE_STATE/swap-mounted"
run
check "/swap not mounted: mounted first" test "$(head -n 1 "$FAKE_CALLS")" == "mount /swap"
check "  then the file made" grep -q mkswapfile "$FAKE_CALLS"
check "  its line kept" grep -qx "$swap_line" "$root/etc/fstab"
system unmountable
rm "$FAKE_STATE/swap-mounted"
export FAKE_MOUNT_FAIL=1
run
check "/swap that cannot be mounted: status 0" test "$code" == 0
check "  no file" test ! -e "$root/swap/swapfile"
check "  its line removed: no start looks for it" not grep -q swapfile "$root/etc/fstab"
check "  /swap's line kept" grep -q ' /swap btrfs ' "$root/etc/fstab"

# No room for it: its line removed, never a failure.
system small
export FAKE_FREE=$((20 << 30))
run
check "20 GiB free: status 0" test "$code" == 0
check "  no file" test ! -e "$root/swap/swapfile"
check "  its line and comment removed" test "$(grep -c -e swapfile -e 'The swap file' "$root/etc/fstab")" == 0
check "  said" grep -q '20 GiB free on the disk, 64 needed' "$work/out"

# The file there and a swap, off: left, turned on.
system there
head -c $(($(getconf PAGESIZE) - 10)) /dev/zero >"$root/swap/swapfile"
printf SWAPSPACE2 >>"$root/swap/swapfile"
run
check "there and a swap: not made again" not grep -q mkswapfile "$FAKE_CALLS"
check "  turned on" grep -qx 'swapon --priority 10 /swap/swapfile' "$FAKE_CALLS"

# fstab names no swap file: nothing.
system none
grep -v -e swapfile -e 'The swap file' "$work/none.fstab" >"$root/etc/fstab"
run
check "no swap file in fstab: status 0" test "$code" == 0
check "  nothing called" test ! -e "$FAKE_CALLS"
check "  said" grep -q 'nothing to check' "$work/out"

# sherlockos-swapfile failing, or missing: never the update's failure.
system fails
printf '#!/bin/sh\nexit 1\n' >"$work/failing-swapfile"
chmod 755 "$work/failing-swapfile"
SHERLOCKOS_SWAPFILE="$work/failing-swapfile" run
check "the swap file fails: status 0" test "$code" == 0
check "  said" grep -q 'could not be made again: zram only' "$work/out"
SHERLOCKOS_SWAPFILE="$work/missing" run
check "no sherlockos-swapfile: status 0" test "$code" == 0
checks_end
