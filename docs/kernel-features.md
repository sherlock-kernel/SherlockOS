# What the kernel brings, and what SherlockOS does with it

Lot K-01, 15 December 2026. SherlockOS runs Arch's `linux` and `linux-lts` unchanged (ADR 0042,
`docs/kernels.md`). On that date the set pins `linux` 7.3.6.arch1-1 and `linux-lts` 6.18.65-1.
Arch's `[core]` had 7.3.8.arch1-1 and 6.18.68-1, and kernel.org had 7.3.9 stable and 7.4-rc7
(13 December). This page goes through the features of Linux 7.0 to 7.3 (and 6.14 to 6.19 where
they matter) for a desktop, a laptop and games. For each one it records:

- whether Arch's configuration enables it: `config.x86_64` of `linux` 7.3.8.arch1-1 and of
  `linux-lts` 6.18.65-1, from Arch's GitLab;
- whether SherlockOS uses it;
- what to do about it.

The sources are kernelnewbies.org's pages for each version, LWN's and Phoronix's summaries, the
kernel's own files at kernel.org (`drivers/misc/ntsync.c` at v7.3.6, `net/bluetooth/mgmt.c` at
v7.3), and the projects' sources and release notes (Wine, Proton, GE-Proton, scx, BlueZ).
"Used" means the code or the packages of this repository use it, not that it was measured on
hardware.

## The table

