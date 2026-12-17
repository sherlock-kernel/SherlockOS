# The texts of the Lab (lot L-10, docs/lab.md), in English.

lab-name = Lab
lab-tagline = Everything to develop, already in place
lab-minimize = Minimize
lab-maximize = Maximize
lab-close = Close
lab-containers = Containers
lab-containers-line = Your projects' containers, running or stopped.
lab-docker = Docker
lab-docker-reading = Reading Docker…
lab-engine-running = Running
lab-engine-absent = Not installed
lab-engine-stopped = Stopped
lab-engine-denied = No access
lab-docker-absent = Docker is not installed
lab-docker-absent-line = Add the Development module in Control Room, on the Modules page: it installs Docker, git and the build tools.
lab-docker-stopped = Docker is stopped
lab-docker-stopped-line = Starting it asks for an administrator's password.
lab-docker-denied = Your account has no access to Docker
lab-docker-denied-line = It is not in the docker group. An administrator can add it with "sudo gpasswd -a { $user } docker"; then log out and log back in.
lab-start-docker = Start Docker
lab-starting = Starting…
lab-start-refused = Docker did not start. Try again in a moment.

# The containers (lot L-11).
lab-refresh = Refresh
lab-no-container = No container yet. Those you create with "docker run" or "docker compose up" show here.
lab-running-since = Running for { $duration }
lab-seconds = { $count } s
lab-minutes = { $count } min
lab-hours = { $count } h
lab-days = { $count ->
    [one] 1 day
   *[other] { $count } days
}
lab-container-running = Running
lab-container-paused = Paused
lab-container-restarting = Restarting
lab-container-exited = Stopped
lab-container-created = Created
lab-container-other = Unknown state
lab-start = Start
lab-stop = Stop
lab-restart = Restart
lab-logs = Logs
lab-working = Working…
lab-failed-gone = This container no longer exists.
lab-failed-refused = Docker refused this action.
# What Docker's line means, in our words (lot UX-08): its line is under "Details".
lab-failed-port = Another program already uses a port of this container. Stop it, then try again.
lab-failed-name = Another container already has this name.
lab-failed-image = The image of this container cannot be found.
lab-failed-full = There is no room left on the disk for Docker.
lab-failed-running = This container is still running. Stop it first.
lab-failed-denied = Your account has no access to Docker.
lab-failed-network = Docker could not reach the network. Check your connection, then try again.
lab-failed-silent = Docker did not answer in time. Try again in a moment.
lab-logs-title = Logs of { $name }
lab-logs-line = The last { $count } lines of its output.
lab-logs-reading = Reading the logs…
lab-logs-empty = This container has not written anything yet.
lab-back = Back
lab-follow = Follow

