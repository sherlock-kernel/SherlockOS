#!/usr/bin/env bash
# Tests sherlockos-swapfile (lot S-40) on a throwaway folder standing for /, with findmnt, df,
# btrfs and swapon stood in for, on any machine with bash and the coreutils: the file made at the
# memory's size between 4 and 8 GiB, its fstab line at priority 10, turned on with --now; nothing
# added beside a swap of the user's, outside @swap, on a disk with less than 64 GiB free; nothing
# left when btrfs or swapon fails; a second run changes nothing; a file fstab names that is not
# there, or not a swap, made again or its line removed (lot Q-310). `just test-update`, and the
# `scripts` job of the CI.
set -euo pipefail

here="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
# shellcheck source=distro/packages/tests/fake-repo.sh
. "$here/../../../tests/fake-repo.sh"
script="$here/../sherlockos-swapfile"
work="$(mktemp -d)"
trap 'rm -rf "$work"' EXIT
not() {
    ! "$@" >/dev/null 2>&1
}

# The stand-ins. findmnt says $FAKE_SWAP_MOUNT for /swap; df says $FAKE_FREE bytes; btrfs makes
# the file, with a swap's signature at the end of its first page (and fails with
# FAKE_BTRFS_FAIL=1); swapon lists $FAKE_ACTIVE, one a line, and turns a
# file on (failing with FAKE_SWAPON_FAIL=1).
install -d "$work/bin"
stub() {
    printf '#!/bin/sh\n%s\n' "$2" >"$work/bin/$1"
    chmod 755 "$work/bin/$1"
}
# shellcheck disable=SC2016 # expanded by the stand-ins.
{
    stub findmnt '[ "$*" = "-n -o FSTYPE,OPTIONS --mountpoint /swap" ] || exit 2
[ -n "$FAKE_SWAP_MOUNT" ] || exit 1
echo "$FAKE_SWAP_MOUNT"'
    stub df 'printf "Avail\n%s\n" "$FAKE_FREE"'
    stub btrfs 'echo "btrfs $*" >>"$FAKE_CALLS"
[ "${FAKE_BTRFS_FAIL:-0}" = 0 ] || { : >"$7"; exit 1; }
[ "$1 $2 $3 $5 $6" = "filesystem mkswapfile --size --uuid clear" ] || exit 2
head -c $(($(getconf PAGESIZE) - 10)) /dev/zero >"$7"
printf SWAPSPACE2 >>"$7"'
    stub swapon 'echo "swapon $*" >>"$FAKE_CALLS"
if [ "$1" = --show=NAME ]; then printf "%s" "$FAKE_ACTIVE" | tr " " "\n" | grep .; exit 0; fi
[ "${FAKE_SWAPON_FAIL:-0}" = 0 ]'
}
export PATH="$work/bin:$PATH" FAKE_CALLS="$work/calls"

fstab_text='# The file systems of SherlockOS: btrfs in subvolumes, the EFI partition on /efi.
UUID=0f0e0d0c-0b0a-4908-8706-050403020100 / btrfs rw,noatime,compress=zstd:3 0 0
UUID=0f0e0d0c-0b0a-4908-8706-050403020100 /var/log btrfs rw,noatime,compress=zstd:3,subvol=/@log 0 0
UUID=0f0e0d0c-0b0a-4908-8706-050403020100 /swap btrfs rw,noatime,compress=zstd:3,subvol=/@swap 0 0
UUID=ABCD-1234 /efi vfat umask=0077 0 2'
# system NAME MEMORY_KIB: a folder for / with SherlockOS's fstab and that much memory; a disk with
# 200 GiB free, @swap on /swap, no swap on.
system() {
    root="$work/$1"
    export SHERLOCKOS_ROOT="$root"
    install -d "$root/etc" "$root/proc" "$root/swap"
    printf '%s\n' "$fstab_text" >"$root/etc/fstab"
    printf 'MemTotal:       %s kB\nMemFree:         1000 kB\n' "$2" >"$root/proc/meminfo"
    export FAKE_FREE=$((200 << 30)) FAKE_ACTIVE="" FAKE_BTRFS_FAIL=0 FAKE_SWAPON_FAIL=0 \
        FAKE_SWAP_MOUNT="btrfs rw,noatime,compress=zstd:3,ssd,space_cache=v2,subvolid=263,subvol=/@swap"
    rm -f "$FAKE_CALLS"
}
run() {
    code=0
    sh "$script" "$@" >"$work/out" 2>&1 || code=$?
}
size_made() {
    sed -n 's/^btrfs filesystem mkswapfile --size \([^ ]*\) .*/\1/p' "$FAKE_CALLS"
}
line='/swap/swapfile none swap defaults,pri=10 0 0'

# A machine of 16 GiB (a little less, as the kernel says), installed: 8 GiB, at the next start.
system sixteen 16303428
run
check "made, status 0" test "$code" == 0
check "8 GiB for 16 GiB of memory" test "$(size_made)" == 8g
check "by btrfs, its UUID cleared, in /swap" grep -qx \
    "btrfs filesystem mkswapfile --size 8g --uuid clear $root/swap/swapfile" "$FAKE_CALLS"
