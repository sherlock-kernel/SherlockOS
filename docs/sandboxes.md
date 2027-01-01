# Sandboxes

A sandbox is a microVM made from any OCI image: its own kernel, its own memory, a disk that is
the image's, the network cut, open or limited to a list of domains, and at most one folder of
the user given to it. ADR 0069 chose the way (rootless Podman with the `krun` runtime) and the
model; this page says how it is built and used. The Lab's « Bacs à sable » (lot L-18), the
desktop (L-19) and Sherlock (L-19) all go through the same engine.

| Piece | Where | What it does |
| --- | --- | --- |
| `sandbox-engine` | `desktop/sandbox-engine` | The library: a sandbox's spec, Podman's commands, snapshots, the guest's client. Its binary is `sherlockos-sandbox` |
| `sandbox-guest` | `desktop/sandbox-guest` | The program inside: the guest agent that runs the host's commands, and the allow-list proxy. Linked statically, so it runs in any image |
| Podman, `krun` | Arch's `extra` | `krun` is crun built with libkrun: each container becomes a KVM microVM, with libkrunfw's kernel |
| `libkrun1`, `libkrunfw5` | `[sherlockos]`, the kernel set | The microVM pair, pinned together (lot L-40): libkrun 1.19.8, which loads `libkrunfw.so.5`, and libkrunfw 5.6.4, Linux 6.12.115 as a library |

The packages: `sherlockos-lab` ships `/usr/bin/sherlockos-sandbox` and
`/usr/lib/sherlockos/sherlockos-sandbox-guest`; the module Development (`docs/modules.md`)
brings `podman`, `krun`, `passt`, `netavark` and `aardvark-dns`, and through `krun` our `libkrun1`
and `libkrunfw5`.

### The microVM pair (lot L-40)

libkrun 1.x loads its guest kernel from `libkrunfw.so.5` by name; libkrunfw 6 is the kernel of
libkrun 2.x, whose TSI (the guest's sockets made on the host) is not 1.x's. Arch's archive at the
date SherlockOS used (`distro/arch/snapshot`, 2026/11/27) had libkrun 1.19.8-2, depending on
`libkrunfw` without a version, beside libkrunfw 6.0.0-1, released the day before: libkrun found
no `libkrunfw.so.5` and no sandbox started; a link to `libkrunfw.so.6` boots, but the network
times out. Arch mended it on 29/11 (libkrun 1.19.8-3 on a new `libkrunfw5`), after our date.

The CI's `sandbox-vm` did not see it: it booted its VMs on Arch of the day (`archlinux:latest`,
`pacman -Syu`), where the pair was already mended, and ran only when the sandboxes' code changed.
The weekly pull request that moves the date (`arch-snapshot.yml`) had never been opened either:
GitHub refuses that the workflow's token opens pull requests in this repository.