# The sandboxes (lot L-18, ADR 0069): microVMs of sandbox-engine.
lab-sandboxes = Sandboxes
lab-sandboxes-line = Small virtual machines to try code, an AI agent or a file without touching the system.
lab-new-sandbox = New sandbox
lab-no-sandbox = No sandbox yet. Choose a preset to make one. Each is a virtual machine of its own, without access to your files.
lab-create = Create
lab-creating = Creating…
lab-cancel = Cancel
lab-network-cut = Network cut
lab-network-open = Network open
lab-terminal = Terminal
lab-freeze = Freeze
lab-thaw = Resume
lab-shell-failed = The terminal could not open.
lab-sbx-reading = Reading the sandboxes…
lab-sbx-unavailable = Sandboxes are not available
lab-sbx-presets = Preset
lab-sbx-name = Sandbox name
lab-sbx-create = Create and start
lab-sbx-form-line = The image is downloaded if missing, then the virtual machine starts.
lab-sbx-creating-line = The first time, the image is downloaded. Then a sandbox starts in a second.
lab-sbx-advanced = Advanced options
lab-sbx-cpus = Processors
lab-sbx-memory = Memory
lab-sbx-disk = Disk
lab-sbx-network = Network
lab-sbx-network-cut = Cut
lab-sbx-network-open = Open
lab-sbx-network-allow = Allow-list
lab-sbx-network-listed = Network limited to a list
lab-sbx-network-domains = { $count ->
    [one] Network limited to one domain
   *[other] Network limited to { $count } domains
}
lab-sbx-domains = Allowed domains, separated by commas
lab-sbx-ports-label = Ports
lab-sbx-ports = For example 3000, 8080
lab-sbx-persistent = Keep it after it stops
lab-sbx-folder = Shared folder
lab-sbx-no-folder = None
lab-sbx-choose-folder = Choose a folder…
lab-sbx-remove-folder = Remove
lab-sbx-writable = Writable from the sandbox
lab-sbx-folder-inside = Seen in the sandbox under { $inside }. Never your whole home folder.
lab-sbx-file = File to examine
lab-sbx-no-file = No file chosen
lab-sbx-choose-file = Choose the file…
lab-sbx-file-inside = It is copied to { $inside }, never shared. The network stays cut.
lab-sbx-file-needed = Choose the file to examine first.
lab-sbx-microvm = microVM
lab-sbx-container = container
lab-sbx-throwaway = throwaway
lab-sbx-failed = failed
lab-sbx-more = More
lab-sbx-less = Less
lab-sbx-more-tip = The other actions of this sandbox
lab-sbx-port = Port { $port }
lab-sbx-name-label = Name
lab-sbx-kept = kept
lab-sbx-usage = Processor { $cpu } % · { $memory } of { $total }
lab-sbx-usage-memory = Memory { $memory } of { $total }
lab-sbx-mib = { $size } MiB
lab-sbx-gib = { $size } GiB
lab-sbx-folder-ro = { $folder } shared read-only
lab-sbx-folder-rw = { $folder } shared writable
lab-sbx-browse = Open in the browser
lab-sbx-disk-full = Stopped because its disk went over its limit.
lab-sbx-start = Start
lab-sbx-stop = Stop
lab-sbx-snapshots = Snapshots
lab-sbx-remove = Delete
lab-sbx-remove-ask = Delete { $name } with its disk and snapshots?
lab-sbx-install-claude = Install Claude Code
lab-sbx-install-codex = Install Codex
lab-sbx-note = Note, for example before the upgrade
lab-sbx-take = Take a snapshot
lab-sbx-snapshots-reading = Reading the snapshots…
lab-sbx-no-snapshot = No snapshot. A snapshot keeps the disk as it is, to go back to it or copy it.
lab-sbx-no-note = No note
lab-sbx-taken = { $age } ago · { $size }
lab-sbx-restore = Restore
lab-sbx-clone = Clone
lab-sbx-image-ready = Ready
lab-sbx-image-missing = To download
lab-sbx-prepare-all = Prepare every preset
lab-sbx-prepare-line = The presets' images are downloaded ahead: a sandbox then starts in a second.
lab-sbx-prepare-failed = The image of "{ $preset }" could not be downloaded. { $reason }
lab-sbx-starting = Starting…
lab-sbx-stopping = Stopping…
lab-sbx-freezing = Pausing…
lab-sbx-thawing = Resuming…
lab-sbx-removing = Deleting…
lab-sbx-snapshotting = Taking a snapshot…
lab-sbx-restoring = Restoring…
lab-sbx-cloning = Cloning…
lab-percent = { $percent }%

