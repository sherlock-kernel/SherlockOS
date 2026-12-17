# The texts of the sandboxes' engine and of its command, sherlockos-sandbox (lot L-17,
# ADR 0069, docs/sandboxes.md).

sandbox-isolation-microvm = microVM
sandbox-isolation-container = container
sandbox-ready-microvm = Sandboxes are microVMs: each has its own kernel.
sandbox-fallback-nokvm = Reduced isolation. This computer does not offer KVM, so the sandbox shares the system's kernel.
sandbox-fallback-nokrun = Reduced isolation. krun is not installed, so the sandbox shares the system's kernel. Reinstall the Development module in Control Room.
sandbox-fallback-krunfailed = Reduced isolation. MicroVMs do not start on this computer, so the sandbox shares the system's kernel.
sandbox-probe-kernel = The test microVM did not find its kernel: libkrunfw does not match libkrun. Update the system in Control Room, which installs the intended pair, then check with "sherlockos-sandbox status --again".
sandbox-probe-silent = The test microVM started, but it never answered on its network. Update the system in Control Room, then check with "sherlockos-sandbox status --again".
sandbox-probe-exited = The test microVM stopped as it started. It wrote: "{ $message }"
sandbox-probe-exited-silent = The test microVM stopped as it started, without writing anything.
sandbox-probe-refused = Podman refused the test microVM: { $message }
sandbox-kvm-closed = For a real virtual machine: /dev/kvm exists but your account cannot open it. Add your account to the kvm group, then log in again.
sandbox-kvm-firmware = For a real virtual machine: the processor can virtualise, but virtualisation is turned off. Turn on Intel VT-x (or AMD SVM) in the computer's UEFI settings, often under "Advanced" or "CPU Configuration", then restart.
sandbox-kvm-nocpu = For a real virtual machine: the processor offers no virtualisation. If the computer allows it, turn on Intel VT-x (or AMD SVM) in its UEFI settings, then restart. If SherlockOS itself runs in a virtual machine, turn on nested virtualisation there.
sandbox-no-podman = Podman is not installed. Add the Development module in Control Room, on the Modules page.
sandbox-no-guest = The sandboxes' program is missing. Reinstall the Development module in Control Room.
sandbox-no-subuid = Your account has no range of subordinate IDs, and Podman needs one to run without root. An administrator can add it with "sudo usermod --add-subuids 100000-165535 --add-subgids 100000-165535 { $user }".
sandbox-not-found = No sandbox is called "{ $name }".
sandbox-exists = A sandbox is already called "{ $name }". Choose another name.
sandbox-invalid-name = A sandbox's name has 1 to 32 lowercase letters, digits and hyphens, and starts with a letter.
sandbox-invalid-image = This image name is not valid. Write it as Docker does, for example "docker.io/library/debian:stable-slim".
sandbox-invalid-cpus = A sandbox has 1 to 16 processors.
sandbox-invalid-memory = A sandbox has 256 MiB to 64 GiB of memory.
sandbox-invalid-disk = A sandbox has 1 to 1,024 GiB of disk.
sandbox-invalid-ports = Ports go from 1 to 65,535, 16 at most, without duplicates or port 7070.
sandbox-invalid-domains = The allow-list holds 1 to 64 valid domain names.
sandbox-invalid-variables = Each variable is NAME=value, on one line: a name of letters, digits and _, without the proxy's or the sandbox key's variables, 64 at most.
sandbox-invalid-command = The start command fits on one line, of 4096 characters at most.
sandbox-folder-missing = This folder does not exist.
sandbox-folder-home = Your home folder is never shared whole. Choose a project's folder.
sandbox-folder-secrets = This folder holds secrets ({ $place }). Choose a project's folder.
sandbox-folder-system = A system folder is never shared. Choose a project's folder.
sandbox-folder-link = { $path } became a link since the folder was given: a link is never followed. Give the folder itself again.
sandbox-not-running = This sandbox is not running. Start it first.
sandbox-podman-refused = Podman refused. { $message }
sandbox-podman-timeout = Podman did not answer in time. Try again in a moment.
sandbox-guest-silent = The sandbox started, but it does not answer. Stop it, then start it again; if it happens again, run "sherlockos-sandbox status --again".
sandbox-exited = The virtual machine stopped as it started. It wrote: "{ $message }"
sandbox-exited-silent = The virtual machine stopped as it started, without writing anything. Run "sherlockos-sandbox status --again": it checks that microVMs start on this computer.
sandbox-exited-cause = The virtual machine stopped as it started. { $cause } It wrote: "{ $message }"
sandbox-guest-silent-cause = The sandbox does not answer. { $cause }
sandbox-not-frozen = This sandbox is not frozen: there is nothing to resume.
sandbox-cause-kernel = The microVMs' kernel (libkrunfw) is missing or does not match libkrun: update the system in Control Room.
sandbox-cause-command = Its start command does not exist in the image: fix it in "Settings".
sandbox-cause-memory = The computer does not have enough free memory for it: lower its memory in "Settings" or close applications.
sandbox-cause-kvm = It could not open /dev/kvm: run "sherlockos-sandbox status --again".
sandbox-cause-disk = The computer's disk is full: free some space, then try again.
sandbox-cause-port = One of its ports is already taken on this computer: change it in "Settings".
sandbox-cause-mounts = It could not keep its folder's .git read only, and chose not to start.
sandbox-io = Could not read or write a file. { $message }
sandbox-exported = Sandbox "{ $name }" exported to { $file }.
sandbox-not-export = This file is not an exported sandbox.