Now `libkrun1` and `libkrunfw5` are ours, in the kernel set (`docs/kernels.md`): the versions
upstream pairs (libkrunfw 5.6.4's release fixes TSI for libkrun 1.19), from their sources, `libkrun1`
depending on `libkrunfw5=5.6.4` and refusing to build when it loads another ABI. They keep Arch's
names: `[sherlockos]` comes first, so neither Arch's libkrun nor its libkrunfw 6 can come back
with an update, and on a system that has them `pacman -Su` replaces them (`replaces`). The pair
moves to libkrun 2 with libkrunfw 6 together, once libkrun 2 is released and crun's `krun` runs
it. `sandbox-vm` boots its VMs on what a system has: Arch's archive at our date and this pair;
it also runs when the date or the pair's recipes change. GitHub makes a tag's archive on demand
and answers 429 to the CI's machines for the kernel's (about 230 MB): libkrunfw5's download agent
(`github-archive.sh`) then makes the same archive from a shallow clone of the tag, `git archive`
through `gzip -n`, byte for byte GitHub's, still checked against the recipe's sum.

Until lot L-44 our package was named `libkrun`, as Arch's. Arch then gave that name to libkrun 2.0
and moved 1.x to `libkrun1`, which its `krun` depends on and which conflicts with `libkrun`: at
the date of 2026/12/27 `krun` could no longer be installed beside ours. Ours took the new name and
`replaces` the old one, in the same pull request as the date, since each needs the other.

## From a terminal

```sh
sherlockos-sandbox status                     # microVMs, or why not
sherlockos-sandbox presets                    # the ready-made sandboxes
sherlockos-sandbox prepare --all              # their images downloaded ahead, with progress
sherlockos-sandbox create trial --preset python --folder ~/Projects/site:rw
sherlockos-sandbox shell trial                # a terminal inside
sherlockos-sandbox run trial -- python3 -c 'print(1)'
sherlockos-sandbox snapshot trial "before the upgrade"
sherlockos-sandbox snapshots trial
sherlockos-sandbox restore trial s1765790000
sherlockos-sandbox clone trial trial-2
sherlockos-sandbox export trial ~/trial.sandbox.tar
sherlockos-sandbox import ~/trial.sandbox.tar   # trial, or trial-2 when trial exists
sherlockos-sandbox freeze trial               # « Figer »: paused, memory kept
sherlockos-sandbox thaw trial
sherlockos-sandbox ports trial                # 3000 → http://127.0.0.1:41234
sherlockos-sandbox stop trial                 # a throwaway one is deleted here
sherlockos-sandbox rm trial
sherlockos-sandbox ls
```

Two commands make a throwaway sandbox and leave it when its shell ends (lot L-19):

- `sherlockos-sandbox quick <preset>`: a sandbox of the preset under a free name (`python`,
  `python-2`…), a shell in it; the browser's page opened for « Navigateur jetable ». The
  launcher's « Bac à sable » entry runs `quick linux` in Inquiry, its actions `python`, `node`,
  `rust` and `browser` (`desktop/sandbox-engine/sandbox.desktop`). It has no icon of its own yet:
  the theme's icons are named after their desktop file, and `sandbox` is not drawn.
- `sherlockos-sandbox open <file>`: the preset « Tester un fichier suspect » (network cut, 1 CPU,
  1 GiB), the file copied to `/suspect`, the shell there. Evidence's « Ouvrir avec » offers it
  as « Ouvrir dans un bac à sable » for one file, once the command is installed: Inquiry opens
  with its tab named after the file.

Closing the terminal hangs the shell up; the command ignores the hangup itself so that it still
throws the sandbox away.

`create` takes `--preset`, `--image`, `--cpus`, `--memory <MiB>`, `--disk <GiB>`,
`--network cut|open|<domain>,<domain>…`, `--folder <path>[:rw]`, `--port <port>` (repeated),
`--persistent` or `--throwaway`, `--image-command` (run the image's own command, as the browser
needs) and `--file <path>` (copied to `/suspect`). `run` gives back the command's exit code;
`shell` puts the terminal in raw mode and follows its size. The texts are French or English, as
the session (`sandbox.ftl`).

## How a sandbox is made

`Engine::create` checks the spec and the folder, pulls the image if missing, makes the network,
then one `podman create`:

- `--runtime krun` with the annotations `krun.cpus` and `krun.ram_mib`, so the VM has the size
  asked; `--cpus`, `--memory`, `--memory-swap` and `--pids-limit 1024` bound it from the host too;
- `--security-opt no-new-privileges`; `--http-proxy=false`, so the host's proxy settings stay
  out;
- the guest, mounted read only at `/.sherlockos/guest`, is the entrypoint; the image's command,
  when asked, runs under it;
- the guest's port 7070 published on the host's `127.0.0.1` only, on a port Podman chooses;
  a random key (`SHERLOCKOS_SANDBOX_KEY`) in the container's environment;
- the labels `org.sherlockos.sandbox` (its name), `.spec` (the whole spec, JSON), `.key` and
  `.isolation`: Podman keeps the state, the engine keeps nothing else.

Each sandbox has its network `sbx-<name>`:

| « Réseau » | Network | What gets out |
| --- | --- | --- |
| « Coupé » | `--internal --disable-dns` | Nothing: no route, no DNS. The host still reaches the guest's port on loopback |
| « Ouvert » | Its network, not internal | Everything, through Podman's NAT |
| « Liste autorisée » | Internal, plus a proxy container | HTTP and HTTPS to the listed domains and their subdomains, on ports 80, 443 and 8443 |

The proxy is `sbx-<name>-proxy`: the same static guest (`proxy <domains>`) in an empty root,
read only, no capability, 128 MiB, on the sandbox's network at `.254` and on Podman's default
network to get out. The sandbox gets `HTTP_PROXY`, `HTTPS_PROXY` and their lower-case
forms. A domain not listed gets `403` with a line that says so; the proxy resolves names itself
(`/etc/hosts`, then `/etc/resolv.conf`'s servers), since glibc's resolver cannot run in a static
binary. What does not honour a proxy reaches nothing.

The folder is mounted at `/projet`, read only unless `:rw`, and becomes the working folder. The
engine refuses the home folder and its ancestors, a folder of secrets (`.ssh`, `.gnupg`,
`.config`, `.local/share`, `.mozilla`, `.var/app`, `.aws`, `.kube`, `.claude`, `.codex`, …) or
anything inside one, and the system's folders.

ADR 0061's guarantees for Sherlock's sandboxes, in the engine (lot L-34):

- **No link followed.** The folder is canonical when given (`places::check`); right before each
  mount (`create`, `start`, a rebuild by `change` or `restore`), `places::unlinked` checks that
  no part of its path became a link since, and refuses the start (« … est devenu un lien
  depuis que le dossier a été donné ») instead of letting Podman follow it. A link inside the
  folder leads nowhere out of it: virtiofs gives it to the VM as a link, which the VM's kernel
  resolves among its own files, never the machine's. What is left: the instant between that
  check and Podman's mount, where bubblewrap mounts a descriptor (`--bind-fd`).
- **`.git` read only.** `Folder::git_read_only` (set by Sherlock, not by the Lab, whose user may
  commit inside): its `.git` (a folder, or a worktree's file; a link refused) is mounted read
  only over the writable folder, and `SHERLOCKOS_SANDBOX_FIXED_MOUNTS=1` tells the guest to
  drop `CAP_SYS_ADMIN` from its bounding set (with `no_new_privs`) before anything runs:
  root in the VM can no longer unmount it, and a user namespace made by a command inherits it
  locked. A guest that holds the capability and cannot drop it stops: no sandbox rather than a
  `.git` that could be unmounted. As with bubblewrap, a folder without `.git` gets none
  protected: a command could make one.

Tests: `places` (a folder or a parent swapped for a link, `.git` a folder, a file or a link),
`tests.rs` (the arguments; a start refused, never asked of Podman, when the folder or its
`.git` became a link), the guest's reading of `CapEff`, and `tests/microvm.rs` in a real VM
(a hook and `HEAD` not written through `umount`, `umount -l`, a remount nor `unshare -m`; an
absolute and a relative link of the folder do not reach a file of the machine).

## Models from a Dockerfile (lot L-36)

`Engine::build_model(dockerfile, name, step)` runs `podman build --pull=missing --layers
--runtime=<krun|crun> -f <file> -t localhost/sherlockos-model/<id>:1 -- <its folder>`: the
folder is the build's context, checked as a shared folder (never the home folder nor a place of
secrets); the `RUN` steps run with the sandboxes' runtime, in microVMs where the engine makes
them. `Podman::stream` hands each line as it comes: `STEP 2/5: RUN …` is told to `step`
(`build::step_of`). The model is kept as those saved from a sandbox (`models.json`), its
settings the « Linux » preset's, its image's own command run, its name the folder's.

A failure is said as the user can act on it (`build::build_error`, `text::build`): the line of
the file Podman cannot read; the image of `FROM` not found or asking a login; no network; a
file to `COPY` missing from the folder; a step that failed, with its instruction, its code and
its last lines; the disk full; otherwise Podman's own words. Tests: the reading of steps and of
each failure (`build.rs`), a build against the fake Podman (`tests.rs`), a real one in a VM
(`tests/microvm.rs`: its `RUN` written, a sandbox of it, a step failing with its code).

## The guest

krun refuses `podman exec`: an exec would run beside the VM, on the host. The guest is the way
in. The host connects to the published port; the guest greets first (`SBX1`), the host answers
with the magic, the key and one request (`argv`, `env`, `cwd`, a terminal's size or none); then
input, size and signals go one way, output and the exit status the other. One command per
connection (`desktop/sandbox-guest/src/wire.rs`).

Two things krun's network (TSI: the guest's sockets are made by the VMM in the container's
namespace) asked for, both found by the CI's test:

- the guest speaks first, so the host sends nothing before the path to the VM is open;
- the guest waits for input with `poll` before reading: a thread blocked in `recv` held the
  socket, and the command's output waited behind it.

A refusal (a wrong key, a program that does not start) is an `Error` frame; the guest then reads
what the host still sends, up to 1 MiB, before closing. Closed with bytes unread, the
connection would be reset, and the host's next write would fail with a broken pipe rather than
the refusal. The host does not count on it (Q-301): a write cut by the guest's close (`EPIPE`,
`ECONNRESET`) is followed by a read of what the guest said before it, the refusal, or the
output and code of a command that stopped reading its input.

After a command's end the guest shuts only its writing side, then reads the host's input left,
up to 1 MiB or 10 s without a byte. Shut for reading as well, the connection no longer told the
host it had room: a host still sending input to a command that had stopped reading waited on a
closed window until the kernel dropped the connection, some 100 s later (Q-301). `run` counts
its time from the start, input included, and sends the input in frames of 64 KiB, under the
guest's 1 MiB per frame.

The guest is PID 1's child (krun's `init.krun` is PID 1). It runs the image's command when
asked, reaps orphans as a subreaper, and on the host's departure sends `SIGHUP` to the command's
group, then `SIGKILL` after three seconds.