# A sandbox's page (lot L-23): its tabs, its facts, its settings.
lab-sbx-details = Details
lab-sbx-tab-overview = Overview
lab-sbx-tab-settings = Settings
lab-sbx-restart = Restart
lab-sbx-restarting = Restarting…
lab-sbx-applying = Applying the settings…
lab-sbx-apply = Apply
lab-sbx-revert = Undo the changes
lab-sbx-settings-line = The sandbox is made again with these settings: its disk is kept, and it starts again if it was running.
lab-sbx-variables = Environment variables
lab-sbx-variables-line = Every command run in the sandbox has them. They stay on this computer, in the sandbox's settings.
lab-sbx-variable = NAME=value
lab-sbx-variable-add = Add a variable
lab-sbx-variable-remove = Remove the variable
lab-sbx-command = Start command
lab-sbx-image-line = An image from a registry (Docker Hub, ghcr.io, quay.io…) in place of the preset's, postgres:16 for instance: it is downloaded, then its program starts. Empty, the preset's.
lab-sbx-command-hint = For instance npm run dev
lab-sbx-command-line = Run at each start, beside the terminal, in place of the image's; what it writes is in « Journal ».
lab-sbx-settings-same = Nothing changed.
lab-sbx-fact-state = State
lab-sbx-fact-isolation = Isolation
lab-sbx-fact-cpu = Processor
lab-sbx-fact-memory = Memory
lab-sbx-fact-disk = Disk
lab-sbx-fact-network = Network
lab-sbx-fact-ports = Ports
lab-sbx-fact-image = Image
lab-sbx-fact-made = Made
lab-sbx-cpus-count = { $count ->
    [one] 1 processor
   *[other] { $count } processors
}
lab-sbx-cpu-now = { $cpu }% of one processor
lab-sbx-memory-of = { $memory } of { $total }
lab-sbx-disk-of = { $used } written, { $total } at most
lab-sbx-disk-max = { $total } at most
lab-sbx-made-ago = { $age } ago
lab-sbx-no-port = No port published.
lab-sbx-stopped-usage = Stopped: it uses nothing.
lab-sbx-isolation-microvm = Virtual machine (krun), its own kernel
lab-sbx-isolation-container = Container: reduced isolation

# A sandbox's files (lot L-24).
lab-sbx-tab-files = Files
lab-sbx-files-stopped = Start the sandbox to browse its files.
lab-sbx-files-reading = Reading the folder…
lab-sbx-files-empty = This folder is empty.
lab-sbx-files-more = And { $count } more, not shown.
lab-sbx-up = Parent folder
lab-sbx-send = Send a file…
lab-sbx-send-title = File to send into the sandbox
lab-sbx-drop-hint = Or drag files here from Evidence: they are copied into this folder.
lab-sbx-download = Download
lab-sbx-sending = Sending…
lab-sbx-downloading = Copying…
lab-sbx-sent = Sent to { $path }.
lab-sbx-sent-many = { $count ->
    [one] 1 file sent to this folder.
   *[other] { $count } files sent to this folder.
}
lab-sbx-downloaded = Copied to { $path }.
lab-sbx-folder-entry = Folder

# A sandbox's journal and its copy (lot L-25).
lab-sbx-tab-logs = Logs
lab-sbx-logs-reading = Reading the logs…
lab-sbx-logs-empty = Nothing written yet.
lab-sbx-logs-line = What the virtual machine and the image's program write: the last 200 lines, read again every 3 seconds. Errors in red.
lab-sbx-duplicate = Duplicate
lab-sbx-duplicating = Duplicating…
lab-sbx-model-save = Save as a preset
lab-sbx-model-saving = Saving the preset…
lab-sbx-model-save-line = The preset keeps its disk as it is and its settings: each sandbox made from it starts there.
lab-sbx-model-name = Preset name
lab-sbx-model-keep = Save
lab-sbx-model-badge = My preset
lab-sbx-model-line = Saved from a sandbox.
lab-sbx-model-from = Saved from a { $preset } sandbox.
lab-sbx-model-remove = Remove this preset
lab-sbx-model-saved = Preset « { $name } » saved: it is among the presets of « New sandbox ».
lab-sbx-dockerfile = From a Dockerfile…
lab-sbx-dockerfile-line = A preset built from a project's Dockerfile.
lab-sbx-dockerfile-title = The preset's Dockerfile
lab-sbx-build-starting = Getting the build ready…
lab-sbx-model-built = Preset « { $name } » built: it is among the presets of « New sandbox ».
lab-sbx-export = Export
lab-sbx-exporting = Exporting…
lab-sbx-exported = Exported to { $file }. This file makes the sandbox again on another computer with « Import… ».
lab-sbx-import = Import…
lab-sbx-import-title = Import a sandbox
lab-sbx-importing = Importing the sandbox…
lab-sbx-imported = Sandbox « { $name } » imported.

