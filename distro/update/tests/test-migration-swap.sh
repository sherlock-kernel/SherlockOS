#!/usr/bin/env bash
# Tests the migration 0016-swap on a throwaway folder standing for /, with findmnt, mount,
# umount, btrfs, swapon and systemctl stood in for, on any machine with bash and the coreutils:
# zram started and the kernel's settings read again; @swap made and mounted from the line of @log,
# then the swap file made by sherlockos-swapfile --now; run twice; a swap of the user's (their zram
# settings, another tool's zram, a partition) left; a root that is not btrfs, or not SherlockOS's
# layout, gets zram only; /swap's line there but not mounted: mounted before the file is made.
# `just test-update`, and the `scripts` job of the CI.
set -euo pipefail

here="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
# shellcheck source=distro/packages/tests/fake-repo.sh
. "$here/../../packages/tests/fake-repo.sh"
migration="$here/../migrations/0016-swap"
work="$(mktemp -d)"
trap 'rm -rf "$work"' EXIT
not() {
    ! "$@" >/dev/null 2>&1
}

# The stand-ins: the top of the file system is $FAKE_TOP, linked where it is mounted; swapon
# lists $FAKE_ACTIVE; systemctl says active the units of $FAKE_UNITS, and starting zram0's swap
# unit adds it to the swaps on (FAKE_ZRAM_FAIL=1: it fails). The real sherlockos-swapfile, with
# df saying 200 GiB free and findmnt saying @swap once /swap is mounted.
install -d "$work/bin"
stub() {
    printf '#!/bin/sh\n%s\n' "$2" >"$work/bin/$1"
    chmod 755 "$work/bin/$1"
}
# shellcheck disable=SC2016 # expanded by the stand-ins.
{
    stub findmnt 'case "$*" in
*"--mountpoint /swap"*) [ -e "$FAKE_STATE/swap-mounted" ] && echo "btrfs rw,noatime,subvol=/@swap" ;;
*FSTYPE*) echo "$FAKE_FSTYPE" ;;
*SOURCE*) echo /dev/vda2 ;;
esac'
    stub mount 'echo "mount $*" >>"$FAKE_CALLS"
if [ "$4" = subvolid=5 ]; then rmdir "$6" && ln -s "$FAKE_TOP" "$6"; fi
if [ "$1" = /swap ]; then : >"$FAKE_STATE/swap-mounted"; fi'
    stub umount 'echo "umount" >>"$FAKE_CALLS"; [ -L "$1" ] && rm "$1"'
    stub btrfs 'echo "btrfs $*" >>"$FAKE_CALLS"
case "$1 $2" in
"subvolume create") mkdir "$3" ;;
"filesystem mkswapfile") head -c $(($(getconf PAGESIZE) - 10)) /dev/zero >"$7"; printf SWAPSPACE2 >>"$7" ;;
esac'
    stub swapon 'echo "swapon $*" >>"$FAKE_CALLS"
if [ "$1" = --show=NAME ]; then cat "$FAKE_STATE/active"; exit 0; fi
if [ "$1" = --show=NAME,SIZE ]; then sed "s/$/ 1.5G/" "$FAKE_STATE/active"; exit 0; fi
echo "$3" >>"$FAKE_STATE/active"'
    stub systemctl 'echo "systemctl $*" >>"$FAKE_CALLS"
case "$1" in
is-active) case " $FAKE_UNITS " in *" $3 "*) exit 0 ;; esac; exit 3 ;;
start) [ "$2" = dev-zram0.swap ] || exit 0
    [ "${FAKE_ZRAM_FAIL:-0}" = 0 ] || exit 1
    echo /dev/zram0 >>"$FAKE_STATE/active" ;;
esac'
    stub df 'printf "Avail\n%s\n" $((200 << 30))'
}
export PATH="$work/bin:$PATH" FAKE_CALLS="$work/calls" SHERLOCKOS_SWAPFILE="$here/../../packages/sherlockos/swap/sherlockos-swapfile"

