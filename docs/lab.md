# The Lab

`desktop/lab` is the Lab (J9), the development environment of the desktop: « Labo » in French.
Its program is `sherlockos-lab`, its app id and desktop entry `lab`, its icon `lab` (the green
tile of `sherlock_ui::app_icon::AppIcon::Lab`). The Labo board (`docs/design/planches/Labo.dc.html`
and its light twin) draws it. It comes in lots: L-10 lays its window and its navigation, L-11
lists the containers, starts, stops and restarts them and reads their logs, L-12 makes the
sandboxes, freezes them, cuts their network and throws them away; the tools (L-13) and the
project templates (L-14) follow.

## The window (lot L-10)

An `xdg_toplevel` window made by `iced_exwlshell`, as Sherlock's application (ADR 0029), 1180
by 720 at first. It follows the theme of the appearance file live, with its fade (ADR 0019).

| Part | What it shows |
| --- | --- |
| Title bar | The Lab's icon, « Labo », « Tout pour développer, déjà en place », the three window buttons; a drag moves it, a double click maximizes it |
| Sections, on the left (208) | One entry per section: « Bacs à sable » and « Conteneurs » with their count (how many of each Docker lists), « Modèles de projet ». Only the sections that do something are there: no « bientôt » entry; each later lot adds its own |
| Docker's card, at the foot | A dot and the engine's state: « En marche · 29.1.0 » (green), « Pas installé » (grey), « Arrêté », « Sans accès » (amber), « Lecture de Docker… » until Docker answers |
| The section open | Its title in Space Grotesk and its line, then its content |

### Docker's states

The Lab reads Docker through its API on the system's socket, `/run/docker.sock` (ADR 0009,
`docs/containers.md`), with the workspace's client, `desktop/docker-engine` (ADR 0034's way: one
HTTP/1.1 request per connection, bounded in time and size, no `docker` command, no shell),
shared with Control Room's « Conteneurs » page. It reads it as the window opens, then every
3 s while it stays open, in a task, off the interface thread. Docker missing is a state of its
own (ADR 0060), and each state says what to do:

| State | How it is known | What the Lab says |
| --- | --- | --- |
| Not installed | No `/usr/bin/dockerd` | « Docker n'est pas installé »: add the Development module in Control Room, on the Modules page |
| Stopped | The socket is missing or refuses | « Docker est arrêté », and « Démarrer Docker »: `systemctl start --no-block docker.service`, for which polkit asks an administrator's password; a refusal is said under the button |
| No access | The socket answers `EACCES`: the account is not in `docker` | « Ton compte n'a pas accès à Docker », with the command an administrator runs (`sudo gpasswd -a <account> docker`) and the login to do again after |
| Running | `/version` answers | Its version on the card, the containers in « Conteneurs » (below) |

**The permissions are Docker's own.** The Lab acts as the user, through the socket: whoever is in
`docker` reaches it (the administrators, given it by `sherlockos-docker-group`,
`docs/containers.md`), nobody else. The Lab never asks for more: no `sudo`, no `pkexec`; only the
start of the service goes through polkit, as Control Room's. Sherlock's consent broker (ADR 0031)
is for Sherlock's actions, not for the user's clicks.

## The containers (lot L-11)

« Conteneurs » lists every container Docker knows, running or not (`/containers/json?all=1`),
the running ones first, then by name, in one card; « Actualiser » reads Docker at once, besides
the read every 3 s. Each row holds:

| Part | What it shows |
| --- | --- |
| Name | The container's name in the code font, its image and its Compose project under it |
| State | A dot and the state: « En marche depuis 3 h » (green: when it started, asked of Docker with `GET /containers/{id}/json` for the running ones only, said in its largest whole unit), « En pause », « Redémarrage » (amber), « Arrêté », « Créé » (grey) |
| Ports | As `docker ps` writes them: `3000→3000/tcp` when published on the host, `9229/tcp` when only exposed; a port Docker lists for IPv4 and IPv6 once |
| Actions | « Arrêter » and « Redémarrer » while it runs, « Démarrer » otherwise, « Journal » always. While Docker acts on one container, its buttons give way to « En cours… » and no other action can be pressed; the list is read again once Docker answers |