check "the file is there" test -e "$root/swap/swapfile"
check "its fstab line, at priority 10" grep -qx "$line" "$root/etc/fstab"
check "the lines before kept" cmp -s <(head -n 5 "$root/etc/fstab") <(printf '%s\n' "$fstab_text")
check "not turned on without --now" not grep -q '^swapon --priority' "$FAKE_CALLS"
check "and said" grep -q 'swapfile made: 8 GiB, at priority 10' "$work/out"
cp "$root/etc/fstab" "$work/fstab.first"
rm -f "$FAKE_CALLS"
run
check "a second run: status 0" test "$code" == 0
check "  fstab unchanged" cmp -s "$root/etc/fstab" "$work/fstab.first"
check "  nothing made" not grep -q mkswapfile "$FAKE_CALLS"

# --now, on a running system: turned on; again, once on, nothing.
system running 3990000
run --now
check "4 GiB at least, for 4 GiB of memory" test "$(size_made)" == 4g
check "turned on at priority 10" grep -qx 'swapon --priority 10 /swap/swapfile' "$FAKE_CALLS"
check "and said" grep -q 'turned on' "$work/out"
rm -f "$FAKE_CALLS"
export FAKE_ACTIVE="/dev/zram0 /swap/swapfile"
run --now
check "on already: not turned on again" not grep -q '^swapon --priority' "$FAKE_CALLS"
# Listed but off (a start where it failed): turned on.
export FAKE_ACTIVE="/dev/zram0"
run --now
check "listed and off: turned on" grep -qx 'swapon --priority 10 /swap/swapfile' "$FAKE_CALLS"

# The sizes: rounded up to a GiB, 4 at least, 8 at most.
for case in "2000000 4g" "6000000 6g" "6291456 6g" "6291457 7g" "33554432 8g"; do
    system "size-${case% *}" "${case% *}"
    run
    check "${case% *} KiB of memory: ${case#* }" test "$(size_made)" == "${case#* }"
done

# zram on already is no reason to skip the file.
system zram 8000000
export FAKE_ACTIVE="/dev/zram0"
run
check "zram on: the file made all the same" grep -qx "$line" "$root/etc/fstab"

# The user's swap: a partition or a file in fstab, or one on by hand; nothing added.
system partition 16000000
printf 'UUID=11111111-2222-3333-4444-555555555555 none swap defaults 0 0\n' >>"$root/etc/fstab"
run
check "a swap partition in fstab: status 0" test "$code" == 0
check "  no file" test ! -e "$root/swap/swapfile"
check "  no line added" test "$(grep -c ' swap ' "$root/etc/fstab")" == 1
check "  said" grep -q 'a swap is in .* already (UUID=11111111' "$work/out"
system commented 16000000
printf '#/dev/sda3 none swap defaults 0 0\n' >>"$root/etc/fstab"
run
check "a swap commented out in fstab does not count" grep -qx "$line" "$root/etc/fstab"
system by-hand 16000000
export FAKE_ACTIVE="/dev/zram0 /home/me/swap.img"
run
check "a swap file on by hand: no file" test ! -e "$root/swap/swapfile"
check "  said" grep -q 'a swap is on already (/home/me/swap.img)' "$work/out"
system leftover 16000000
: >"$root/swap/swapfile"
run
check "a file there but not listed: left, no line" not grep -q swapfile "$root/etc/fstab"
check "  not made again" not grep -q mkswapfile "$FAKE_CALLS"

# Not @swap, not btrfs, not mounted.
for mount in "" "btrfs rw,subvol=/@" "btrfs rw,subvol=/@swapped" "ext4 rw,relatime"; do
    system not-swap 16000000
    export FAKE_SWAP_MOUNT="$mount"
    run
    check "/swap as « ${mount:-not mounted} »: status 0, nothing made" \
        test "$code" == 0 -a ! -e "$root/swap/swapfile"
done
check "  said" grep -q 'not the subvolume @swap' "$work/out"

# The room: 64 GiB free at least.
system small 16000000
export FAKE_FREE=$(((64 << 30) - 1))
run
check "just under 64 GiB free: nothing" test ! -e "$root/swap/swapfile" -a "$code" == 0
check "  said" grep -q '63 GiB free on the disk, 64 needed' "$work/out"
export FAKE_FREE=$((64 << 30))
run
check "64 GiB free: made" grep -qx "$line" "$root/etc/fstab"

# Failures leave nothing behind.
system btrfs-fails 16000000
export FAKE_BTRFS_FAIL=1
run --now
check "btrfs fails: status 1" test "$code" == 1
check "  no file left" test ! -e "$root/swap/swapfile"
check "  fstab unchanged" cmp -s "$root/etc/fstab" <(printf '%s\n' "$fstab_text")
system swapon-fails 16000000
export FAKE_SWAPON_FAIL=1
run --now
check "swapon fails: status 1" test "$code" == 1
check "  no file left" test ! -e "$root/swap/swapfile"
check "  fstab as before" cmp -s "$root/etc/fstab" <(printf '%s\n' "$fstab_text")
run --wrong
check "a wrong argument: status 2" test "$code" == 2