| Feature | Kernel | In Arch's config | Used by SherlockOS | Action |
| --- | --- | --- | --- | --- |
| NTSYNC, `/dev/ntsync` (Windows' synchronization objects for Wine) | 6.14 (fixes in 7.2, 7.3) | `CONFIG_NTSYNC=m`, both kernels | Partly. Wine 11, Proton 11 and GE-Proton 10-10+ use it on their own, but nothing loaded the module: no alias, no udev or systemd rule | **K-02**: loaded at each boot by `sherlockos-base`; `options:no-sync` also turns it off; boot test |
| sched_ext, BPF schedulers | 6.12; deadline server 7.0, sub-schedulers 7.1 to 7.3 | `SCHED_CLASS_EXT=y`, both | Yes: `scx_lavd` (scx 1.1.5) in game mode only (`docs/game-scheduler.md`), in its default `--autopilot` mode | None now. `--autopower` (follows power-profiles-daemon) or `--performance` in game mode only once J-17 has measured them |
| amd-pstate EPP (active mode); raw EPP and CPPC priority 7.1; per-core "dynamic" EPP 7.3 | 7.1, 7.3 | `X86_AMD_PSTATE=y`, default mode 3 (active) | Partly: power-profiles-daemon 0.30 sets EPP and `platform_profile` (Control Room's « Énergie », the bar, game mode's performance) | None. 7.3's "dynamic" EPP is a value power-profiles-daemon does not write; left to PPD |
| `platform_profile` class, several handlers | 6.14 | `ACPI_PLATFORM_PROFILE=y` | Yes: read by Control Room's fans page, followed by PPD and `asus-wmi` | None |
| s2idle fixes (AMD PMC, Microsoft `_DSM` "display on") | 6.19, 7.0, 7.2 | Yes | Yes, through logind (`docs/laptop.md`); a sleep and wake checked in the CI | None: inherited |
| Hibernation: compression threads 6.19, faster swap allocator 7.1 | 6.19, 7.1 | `HIBERNATION=y`, lzo | No: not offered; zram cannot hold an image and the swap file may be smaller than memory (ADR 0071) | None (ADR 0071) |
| zswap, on by default | long-standing | `ZSWAP_DEFAULT_ON=y`, zstd, both | It was on in front of zram (S-40), which Arch's wiki says to avoid | **K-03**: off before zram's swap comes on, kept on without zram; boot test |
| zram: recompression, writeback, compressed writeback 7.0 | 6.x, 7.0 | `ZRAM_MULTI_COMP=y`, `ZRAM_WRITEBACK=y` | Partly: one zstd device, no recompression, no writeback | None now. Writeback needs a block device (a loop device over the swap file); not worth it beside the swap file |
| Swap tables, phases II to IV | 7.0 to 7.2 | Built in | Yes, with zram and the swap file | None: inherited |
| MGLRU | 6.1; protection of executable pages 7.3 | `LRU_GEN=y`, `LRU_GEN_ENABLED=y` | Yes | None |
| btrfs: large folios by default 7.2, faster fsync 7.3; v1 free-space cache removed in 7.4 | 7.2 to 7.4 | `BTRFS_FS=y` | Yes: `compress=zstd:3`, free-space tree (mkfs's default), snapper | Ready for 7.4: no v1 cache. A monthly scrub is **planned** (K-10) |
| io_uring additions (BPF filters 7.0, zero-copy receive, DMA-BUF to NVMe 7.4) | 7.0 to 7.4 | `IO_URING=y` and the rest | No: nothing of ours uses io_uring (Steam and Wine use what they use) | None |
| amdgpu: dmem cgroup VRAM protection 7.3; HDMI 2.1 FRL, HDMI VRR and ALLM by default in 7.4 | 7.3, 7.4 | `DRM_AMDGPU=m` | Inherited by the driver | None for the kernel. Using VRR is the compositor's (K-07) |
| DRM color pipeline (per-plane color operations, HDR) | 6.19; more operations in 7.3, 7.4 | Built in | No: the compositor composes in sRGB, no HDR output | **Planned** (K-06, below) |
| Async page flips (tearing) and VRR properties | 6.15, 6.16 | Built in | No: no `wp_tearing_control_v1`, no adaptive sync (`output_management.rs` leaves it out) | **Planned** (K-07, with J-11) |
| DRM panic screen with a QR code | 6.12; i915/xe 6.17 | `linux`: `DRM_PANIC_SCREEN="qr_code"` (Arch's `panic.archlinux.org`); `linux-lts`: `"kmsg"` | Yes, as Arch sets it: no change of ours | None. The QR code points to Arch's panic page, which is right for Arch's kernel |
| Nova (NVIDIA's driver in Rust) | bring-up, 7.0 to 7.4 | `NOVA_CORE`, `DRM_NOVA` not set | No: NVIDIA cards use our `nvidia-open`; cards before Turing use nouveau | None: not usable yet |
| nouveau: GSP, NVDEC for NVK 7.3 | 7.3 | `DRM_NOUVEAU=m` | Yes, for NVIDIA cards before Turing (S-32) | None |
| HID-BPF, and the fixes shipped in the kernel tree | 6.11; fixes in 6.15, 6.19, 7.1 | `HID_BPF=y` | Inherited: the in-tree fixes load by themselves; `udev-hid-bpf` is not shipped | None |
| Game controller drivers (Legion Go 7.1, 2026 Steam Controller and MSI Claw 7.3, Switch 2 controller 7.4) | 7.1 to 7.4 | Modules | Inherited | None |
| Landlock, ABI 11 in 7.3 (12 in 7.4) | 7.x | `SECURITY_LANDLOCK=y`, in `LSM=` | No: Sherlock's servers are confined by path checks (ADR 0033) and its sandboxes by bubblewrap (ADR 0061) | **Planned** (K-09): Landlock for sherlockd's files server, as ADR 0033 foresaw |
| pidfd (`PIDFD_INFO_EXIT` 6.15, `CLONE_PIDFD_AUTOKILL` 7.1) | 6.15, 7.1 | Built in | Partly: the launcher pins its other instance with `pidfd_open` and `pidfd_send_signal` | None |
| mseal of the system mappings | 6.15 | `MSEAL_SYSTEM_MAPPINGS` not set | No | None: Arch's choice (it breaks CRIU, rr, gVisor); not ours to change in an unchanged kernel |
| Yama `ptrace_scope` | no change in 7.x | `SECURITY_YAMA=y`, default 1 | Being changed: scope 0 with the private programs made non-dumpable (Q-293, #1173, ADR 0023 amended) | None here: no kernel feature replaces it; Q-293 has it |
| Bluetooth LE Audio (ISO sockets) | ISO still behind an experimental flag in 7.3 | `BT_LE=y` | No: BlueZ 5.88's LE Audio profiles need `Experimental = true` and the ISO kernel feature in `KernelExperimental` | **Planned** (K-08), with the earbuds' lots (EB) |
| Cache-aware scheduling (LLC), 7.2; cgroup scheduling rework 7.3 | 7.2, 7.3 | Default | Inherited | None |
| Preemption: full or lazy only (7.0) | 7.0 | `PREEMPT=y`, `PREEMPT_DYNAMIC=y` | Inherited (full) | None |

## What was done

- **K-02, NTSYNC** (`docs/games.md`, « NTSYNC »). Arch builds `ntsync` as a module, and nothing
  loads it: its minor is dynamic and it has no `devname:` alias. As a result, `/dev/ntsync` never
  existed, and every Proton fell back to fsync. `sherlockos-base` now loads the module at each
  boot. The driver makes the device `0666` itself.
- **K-03, zswap off in front of zram** (`docs/disk.md`). Arch's kernels turn zswap on by
  default. In front of zram, zswap caught pages before they reached zram and compressed them a
  second time.
- **K-04, the set follows Arch** (`docs/kernels.md`, « Moving the set »). A daily pull request
  moves `distro/kernels/set` when Arch moves. The CI then builds the modules for the new kernels
  and boots them.
- **K-05, the next kernel tried early** (`docs/kernels.md`, « The next kernel »). Every week our
  NVIDIA and Broadcom modules are built against Linus's latest release candidate.

## Planned, with a short design note

- **K-06, HDR and colour management in the compositor.** The kernel side has been ready since
  6.19: the plane `COLOR_PIPELINE` property, behind `DRM_CLIENT_CAP_PLANE_COLOR_PIPELINE`, on
  amdgpu DCN3+ and Intel. The work is ours to do:
  - the Wayland `wp_color_management_v1` protocol, so that clients can describe their surfaces;
  - an output in BT.2020/PQ with `HDR_OUTPUT_METADATA` when the screen's EDID says it supports
    it, and composition in linear light;
  - either the planes' pipelines or a shader pass, falling back to SDR when neither is available.

  It is gated on a screen to test with. No CI bench has HDR, so nothing will be called supported
  before it has been seen on a real screen.
- **K-07, VRR and tearing for games (with J-11).**
  - Set the connector's `VRR_ENABLED` for a fullscreen game when `vrr_capable` is 1.
  - Offer `wp_tearing_control_v1`, and use atomic async page flips when the game asks for them.
  - Add adaptive sync (version 4) to `output_management`.
  - Amdgpu's 7.4 enables HDMI VRR by default, which widens the set of screens this works on.
- **K-08, LE Audio earbuds.** In BlueZ 5.88, turn on `Experimental` and the kernel's ISO socket
  feature, then check on real LE Audio earbuds that WirePlumber's `bap_sink` and `bap_source`
  appear and that classic A2DP and HFP pairing is unchanged. To be coordinated with the earbuds'
  lots: it changes Bluetooth for every device.
- **K-09, Landlock for Sherlock's servers.** Confine sherlockd's files server to the folders the
  user allowed (ADR 0033's "sandbox for the servers"), using ABI 11's
  `LANDLOCK_RESTRICT_SELF_NO_NEW_PRIVS`. The path checks stay as a second line of defence.
- **K-10, a monthly btrfs scrub.** Enable `btrfs-scrub@-.timer` (from `btrfs-progs`) on an
  installed system, so that silent corruption is found while snapshots still hold a good copy.
  Since 6.19 a scrub no longer blocks suspend. It still costs one full read of the disk a month,
  so it should run on mains power only.

## Ready for 7.4

On 15 December 2026, 7.4 is at rc7 (13 December). Linus said rc7 is "on track", which points to a
final release on 20 December. Arch puts a new major kernel in `core-testing` first, then in
`core`. In SherlockOS nothing assumes 7.3:

- `distro/kernels/tests/test-versions.sh` already checks that `7.3.9.arch1-1` to
  `7.4.arch1-1` gives a newer module package.
- Nothing in the repository names the 7.3 series outside the set and the examples of the tests
  and the docs.
- The free-space cache v1 that 7.4 removes is not used: mkfs makes the free-space tree.
- The daily Kernel watch (K-04) opens the set's pull request once Arch's `[core]` and the archive
  have 7.4. Its `kernels` job then shows whether NVIDIA 620.85.02's open modules and
  Broadcom's `wl` build for it, and Kernel mainline (K-05) shows it now against the release
  candidates. If either fails, the set keeps 7.3 until Arch has a driver that builds.
- First result of Kernel mainline against 7.4-rc7 (its pull request, 15 December): Arch's
  `broadcom-wl-dkms` 6.30.223.271-50 does **not** build (`ndo_do_ioctl` is gone from
  `net_device_ops`, and cfg80211's key operations now take an `enum nl80211_key_type`). Unless
  Arch patches it first, the set's pull request for 7.4 will fail its `kernels` job on `wl` alone
  and hold back the kernel and NVIDIA's modules with it: K-11. NVIDIA 620.73.04's first failure
  (`del_timer_sync`) came from the job's missing `Module.symvers`, since fixed. Its next run
  against 7.4-rc7 builds NVIDIA 620.73.04's five open modules: `wl` alone fails.
