# The kernel set

ADR 0042: the kernels of SherlockOS, their NVIDIA modules and NVIDIA's libraries move together,
as one set carried by our `[sherlockos]` repository, and reach users only once the images booted
with them (lot J-10). No machine ever builds a module: there is no DKMS on SherlockOS.

## What is in it

`distro/kernels/set` holds four versions, as pacman writes them:

| Line | Packages |
| --- | --- |
| `linux=` | Arch's `linux` and `linux-headers`, copied unchanged |
| `linux_lts=` | Arch's `linux-lts` and `linux-lts-headers`, copied unchanged |
| `nvidia=` | Arch's `nvidia-utils`, `opencl-nvidia`, `lib32-nvidia-utils`, `lib32-opencl-nvidia`, copied unchanged; our `nvidia-open` and `nvidia-open-lts`, built for the two kernels above |
| `broadcom_wl=` | Our `broadcom-wl` and `broadcom-wl-lts`, Broadcom's Wi-Fi driver `wl` built for the two kernels above from Arch's `broadcom-wl-dkms` at that version (lot S-32, `docs/hardware.md`) |

The set also carries the sandboxes' guest kernel (lot L-40, `docs/sandboxes.md`): `libkrunfw5`,
the Linux kernel libkrun boots each microVM with, as a library, and the `libkrun1` that loads it,
both built from their authors' sources at the versions and checksums of their recipes
(`distro/packages/libkrunfw5`, `distro/packages/libkrun1`), not of `set`. `libkrun1` depends on the
exact `libkrunfw5` (`libkrunfw5=5.6.4`) and its `check()` refuses a build that loads another
libkrunfw ABI; `libkrunfw5` replaces Arch's `libkrunfw` on installed systems, and `libkrun1` our former
`libkrun` (lot L-44). Both keep Arch's
names, so Arch's `krun` takes ours by the order of the repositories, as `linux` does. They move
together, in a pull request of their own, which the CI's `sandbox-vm` boots (`docs/ci.md`).
`build.sh --microvm` builds this pair alone, for that job.

The Arch packages come from `https://archive.archlinux.org/packages/`, which keeps every version,
with their signature: `build.sh` checks each against Arch's keyring and keeps it beside the
package in `distro/output/kernels/`. In the repository, like every package of `[sherlockos]`, they
are signed by the project's key on `main` (`distro/packages/sign.sh`): `publish.sh` publishes
nothing else, and an installed system checks them as it checks ours. The `lib32-*` packages are
carried for when `[multilib]` is enabled (S-16); the images do not install them yet.

Our modules (`distro/packages/nvidia-open/PKGBUILD`) are built as Arch builds its own: `dkms
build` on NVIDIA's sources (Arch's `nvidia-open-dkms` at the same version), against the headers
of each kernel, in the build container. Each package depends on the **exact** version of its
kernel and of `nvidia-utils`. Their version is NVIDIA's followed by both kernels'
(`620.73.04_7.3.6.arch1.1_6.18.65.1-1`, lot S-33): when a kernel moves alone, the module built for
it is still a newer package, which pacman installs with the kernel. With NVIDIA's version alone,
it had the number of the one installed: pacman did not take it, and the installed module's
dependency on the old kernel refused the new one. `distro/kernels/tests/test-versions.sh` (`just test-update`) checks with pacman's `vercmp`
that each line of the set moving gives a newer version. They carry no epoch (Arch's
`nvidia-open-lts` has one): the CI's artifacts and GitHub's release assets refuse a colon in a
file's name, and ours win by the order of the repositories anyway.

`distro/packages/broadcom-wl/PKGBUILD` builds the same way, from Broadcom's sources as Arch patches
them for its kernels. Its version is Broadcom's followed by both kernels'
(`6.30.223.271_7.3.6.arch1.1_6.18.65.1-50`): a kernel that moves alone gives a newer package,
built for it. `broadcom-wl` carries the list of the drivers it keeps out
(`/usr/lib/modprobe.d/broadcom-wl.conf`); only the machines whose card needs it get it.

### Reproducible modules (lot S-39)