# A container's terminal, details and removal (lot L-27).
lab-ct-remove-ask = Delete the container { $name }? Its volumes are kept.
lab-ct-inspect = Inspect
lab-ct-details-reading = Reading the details…
lab-ct-image = Image
lab-ct-id = ID
lab-ct-command = Command
lab-ct-created = Made
lab-ct-exit = Exit code
lab-ct-restart = Automatic restart
lab-ct-mounts = Mounts
lab-ct-networks = Networks
lab-ct-variables = Variables
lab-ct-variables-hidden = { $names } (values hidden)
lab-ct-mount-rw = { $from } → { $to }, writable
lab-ct-mount-ro = { $from } → { $to }, read only
lab-ct-none = None
lab-ct-restart-no = No
lab-ct-restart-always = Always
lab-ct-restart-unless-stopped = Unless it was stopped
lab-ct-restart-on-failure = On failure

# What Docker keeps besides the containers (lot L-20).
lab-dk-containers = Containers
lab-dk-images = Images
lab-dk-volumes = Volumes
lab-dk-networks = Networks
lab-dk-reading = Reading what Docker keeps…
lab-dk-room = Images { $images } · volumes { $volumes } · build cache { $cache }
lab-dk-no-image = No image. Pull one, or start a project that builds one.
lab-dk-no-volume = No volume. A container keeps its data there from one start to the next.
lab-dk-no-network = No network.
lab-dk-projects = Compose projects
lab-dk-project-running = { $running } of { $total } running · { $dir }
lab-dk-project-stopped = Stopped · { $dir }
lab-dk-pull-label = Pull an image
lab-dk-pull-placeholder = python:3.13-slim
lab-dk-pull = Pull
lab-dk-pulling = Pulling { $image }…
lab-dk-pulled = { $image } is pulled.
lab-dk-pull-invalid = An image's name is written in lowercase, like python:3.13-slim or ghcr.io/org/app:v1.
lab-dk-untagged = Untagged ({ $id })
lab-dk-image-line = { $size } · { $count ->
        [0] unused
        [one] used by one container
       *[other] used by { $count } containers
    } · { $age } ago
lab-dk-size-unknown = size unknown
lab-dk-volume-line = { $size } · { $count ->
        [0] unused
        [one] mounted by one container
       *[other] mounted by { $count } containers
    }
lab-dk-with-project = { $line } · project { $project }
lab-dk-network-line = { $driver } · { $count ->
        [0] no container
        [one] one container
       *[other] { $count } containers
    }
lab-dk-network-builtin = { $driver } · Docker's own network
lab-dk-remove = Remove
lab-dk-remove-ask = Remove { $name }?
lab-dk-removing = { $what }…
lab-dk-removed = Removed.
lab-dk-freed = { $size } freed.
lab-dk-prune-images = Remove unused images
lab-dk-prune-cache = Empty the build cache
lab-dk-prune-volumes = Remove unused volumes
lab-dk-prune-networks = Remove unused networks
lab-dk-prune-images-ask = Remove every image no container uses? They will have to be pulled again.
lab-dk-prune-cache-ask = Empty the build cache? The next builds will take longer.
lab-dk-prune-volumes-ask = Remove every volume no container mounts? Their data will be lost.
lab-dk-prune-networks-ask = Remove every network no container is on?

