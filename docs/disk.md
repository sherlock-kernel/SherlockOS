# The disk of an installed system

`distro/disk/build.sh` builds the disk of an installed SherlockOS, as ADR 0042 describes it, so
that the CI boots it in the QEMU bench before the installer (S-21) exists: two kernels, GRUB,
btrfs in subvolumes, snapper and grub-btrfs (lot S-11).

## Commands

| Command | What it does |
| --- | --- |
| `just packages` | Builds our packages first, in `distro/output/repo/` |
| `just kernels` | Builds the kernel set (`docs/kernels.md`); `just disk` adds it to the repository |
| `just disk` | Builds `distro/output/disk/sherlockos.img`, and the fallback kernel's files for its test |
| `BOOT_MEMORY=2048 BOOT_TIMEOUT=240 just test-boot distro/output/disk/sherlockos.img` | Boots it through GRUB |

The fallback kernel, started by QEMU with the command line of its GRUB entry:

```sh
BOOT_KERNEL=distro/output/disk/vmlinuz-linux-lts BOOT_INITRD=distro/output/disk/initramfs-linux-lts.img \
BOOT_APPEND="$(cat distro/output/disk/cmdline)" BOOT_MEMORY=2048 BOOT_TIMEOUT=240 \
just test-boot distro/output/disk/sherlockos.img
```

Our packages come from `distro/output/repo` only: files of the same name in the shared package cache
(a `sherlockos-keyring` built and signed by another run) are removed first, and the project's key is
trusted in the build container, so that a repository signed on main is checked; a development build
has no signatures, which the build's `SigLevel = Optional TrustAll` allows. The disk's own
`pacman.conf`, which requires them, is written after `pacstrap`.

`just disk` runs in the privileged Arch container (`docs/packages.md`), and mounts nothing: the
EFI partition is written with mtools, btrfs with `mkfs.btrfs --rootdir`, the partition table with
`sfdisk`, all into files. The image is sparse: its size is that of the disk, its blocks only those
written.

## The recipe, shared with the installer (ADR 0055)

What is done to the system around `pacstrap` is one script, `distro/disk/sherlockos-install-recipe`,
run by `build.sh` on this disk and, from the install key (package `sherlockos-installer`, in
`/usr/lib/sherlockos`), by the installer's engine on the user's disk, so that both are made the
same way:

| Command | When | What it does |
| --- | --- | --- |
| `sherlockos-install-recipe prepare ROOT` | Before `pacstrap` | The initramfs's settings (`/etc/mkinitcpio.conf.d/sherlockos.conf`), so that the kernels' is not built for the machine that installs |
| `sherlockos-install-recipe configure ROOT ARCH_DATE` | After `pacstrap` | The system's files (`/etc/shadow` of `pacstrap` kept), the mirrorlist and `pacman.conf` reading `[sherlockos]` first through `/etc/pacman.d/sherlockos-mirrors`, Arch's archive at `ARCH_DATE`, `[multilib]` turned on; each repository it turns on has its sync database from `pacstrap`, or the recipe fails (lot I-11); snapper and grub-btrfs; `/etc/kernel/cmdline`; root locked; `locale-gen`; every migration marked applied; snapper's timers, `grub-btrfsd` and greetd enabled |
| `sherlockos-install-recipe --release-server URL [--release-serial SERIAL] configure ROOT ARCH_DATE` | After `pacstrap`, by the installer's engine | The same, and `[sherlockos]` names the release `URL` (`https://`, a host, a path of plain characters; anything else refused) in the folder `SERIAL` (14 digits) of the mirrors, the serial written in `/var/lib/sherlockos-update/serial`: the system installed from a signed index names it from its first start, even offline. `SigLevel` unchanged. `build.sh` passes neither: the disk's release is published after its test, and the folder `0` names none |

The files it puts are laid out by `distro/disk/recipe-files.sh`: the install key's settings
(`distro/image/profile/airootfs`: language, keyboard, NetworkManager, the `wheel` administrators,
the boot marker) without the key's own (its `live` account and session, archiso's initramfs, the
journal in memory, its `/etc/shadow`), then `distro/disk/rootfs`. `build.sh` passes them with
`--files`; the package carries them in `/usr/share/sherlockos/install-recipe/files`.

The file systems, `/etc/fstab`, the initramfs, GRUB, the language, the keyboard, the host name and
the account are the machine's: `build.sh` and the engine each make their own. `just test-recipe`
runs the recipe on a root made of files, `arch-chroot` stood in for (`distro/disk/tests`).

## What is in it