The same set must build the same modules: the publication (`docs/publishing.md`, S-37) keeps the
published package only when the one built installs the same files, and a module that changed
under the same version would never reach installed systems. NVIDIA's did; Broadcom's did not: its
sources print the date and time of their build (`wl0: Dec  1 2026 04:45:16 version …`, GCC's
`__DATE__` and `__TIME__`), and makepkg's `SOURCE_DATE_EPOCH` defaulted to the moment of the
build. Two builds of the same set (releases `repo-2026.12.01-5` and `-6`) differed by that time
in `.rodata` (4 bytes) and the 20 bytes of the build ID that hashes the module, nothing else, in
`wl.ko` for both kernels: no signature (dkms signs nothing without a key, and none is given),
same paths (`--dkmstree` in the recipe's own folder), same `zstd -19`.

`distro/kernels/build.sh` now gives `SOURCE_DATE_EPOCH` to both recipes: the newest `builddate`
of the Arch packages the modules are built from (both kernels' headers, `nvidia-open-dkms`,
`broadcom-wl-dkms`), which only moves with the set. GCC takes `__DATE__` and `__TIME__` from it,
and makepkg, given it, also sets every file's date to it. `broadcom-wl`'s `build()` refuses a
module whose date and time are not those of `SOURCE_DATE_EPOCH`, so that a dkms or a compiler
that stops passing it on fails the build instead of the publication. The first build after this
change still differs once from the module published (its date moves to the set's).

## Which machine gets what

| System | Kernels | NVIDIA modules and libraries |
| --- | --- | --- |
| The install key | `linux`, from the set | None: the key never loads NVIDIA's driver; the installer downloads the modules with the system when the card is there (ADR 0055) |
| An installed system, any machine | Both, from the set | None |
| An installed system with an NVIDIA graphics card | Both, from the set | `nvidia-open` and `nvidia-open-lts`, which bring `nvidia-utils`: installed by the installer from the key, or proposed in the session (`docs/hardware.md`) |

The system image the installer writes (`docs/disk.md`) has no NVIDIA package: a machine with AMD
or Intel graphics alone never gets one. `sherlockos-hardware-packages` names the modules when the
machine has a PCI device of NVIDIA (vendor `10de`) of the display class (`03`): the installer
installs them from the key, at the versions of the set its system has (lot S-23b).

## Why Arch's kernel never gets ahead

1. `[sherlockos]` comes before `[core]` and `[extra]` in `pacman.conf`, and pacman takes a package
   from the first repository that has it, whatever its version further down: while our repository
   carries `linux`, `pacman -Syu` keeps ours, even when Arch's is newer.
2. `nvidia-open` depends on `linux=<version of the set>`: a different `linux`, installed by hand
   from `[core]` or with `pacman -U`, breaks that dependency, and pacman refuses the transaction.
3. On a system with the modules, `sherlockos-update` holds the whole update back when a kernel
   would arrive without the module built for it (`docs/updates.md`, status 20); on a system
   without them, the kernels move alone, with the set.

## Commands

| Command | What it does |
| --- | --- |
| `just kernels` | Downloads and checks the set, builds the modules: `distro/output/kernels/` |
| `just image`, `just disk` | Add the set to `distro/output/repo` (`distro/kernels/merge.sh`), then build; nothing to add when the repository has it already |

`merge.sh` refuses a repository signed already: `repo-add` would drop the signature of its
database. The set goes in first, then `sign.sh` signs everything.

## The test before publication

In the CI (`.github/workflows/ci-distro.yml`), the job `kernels` builds the set beside `packages`;
the job `repository` adds it to our packages and, on `main`, signs them all; the job `image`
builds the disk and the install key from that repository and boots them: the disk with `linux`
through GRUB and with `linux-lts`, started by QEMU with the command line of « Démarrage de
secours ». The modules are tried on the disk's NVIDIA variant (`distro/output/disk/sherlockos-nvidia.img`,
written by `distro/disk/build.sh`: the same disk with `nvidia-open` and `nvidia-open-lts`
installed, as a machine with an NVIDIA card gets them, and `/etc/sherlockos/nvidia-test-variant`,
which tells the boot marker that these packages without an NVIDIA card are on purpose and that the
running kernel's module must be there), booted the same two ways; the reference
disk and the install key carry none (ADR 0055: the key never loads NVIDIA's driver). On each boot
of the variant, the boot marker (`docs/image.md`) checks that the version magic of `nvidia` is the
running kernel's, loads it with `modprobe`, and reads the kernel's log:

- `Invalid module format`, `Unknown symbol` or `disagrees about version`: the module was built for
  another kernel, no `BOOT-OK`;
- `nvidia: loading out-of-tree module` or a line of `NVRM`: the kernel accepted the module. In
  QEMU, without an NVIDIA card, its start then stops at "No NVIDIA GPU found", which is expected.

It also checks that `sherlockos-hardware-packages` does not propose the modules to the virtual
machine, which has no NVIDIA card. The job `publish` publishes the repository only once every boot,
the installation and the upgrade test passed (`docs/publishing.md`). The real start of the module
on a card is not tried by the CI.

## The next kernel

Since lot K-05 the workflow `Kernel mainline` (`.github/workflows/kernel-mainline.yml`) builds our
out-of-tree modules against Linus's latest kernel every Monday at 07:13 UTC, and by hand: weeks
before Arch's `linux` takes a new major version, it shows whether NVIDIA's and Broadcom's sources
still build for it. It is never a required check and publishes nothing.

1. It reads kernel.org's `releases.json`: the `mainline` entry is the latest release candidate
   (`7.4-rc7` on 13 December 2026), or the latest release during a merge window.
2. `.github/watch/kernel-mainline.sh`, in the Arch container, downloads from the archive and
   checks against Arch's keyring `linux-headers`, `nvidia-utils`, `nvidia-open-dkms` and
   `broadcom-wl-dkms` at the versions of `distro/kernels/set`; it takes the configuration of the
   set's `linux` from its headers (`build/.config`), unpacks the release candidate's tarball
   (git.kernel.org's archive of the tag, which kernel.org does not sign: nothing built from it
   leaves the container), runs `make olddefconfig` (the new options at their defaults) and
   `make modules_prepare`.
3. It runs `dkms build` for `nvidia/<version>` and `broadcom-wl/<version>` against that tree, as
   `build.sh` does for the set's kernels, and fails when either does not build or gives no module.

What it catches: a change of the kernel's interfaces that NVIDIA's or Broadcom's sources (Arch's
patches included) do not follow yet, the usual breakage of a new kernel. What it does not: the
kernel itself is not built, so it has no `Module.symvers`. The script writes one from the
sources (every `EXPORT_SYMBOL*` of the tree, without CRCs): NVIDIA's `conftest.sh` chooses by it
which functions to call (`timer_delete_sync` rather than the removed `del_timer_sync`), and
without it the module failed on functions the release candidate still has. That list also holds
symbols of code the configuration leaves out, so modpost only warns (`KBUILD_MODPOST_WARN=1`)
about a symbol the module uses and the kernel no longer exports. Nothing is loaded or booted; that is the set's
own pull request's job (« Moving the set », below).

A scheduled or manual run that fails opens one issue, « Noyau mainline : nos modules ne se
construisent plus », or updates the open one; a later run that passes comments on it. A pull
request that changes the workflow or its script runs the job, without touching the issue.

When it fails: the module's log is in the job (`::group::dkms build …`). The fix is a newer
NVIDIA driver, or a patch in Arch's `nvidia-open-dkms` or `broadcom-wl-dkms`; until Arch has it,
the set's pull request opened by `Kernel watch` for the new kernel stays red (its job `kernels`)
and the set keeps the kernel it has. A patch of ours to the recipes is a lot of its own.

## Moving the set

Since lot K-04 the set follows Arch by itself, up to the merge:

1. The workflow `Kernel watch` (`.github/workflows/kernel-watch.yml`) runs every day at 05:37 UTC,
   and by hand. `.github/watch/kernel-watch.py check --write` reads Arch's current `core`,
   `extra` and `multilib` databases (`geo.mirror.pkgbuild.com`) and moves a line of
   `distro/kernels/set` only when:
   - every package `build.sh` downloads for it is at the same version in Arch: `linux` and
     `linux-headers`; `linux-lts` and `linux-lts-headers`; `nvidia-utils`, `opencl-nvidia`,
     `lib32-nvidia-utils`, `lib32-opencl-nvidia` and `nvidia-open-dkms`; `broadcom-wl-dkms`. A
     line half-way through Arch's own update waits;
   - that version is newer than ours by pacman's rules (never back) and has no epoch;
   - the Arch Linux Archive already keeps each of those files and its signature, where `build.sh`
     downloads them from.
2. When a line moves, it pushes the branch `auto/kernel-set` and opens one pull request, « K-04:
   the kernel set moves: … », with the comparison in its text; the next runs replace it while it
   is open, and leave it alone when it carries the same set already (its CI does not run again
   each day). It then starts `ci-rust.yml`, `ci-boot.yml` and `ci-distro.yml` on the branch: a
   pull request opened with the CI's own token starts none. The repository's setting « Allow
   GitHub Actions to create and approve pull requests » is off today (the weekly `Arch snapshot`
   fails on it too, since 30 November): GitHub then refuses the pull request, and the workflow
   keeps one issue, « Noyaux : la mise à jour attend sa pull request », with the link that opens
   it from the branch (lot K-04b). A pull request opened by a person runs the CI by itself.
3. CI distro builds our `nvidia-open`, `nvidia-open-lts`, `broadcom-wl` and `broadcom-wl-lts`
   for the new kernels (`kernels`), boots the disk and its NVIDIA variant with each kernel, the
   key, the installation and the upgrade (`image`, `install`, `upgrade`).
4. **The merge stays a person's**, once `verify`, `checks`, `test-boot` and CI distro's jobs are
   green: the repository has no auto-merge (`allow_auto_merge` is off), and a merge by the
   workflow's token would start no workflow on `main`, so `publish` would never run. A red
   `kernels` usually means that NVIDIA's or Broadcom's sources do not build for the new kernel
   yet (Arch then holds `nvidia-open-dkms` back, or patches it): the pull request stays open
   until Arch moves again.

By hand, the same: `python3 -I .github/watch/kernel-watch.py check` prints the comparison,
`--write` changes the file. Its self-test (`--self-test`, offline: the decisions, the file's
comments kept, a whole check against a mirror and an archive by `file://`) runs on every pull
request that changes it. pacman's version comparison and the reading of a database are those of
`arch-watch.py` (`docs/ci.md`).

The pinned date of `distro/arch/snapshot` moves apart: everything else follows the date, the set
only follows this file. When the date moves past a newer `linux` than the set's, systems installed
before the set reached them may keep that newer kernel (pacman does not go back by itself) until
the set catches up: move the set with the date.
