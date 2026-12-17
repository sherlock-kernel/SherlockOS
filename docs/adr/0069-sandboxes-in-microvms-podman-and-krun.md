# ADR 0069: Sandboxes in microVMs: any OCI image, rootless Podman and krun, one service for the Lab and Sherlock

- Status: accepted (2026-12-15, the author's request: « une intégration complète, hyper simple
  d'utilisation »); supersedes ADR 0010, amends ADR 0061
- Date: 2026-12-15
- Lot: L-16 (this ADR), then L-17 to L-20

## Context

The Lab's sandboxes (lot L-12, ADR 0010) are Docker containers labelled
`org.sherlockos.lab.sandbox`: the machine's kernel shared, `NetworkMode none`, no folder, 2 GiB,
512 processes, five images, a « Terminal » button that runs `docker exec`. Sherlock's sandboxes
(lot A-29, ADR 0061) are something else: bubblewrap, a process per command, no image. The author
finds the first « léger et pas complet du tout » and the whole « éclaté », and expected what
Docker's own sandboxes do: a microVM per sandbox, its own kernel, the project folder shared, the
network filtered by a proxy, an AI agent run inside with no risk to the machine.

What a container leaves open, and a sandbox should not:

- **One kernel.** A container's process makes the machine's system calls. A kernel bug reached
  from inside (the kind fixed every month) is the machine's. A file one wants to « try » is
  precisely what one does not trust.
- **Docker's group is root.** The Lab speaks to `/run/docker.sock`; whoever reaches it is root
  on the machine (ADR 0009). A sandbox should need no such right.
- **No shared folder, so no use.** L-14 had to write « no sandbox for a project »: a sandbox
  that cannot see a project cannot build it, nor host an agent working on it.
- **Network all or nothing.** An agent needs its API and the package registries, nothing else.

## The options, as they are on 2026-12-15

Read on their upstreams, on Arch's package database and the AUR the day of this ADR, and tried
on the author's desktop (Ryzen 9 5900X, Linux 7.3, `/dev/kvm` mode 0666 as systemd sets it) in an
Arch container with Arch's own packages, rootful and rootless (below, « Tried »).

| Option | Kernel | KVM | Rootless | Start | Folder | Network | Snapshots | OCI images | On Arch |
| --- | --- | --- | --- | --- | --- | --- | --- | --- | --- |
| Docker Sandboxes (`sbx` 0.56, which replaced Docker Desktop's `docker sandbox`) | Its own, in Docker's own VMM | Required | Yes, user in `kvm` | ~1 s | virtiofs, the workspace at the same path | Everything through a host proxy with a policy | None, no pause, no clone | Only templates derived from `docker/sandbox-templates` | AUR `docker-sbx` (repackaged); proprietary, a Docker login; Linux builds for Ubuntu |
| **krun**: crun built with libkrun (`podman run --runtime krun`) | Its own (libkrunfw's, 6.12) | Required | Yes, with rootless Podman | < 1 s | virtiofs, built in: the container's root and its volumes | TSI (the guest's sockets made by the VMM in the container's network namespace) or passt | None in libkrun; Podman's `commit` of the root (disk), `pause` by the cgroup freezer | Any | `extra`: `krun` (split from `crun` 1.31), `libkrun` 1.19, `libkrunfw`, `podman` 6.2, `passt` |
| Firecracker 1.18 | Its own (to provide) | Required | The binary yes; the jailer and TAP need root | ~125 ms | **None**: block devices only | TAP | Full, diff in preview | Converted to ext4; firecracker-containerd archived | `extra`: `firecracker` |
| Cloud Hypervisor v55 | Its own (to provide) | Required | Yes, TAP aside | 100–200 ms | virtiofs through `virtiofsd` | TAP, vhost-user | pause, snapshot, restore, clone by shared memory | None built in (skopeo, umoci, then a disk) | AUR only; a kernel to build and maintain |
| Kata Containers 4.4 | Its own | Required | No: containerd as root | 0.5–1.5 s | virtiofs | CNI | None | Yes, through containerd or Docker | AUR `kata-all-bin` (one vote, the rest dead); Podman not supported |
| gVisor (runsc) | An application kernel in Go, not a VM | No (systrap) | Yes, with limits: outbound IPv4 only, no published port, no save | ~150 ms | The host's directory through its gofer | Its netstack, passt rootless | Checkpoint as root only | Yes | AUR `gvisor` |
| QEMU's `microvm` | Its own | Optional (TCG, 5–20 times slower) | Yes | ~300 ms | virtiofs | passt, user-mode | savevm | None built in | `extra` |

Docker's sandboxes are the design to follow, not the base: proprietary, tied to Docker's
account and to images of its own, no snapshot, and not in Arch. Firecracker cannot share a
folder, which is the main use. Cloud Hypervisor is the strongest VMM here (true snapshots) but
leaves to us the image to disk conversion, the guest kernel and its updates, and comes from the
AUR. Kata is rootful and dying on Arch. gVisor is not a VM.

### Tried

In an Arch container on the author's machine, with Arch's `podman`, `krun`, `passt` (2026-12-15):

- `podman run --runtime krun alpine uname -r` answers `6.12.115` on a 7.3 host: a VM, its kernel
  libkrunfw's. Under a second from the command to the answer, the image already pulled.
- Rootless (a user with a `subuid` range): the same VM, the network through pasta.
- A folder given with `-v /proj:/projet:ro` is read in the VM; a write there fails.
- `--network none`: only the VM's loopback. A Podman network made `--internal`: no route out
  (`Network unreachable`), and still **a port published on `127.0.0.1` reaches a server in the
  VM** (rootless: Podman's port forwarder enters the network namespace itself).
- `-p 127.0.0.1:18080:8080` reaches a server in the VM: TSI makes the guest's listening socket
  in the container's namespace.
- An internal network plus a second container on it and on the open one: the VM reaches that
  container by its address (not by name: the guest's DNS over UDP did not answer through TSI
  there), and nothing else.
- **`podman exec` is refused** by krun (« the handler does not support exec »): `exec` would run
  in the container's namespaces on the host, outside the VM, so crun refuses it. A shell in the
  VM needs a program of ours in it (below).
- A static binary given read only at `/.sherlockos/guest` and made the entrypoint runs in an
  Alpine VM (musl) and answers on its port; `podman commit` makes an image of the VM's root.
- Not tried there: `pause` (the nested container had no cgroup to freeze), the start of a large
  image, a GPU.

## Decision

**The sandboxes are microVMs started by rootless Podman with the `krun` runtime, from any OCI
image, driven by one engine of ours, `sandbox-engine`, through one command, `sherlockos-sandbox`,
for the Lab, the desktop and Sherlock.** Docker stays the engine of the Lab's containers and of
Compose (ADR 0009); it no longer makes sandboxes.

Why this one:

1. **All in Arch's `extra`**: `podman`, `krun` (and through it `crun`, `libkrun`, `libkrunfw`),
   `passt`, `netavark`, `aardvark-dns`. Updated with the system, nothing to build, no kernel of
   ours to maintain: libkrunfw's is Arch's package. The Development module (ADR 0060) depends on
   them; nothing is added to the base. *Amended by lot L-40*: Arch's archive at our date paired
   libkrun 1.19.8 with libkrunfw 6, the ABI of libkrun 2, and no sandbox started; `libkrun` and
   `libkrunfw5` are now ours, built in the kernel set and pinned together (`docs/sandboxes.md`).
2. **Any image is a sandbox.** krun is an OCI runtime: Podman pulls, stores, layers and commits
   images as it does for containers. `docker.io/library/python:3-slim`, a private registry's,
   one built locally: all the same.
3. **Rootless.** Podman runs as the user, `/dev/kvm` is open to everyone on Arch (systemd's
   `0666`), the `subuid` range is given by `useradd` (Arch's `login.defs`). No group that is
   root, no daemon as root, no polkit rule to run a sandbox.
4. **Two walls.** The VM (its own kernel), and around the VMM the rootless container's
   namespaces, seccomp and cgroup: a guest that broke libkrun would still be a process of the
   user's in a user namespace, seeing only the sandbox's root and its volumes. libkrun's own
   README asks for that second wall: its virtio-fs alone does not stop a guest from reaching
   the host's other files.
5. **Fast enough to throw away**: under a second, the first pull aside.

What krun does not give, and how the engine does it instead:

| Need | How |
| --- | --- |
| A shell, a command, an exit code | `sherlockos-sandbox-guest`, a static program of ours (no libc of the image needed: Alpine's musl, Debian's glibc), given read only at `/.sherlockos/guest` and made the sandbox's entrypoint. In the VM it serves commands, with or without a terminal, on a port published on `127.0.0.1` only, behind a random key of the sandbox |
| Snapshots | Disk snapshots: `podman commit` of the sandbox's root to `localhost/sherlockos-sandbox/<name>:<snapshot>`, the VM paused meanwhile. Restoring makes the sandbox again from that image: the files come back, the memory does not (the VM starts again) |
| « Figer » | `podman pause`: the cgroup freezer stops the VMM, its vCPUs with it; the memory stays held |
| Disk limit | Not enforceable rootless on overlay: the engine reads each sandbox's size (`podman ps --size`) and stops one over its limit, said as « Disque plein ». A soft limit, written as such |

### Without KVM

`/dev/kvm` missing or closed (a VM without nested virtualisation, a BIOS without SVM or VT-x),
or `krun` not installed: the engine makes the same sandbox with `crun`, a rootless container,
and **says so everywhere it shows a sandbox**: « Isolation réduite. Cet ordinateur n'offre pas
KVM, le bac à sable partage donc le noyau du système. » The CLI prints it
on `create`, `ls` has a column, Sherlock's tools say it in their result. gVisor would be a better
fallback; it is in the AUR only, so it waits (« What would change our mind »).

## The sandbox

| Part | What |
| --- | --- |
| Name | 1 to 32 lowercase letters, digits and `-`, a letter first; the container `sbx-<name>` |
| Image | Any OCI reference; the presets name theirs |
| Kernel | libkrunfw's, the VM's own; `crun`'s fallback said |
| CPU, memory | `--cpus`, `--memory`, and krun's `krun.cpus`, `krun.ram_mib`: 2 vCPUs and 2 GiB by default, 16 vCPUs at most (libkrun's bound), 128 MiB at least |
| Disk | 10 GiB by default, the soft limit above |
| Processes | 1024 (`--pids-limit`, the VMM's side) |
| Network | « Coupé » (an internal Podman network of its own: no route out), « Ouvert » (a network of its own with Podman's outbound), « Liste autorisée » (the internal network, plus a proxy of ours on it and on the outbound network: `HTTP_PROXY`, `HTTPS_PROXY` set in the sandbox; the proxy lets through only the domains listed, `CONNECT` for HTTPS without reading it, and logs what it refused). Cut by default |
| Shared folder | None by default. One folder, read only or writable, at `/projet`, chosen by the user: never the home folder itself, nor a folder holding it, nor a place of secrets (`~/.ssh`, `~/.gnupg`, the keyrings, `~/.config`, `~/.local/share`, the browsers' profiles: the files server's list, ADR 0033) |
| Ports | Ports of the sandbox published on `127.0.0.1` (an ephemeral port each), set at creation; « Ouvrir dans le navigateur » opens `http://127.0.0.1:<port>` |
| Lifetime | « Jetable »: deleted when stopped (`--rm`), its network and proxy with it. « Persistant »: kept, stopped and started again, its files kept |
| Snapshots | Named, dated, a note; restored, or cloned into a new sandbox; deleted with the sandbox |
| Privileges | `no-new-privileges`, Podman's default capabilities inside the user namespace (a package manager works), no device but the VM's |

Everything the engine needs to make the sandbox again (its spec) is in a label of the container,
`org.sherlockos.sandbox.spec`, in JSON: no state file of ours to lose or to keep in step.

### Presets

| Preset | Image | Network | Folder | Lifetime |
| --- | --- | --- | --- | --- |
| « Linux vierge » | `docker.io/library/debian:stable-slim` | Cut | None | Throwaway |
| « Python » | `docker.io/library/python:3-slim` | Allow-list: PyPI | Asked | Persistent |
| « Node » | `docker.io/library/node:22-slim` | Allow-list: npm, GitHub | Asked | Persistent |
| « Rust » | `docker.io/library/rust:1-slim` | Allow-list: crates.io, GitHub | Asked | Persistent |
| « Agent IA » | `docker.io/library/node:22` | Allow-list: Anthropic, OpenAI, npm, PyPI, GitHub | The project, writable | Persistent; « Installer Claude Code », « Installer Codex » run `npm install -g` in it |
| « Navigateur jetable » | A browser served on a web page from the VM (below) | Open | None | Throwaway |
| « Tester un fichier suspect » | `docker.io/library/debian:stable-slim` | Cut | None: the file is **copied** into `/suspect`, never shared | Throwaway |

### GUI applications

A window from the VM needs a display channel: libkrun has virtio-gpu with Wayland's
cross-domain context (what muvm does on Asahi), but crun's krun handler does not expose it to an
OCI container, and waypipe needs a socket the VM cannot reach under TSI. Not done in these lots:
the « Navigateur jetable » preset serves its browser as a web page on a published port (an image
that draws Firefox through a VNC in a page), opened in the host's browser. A window badge
(« bac à sable » on the dock and the title bar) waits for a window that can come from a
sandbox; Inquiry's tab of a sandbox is tinted already (lot T-02).

## Sherlock and the Lab: one service

**One engine, one CLI, one list.** The Lab's « Bacs à sable », Evidence's « Ouvrir dans un bac à
sable », the launcher's « Lancer dans un bac à sable » and Sherlock all go through `sandbox-engine`
(the library) or `sherlockos-sandbox` (its command): a sandbox made by one is seen by the others,
with who made it (`org.sherlockos.sandbox.owner`: `lab`, `sherlock`, `cli`).

**Sherlock's tools move onto it when it is there, and keep bubblewrap when it is not.** The
tools of ADR 0061 (`creer_bac`, `executer_dans_bac`, `donner_dossier_bac`, `donner_reseau_bac`,
…) keep their names, levels and consents; `creer_bac` makes a microVM sandbox when the engine
answers « microVM », and a bubblewrap one otherwise (the Development module absent, KVM
missing). Why both:

- bubblewrap is in every system (flatpak's dependency), the engine only with the Development
  module; Sherlock must work on a system without it.
- Without KVM, bubblewrap's sealed sandbox (no network namespace shared, no image, read-only
  `/usr`) is as strong as `crun`'s fallback and lighter.
- With KVM, the microVM is the stronger wall for what a hidden instruction might make Sherlock
  run, and an agent's commands get the project's real tools (its image), not the host's.

Sherlock also gets to work in the user's sandboxes: listing them, and running a command in one
the user names, an action asked each time (the consent broker, ADR 0031), shown whole.
Done in lot L-32: `lister_bacs_labo` and `executer_dans_bac_labo` of Sherlock's sandboxes
server (`docs/sherlockd.md`). Lot L-34 gave the engine ADR 0061's guarantees (a writable folder's `.git` read only, the
VM's mounts fixed, no link followed at a mount); lot L-35 moved `creer_bac` onto it: a microVM
where the engine answers « microVM », bubblewrap otherwise or when the VM cannot be made.

## Consequences

- The Development module depends on `podman`, `krun`, `passt`, `netavark`, `aardvark-dns`
  (`sherlockos-lab` on them); `sherlockos-lab` ships `sherlockos-sandbox` and
  `sherlockos-sandbox-guest`, the latter linked statically (glibc's `crt-static`).
- Podman's images are not Docker's: a sandbox pulls its image again even when Docker has it.
  Two stores on disk; the Lab shows both sizes.
- The Lab's sandboxes of L-12 (Docker containers with `org.sherlockos.lab.sandbox`) are no longer
  shown as sandboxes: they appear in « Conteneurs », where they can be thrown away.
- A sandbox's memory is the VM's: the whole `krun.ram_mib` is the most it takes, and the host
  sees the VMM's resident memory, which « Bacs à sable » shows live with its CPU.
- A snapshot is a disk image: restoring one restarts the sandbox. A running process is not kept.
- Rootless Podman needs the user's `subuid` and `subgid` ranges; an account made before
  `/etc/subuid` existed has none. The engine says so with the command an administrator runs
  (`usermod --add-subuids 100000-165535 --add-subgids 100000-165535 <account>`); it asks no
  password itself.
- The CI boots a real microVM when its runner opens `/dev/kvm` (GitHub's do), in an Arch
  container with Arch's packages; the unit tests drive a fake `podman`.

## Not chosen

- **Docker Sandboxes (`sbx`).** Proprietary, a Docker login, its own template images only, no
  snapshot, not in Arch.
- **Cloud Hypervisor.** Real memory snapshots and copy-on-write clones, but the AUR, a guest
  kernel of ours, and the image to disk conversion. If memory snapshots matter, it is the next
  engine, behind the same CLI.
- **Firecracker.** No shared folder.
- **Kata Containers.** Root through containerd, not with Podman, a dead package on Arch.
- **krun under Docker** (`daemon.json`'s `runtimes`). Docker's group is root, and upstream does
  not document it.
- **Keeping Docker for sandboxes, or gVisor as the main one.** Not a VM.
- **A daemon of ours.** Podman keeps the state (labels), the proxy is a container, the disk limit
  is checked by whoever lists: nothing to keep running when no sandbox is open.

## What would change our mind

- libkrun's memory snapshots (asked upstream), or Cloud Hypervisor in `extra`: true « figer » to
  disk and clones of a running VM.
- gVisor in `extra`: the fallback without KVM.
- crun exposing libkrun's virtio-gpu cross-domain: Wayland windows from a sandbox, and their
  badge.
- A security review (A-20's way) that finds the TSI path or the proxy weaker than said.