# system NAME: a folder for / with the fstab of a disk installed before S-40, 16 GiB of memory,
# the updated sherlockos-base's zram settings, no swap on.
system() {
    root="$work/$1"
    export SHERLOCKOS_ROOT="$root" FAKE_TOP="$work/$1-top" FAKE_STATE="$work/$1-state" \
        FAKE_FSTYPE=btrfs FAKE_UNITS="" FAKE_ZRAM_FAIL=0
    install -d "$root/etc" "$root/run" "$root/proc" "$root/usr/lib/systemd" "$FAKE_TOP/@" \
        "$FAKE_TOP/@log" "$FAKE_STATE"
    : >"$FAKE_STATE/active"
    cp "$here/../../packages/sherlockos/swap/zram-generator.conf" "$root/usr/lib/systemd/zram-generator.conf"
    printf 'MemTotal:       16303428 kB\n' >"$root/proc/meminfo"
    cat >"$root/etc/fstab" <<'FSTAB'
# The file systems of SherlockOS: btrfs in subvolumes, the EFI partition on /efi.
UUID=0f0e0d0c-0b0a-4908-8706-050403020100 / btrfs rw,noatime,compress=zstd:3 0 0
UUID=0f0e0d0c-0b0a-4908-8706-050403020100 /home btrfs rw,noatime,compress=zstd:3,subvol=/@home 0 0
UUID=0f0e0d0c-0b0a-4908-8706-050403020100 /var/log btrfs rw,noatime,compress=zstd:3,subvol=/@log 0 0
UUID=0f0e0d0c-0b0a-4908-8706-050403020100 /var/cache btrfs rw,noatime,compress=zstd:3,subvol=/@cache 0 0
UUID=0f0e0d0c-0b0a-4908-8706-050403020100 /.snapshots btrfs rw,noatime,compress=zstd:3,subvol=/@snapshots 0 0
UUID=ABCD-1234 /efi vfat umask=0077 0 2
UUID=0f0e0d0c-0b0a-4908-8706-050403020100 /var/lib/docker btrfs rw,noatime,compress=zstd:3,subvol=/@docker 0 0
UUID=0f0e0d0c-0b0a-4908-8706-050403020100 /var/lib/containerd btrfs rw,noatime,compress=zstd:3,subvol=/@containerd 0 0
FSTAB
    cp "$root/etc/fstab" "$work/$1.fstab"
    rm -f "$FAKE_CALLS"
}
run() {
    code=0
    sh "$migration" >"$work/out" 2>&1 || code=$?
}
swap_line='/swap/swapfile none swap defaults,pri=10 0 0'
mount_line='UUID=0f0e0d0c-0b0a-4908-8706-050403020100 /swap btrfs rw,noatime,compress=zstd:3,subvol=/@swap 0 0'

# A system updated by the service.
system updated
run
check "status 0" test "$code" == 0
check "zram started now" grep -qx 'systemctl start dev-zram0.swap' "$FAKE_CALLS"
check "  after the generator ran again" test "$(grep -n 'daemon-reload' "$FAKE_CALLS" | head -n 1 | cut -d: -f1)" -lt \
    "$(grep -n 'start dev-zram0.swap' "$FAKE_CALLS" | cut -d: -f1)"
check "  and said, with its size" grep -qx 'zram: on, 1.5G' "$work/out"
check "the kernel's settings read again" grep -qx 'systemctl restart systemd-sysctl.service' "$FAKE_CALLS"
check "@swap made at the top" test -d "$FAKE_TOP/@swap"
check "the top mounted from the root's device, then unmounted" grep -q '^mount -t btrfs -o subvolid=5 /dev/vda2 ' "$FAKE_CALLS"
check "  and its folder removed" test -z "$(ls "$root/run")"
check "the line of /swap, as a new installation's" grep -qx "$mount_line" "$root/etc/fstab"
check "the lines before kept" cmp -s <(head -n 9 "$root/etc/fstab") "$work/updated.fstab"
check "/swap made and mounted" test -d "$root/swap" -a -e "$FAKE_STATE/swap-mounted"
check "the swap file made, 8 GiB" grep -q 'mkswapfile --size 8g --uuid clear' "$FAKE_CALLS"
check "  listed at priority 10" grep -qx "$swap_line" "$root/etc/fstab"
check "  and turned on" grep -qx 'swapon --priority 10 /swap/swapfile' "$FAKE_CALLS"
check "zram first, then the file" test "$(tr '\n' ' ' <"$FAKE_STATE/active")" == "/dev/zram0 /swap/swapfile "
cp "$root/etc/fstab" "$work/fstab.first"
rm -f "$FAKE_CALLS"
export FAKE_UNITS="systemd-zram-setup@zram0.service"
run
check "a second run: status 0" test "$code" == 0
check "  fstab unchanged" cmp -s "$root/etc/fstab" "$work/fstab.first"
check "  nothing mounted, nothing made" not grep -qE '^(mount|btrfs)' "$FAKE_CALLS"
check "  zram not started again" not grep -q 'systemctl start' "$FAKE_CALLS"
check "  said" grep -q 'zram: on already (/dev/zram0)' "$work/out"