## Snapshots, « Figer », the disk

- **Snapshot**: `podman commit` of the container's disk to `localhost/sherlockos-sandbox/<name>:s<time>`,
  with its note as a label; the VM is paused meanwhile when Podman has cgroups.
- **Restore**: the sandbox made again from that image, with the same spec, network and key
  renewed; started again if it was running.
- **Clone**: the disk committed, then a new sandbox from it.
- **« Figer »**: `podman pause`, the VM's memory kept; « Reprendre » thaws it.
- **The disk**: `ls` reads each container's size; a sandbox over its `disk_gib` is stopped and
  said (a soft limit: krun's disk is the image's layers, with no quota of its own).
- **Throwaway**: stopping it deletes it, its network and its proxy. Not Podman's `--rm` (lot L-42): a VM that failed as it started vanished with its journal before its failure could be read; it now stays, stopped and said « échec », until it is deleted.

## A sandbox's files (lot L-24)

`Engine::files(name, dir)` lists a folder of a running sandbox: the guest runs the image's
`/bin/sh` with `stat -c '%F\t%s\t%Y\t%n'` on each entry (GNU and BusyBox both have it;
`LC_ALL=C` keeps the kinds in English), 2000 entries at most, folders first. `Engine::put`
copies a file or folder of the machine into a folder of the sandbox, `Engine::take` one out
into a folder of the machine under a free name: both by `podman cp`, which reads and writes the
container's root on the host (krun shares it with the VM), so a sandbox's files are reached even
while it runs, never through the guest's network.

