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
lab-failed-refused = Docker refused: { $message }
lab-failed-silent = Docker did not answer in time. Try again in a moment.
lab-logs-title = Logs of { $name }
lab-logs-line = The last { $count } lines of its output.
lab-logs-reading = Reading the logs…
lab-logs-empty = This container has not written anything yet.
lab-back = Back
lab-follow = Follow

# The sandboxes (lot L-12).
lab-sandboxes = Sandboxes
lab-sandboxes-line = A throwaway space to try code without touching the system.
lab-new-sandbox = New sandbox
lab-no-sandbox = No sandbox yet. Each one starts without network and without access to your files.
lab-sandbox-name = Name, for example try-script
lab-sandbox-name-rule = Lowercase letters, digits and dashes, 32 at most, no dash first.
lab-sandbox-name-taken = This name is taken.
lab-sandbox-sealed = It starts without network and without access to your files. The image is downloaded if missing.
lab-create = Create
lab-creating = Creating…
lab-cancel = Cancel
lab-sandbox-frozen = Frozen
lab-network-cut = Network cut
lab-network-open = Network open
lab-terminal = Terminal
lab-freeze = Freeze
lab-thaw = Resume
lab-launch = Start
lab-cut-network = Cut the network
lab-open-network = Open the network
lab-throw-away = Throw away
lab-throw-away-ask = Throw away { $name } and all it holds?
lab-shell-failed = The terminal could not open.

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
lab-template-web = Static web page
lab-template-web-line = An index.html, its style sheet and its script, nothing to install.
lab-template-web-folder = web-page
lab-template-java = Java application with Maven
lab-template-java-line = A pom.xml and its main class, for Java 21.
lab-template-java-folder = java-app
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
