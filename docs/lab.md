# The Lab

`desktop/lab` is the Lab (J9), the development environment of the desktop: « Labo » in French.
Its program is `sherlockos-lab`, its app id and desktop entry `lab`, its icon `lab` (the green
tile of `sherlock_ui::app_icon::AppIcon::Lab`). The Labo board (`docs/design/planches/Labo.dc.html`
and its light twin) draws it. It comes in lots: L-10 lays its window and its navigation, L-11
lists the containers and acts on them; the sandboxes (L-12), the tools (L-13) and the project
templates (L-14) follow.

## The window (lot L-10)

An `xdg_toplevel` window made by `iced_exwlshell`, as Sherlock's application (ADR 0029), 1180
by 720 at first. It follows the theme of the appearance file live, with its fade (ADR 0019).

| Part | What it shows |
| --- | --- |
| Title bar | The Lab's icon, « Labo », « Tout pour développer, déjà en place », the three window buttons; a drag moves it, a double click maximizes it |
| Sections, on the left (208) | One entry per section, with its count: « Conteneurs » (how many Docker lists). Only the sections that do something are there: no « bientôt » entry; each later lot adds its own |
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
| Running | `/version` answers | Its version on the card, the containers in « Conteneurs » |

**The permissions are Docker's own.** The Lab acts as the user, through the socket: whoever is in
`docker` reaches it (the administrators, given it by `sherlockos-docker-group`,
`docs/containers.md`), nobody else. The Lab never asks for more: no `sudo`, no `pkexec`; only the
start of the service goes through polkit, as Control Room's. Sherlock's consent broker (ADR 0031)
is for Sherlock's actions, not for the user's clicks.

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
| `captures_of_the_lab` | `target/tmp/lab-<state>-<dark/light>-<1080p/small>-tiny-skia.png` |

`cargo test -p docker-engine` checks the client: an answer read whole, chunked or bounded; the
containers and the room read from Docker's answers.

Not tried for real: the window in a session, the start of the service through polkit, a real
Docker.
