# ADR 0071: memory swap: zram first, then a swap file in its own subvolume

- Status: accepted
- Date: 2026-12-15
- Lot: S-40

## Context

Until lot S-40 an installed SherlockOS had no swap: neither the installer (`desktop/install-engine`,
`distro/disk/sherlockos-install-recipe`) nor the base set one up. When the memory was full, the
kernel's OOM killer ended a program, often the largest: a game, a browser, a build. The owner
asked for swap « like Windows does, to help the RAM »: Windows always has a page file, and grows
it when needed.

What others do: Fedora (since 33) and Pop!_OS swap to zram, memory compressed in memory itself,
made at each start by `zram-generator`; Pop!_OS keeps a swap partition behind it. zstd gives about
a third: 8 GiB of zram hold about 24 GiB, for some of the memory. Pop!_OS tunes the kernel for
zram (`vm.swappiness = 180`, `vm.watermark_boost_factor = 0`, `vm.watermark_scale_factor = 125`,
`vm.page-cluster = 0`): a page swapped to zram costs less to read back than a file dropped from the
cache, and zram has no seek for `page-cluster` to save. zram alone has a limit: what does not
compress, and a memory too full to hold even the compressed pages, still ends in the OOM killer.

A swap file on btrfs works (since Linux 5.0) with no copy on write and no compression, which
`btrfs filesystem mkswapfile` sets. But btrfs refuses to snapshot a subvolume holding an active
swap file: in `@`, every snapshot of snapper (`snap-pac`, its timeline, `sherlockos-update`'s)
would fail. Partitions are out: the installer makes one btrfs partition, and a partition cannot
change size later.

## Decision

**zram, on every system.** `zram-generator` is a dependency of `sherlockos-base`, with
SherlockOS's settings in `/usr/lib/systemd/zram-generator.conf`: `zram0` of `min(ram / 2, 8192)`
MiB, `zstd`, at zram-generator's priority, 100. In `/usr/lib`, so that the user's
`/etc/systemd/zram-generator.conf` replaces it, as zram-generator documents (an empty one turns
zram off). Pop!_OS's and Fedora's kernel settings in `/usr/lib/sysctl.d/60-sherlockos-zram.conf`,
of the same package.

**A swap file behind it, in `@swap`.** A subvolume of its own at the top of the file system,
beside `@home`, `@log` and the others, mounted on `/swap` from fstab: the snapshots of `@` never
hold the file, and an active swap file never stops one. A subvolume nested in `@` at `/swap`
would be left out of the snapshots too, but after a `snapper rollback` the new root would have an
empty folder in its place and fstab a line for a file that is gone; `@swap` survives a rollback,
as the other subvolumes do, and is in line with them. The file,
`/swap/swapfile`, is made by `btrfs filesystem mkswapfile --size <N>g --uuid clear`, the memory's
size rounded up to a GiB, 4 GiB at least and 8 at most, and listed in fstab at priority 10: the
kernel fills zram first, the disk only when zram is full. It is made only on a disk with 64 GiB
free: on a smaller one, the room is worth more than the backstop. Its size is fixed, unlike
Windows', which grows: a file that grows would take the disk's room unasked, and the 64 GiB rule
keeps it small beside what is free.

**One program for both ways in.** `/usr/lib/sherlockos/sherlockos-swapfile`, of `sherlockos-base`,
holds these rules: the installer runs it in the chroot of the new system once fstab is written
(the file turned on at the first start), and the migration `0016-swap` runs it with `--now` on a
system installed before, after making `@swap` and its fstab line from the line of `@log`, as
`0009-containers` does. It adds no swap file when there is a swap on a disk already (a line of
type `swap` in fstab, or a swap on that is not zram): the user's partition or file is left, with
zram in front of it. The migration leaves the user's zram settings, and keeps ours off when
another tool's zram is on. A swap file that cannot be made never stops an installation nor an
update.

**Shown, not set, in Control Room.** « À propos » shows the « Mémoire d'échange » beside the
« Mémoire »: zram and the file, each with its size. No switch for now: zram's settings and fstab
are the place to change them (`docs/disk.md`).

## Consequences

- Every system swaps to zram after its update; one installed on, or updated with, 64 GiB free also
  has a swap file of 4 to 8 GiB. The upgrade test compares the swaps of an updated system with a
  new installation's, and the installation test checks both are on, at their priorities.
- Hibernation is still not offered: zram does not survive the power going, and the swap file may
  be smaller than the memory, with no resume set.
- `vm.swappiness = 180` also applies to the swap file once zram is full; the kernel then swaps to
  the disk readily. That is Pop!_OS's choice too, with its swap partition.
- A larger swap file, or one on a smaller disk, is the user's to make; `sherlockos-swapfile`
  makes none where fstab lists a swap already.
- Lot K-03 adds what this decision missed: Arch's kernels turn zswap on, which in front of zram
  compresses the same pages twice; it is turned off before zram's swap comes on, and only then
  (`docs/disk.md`).
- Lot Q-310 adds what this decision missed: `@swap` surviving a rollback also means fstab, in `@`,
  can go back to a state that names a file `@swap` does not hold (or the reverse), and a line
  without its file failed at every start. `sherlockos-swapfile` checks the file fstab names first,
  makes it again or removes the line by the same rules, and runs at each start before the swap unit
  (`sherlockos-swapfile.service`); the migration `0019-swapfile` repairs the systems already in that
  state.