# The project templates (lot L-14).
lab-templates = Project templates
lab-templates-line = A project ready to code, made in one click in your Projects folder.
lab-template-rust = Rust command-line tool
lab-template-rust-line = A cargo program: Cargo.toml and src/main.rs.
lab-template-rust-folder = rust-tool
lab-template-python = Python script
lab-template-python-line = A main.py and its requirements.txt, to run in a virtual environment (venv).
lab-template-python-folder = python-script
lab-template-node = Node.js app in TypeScript
lab-template-node-line = A package.json, a tsconfig.json and src/index.ts; npm install does the rest.
lab-template-node-folder = node-app
lab-template-go = Go program
lab-template-go-line = A go.mod and its main.go, to run with go run.
lab-template-go-folder = go-program
lab-open-sandbox = Open in a sandbox
lab-template-web = Static web page
lab-template-web-line = An index.html, its style sheet and its script, nothing to install.
lab-template-web-folder = web-page
lab-template-java = Java application with Maven
lab-template-java-line = A pom.xml and its main class, for Java 21.
lab-template-java-folder = java-app
lab-template-spring = Spring Boot API with PostgreSQL
lab-template-spring-line = A Java 21 API and its PostgreSQL database in Docker: make db-up, make run, make test.
lab-template-spring-folder = spring-api
lab-template-node-postgres = Node.js API with PostgreSQL
lab-template-node-postgres-line = A Node.js 22 server and its PostgreSQL database in Docker: make db-up, make run, make test.
lab-template-node-postgres-folder = node-api
lab-template-image = Dev container: { $image }
lab-customize = Name and folder…
lab-project-name = Project name
lab-project-name-rule = Lowercase letters, digits, dashes and underscores, 64 at most, a letter first.
lab-project-in = It will be made in { $folder }, with a git repository if git is installed.
lab-choose-folder = Choose the folder…
lab-choose-folder-title = Folder of the new project
lab-chooser-failed = The folder chooser could not open.
lab-project-exists = A folder of this name is already here: nothing was replaced.
lab-project-denied = You cannot write in this folder.
lab-project-failed = Writing failed; nothing was left half-done.
lab-project-made = { $name } is ready
lab-git-done = Git repository made.
lab-git-missing = No git repository: git is not installed.
lab-git-failed = No git repository: git init failed.
lab-open-terminal = Open in the terminal
lab-open-folder = Open the folder
lab-folder-failed = Evidence could not open.

# The tools (lot L-13).
lab-tools = Tools
lab-tools-line = The version of Rust, Node.js, Python and Java each project uses.
lab-tools-hint = Rust goes through rustup, Node.js, Python and Java through mise. For your shell to take the folder's version, turn mise on once with "mise activate".
lab-choose-project = Choose the project…
lab-choose-project-title = Folder of the project
lab-no-project = No project chosen
lab-no-project-line = Choose a project's folder to see the versions it pins and install the missing ones.
lab-project-reading = Reading the project…
lab-tool-rust = Rust
lab-tool-node = Node.js
lab-tool-python = Python
lab-tool-java = Java
lab-tool-pinned = Version { $version }, pinned in { $file }
lab-tool-not-pinned = No version pinned. The project takes your account's default one.
lab-tool-unreadable = { $file } names this tool in a form the Lab does not read.
lab-tool-installed = Installed
lab-tool-missing = Not installed
lab-rustup-missing = rustup is not installed. Add the Development module in Control Room, on the Modules page.
lab-mise-missing = mise is not installed. Add the Development module in Control Room, on the Modules page.
lab-pin = Pin…
lab-set-pin = Pin
lab-version = Version
lab-version-rule = Letters, digits, dots, dashes, underscores and +, 40 at most, no space.
lab-pin-in = It will be written in { $file }. The rest of the file does not change.
lab-pin-elsewhere = This project pins { $tool } in { $file }. Change the version in that file.
lab-pin-failed = The version was not written. The file was left as it was.
lab-install = Install
lab-installing = Installing { $tool } { $version }…
lab-install-done = { $tool } { $version } is installed.
lab-install-failed = The install failed (code { $code }). Its output is below.
lab-install-stopped = The install stopped before the end. Its output is below.
lab-install-cancelled = Install cancelled. Start it again to resume.

# The shortcuts, in the tooltips of the buttons they double (lot L-38).
lab-key-section-1 = Ctrl + 1
lab-key-section-2 = Ctrl + 2
lab-key-section-3 = Ctrl + 3
lab-key-section-4 = Ctrl + 4
lab-key-new = Ctrl + N
lab-key-terminal = Ctrl + T
lab-key-refresh = F5
lab-key-tabs = Ctrl + Page Down or Page Up
