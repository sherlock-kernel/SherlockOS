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

The packages: `sherlockos-lab` ships `/usr/bin/sherlockos-sandbox` and
`/usr/lib/sherlockos/sherlockos-sandbox-guest`; the module Development (`docs/modules.md`)
brings `podman`, `krun`, `passt`, `netavark` and `aardvark-dns`.

## From a terminal

```sh
sherlockos-sandbox status                     # microVMs, or why not
sherlockos-sandbox presets                    # the ready-made sandboxes
sherlockos-sandbox create trial --preset python --folder ~/Projects/site:rw
sherlockos-sandbox shell trial                # a terminal inside
sherlockos-sandbox run trial -- python3 -c 'print(1)'
sherlockos-sandbox snapshot trial "before the upgrade"
sherlockos-sandbox snapshots trial
sherlockos-sandbox restore trial s1765790000
sherlockos-sandbox clone trial trial-2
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
- **Throwaway**: `--rm`; stopping it deletes it, its network and its proxy.

## Without KVM, without krun

`status` says what is offered. Without `/dev/kvm`, or without `krun`, a sandbox is an ordinary
rootless container (`crun`), and every surface says so: « Isolation réduite. Cet ordinateur
n'offre pas KVM, le bac à sable partage donc le noyau du système. » Without Podman,
without the guest, or without sub-ids for the user (`/etc/subuid`), nothing is made and the
reason is given.

## Tests

| Where | What | Runs |
| --- | --- | --- |
| `sandbox-guest` | The wire, the agent in-process (output, codes, stdin, terminal and resize, signals, the key refused, timeouts), the proxy's allow-list, parsing and a real forward and tunnel on loopback, the DNS parser | `verify` |
| `sandbox-engine` `src/tests.rs` | Against a fake `podman` script that writes its calls, with a real guest agent in-process: the order of the calls to make, start, stop, snapshot, restore, clone and copy; the arguments (VM size, proxy, folder, ports, labels); every refusal; usage from cgroup files. Podman itself is **mocked** here | `verify` |
| `sandbox-engine` `tests/microvm.rs` | A **real microVM**: its kernel is not the host's, the folder read only, the network cut, the allow-list (one domain through, another refused, nothing around the proxy), a snapshot restored, a throwaway gone, a port answering on the host. Skipped unless `SHERLOCKOS_SANDBOX_VM=1` | `CI sandbox` (below) |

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
| `SHERLOCKOS_SANDBOX_VM` | unset | `1`: run `tests/microvm.rs` |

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