sandbox-step-pulling = Downloading the image…
sandbox-step-pulling-percent = Downloading the image… { $percent }%
sandbox-step-network = Preparing the network…
sandbox-step-creating = Creating…
sandbox-step-starting = Starting the virtual machine…
sandbox-prepared-none = The presets' images are already there.
sandbox-preparing = Preparing the preset "{ $preset }"…
sandbox-made = Sandbox "{ $name }" ready ({ $isolation }).
sandbox-stopped = Sandbox "{ $name }" stopped.
sandbox-thrown = Sandbox "{ $name }" deleted.
sandbox-started = Sandbox "{ $name }" started.
sandbox-frozen = Sandbox "{ $name }" frozen.
sandbox-thawed = Sandbox "{ $name }" resumed.
sandbox-snapshot-taken = Snapshot { $tag } taken.
sandbox-restored = Sandbox "{ $name }" restored from { $tag }.
sandbox-open-hint = The file is in /suspect, the network is cut. Type exit or close this terminal to erase it all.
sandbox-quick-hint = This sandbox is throwaway. Type exit or close this terminal to erase it.
sandbox-copied = File copied to { $path }.
sandbox-none = No sandbox. Create one with "sherlockos-sandbox create <name>".
sandbox-no-snapshot = No snapshot.
sandbox-no-port = No published port.
sandbox-column-name = NAME
sandbox-column-state = STATE
sandbox-column-isolation = ISOLATION
sandbox-column-network = NETWORK
sandbox-column-image = IMAGE
sandbox-state-running = running
sandbox-state-frozen = frozen
sandbox-state-stopped = stopped
sandbox-state-created = created
sandbox-state-other = other
sandbox-network-cut = cut
sandbox-network-open = open
sandbox-network-allow = { $count ->
    [one] allow-list (1 domain)
   *[other] allow-list ({ $count } domains)
}
sandbox-disk-full = The disk of "{ $name }" went over its limit. It was stopped.
sandbox-usage = Usage: sherlockos-sandbox <command> …
    status                      What sandboxes offer on this computer
    ls                          The sandboxes
    presets                     The ready-made presets
    prepare [--all | <preset>…]  Downloads the presets' images ahead
    create <name> [options]     Creates a sandbox and starts it
        --preset <id>  --image <image>  --cpus <n>  --memory <MiB>  --disk <GiB>
        --network cut|open|<domain>,<domain>…  --folder <folder>[:rw]
        --port <port>…  --persistent  --image-command
    run <name> -- <command>…    Runs a command and gives back its code
    shell <name> [-- <command>…]  Opens a terminal in the sandbox
    start|stop|freeze|thaw|rm <name>
    snapshot <name> [note]   snapshots <name>   restore <name> <snapshot>
    clone <name> <new name> [snapshot]
    export <name> <file>        Exports the sandbox to a file
    import <file>               Makes an exported sandbox again
    open <file>                 Examines a file in a throwaway sandbox
    quick <preset>              A throwaway sandbox of the preset, erased on exit
    copy <name> <file>          Copies a file into /suspect
    ports <name>                The published ports and their address

sandbox-preset-linux = Plain Linux
sandbox-preset-linux-line = Debian, network cut, deleted when closed.
sandbox-preset-python = Python
sandbox-preset-python-line = Python 3 and PyPI, your project mounted.
sandbox-preset-node = Node
sandbox-preset-node-line = Node.js 22, npm and GitHub, port 3000 published.
sandbox-preset-rust = Rust
sandbox-preset-rust-line = Stable Rust, crates.io and GitHub, your project mounted.
sandbox-preset-go = Go
sandbox-preset-go-line = Go and its module proxy, your project mounted, port 8080 published.
sandbox-preset-agent = AI agent
sandbox-preset-agent-line = Claude Code, Codex and the others, your project mounted writable, only their services reachable.
sandbox-preset-browser = Throwaway browser
sandbox-preset-browser-line = Firefox in a virtual machine, shown in a page, deleted when closed.
sandbox-preset-suspect = Test a suspicious file
sandbox-preset-suspect-line = The file copied into a virtual machine without network, deleted when closed.

# A model built from a Dockerfile (lot L-36).
sandbox-build-no-file = This file is not a readable Dockerfile. Choose a project's Dockerfile.
sandbox-build-parse = Line { $line } of the Dockerfile: { $what }. Fix it, then try again.
sandbox-build-base = The base image { $image } is not found, or its registry asks for a login. Check the FROM line.
sandbox-build-base-unnamed = The base image is not found, or its registry asks for a login. Check the FROM line.
sandbox-build-network = No network to download the base image or the packages. Check the connection, then try again.
sandbox-build-copy = The file { $file } to copy is not in the Dockerfile's folder.
sandbox-build-step = Step { $step } failed (code { $code }): { $instruction }. Its last lines:
sandbox-build-step-stopped = Step { $step } was stopped: { $instruction }. Its last lines:
sandbox-build-disk = The disk is full: free some space, then try again.
sandbox-build-other = The build failed: { $message }
sandbox-build-at = Step { $step } of { $total }: { $instruction }