Under 820 px of list, the actions go under the name and the state. Docker's refusal of an action
is said under its row: « Ce conteneur n'existe plus. » (404), « Docker a refusé : <its own
message> » (its first line, in English, bounded), « Docker n'a pas répondu à temps. » (the
socket silent, 40 s at most for an action; a stop or a restart gives the container 10 s before
Docker kills it).

**« Journal »** opens the container's logs in place of the list: its last 500 lines of standard
output and error (`/containers/{id}/logs?stdout=1&stderr=1&tail=500`), in the code font,
without a terminal's colors, each line cut at 2,000 characters. Without a terminal Docker
frames each write (8 bytes: its stream, its length), which the client takes off; with one, the
bytes are as they are. « Suivre », on for a running container, reads them again with each tick
and keeps the end in sight: it is a read every 3 s, not Docker's stream (`follow=1`), which
the client's one bounded request per connection cannot hold. « Retour » goes back to the list.

## The sandboxes (lot L-12)

ADR 0010 builds the Lab's sandboxes on Docker: throwaway places to try code or a command, with
the network cut and the home folder hidden. A sandbox is a container with the label
`org.sherlockos.lab.sandbox`; « Bacs à sable » lists those, « Conteneurs » the others. They are
not Sherlock's sandboxes, which run under bubblewrap without Docker (ADR 0061, `docs/sherlockd.md`)
and are not shown here.

