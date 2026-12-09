# The Lab

`desktop/lab` is the Lab (J9), the development environment of the desktop: « Labo » in French.
Its program is `sherlockos-lab`, its app id and desktop entry `lab`, its icon `lab` (the green
tile of `sherlock_ui::app_icon::AppIcon::Lab`). The Labo board (`docs/design/planches/Labo.dc.html`
and its light twin) draws it. It comes in lots: L-10 lays its window and its navigation, L-11
lists the containers, starts, stops and restarts them and reads their logs; the sandboxes (L-12), the tools (L-13) and the project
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
| `captures_of_the_lab` | `target/tmp/lab-<reading/absent/stopped/denied/containers/logs>-<dark/light>-<1080p/small>-tiny-skia.png`; `lab-containers-dark-1080p` and `lab-containers-light-small` are references of `visual-check` |

`cargo test -p docker-engine` checks the client: an answer read whole, chunked or bounded; the
containers, their ports and the room read from Docker's answers; a log's frames, colors and
tail; Docker's times (RFC 3339) to the second.

Not tried for real: the window in a session, the start of the service through polkit, a real
Docker (its logs with and without a terminal, a stop that takes its 10 s, a restart).