## Variables and the start command (lot L-28)

A spec has `env`, a list of `NAME=value`, and `command`, a shell line. Podman gets each variable
as `--env` after the engine's own (its key, its proxy's or their `--unsetenv`), and the guest's
commands, the terminal included, inherit them. A name is letters, digits and `_`, not a digit
first, never `SHERLOCKOS_SANDBOX_KEY` nor a proxy variable; 64 at most, each value 4 KiB at most
on one line (`Invalid::Variables`). They live in the sandbox's label as the rest of its spec:
on this computer, readable by its user, never sent anywhere.

The start command runs beside the guest at each start as `/bin/sh -c <command>`, in place of the
image's own command (`run_image_command`): a server of one's own, its output in the journal
(lot L-25). One line of 4 KiB at most (`Invalid::Command`). Both are changed by
`Engine::change` with the disk kept, as the other settings.

## Export and import (lot L-29)

`Engine::export` commits the sandbox's disk (paused while it is copied when it runs) to
`localhost/sherlockos-sandbox/<name>:export` with its spec in the label
`org.sherlockos.sandbox.export`, in hexadecimal (a label goes through `--change`, where JSON's
quotes would need escaping), `podman save`s it to the file and removes that image. The file holds
every layer, the base image's too: it makes the sandbox again on a machine that never pulled it.