# The owner's laptop (lot Q-310): fstab names the file, /swap is @swap, mounted and empty; its swap
# unit failed at every start. Made again under its line, turned on with --now.
owner_state() {
    system "$1" 16000000
    printf '%s\n%s\n' '# The swap file, after zram (sherlockos-swapfile, docs/disk.md).' "$line" >>"$root/etc/fstab"
    cp "$root/etc/fstab" "$work/fstab.listed"
}
owner_state laptop
run --repair --now
check "listed and gone: status 0" test "$code" == 0
check "  made again, 8 GiB" grep -qx "btrfs filesystem mkswapfile --size 8g --uuid clear $root/swap/swapfile" "$FAKE_CALLS"
check "  a swap file" test "$(tail -c 10 "$root/swap/swapfile")" == SWAPSPACE2
check "  its line kept, once" cmp -s "$root/etc/fstab" "$work/fstab.listed"
check "  turned on" grep -qx 'swapon --priority 10 /swap/swapfile' "$FAKE_CALLS"
check "  said" grep -q 'is in .* but is not there' "$work/out"
rm -f "$FAKE_CALLS"
export FAKE_ACTIVE="/dev/zram0 /swap/swapfile"
run --repair --now
check "  again, on: nothing made" not grep -qE 'mkswapfile|swapon --priority' "$FAKE_CALLS"
export FAKE_ACTIVE="/dev/zram0"
run --repair
check "  again, there and off, at a start: left for the swap unit" not grep -qE 'mkswapfile|swapon --priority' "$FAKE_CALLS"
check "    said" grep -q 'is in .* already' "$work/out"
# Without --repair (the installer, 0016-swap), the same check.
owner_state laptop-install
run
check "listed and gone, without --repair: made again" test "$(tail -c 10 "$root/swap/swapfile")" == SWAPSPACE2
check "  its line kept, once" cmp -s "$root/etc/fstab" "$work/fstab.listed"
check "  not turned on without --now" not grep -q '^swapon --priority' "$FAKE_CALLS"
# Listed beside a swap partition of the user's: still made again.
owner_state beside-partition
printf 'UUID=11111111-2222-3333-4444-555555555555 none swap defaults 0 0\n' >>"$root/etc/fstab"
run --repair
check "listed beside a partition and gone: made again" test -f "$root/swap/swapfile"

# A file that is not a swap (empty, cut short): removed and made again.
owner_state not-a-swap
printf 'nothing\n' >"$root/swap/swapfile"
run --repair --now
check "listed and not a swap: made again" test "$(tail -c 10 "$root/swap/swapfile")" == SWAPSPACE2
check "  said" grep -q 'is not a swap file' "$work/out"
check "  its line kept, once" cmp -s "$root/etc/fstab" "$work/fstab.listed"
# A folder in its place: not ours to remove; the line goes.
owner_state folder
install -d "$root/swap/swapfile"
run --repair
check "listed and a folder: left" test -d "$root/swap/swapfile"
check "  its line removed" not grep -q swapfile "$root/etc/fstab"

# A reason against the file: its line removed, nothing made, status 0.
owner_state listed-small
export FAKE_FREE=$((10 << 30))
run --repair --now
check "listed and gone, 10 GiB free: status 0" test "$code" == 0
check "  nothing made" test ! -e "$root/swap/swapfile"
check "  its line and comment removed" cmp -s "$root/etc/fstab" <(printf '%s\n' "$fstab_text")
check "  said" grep -q '10 GiB free on the disk, 64 needed: no swap file, its line removed' "$work/out"
owner_state not-mounted
export FAKE_SWAP_MOUNT=""
run --repair --now
check "listed and gone, /swap not @swap: its line removed" cmp -s "$root/etc/fstab" <(printf '%s\n' "$fstab_text")
check "  nothing made" test ! -e "$root/swap/swapfile"
owner_state listed-swapon-fails
export FAKE_SWAPON_FAIL=1
run --repair --now
check "made again but not turned on: status 1" test "$code" == 1
check "  no file left" test ! -e "$root/swap/swapfile"
check "  no line left" cmp -s "$root/etc/fstab" <(printf '%s\n' "$fstab_text")

# A swap file that is there, off, and a swap: left as it is.
owner_state there
printf '%s' "$(head -c $(($(getconf PAGESIZE) - 10)) /dev/zero | tr '\0' x)SWAPSPACE2" >"$root/swap/swapfile"
cp "$root/swap/swapfile" "$work/there.swapfile"
run --repair
check "listed and a swap: left" cmp -s "$root/swap/swapfile" "$work/there.swapfile"
check "  nothing made" not grep -q mkswapfile "$FAKE_CALLS"

# --repair where fstab names no swap file: nothing.
system nothing-listed 16000000
run --repair --now
check "--repair, nothing listed: nothing made" test ! -e "$root/swap/swapfile"
check "  fstab unchanged" cmp -s "$root/etc/fstab" <(printf '%s\n' "$fstab_text")
check "  said" grep -q 'is not in .*: nothing to check' "$work/out"
checks_end