**« Nouveau bac à sable »** opens a form: a name (1 to 32 lowercase letters, digits and `-`, not
`-` first, and not a container's already; the form says what is wrong before anything is sent)
and an image among five, `debian:stable-slim` (the default), `ubuntu:24.04`, `alpine:3`,
`python:3-slim`, `node:22-slim`. « Créer » sends `POST /containers/create?name=<name>` with:

| Field | Value | Why |
| --- | --- | --- |
| `Cmd` | `sleep infinity` | It stays up, for its shell |
| `HostConfig.NetworkMode` | `none` | The network cut from its birth: only its loopback |
| `Binds`, `Mounts` | empty | No folder of the machine, the home folder least of all |
| `Privileged` | `false`, Docker's default capabilities | |
| `SecurityOpt` | `no-new-privileges:true` | No setuid program gains a right |
| `Memory`, `MemorySwap` | 2 GiB, no swap besides | A runaway script does not take the machine's memory |
| `PidsLimit` | 512 | Nor fork without end |

then starts it. An image not on the machine (`404`) is pulled first (`POST /images/create`,
10 min at most; Docker says a failure in the lines of its answer), and the creation asked again.
While Docker works, the button says « Création… »; its refusal is said under the form.

Each row holds the name and image, the state (« Figé » for a paused one) and the network
(« Réseau coupé », « Réseau ouvert » in amber), and the actions:

| Action | When | What Docker is asked |
| --- | --- | --- |
| « Terminal » | Running | Nothing: `sherlockos-terminal --sandbox <name> -e docker exec -it <id> sh`, its tab « bac à sable : <name> » (`docs/terminal.md`), with Docker's id, never what was typed |
| « Figer », « Reprendre » | Running, frozen | `POST /containers/{id}/pause`, `unpause` |
| « Ouvrir le réseau » | Cut | `POST /networks/none/disconnect` (made in `none`, which shares with no other network; its refusal is let go), then `POST /networks/bridge/connect`: Docker's default bridge |
| « Couper le réseau » | Open | `POST /networks/bridge/disconnect`, forced |
| « Lancer » | Stopped | `POST /containers/{id}/start`, as a container's « Démarrer » |
| « Jeter » | Always | First « Jeter <name> et tout ce qu'il contient ? », then `DELETE /containers/{id}?v=1&force=1`: killed and removed with its anonymous volumes |

As for the containers, one action at a time, « En cours… » meanwhile, Docker's refusal under
its row; the list is read again once Docker answers. A change that does not fit the state, or
« Jeter » not confirmed, is not sent.

Decided here, since ADR 0010 leaves it open: the network cut by `none` rather than by a network
of its own (if opening fails, the sandbox stays cut); the throw-away by force in one request
rather than a stop then a removal (a sandbox has nothing to save); the memory and process bounds
above, Docker's default capabilities kept so that a package manager works once the network is
open.

## The project templates (lot L-14)

« Modèles de projet » holds a small catalog shipped with the Lab: each template's files are in
`desktop/lab/templates/<id>/`, embedded in the program (`include_str!`), so a project is made
without the network. Each row shows the template's icon, name, line and the image of its dev
container, then « Nom et dossier… » and « Créer ».

| Template | Files | Dev container |
| --- | --- | --- |
| « Outil Rust en ligne de commande » (`outil-rust`) | `Cargo.toml`, `src/main.rs`, `README.md`, `.gitignore` | `rust:1` |
| « Script Python » (`script-python`) | `main.py`, `requirements.txt` (empty), `README.md` (the venv's commands), `.gitignore` | `python:3-slim` |
| « App Node.js en TypeScript » (`app-node`) | `package.json`, `tsconfig.json`, `src/index.ts`, `README.md`, `.gitignore` | `node:22-slim` |
| « Page web statique » (`page-web`) | `index.html`, `style.css`, `script.js`, `README.md` | None |
| « Application Java avec Maven » (`app-java`) | `pom.xml` (Java 21), `src/main/java/app/App.java`, `README.md`, `.gitignore` | `maven:3-eclipse-temurin-21` |

`{{name}}` in a file becomes the project's name. The dev container is a
`.devcontainer/devcontainer.json` naming the image, for an editor that opens a project in its
container: the Lab pulls nothing and starts nothing.

**« Créer »** is the one click: the project gets the template's folder name (`outil-rust`,
`rust-tool` in English), or the first free one of `-2` to `-99`, in the projects' folder,
`~/Projets` (Evidence's « Projets », `~/Projects` in English), made when missing. **« Nom et
dossier… »** opens a form first: the name (1 to 64 lowercase letters, digits, `-` and `_`, a
letter first: a folder's and a package's name, never a path; the form says what is wrong before
anything is written) and « Choisir le dossier… », the desktop's folder chooser through
xdg-desktop-portal's `FileChooser` (`directory`, on the session bus, as the games app asks for a
file).

In a task, off the interface thread, the project's folder is made alone first (`mkdir`, never
an existing one, even empty: « Un dossier de ce nom existe déjà ici : rien n'a été remplacé. »),
the files written in it with `O_EXCL`, and the folder removed whole if one fails; then
`git init -q` runs there when git is installed (without a commit: no name or e-mail is asked).
One project at a time; « Création… » meanwhile. The project made is said in a card, with
whether git made its repository, and:

| Button | What runs |
| --- | --- |
| « Ouvrir dans le terminal » | `sherlockos-terminal --working-directory <folder>` (`docs/terminal.md`) |
| « Ouvrir le dossier » | `evidence <folder>`, the file manager |
| « Fermer » | Nothing: the card goes |

Decided here: **no sandbox for a project.** A sandbox sees no folder of the machine (ADR 0010,
L-12 above), and a project is a folder: a « Dans un bac à sable » choice would make a sandbox
without the project in it, so there is none. A project is not one of Sherlock's projects either
(ADR 0058): nothing is added to Sherlock's application. The plan's criterion names a Spring and
Postgres template; the catalog holds a plain Maven one, which needs no download to be written
(Spring needs its dependencies from the network at the first build).

## Packaging

The package `sherlockos-lab` ships `/usr/lib/sherlockos/sherlockos-lab`, its link
`/usr/bin/sherlockos-lab` and `lab.desktop`. It belongs to the module Development (ADR 0060,
`docs/modules.md`): `sherlockos-module-development` depends on it, beside Docker.

## Tests

`cargo test -p lab` (`src/app/tests.rs`), against a fake Docker on a socket of the test, never
the machine's:

| Test | What it checks |
| --- | --- |
| `docker_missing_stopped_and_closed_are_said_apart` | Each state of the engine read and said with what to do; « Démarrer Docker » asked once, its wait, polkit's refusal |
| `a_running_docker_is_read_through_its_socket_and_counted_in_the_sections` | The version and the containers read through the socket, reads only; the count beside « Conteneurs »; the section's entry |
| `the_tick_waits_for_the_read_under_way` | No second read while one runs |
| `the_window_speaks_english_too` | The texts of `lab.ftl` in English |
| `the_containers_are_listed_with_their_state_ports_and_uptime` | The list from the fake: names, images, projects, ports, uptime; when it started asked for the running container only; each button's message |
| `an_action_goes_to_docker_once_and_its_refusal_is_said` | An action that does not fit the state is not sent, one at a time, « En cours… »; Docker's answers read (204, 304, 404, its message, a silent socket), an id that is not Docker's never sent; each refusal said |
| `the_logs_are_read_followed_and_closed` | Docker's frames taken off and the colors left out; followed, read again with each tick, one read at a time; another container's lines left; « Suivre » and « Retour » |
| `an_uptime_is_said_in_its_largest_unit` | Seconds, minutes, hours, days |
| `the_sandboxes_are_listed_apart_with_their_state_and_network` | The label tells them apart; frozen, network open or cut, stopped; each button's message |
| `a_sandbox_is_named_checked_and_made_sealed` | A wrong or taken name never sent; « Création… », Docker's refusal; the body sent (network `none`, no folder); an image pulled when missing, its failure read from its lines |
| `a_sandbox_is_frozen_cut_and_thrown_away_once_confirmed` | A change that does not fit is not sent, « Jeter » only once confirmed, one at a time; the requests of each change |
| `a_running_sandbox_s_shell_opens_in_the_terminal` | A fake terminal given `--sandbox <name> -e docker exec -it <id> sh` for the running one only; a missing terminal said |
| `the_sandboxes_speak_english_too` | The sandboxes' texts in English |
| `a_template_makes_its_project_in_one_click` | « Créer » sends the template, one at a time, « Création… »; the files written with the name, `.gitignore` and the dev container; a fake git run in the folder; the next free name; without git, the project all the same |
| `a_project_is_named_placed_and_never_written_over` | A wrong name not sent; the chooser's folder and its failure; a folder already there left as it was; a name that is a path, a parent that is a file refused |
| `a_project_made_opens_in_the_terminal_and_in_evidence` | Fake programs given `--working-directory <folder>` and `<folder>`; each missing one said |
| `the_templates_speak_english_too` | The templates' texts in English; every default folder name a valid name in both languages |
| `captures_of_the_lab` | `target/tmp/lab-<reading/absent/stopped/denied/containers/logs/sandboxes/templates>-<dark/light>-<1080p/small>-tiny-skia.png`; `lab-containers-dark-1080p`, `lab-containers-light-small`, `lab-sandboxes-dark-1080p`, `lab-sandboxes-light-small`, `lab-templates-dark-1080p` and `lab-templates-light-small` are references of `visual-check` |

`cargo test -p docker-engine` checks the client: an answer read whole, chunked or bounded; the
containers, their ports and the room read from Docker's answers; a log's frames, colors and
tail; Docker's times (RFC 3339) to the second; a sandbox's name checked, and what it is made
with (`sandbox.rs`).

Not tried for real: the window in a session, the start of the service through polkit, a real
Docker (its logs with and without a terminal, a stop that takes its 10 s, a restart). For the
sandboxes, against a real Docker: a script in one reaching neither the network nor the home
folder (ADR 0010's proof, plan's criterion of L-12), the network opened from `none` and cut
again, a pull of each image, the shell in the terminal. For the templates: the portal's folder
chooser in a session, the terminal and Evidence opened on a project, a build of each template
(only the Rust and Python ones were run, by hand; the Node, Java and dev container ones were
not, nor their images).

`templates.rs` checks a project's name and that every template's files are relative and small;
`chooser.rs` the portal's `file://` answers.