`Engine::import` `podman load`s the file, reads the spec from the label (else « Ce fichier n'est
pas un bac à sable exporté. » and the image loaded is removed), names it after the export or the
first free `<name>-2`…, tags the image `…/<name>:origin` as its base, keeps its folder only when
it is one of this account's (`places::check`), and makes it as `create` does: started. Its key is
a new one; its snapshots are not in the file.

## An image of one's own (lot L-31)

`spec::full_image` completes an image named as Docker names it, since Podman asks which
registry a short name comes from, or fails without a terminal: `postgres:16` becomes
`docker.io/library/postgres:16` and `bitnami/redis` `docker.io/bitnami/redis`; a name whose
first part is a host (a dot, a port, `localhost`) is kept. A sandbox of such an image runs the
image's command (`run_image_command`), its output in « Journal ».

## Models of one's own (lot L-30)

`Engine::save_model` commits a sandbox's disk (paused while copied when it runs) to
`localhost/sherlockos-model/<id>:1`, a repository apart from the snapshots', and keeps the model
in `models.json` of the engine's folder: its id (its name in lowercase letters and digits, `-`
between, `-2`… when taken), its name, and the sandbox's spec with that image, kept (not
throwaway). 32 models at most. `model_spec` gives a new sandbox's spec from one;
`remove_model` forgets it and removes its image, which Podman keeps while a sandbox still runs
from it. A model is this account's, on this machine: `export` carries a sandbox elsewhere.

## How long it takes (lot L-21)

The author found the sandboxes slow: « les VM mettent 15 ans à s'allumer ». Lot L-21 measured
each step on the development workstation (Ryzen 9 5900X, NVMe, Podman's storage `overlay` on
btrfs as on SherlockOS, in the Arch container of the CI's script; `tests/boot_time.rs` with
`SHERLOCKOS_SANDBOX_TRACE=1`, below), before and after its changes. The machine was shared with
other heavy jobs during the first runs: the largest numbers of the « before » column carry that
load too.

| Step | Before | After |
| --- | --- | --- |
| krun's boot alone: `podman start` until the guest greets | 0.27 to 0.3 s | the same |
| A sandbox made from an image already there, to its first command | 0.5 to 0.8 s (1.4 s under load) | 0.55 to 0.8 s |
| Started again (warm), to its first command | 0.45 to 0.6 s (1.7 s under load) | 0.46 to 0.62 s |
| Stopped | 4 to 5 s, 13 s under load | 0.3 to 0.5 s (1.2 s once) |
| A throwaway one stopped (stop, then removal) | 9 to 19 s | 0.3 to 0.6 s (the removal alone) |
| The image downloaded, the first time | Shown as « Création… » only | Its share shown, and prepared ahead (below) |

What each preset's first sandbox waits for is its image: compressed, Linux's and the suspect
file's 28 Mio, Python's about 45, Node's about 70, Rust's 285, the AI agent's 390 and the
browser's 322. Here they came in 3 to 12 s (pulls of 3 s to 39 s under load); on a laptop's
Wi-Fi at 5 Mo/s, the agent's takes about 80 s, and nothing said so before.

So the minutes were not krun's: a microVM is ready in 0.3 s. They were:

- **the first download of an image**, minutes for the large ones, in a form frozen on
  « Création… », with `podman pull -q` saying nothing;
- **every stop**: `podman stop -t 3` sends `SIGTERM`, which the VM's process ignores, so each
  stop waited its whole 3 s, then the proxy's 1 s, then Podman's cleanup; a throwaway sandbox
  was stopped that way, then removed with another wait of 1 s;
- the guest awaited by listing Podman's containers every 200 ms before each try.