# Run again with /swap's line there but /swap not mounted (lot Q-310): @swap made and mounted
# before the file, which never goes into the folder of @ that the mount hides at the next start.
system line-unmounted
printf '%s\n' "$mount_line" >>"$root/etc/fstab"
run
check "/swap's line there, not mounted: status 0" test "$code" == 0
check "  @swap made and mounted" test -d "$FAKE_TOP/@swap" -a -e "$FAKE_STATE/swap-mounted"
check "  before the file is made" test "$(grep -n '^mount /swap' "$FAKE_CALLS" | cut -d: -f1)" -lt \
    "$(grep -n 'mkswapfile' "$FAKE_CALLS" | cut -d: -f1)"
check "  its line not added twice" test "$(grep -c ' /swap btrfs ' "$root/etc/fstab")" == 1
check "  the swap file listed" grep -qx "$swap_line" "$root/etc/fstab"

# zram that does not start now: it will at the next start; the rest goes on.
system zram-later
export FAKE_ZRAM_FAIL=1
run
check "zram not started: status 0" test "$code" == 0
check "  said" grep -q 'it starts with the system' "$work/out"
check "  the swap file made all the same" grep -qx "$swap_line" "$root/etc/fstab"

# The user's zram settings, or another tool's zram: ours left off.
system their-settings
install -d "$root/etc/systemd"
printf '[zram0]\nzram-size = ram\n' >"$root/etc/systemd/zram-generator.conf"
run
check "their zram-generator.conf: left" test "$(cat "$root/etc/systemd/zram-generator.conf")" == "$(printf '[zram0]\nzram-size = ram')"
check "  zram not started by us" not grep -q 'systemctl start' "$FAKE_CALLS"
check "  said" grep -q "the user's: left as they are" "$work/out"
system their-drop-in
install -d "$root/etc/systemd/zram-generator.conf.d"
printf '[zram0]\nzram-size = ram\n' >"$root/etc/systemd/zram-generator.conf.d/mine.conf"
run
check "a drop-in of theirs: left, nothing written" test ! -e "$root/etc/systemd/zram-generator.conf"
system other-tool
echo /dev/zram0 >"$FAKE_STATE/active"
run
check "another tool's zram: ours kept off" test -f "$root/etc/systemd/zram-generator.conf"
check "  by a file that names no device" not grep -q '^\[' "$root/etc/systemd/zram-generator.conf"
check "  zram not started by us" not grep -q 'systemctl start dev-zram0' "$FAKE_CALLS"
check "  the swap file made all the same" grep -qx "$swap_line" "$root/etc/fstab"

# A swap partition of the user's: @swap made, no swap file.
system partition
printf 'UUID=11111111-2222-3333-4444-555555555555 none swap defaults 0 0\n' >>"$root/etc/fstab"
echo /dev/vda3 >"$FAKE_STATE/active"
run
check "a swap partition: status 0" test "$code" == 0
check "  @swap on /swap all the same, as a new installation" grep -qx "$mount_line" "$root/etc/fstab"
check "  no swap file" not grep -q swapfile "$root/etc/fstab"
check "  zram beside it" grep -qx 'systemctl start dev-zram0.swap' "$FAKE_CALLS"

# sherlockos-swapfile failing: never the update's failure.
system swapfile-fails
printf '#!/bin/sh\nexit 1\n' >"$work/fails"
chmod 755 "$work/fails"
SHERLOCKOS_SWAPFILE="$work/fails" run
check "the swap file fails: status 0" test "$code" == 0
check "  said" grep -q 'no swap file: zram only' "$work/out"

# Not SherlockOS's layout, or not btrfs: zram only.
system other
sed -i '/@log/d' "$root/etc/fstab"
run
check "without @log: status 0" test "$code" == 0
check "  zram on" grep -qx 'systemctl start dev-zram0.swap' "$FAKE_CALLS"
check "  nothing added to fstab" cmp -s "$root/etc/fstab" <(grep -v '@log' "$work/other.fstab")
check "  said" grep -q "not SherlockOS's layout, zram only" "$work/out"
system ext4
FAKE_FSTYPE=ext4 run
check "a root that is not btrfs: fstab unchanged" cmp -s "$root/etc/fstab" "$work/ext4.fstab"
check "  zram on" grep -qx 'systemctl start dev-zram0.swap' "$FAKE_CALLS"
checks_end