| Item | Choice |
| --- | --- |
| Partitions | GPT: EFI (FAT32, 256 MiB, mounted on `/efi`), then btrfs |
| Subvolumes | `@`, the **default** subvolume, on `/` (mounted without `subvol=`), `@home`, `@log` on `/var/log`, `@cache` on `/var/cache`, `@snapshots` on `/.snapshots`, `@docker` on `/var/lib/docker` and `@containerd` on `/var/lib/containerd` (Docker's images, containers and volumes, outside the snapshots of `@`: a rollback keeps them, `docs/containers.md`), `@swap` on `/swap` (the swap file, below); zstd compression |
| Memory swap | zram first, then a swap file on the disk (lot S-40, ADR 0071, below) |
| Kernels | Arch's `linux` and `linux-lts` of the kernel set (`docs/kernels.md`), in `/boot` of `@`: a snapshot holds the kernel that goes with its modules. Their NVIDIA modules are not on the disk: only a machine with an NVIDIA card gets them (`docs/hardware.md`) |
| Initramfs | Without `autodetect` (built in a container), the keyboard, btrfs; `linux`'s systemd's, with `systemd.volatile=overlay` to boot a read-only snapshot, `linux-lts`'s busybox's, with grub-btrfs's overlay hook (`docs/splash.md`, lot S-31d) |
| GRUB | On the EFI partition: `EFI/BOOT/BOOTX64.EFI`, made by `grub-mkimage`, finds `/grub` (its modules and menu, `/efi/grub` once booted) by the partition's UUID |
| Menu | « SherlockOS » (`linux`, default, 3 s), « Démarrage de secours » (`linux-lts`), grub-btrfs's « Snapshots » (« Instantanés » on a French system) once it listed snapshots, the other systems, « Réglages du firmware »; themed by `sherlockos-boot-theme` (`docs/boot-theme.md`); on the screen and on the serial port |
| Snapshots | snapper's `root` configuration from its default template, `snap-pac` (before and after each pacman transaction), its timeline and cleanup timers, `grub-btrfsd` |
| Updates | `sherlockos-update` and `sherlockos-keyring`; `pacman.conf` reads `[sherlockos]` first, then Arch's `[core]`, `[extra]` and `[multilib]` (the 32-bit libraries, none installed, lot S-16), all through `/etc/pacman.d/sherlockos-mirrors`, no release named until the first index (`docs/updates.md`) |
| Command line | `/etc/kernel/cmdline`: `rw`, the encryption's parameters on an encrypted system (`docs/installer.md`); no console (below) |
| The rest | As the install key (`docs/image.md`): our packages, English and the US keyboard by default (the installer writes the user's choice), NetworkManager, the `wheel` administrators, the boot marker; not the key's `live` account (the installer creates the user's); root locked (`docs/boot-theme.md`, "Security"); greetd and our login screen; the journal on disk |

## Memory swap (lot S-40, ADR 0071)

When the memory is full, the kernel moves what is used least out of it. As Fedora and Pop!_OS,
SherlockOS swaps first to **zram**, memory compressed in memory itself, then, as Windows has its
page file, to a **swap file** on the disk:

| What | Where | Settings |
| --- | --- | --- |
| zram | `zram-generator`, a dependency of `sherlockos-base`, with SherlockOS's settings in `/usr/lib/systemd/zram-generator.conf` | `zram0`: `min(ram / 2, 8192)` MiB, `zstd`, priority 100 (zram-generator's) |
| The kernel | `/usr/lib/sysctl.d/60-sherlockos-zram.conf`, of `sherlockos-base` | `vm.swappiness = 180`, `vm.watermark_boost_factor = 0`, `vm.watermark_scale_factor = 125`, `vm.page-cluster = 0`: Pop!_OS's and Fedora's values for zram |
| zswap | `sherlockos-zswap-off.service` and `dev-zram0.swap.d/50-sherlockos-zswap-off.conf`, of `sherlockos-base` (lot K-03) | Off before `zram0`'s swap comes on (`/sys/module/zswap/parameters/enabled` at `N`); left on when zram is off |
| The swap file | `/swap/swapfile`, in the subvolume `@swap` on `/swap`, listed in `/etc/fstab` | The memory rounded up to a GiB, 4 GiB at least, 8 at most; priority 10, after zram; made only on a disk with 64 GiB free |

**zswap off in front of zram** (lot K-03). Arch's kernels, `linux` and `linux-lts`, turn zswap
on (`CONFIG_ZSWAP_DEFAULT_ON=y`, zstd): a pool of compressed pages in memory in front of every
swap. In front of zram it catches the pages on their way there and compresses them in its own
pool, and zram, which does the same, holds little; Arch's wiki (« zram ») says to turn zswap off
with zram. `sherlockos-zswap-off.service` writes `N` to `/sys/module/zswap/parameters/enabled`,
before `dev-zram0.swap`, which wants it through a drop-in: a system whose zram the user turned off
(an empty `/etc/systemd/zram-generator.conf`) has no `dev-zram0.swap`, and keeps zswap in front of
its swap file, where it helps. A system updated takes it at its next start. The boot test checks
`N` whenever `zram0` is on.

The swap file has a subvolume of its own because btrfs cannot snapshot a subvolume that holds an
active swap file: in `@`, every snapshot of snapper would fail. In `@swap`, the snapshots of `@`
never hold it. `@swap` is at the top of the file system, beside the others; it is mounted like
them. `btrfs filesystem mkswapfile --size <N>g --uuid clear /swap/swapfile` makes it (no copy on
write, no compression, as a swap file must be on btrfs).

`/usr/lib/sherlockos/sherlockos-swapfile` (of `sherlockos-base`) makes it, for the installer
(in the chroot of the new system, turned on at the first start) and for the migration
`0016-swap` (`--now`, turned on at once). It adds nothing when a swap on a disk is there already
(a line of type `swap` in fstab, or a swap that is on and is not zram), when `/swap` is not the
subvolume `@swap` of btrfs, or when the disk has less than 64 GiB free; it says why on its output.
`distro/packages/sherlockos/swap/tests/test-swapfile.sh` tests it, `findmnt`, `df`, `btrfs` and
`swapon` stood in for.

**The file fstab names is always there** (lot Q-310). fstab lives in `@`, which snapshots and
rollbacks take back in time, and the file in `@swap`, which they never touch: the two can
disagree, and a line without its file made `swap-swapfile.swap` fail at every start
(« swapon: impossible d'ouvrir /swap/swapfile »), with nothing to make the file again, as
`sherlockos-swapfile` only saw the line. It now checks the file a line names before anything
else: one that is on, or holds a swap's signature (`SWAPSPACE2` at the end of its first page), is
left; one that is not there, or is not a swap, is made again under its line, by the same rules;
when a rule forbids it (`/swap` not `@swap`, less than 64 GiB free), the line and its comment are
removed instead, so that no start looks for the file again; a folder or a link in its place is
left, and its line removed. A file that cannot be made or turned on leaves neither itself nor its
line. `--repair` does that check alone, and never makes a file where fstab names none.

`sherlockos-swapfile.service` runs `sherlockos-swapfile --repair` at each start, between the mount
of `/swap` and the swap unit of the file, which wants it through a drop-in
(`swap-swapfile.swap.d/50-sherlockos-swapfile.conf`): it exists only when fstab names the file, so
a system without one never runs it. The migration `0019-swapfile` does the same at once on a
system updated (`docs/updates.md`). The migration `0016-swap` mounts `/swap` before making the
file whenever fstab's line of `@swap` is there and `/swap` is not mounted, also on a run again,
where it used to find `/swap` unmounted and make no file.

The disk of this page has `@swap` and its fstab line, but no swap file: it is built from folders,
not on a mounted btrfs. The installer makes it for the machine.

The user changes zram in `/etc/systemd/zram-generator.conf`, which replaces SherlockOS's (an
empty one turns zram off), or with a file of `/etc/systemd/zram-generator.conf.d`; the kernel's
settings in a file of `/etc/sysctl.d` named `60-sherlockos-zram.conf`. The swap file is turned off
by removing its line from `/etc/fstab`, then the file. Control Room's « À propos » shows the
memory and the « Mémoire d'échange »: zram, the file, a partition, each with its size.

The boot marker checks it on an installed system: `/dev/zram0` on at priority 100, the swap file
on at priority 10 when fstab lists it, `vm.swappiness` at 180; its line `sherlockos: swap` lists
what is on (`docs/boot-tests.md`).

## No serial console (lot S-31c)

The command line names no console: the kernel writes on the screen, its default. Until lot S-31c
it held `console=tty0 console=ttyS0,115200`, for the bench; with the serial one, systemd started
a login prompt on `ttyS0` (`serial-getty@ttyS0`), which failed and started again for ever on a
machine without that port, as the author's laptop. The bench needs no serial console: the boot
marker writes its lines on the port itself, and GRUB's menu has its own serial terminal, used
when the machine has a port (`docs/boot-theme.md`). The kernel's own messages are therefore no
longer in the bench's serial log.

The migration `0004-serial-console` (`docs/updates.md`) takes both consoles out of the line of a
system installed before, when it holds `console=ttyS0,115200`, then writes the boot menu again
with `sherlockos-grub-config`. The boot marker fails an installed system whose command line names
a serial console.

## Rollback: the default subvolume (lot S-11c)

`snapper rollback` makes a writable copy of a snapshot and sets it as the **default** subvolume of
btrfs. For that to boot, nothing names `@`: `/` is mounted without `subvol=` in `/etc/fstab`, and
the kernel's command line (`/etc/kernel/cmdline`: `rw`, above) has no `rootflags=subvol=`,
so the kernel mounts the default subvolume. GRUB (upstream, as Arch builds it) cannot follow the
default subvolume by itself; its menu, on the EFI partition, names the default subvolume's path
for the kernels, so that a kernel always comes with its own modules. `sherlockos-grub-config`
(package `sherlockos-boot`) writes that menu from `/usr/share/sherlockos/grub.cfg.in`, for the
subvolume `btrfs subvolume get-default /` gives: **run it after `snapper rollback`, before the
reboot** (the update service does). `build.sh` runs the same script for `@`; `grub-mkconfig` is
not used, it cannot probe a folder in a container. grub-btrfs writes its snapshot entries beside
the menu (`/efi/grub/grub-btrfs.cfg`).

## GRUB after an update (lot S-25)

The EFI binaries and the modules on the partition come from the `grub` package at the time they
were written: pacman updates `/usr/lib/grub`, never the EFI partition. `sherlockos-boot` adds a
pacman hook, `90-sherlockos-grub.hook`, which runs `sherlockos-grub-install` after each
transaction that installs or upgrades `grub` or `sherlockos-boot`:

1. it finds what the installer wrote: the firmware's entry (`EFI/SherlockOS/grubx64.efi`), the
   fallback path (`EFI/BOOT/BOOTX64.EFI`), but never the fallback path of a system installed
   beside Windows, which is Windows' (the installer's mark `/etc/sherlockos/grub-not-fallback`);
   nothing on a system without them (an image being built);
2. it copies them into `/var/lib/sherlockos/grub-backup`;
3. it runs `grub-install` with the installer's options (`--target=x86_64-efi
   --efi-directory=/efi --boot-directory=/efi --bootloader-id=SherlockOS`, then `--removable`):
   the modules and the menu in `/efi/grub`, where a rollback leaves them; the firmware's entry is
   written only when it is missing and the variables can be written;
4. it writes the menu again with `sherlockos-grub-config`;
5. it checks the binaries, that the modules are those of the package, and the menu with
   `grub-script-check`. Anything that fails puts the copy back: the partition keeps the GRUB of
   before, which still boots the kernels of before, and the hook's error shows in pacman's output.

`distro/packages/sherlockos/boot/tests/test-grub-install.sh` (`just test-update`) runs it with
`grub-install` stood in for. The upgrade test (`docs/updates.md`) checks on a real update that the
modules on the partition are those of the `grub` installed.

## The test

The boot marker (`docs/image.md`) checks more on a btrfs root: that `/` is the `@` subvolume and
`@` the default one, that neither the command line nor `/etc/fstab` names a subvolume for `/`,
that the command line names no serial console,
that `sherlockos-grub-config` writes exactly the menu of `/efi/grub/grub.cfg`, that snapper takes
a snapshot, that grub-btrfs then writes its entries (`/efi/grub/grub-btrfs.cfg`), that pacman
reads `[sherlockos]` before `[core]`, that the timer of the updates runs and that
`sherlockos-update check` answers (`docs/updates.md`).
`BOOT-OK` only comes when all of them pass, and the kernel's release is written before it, so that
the log says which kernel booted.

The CI job `image` (`.github/workflows/ci-distro.yml`, after `packages`) builds the disk and boots
it twice, before it builds the install key that carries the disk's system (one build of the disk
for both since lot Q-94): through GRUB, whose default entry starts `linux`, with a network card,
which then sleeps and wakes up (`docs/laptop.md`); then `linux-lts` started by QEMU with
the command line of the « Démarrage de secours » entry. The menu itself is not driven in the
bench: choosing its second entry is tried on the author's machine. The serial logs and the
screenshots are in the `disk-boot` artifact, kept 3 days; the disk is not uploaded.

## Not done yet

- The other systems, tried on a real machine (`docs/boot-theme.md`).
- A real `snapper rollback` then a reboot: the bench boots once; tried by the lot of the updates.