Not found: no image pulled again at each creation (only when missing), no layer built again, no
DNS waited for in a limited network (the guest's port is reached on loopback, the proxy resolves
names itself), no conversion of the image (krun shares the container's root by virtio-fs).

What changed:

- **A pull shows its progress.** `Engine::pull` gives Podman a terminal (it draws its bars only
  on one) and reads them: `Step::Pulling { done, total }`, in bytes, summed over the layers
  (`podman::Bars`). The command says « Téléchargement de l'image… 40 % » every 10 %, the Lab its
  bar (lot L-22). One pull of an image at a time on the machine (a lock file per image in
  `~/.local/share/sherlockos/sandboxes/pulls`): a creation waits for the same image's
  preparation and then finds it there.
- **The presets' images are prepared ahead**, once per preset version: `Preset::light` (Linux,
  Python, Node, and the suspect file's, which is Linux's) are pulled in the background as the
  Lab opens; the others when asked (« Préparer tous les modèles », `sherlockos-sandbox prepare
  --all`) or at their first sandbox. `Preset::version` is raised when a preset's image changes:
  the file `prepared` (`<id> <version>` a line) makes the next opening pull it again, once.
- **A stop writes the disk, then powers the VM off at once**: `sync` through the guest, then
  `podman stop --ignore -t 0` of the sandbox and its proxy in one command. A throwaway sandbox
  is removed directly (`podman rm -f -t 0` of both). The programs in the VM get no `SIGTERM`;
  they never did, Podman's went to the VMM, which ignores it.
- **A start is one command** (`podman start <proxy> <sandbox>`), and the guest is tried every
  25 ms on its port, Podman asked again only once a second, to notice a VM that stopped as it
  started: that is said with its last line (`Failure::Exited`), not after 30 s of silence.
- **The Lab's reads every 3 s**: each running sandbox's cgroup is asked of Podman once per start
  and its files read directly after (`Engine::cgroup`), instead of a `podman inspect` per
  sandbox per read; the disk's sizes (`podman ps --size`) wait for a pull to end.

**Each command answered at once** (lot L-22). The CI's timings showed every first command at
100 ms: the guest, the VM's first process, reaps every process, and with no child left it slept
100 ms before asking again; a command that ended meanwhile was answered late, and so was each
try of the guest while a sandbox starts. The reaper now sleeps until a command is started.

**No pool of VMs started ahead.** A microVM is ready 0.3 s after `podman start` and a sandbox
from a local image in under a second: a pool would hold memory (2 to 4 Gio a VM) to save less
than a second, and its VMs would not have the user's folder, network or name. The time was in
the images; they are prepared ahead.

**The budgets in the CI.** `tests/boot_time.rs` runs in `CI sandbox` after `tests/microvm.rs`:
Linux and Python (its proxy) made twice, the second from the image already there, stopped and
started again. It fails when a warm start passes 2.5 s, a creation from a local image 4 s, or a
stop 2 s: about four times the workstation's numbers, for a shared runner whose storage is `vfs`
(each creation copies the image) and whose VMs are nested; each budget still fails on what L-21
removed (a stop's 3 s wait, a guest polled through Podman).

```sh
# The same measure on a workstation with Docker and KVM, as the CI's script runs it:
cp "$(cargo test -p sandbox-engine --test boot_time --no-run --message-format=json \
  | jq -r 'select(.target.name == "boot_time" and .executable != null) | .executable')" /tmp/out/boot_time
# then, in the container: SHERLOCKOS_SANDBOX_BENCH=linux,python,rust SHERLOCKOS_SANDBOX_BENCH_COLD=1 ./boot_time --nocapture
```

## Without KVM, without krun

Without KVM, what to do is said under the notice (lot L-25, `text::fallback_advice`), from
`/proc/cpuinfo` and `/dev/kvm` (`engine::kvm_cause`): `/dev/kvm` there but closed to the account,
the group `kvm`; the processor's `vmx` or `svm` flag without `/dev/kvm`, Intel VT-x or AMD SVM
to turn on in the UEFI settings, then restart; no flag at all, the same if the computer allows
it, or nested virtualisation when SherlockOS itself runs in a virtual machine. The Lab and
`sherlockos-sandbox create` say it.

`status` says what is offered. Without `/dev/kvm`, or without `krun`, a sandbox is an ordinary
rootless container (`crun`), and every surface says so: « Isolation réduite. Cet ordinateur
n'offre pas KVM, le bac à sable partage donc le noyau du système. » Without Podman,
without the guest, or without sub-ids for the user (`/etc/subuid`), nothing is made and the
reason is given.

### What a failure says (lot L-42)

A VM that stops as it starts, or whose guest never answers, is said from its own words: the
last 20 lines of `podman logs`, standard output **and** error (the VM's and the guest's words
are on the error, which was not read: every failure said « … sans rien écrire. Vérifie que
l'image contient /bin/sh », which was never the cause). The line kept is one the engine knows
(`text::cause`), else the last; the known causes are said in French before the line itself:
libkrunfw missing or not matching libkrun, the start command missing from the image, the
memory, `/dev/kvm`, the disk full, a port taken, the `.git` that could not be kept read only.
With no word at all, the user is sent to `sherlockos-sandbox status --again` (the probe).

The failure is kept in `~/.local/share/sherlockos/sandboxes/failed/<name>` until the sandbox
starts or is deleted: its card says « échec » in place of its state, with the sentence, after
the Lab is opened again too. « Figer » on a sandbox that does not run and « Reprendre » on one
that is not frozen are said in French without asking Podman, whose refusal was English.

### The probe VM (lot L-41)

`krun` installed and `/dev/kvm` open do not prove that a microVM starts: with libkrun 1.19.8
beside libkrunfw 6 (lot L-40) every sandbox failed while `status` and the Lab said « microVM ».
Now `status`, the Lab, a creation and Sherlock (`checked_readiness`) first boot a **probe VM**
when none was kept for what is installed (`probe.rs`): the smallest sandbox, no image (a folder
of the engine's, `probe-root`, as its root through `podman run --rootfs`), the guest on its
published port, asked one command. It proves what a sandbox needs: the VM boots on libkrunfw's
kernel and a listen of the guest answers through TSI, within 20 s.

Its verdict is kept in `~/.local/share/sherlockos/sandboxes/probe` with a fingerprint of what it
ran on: `krun`, `podman`, the guest, each `libkrun*` file of `/usr/lib` (path, target, size,
date) and the running kernel. An update that changes any of them probes again; nothing else
does. `sherlockos-sandbox status --again` probes anew. `SHERLOCKOS_SANDBOX_PROBE=0` turns it off.

When the probe fails, sandboxes are made with `crun`: the owner always has a sandbox that
works, said everywhere as « Isolation réduite. Les microVM ne démarrent pas sur cet ordinateur,
le bac à sable partage donc le noyau du système. », with the cause below it: libkrunfw that
does not go with libkrun, a VM that never answers on its network, the VM's last words, or
Podman's refusal. The sandboxes already made as microVMs keep their isolation.

## Tests

| Where | What | Runs |
| --- | --- | --- |
| `sandbox-guest` | The wire, the agent in-process (output, codes, stdin, terminal and resize, signals, the key refused, timeouts), the proxy's allow-list, parsing and a real forward and tunnel on loopback, the DNS parser | `verify` |
| `sandbox-engine` `src/tests.rs` | Against a fake `podman` script that writes its calls, with a real guest agent in-process: the order of the calls to make, start, stop, snapshot, restore, clone and copy; the arguments (VM size, proxy, folder, ports, labels); every refusal; usage from cgroup files. Podman itself is **mocked** here | `verify` |
| `sandbox-engine` `tests/boot_time.rs` | A **real microVM** timed: each preset of `SHERLOCKOS_SANDBOX_BENCH` made (each step's time), stopped, started again; its image removed first with `SHERLOCKOS_SANDBOX_BENCH_COLD=1`; the budgets above | `CI sandbox` |
| `sandbox-engine` `tests/microvm.rs` | A **real microVM**: the probe VM answers and its verdict is kept, its kernel is not the host's, the folder read only, the network cut, the allow-list (one domain through, another refused, nothing around the proxy), a snapshot restored, a throwaway gone, a port answering on the host, a writable folder's `.git` kept read only and its links not followed out of it. Skipped unless `SHERLOCKOS_SANDBOX_VM=1` | `CI sandbox` (below) |

The workflow `.github/workflows/ci-sandbox.yml`, job `sandbox-vm`, runs when the sandboxes
change: it builds the static guest and the test on the runner, opens `/dev/kvm`, then runs
`.github/scripts/sandbox-vm.sh` in an Arch container given `/dev/kvm`, which installs Podman and
`krun` from Arch's packages and runs the test rootless as a user of its own. In that container
the storage is `vfs` and Podman makes no cgroups (`SHERLOCKOS_SANDBOX_CGROUPS=0`: the runner's
container has no memory controller to give), so « Figer » is not tested there; on SherlockOS it
has them. The same script runs on a workstation with Docker and KVM:

```sh
mkdir -p /tmp/out
RUSTFLAGS="-C target-feature=+crt-static" cargo build --release -p sandbox-guest \
  --target x86_64-unknown-linux-gnu --target-dir target/static
cp target/static/x86_64-unknown-linux-gnu/release/sherlockos-sandbox-guest /tmp/out/
cp "$(cargo test -p sandbox-engine --test microvm --no-run --message-format=json \
  | jq -r 'select(.target.name == "microvm" and .executable != null) | .executable')" /tmp/out/microvm
docker run --rm --privileged --device /dev/kvm -v /tmp/out:/out:ro \
  -v "$PWD/.github/scripts:/scripts:ro" archlinux:latest bash /scripts/sandbox-vm.sh
```

## Environment

| Variable | Default | Use |
| --- | --- | --- |
| `SHERLOCKOS_SANDBOX_PODMAN` | `podman` | Another Podman (the tests' fake) |
| `SHERLOCKOS_SANDBOX_GUEST` | `/usr/lib/sherlockos/sherlockos-sandbox-guest`, else beside the binary | Another guest |
| `SHERLOCKOS_SANDBOX_CGROUPS` | on | `0`: no cgroups asked of Podman (a container without the controllers) |
| `SHERLOCKOS_SANDBOX_VM` | unset | `1`: run `tests/microvm.rs` and `tests/boot_time.rs` |
| `SHERLOCKOS_SANDBOX_TRACE` | unset | `1`: each Podman command and how long it took, on the standard error |
| `SHERLOCKOS_SANDBOX_BENCH`, `SHERLOCKOS_SANDBOX_BENCH_COLD` | `linux`, unset | The presets `tests/boot_time.rs` times; `1`: their images removed first |

## Not yet

- Sherlock's sandbox tools still run under bubblewrap (ADR 0061): moving `creer_bac` and the
  others to the engine is left for a later lot, with their consent levels unchanged. The Lab
  (L-18), Evidence, the launcher and the CLI (L-19) use the engine.
- A sandbox's badge on windows: a sandbox shows no window of its own (no graphical application
  runs in the VM). Its terminal is Inquiry's tab tinted as a sandbox's, named after it.
- Graphical applications in a microVM (evaluated in L-19, not offered).
  - **What exists:** Arch's libkrun 1.19 is built with virglrenderer and exports
    `krun_set_gpu_options` and `krun_add_display`. crun 1.31 passes the annotation
    `krun.gpu_flags` to it, which gives the guest a virtio-gpu (Venus, Vulkan) when `/dev/dri` is
    there, and runs `virgl_render_server` under bubblewrap when asked.
  - **What is missing:** crun sets no display backend. A window reaches the host's compositor only
    through virtio-gpu's Wayland cross-domain context, which needs a proxy in the guest (as
    `muvm` does on Asahi Linux, with sommelier or its own) and a guest image that has it. Arch
    does not ship `virgl_render_server` in `/usr/libexec` either.
  - **The way, for a later lot:** `muvm` (or libkrun driven directly) for an application
    sandbox, with the compositor's socket proxied and the badge drawn by the compositor from
    the client's cgroup. Until then, the throwaway browser is served from the VM to the host's
    browser.
- Graphical applications in the VM: only the web page of an image that serves one (the
  « Navigateur jetable » preset, noVNC on port 5800). ADR 0069 says why.
- The GPU in the VM: out of scope.
