# The Lab

`desktop/lab` is the Lab (J9), the development environment of the desktop: « Labo » in French.
Its program is `sherlockos-lab`, its app id and desktop entry `lab`, its icon `lab` (the green
tile of `sherlock_ui::app_icon::AppIcon::Lab`). The Labo board (`docs/design/planches/Labo.dc.html`
and its light twin) draws it. It comes in lots: L-10 lays its window and its navigation, L-11
lists the containers, starts, stops and restarts them and reads their logs, L-12 makes the
sandboxes, freezes them, cuts their network and throws them away, L-14 makes projects from
templates and L-13 pins and installs a project's tools. L-18 moves the sandboxes to the microVMs
of `sandbox-engine` (ADR 0069), with presets, live usage and snapshots.

## The window (lot L-10)

An `xdg_toplevel` window made by `iced_exwlshell`, as Sherlock's application (ADR 0029), 1180
by 720 at first. It follows the theme of the appearance file live, with its fade (ADR 0019).

The keyboard (lot UX-09b; until then the Lab took the pointer only, no key was read): Tab and
Shift + Tab move the focus through every control of the window, and what takes it is scrolled
into view (`app::key`, `focus::advance_seen`). Escape closes what is open in the section
shown, one thing at a time, as the button that closes it would (`App::back`): the logs of a
container; a sandbox's removal asked, then the form of a new one, then a timeline; the form
of a project, then the project made; the form of a version, then an install that ended. An
install that runs is never cancelled by Escape: « Annuler » stays a choice made on purpose.
Tests (`app/keyboard_tests.rs`, on `sherlock_ui::probe`):
`everything_the_pointer_presses_the_keyboard_presses_too` in the four sections and their
open states, `tab_walks_every_stop_once_and_shift_tab_walks_back`,
`escape_closes_what_is_open_one_thing_at_a_time`. The dropdowns are stops of Tab whose
choice the arrows change in place.

Shortcuts (lot L-38), each the key of a button, said in its tooltip: Ctrl + 1 to 4 open the
sections (the keys of the row of digits, whatever the layout writes on them, AZERTY's
included); Ctrl + N is « Nouveau bac à sable » from any section, a sandbox's page closed first;
on a sandbox's page, Ctrl + T is its « Terminal » and Ctrl + Page Down or Up (or Ctrl + Tab and
Ctrl + Shift + Tab) go round its tabs; F5 or Ctrl + R read everything again, as « Actualiser ».
A key does nothing where its button is not shown or waits (`App::shortcut`). Tests: the pages
of a sandbox, its files, a model's name asked and the advanced form, a container's details
and its removal asked are reached whole at the keyboard
(`every_page_of_a_sandbox_is_reached_at_the_keyboard`,
`a_container_s_details_are_reached_at_the_keyboard`); in a window 900 by 600, every stop of
every page, once focused, is scrolled whole into view with its ring, and Tab goes down a page
as it reads (`on_every_page_the_focus_goes_down_as_it_reads_and_is_seen`);
`the_shortcuts_do_what_their_buttons_do`.

| Part | What it shows |
| --- | --- |
| Title bar | The Lab's icon, « Labo », « Tout pour développer, déjà en place », the three window buttons; a drag moves it, a double click maximizes it |
| Sections, on the left (208) | One entry per section: « Bacs à sable » and « Conteneurs » with their count (how many of each Docker lists), « Modèles de projet », « Outils ». Only the sections that do something are there: no « bientôt » entry; each later lot adds its own |
| Docker's card, at the foot (on « Conteneurs » only since lot L-43) | A dot and the engine's state: « En marche · 29.1.0 » (green), « Pas installé » (grey), « Arrêté », « Sans accès » (amber), « Lecture de Docker… » until Docker answers |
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

The page shown arrives (lot UX-11): a section that opens, a container's logs, a sandbox's page
and the way back from them rise 12 px into place while they fade in, in 250 ms, as every page
of the desktop does (`motion::Appear::PAGE`, as Supplies; `app/pages.rs`). The same section
asked again does not move. Frames are asked only while a page arrives; under « Réduire les
animations » it is there at once. The tests draw a page in place
(`a_section_that_opens_arrives` checks the arrival).

## The containers (lot L-11)

« Conteneurs » lists every container Docker knows, running or not (`/containers/json?all=1`),
the running ones first, then by name, in one card; « Actualiser » reads Docker at once, besides
the read every 3 s. Each row holds:

| Part | What it shows |
| --- | --- |
| Name | The container's name in the code font, its image and its Compose project under it |
| State | A dot and the state: « En marche depuis 3 h » (green: when it started, asked of Docker with `GET /containers/{id}/json` for the running ones only, said in its largest whole unit), « En pause », « Redémarrage » (amber), « Arrêté », « Créé » (grey) |
| Ports | As `docker ps` writes them: `3000→3000/tcp` when published on the host, `9229/tcp` when only exposed; a port Docker lists for IPv4 and IPv6 once |
| Actions | « Terminal », « Arrêter » and « Redémarrer » while it runs, « Démarrer » otherwise, « Journal », « Inspecter » and « Supprimer » always (lot L-27). While Docker acts on one container, its buttons give way to « En cours… » and no other action can be pressed; the list is read again once Docker answers |

Under 820 px of list, the actions go under the name and the state. Docker's refusal of an action
is said under its row: « Ce conteneur n'existe plus. » (404), what Docker's own message
means in our words (lot UX-08, `sherlock_ui::said::docker`: a port taken, a name taken, an
image that cannot be found, no room left, a container that still runs, an account without
access, the network; « Docker a refusé cette action. » for anything else), with its message
(its first line, in English, bounded) folded under « Détails » (`component::failure`, which
the keyboard reaches; the same under a Compose project and under the shelf of images,
volumes and networks), « Docker n'a pas répondu à temps. » (the
socket silent, 40 s at most for an action; a stop or a restart gives the container 10 s before
Docker kills it).

**A container's terminal, details and removal (lot L-27).** « Terminal » opens Inquiry on
`docker exec -it <id>` with its bash, else its sh (`-e`, in a process group of its own, as a
sandbox's terminal); « Le terminal n'a pas pu s'ouvrir. » under its row when Inquiry did not
start. « Inspecter » reads `GET /containers/{id}/json` (`docker-engine/src/inspect.rs`) and shows
under its row its « Identifiant » (twelve digits, as `docker ps` shows it, with the kit's copy
button that says it copied, lot UX-33b), its image, entrypoint and command, when it was made, its exit code once stopped,
its restart policy said in words, its mounts (a volume's name or the folder, where it is seen,
writable or not), its networks and its variables' **names only**: their values, often a
password, are never read into the Lab. « Inspecter » again, or Escape, closes them. « Supprimer »
asks first on its row (« Supprimer le conteneur shop-db-1 ? Ses volumes sont gardés. »,
« Annuler » or Escape), then `DELETE /containers/{id}?force=true`, stopped first when it runs,
its volumes kept (`v` is not given).

**« Journal »** opens the container's logs in place of the list: its last 500 lines of standard
output and error (`/containers/{id}/logs?stdout=1&stderr=1&tail=500`), in the code font,
without a terminal's colors, each line cut at 2,000 characters. Without a terminal Docker
frames each write (8 bytes: its stream, its length), which the client takes off; with one, the
bytes are as they are. « Suivre », on for a running container, reads them again with each tick
and keeps the end in sight: it is a read every 3 s, not Docker's stream (`follow=1`), which
the client's one bounded request per connection cannot hold. « Retour » goes back to the list.

### Images, volumes, networks and Compose (lot L-20)

Over the list, four shelves: « Conteneurs », « Images », « Volumes », « Réseaux » (a segmented
control). The three last read `GET /system/df` and `GET /networks` when they open and on
« Actualiser », and say the room taken first: « Images 2 Go · volumes 51 Mo · cache de build
300 Mo » (the images' layers once each, as Docker counts them).

| Shelf | A row | What can be done |
| --- | --- | --- |
| Images | Its tags (« Sans nom (3c00…) » for a dangling one), its size, how many containers use it, its age | « Supprimer » for an image no container uses; « Supprimer les images inutilisées » (`/images/prune` with `dangling=false`, as `docker image prune -a`); « Vider le cache de build » (`/build/prune`); « Télécharger une image »: a reference in lowercase (`python:3.13-slim`, `ghcr.io/org/app:v1`) pulled through `/images/create`, then asked for, which says whether it came |
| Volumes | Its name, size (« taille inconnue » when Docker could not measure it), how many containers mount it, its Compose project | « Supprimer » for one no container mounts; « Supprimer les volumes inutilisés » (named ones too, `all=true`) |
| Networks | Its name, driver, how many containers are on it; Docker's own (`bridge`, `host`, `none`) said so | « Supprimer » for one no container is on and not Docker's own; « Supprimer les réseaux inutilisés » |

Each removal and prune asks first, in place of its button (« Supprimer node:22 ? », « Supprimer
tous les volumes qu'aucun conteneur ne monte ? Leurs données seront perdues. »), one at a
time; what it freed or Docker's refusal is said under the buttons. What is in use is refused
before any request, and only an id or a name Docker could have given goes into a path.

**Compose projects.** A card over the containers lists every project seen since the Lab opened,
from its containers' labels (`com.docker.compose.project`, its `working_dir` and
`config_files`): « 1 sur 2 en marche · ~/shop » with « Arrêter » (`docker compose -p shop
--project-directory ~/shop -f compose.yaml down`), or « Arrêté » with « Démarrer » (`up -d`): a
project stopped with `down` has no container left, and stays on the card to be started again.
Compose's last line is said when it fails. The project's name must be one Compose gives
(lowercase letters, digits, `_` and `-`).

**Usage.** While the containers are shown, each tick reads the running ones' counters side by
side (`/containers/{id}/stats?stream=false&one-shot=true`): their row says « Processeur 12 % ·
340 Mio sur 2 Gio » once read twice, the memory without the page cache that can be dropped, as
`docker stats`.

## The sandboxes (lots L-12, L-18, L-22 to L-25)

Since lot L-18, « Bacs à sable » shows the sandboxes of `sandbox-engine` (ADR 0069,
`docs/sandboxes.md`): microVMs made by rootless Podman with `krun`, from any OCI image. The view
asks the engine for everything, in a task off the interface thread, and reads it again every
three seconds with Docker. Docker is not needed: the section works with Docker absent. The
sandboxes of lot L-12, Docker containers labelled `org.sherlockos.lab.sandbox`, now show among
« Conteneurs », where they can be stopped and removed.

**What the engine offers** heads the section. With microVMs, nothing is said. Without KVM or
without `krun`, a card says « Isolation réduite… » and why, and sandboxes are still made, each
card's badge « conteneur » in amber. Without Podman, the guest or sub-ids, a notice says what is
missing and what to do, and nothing is offered.

**« Nouveau bac à sable »** opens the form on « Linux vierge ». An empty list shows the presets
at once, and a click on one opens the form on it.

- The presets are tiles: each its name, line and network, and whether its image is here:
  « Prête », « À télécharger », or the share of its download, a bar at its foot while it is
  prepared (lot L-22). A click takes its image, size,
  network, ports and kind (throwaway or kept), and a name free among the sandboxes (`python`,
  then `python-2`…).
- « Dossier partagé »: « Choisir un dossier… » asks the portal's chooser. The engine's rules
  (`places::check`) judge the folder at once: never the home folder, a folder of secrets or the
  system's. « Modifiable depuis le bac à sable » makes it writable; it is seen under `/projet`.
- « Tester un fichier suspect » adds « Fichier à examiner »: the file chosen is copied to
  `/suspect` once the sandbox runs, never shared, and « Créer » waits for it.
- « Options avancées » opens the processors (1 to 16), the memory (512 Mio to 16 Gio), the disk
  (5 to 100 Gio), the network (« Coupé », « Ouvert », « Liste autorisée » and its domains), the
  ports, and « Le garder après l'arrêt ».
- « Créer et démarrer » checks the spec as the engine does (the name, a port, a domain), says
  what is wrong under the form, then makes the sandbox: the image pulled if missing, the
  network, the VM started and its guest answering. The form stays until then and says each
  step with a spinner: « Téléchargement de l'image… 43 % » and its bar, « Création du bac à
  sable… », « Démarrage de la machine virtuelle… » (lot L-22). The engine runs on a thread of
  its own and sends each step as it comes; while the same image is being prepared, the form
  shows the preparation's share.

**The presets' images are prepared ahead** (lot L-22, `docs/sandboxes.md`, « How long it
takes »). Once the engine is read ready, the Lab lists Podman's images once, and pulls in the
background, one after the other, the light presets' (Linux, Python, Node) never prepared at
their version. « Préparer tous les modèles » under the presets queues the others (Rust's, the
agent's, the browser's: hundreds of Mio). A preparation that fails says so under the presets,
« L'image de « Python » n'a pas pu être téléchargée. » and why; the others go on. The disk's
sizes are not read while an image comes down.

**Each sandbox is a card** (redrawn in lot L-43).

- Its first line: its name, its state as a pill (« en marche » green, « figé » amber,
  « arrêté » grey, « échec » in salmon while its last start failed, lot L-42), the badge of its
  isolation (« microVM », or « conteneur » in amber) and of its kind (« jetable »,
  « persistant »). Nothing on the right: no gap across a large screen.
- Under it, in small grey: its preset, its image and its network (« Réseau limité à 10
  domaines »); while it runs « Processeur 12 % · 340 Mio sur 4 Gio », read from its cgroup at
  each read (its path asked of Podman once per start); the processor once read twice.
- Its folder (« ~/Projets/site partagé en écriture »), each published port as « Port 5800 » with
  « Ouvrir dans le navigateur » (`xdg-open http://127.0.0.1:<port>/`, the host's port is the
  browser's business; the guest's port is not offered).
- What failed, in salmon, from the VM's own words (lot L-42).
- Its actions: one first, for its state (« Terminal » while it runs, « Reprendre » frozen,
  « Démarrer » stopped), then « Arrêter » while it runs and « Détails », then « Plus ». « Plus »
  (« Moins » once open) shows the rest in a menu under them: « Figer » while it runs, and apart
  under a line, « Supprimer » in salmon, which asks « Supprimer <name> avec son disque et ses
  instantanés ? » first. A choice in the menu closes it.
- One action at a time; on its card meanwhile, a spinner and what is done (« Démarrage… »,
  « Arrêt… », « Suppression… »); the engine's refusal under it.
  A sandbox stopped for its disk says so.

The presets and the models are tiles drawn as cards, the chosen one's border in the accent; the
form names its field « Nom », labelled as « Dossier partagé » is, above « Créer et démarrer ».
Docker's card, at the sidebar's foot, is on « Conteneurs » only: on the sandboxes' pages it
spoke of an engine they do not use.

What the others do, which the cards follow (lot L-43; from their releases as known when it was
written, not measured side by side): OrbStack lists its machines with a state dot and one obvious
way in (a terminal), the rest in a context menu; Docker Desktop gives each container row
start or stop and a « ⋮ » menu, the bin last; GNOME Boxes shows a state under each machine's name
and puts pause, properties and delete in a menu, delete undoable; UTM has one large « play » per
machine and edit, share and delete in its toolbar, delete confirmed. All four: one primary action
at most, the state next to the name, deleting set apart and never beside the primary action.

**An image of one's own (lot L-31).** « Options avancées » of « Nouveau bac à sable » ends
with « Image »: the preset's image in grey, or any image of a registry written as Docker writes
it (`postgres:16`, `bitnami/redis`, `ghcr.io/owner/tool:1`), completed for Podman
(`docker.io/library/postgres:16`). The rest of the form stays the preset's; the image is
downloaded if missing, and its own program (the database, the server) starts beside the
terminal unless a start command replaces it. « Enregistrer comme modèle » then keeps such a
sandbox as a preset of one's own.

**Models of one's own (lot L-30).** « Enregistrer comme modèle » on a sandbox's page asks a name
(the sandbox's by default), then keeps the sandbox as it is: its disk and its settings
(« Enregistrement du modèle… », then where to find it). The models follow the presets as tiles of their own, « Mon
modèle » on each, the preset they came from and their network said; a click fills the form from
the model (its sizes, network, ports, folder, variables, start command), named after it.
« Retirer ce modèle », beside « Créer et démarrer » while a model is chosen, forgets it.

**Models from a Dockerfile (lot L-36).** The last tile, « Depuis un Dockerfile… » (« Un modèle
construit à partir du Dockerfile d'un projet. », `podman build` under it), opens the portal's
chooser; the file's folder names the model and is the build's context. While it builds, the
tile shows its name, a spinner, the step under way (« Étape 2 sur 5 : RUN apt-get install… »)
and a bar; once built, « Modèle « api » construit : … », the model among the tiles, chosen in
the open form. A failure is said under the tiles in plain words (which line of the Dockerfile,
the image of `FROM` not found, no network, a file to copy missing, the step that failed with
its code), the step's last lines under it in the code font (`docs/sandboxes.md`).

**A sandbox's page** (lot L-23): « Détails » on its card opens it, « Retour » or Escape
closes it. Its title is the sandbox's name, its preset and image; a card says its isolation,
kind and state (its pill, then « En marche depuis 3 h ») with its actions (lot L-43): the
first for its state, as on the card; « Arrêter » and « Redémarrer » while it runs, « Terminal »
stopped (it starts the sandbox, or thaws a frozen one, and opens its shell once it runs); then
« Plus »: « Figer » while it runs, an agent's installs, « Dupliquer » (lot L-25: a new sandbox,
`<name>-2`, from its disk now), « Exporter » (lot L-29: written to the downloads folder as
`<name>.sandbox.tar`, « Exportation… » meanwhile, then « Exporté dans
~/Téléchargements/site.sandbox.tar. » above the list), « Enregistrer comme modèle », and apart
« Supprimer ». « Importer… », beside
« Nouveau bac à sable », asks the portal for an export and makes it again (« Importation du bac
à sable… », then « Bac à sable « site-2 » importé. » or why not).
The list's cards keep the first actions and « Détails »; the installs and the snapshots are on
the page. Three tabs:

- « Vue d'ensemble »: a line per fact. Isolation (« Machine virtuelle (krun), son propre
  noyau », or the container's reason); processor (« 12 % d'un processeur », its bar against
  all its processors) and memory (« 340 Mio sur 4 Gio », its bar), live while it runs, « Arrêté :
  il n'utilise rien » otherwise; disk (what it wrote once read, its limit); network and its
  domains; shared folder; ports, each with « Ouvrir dans le navigateur » while it runs, or
  « Aucun port publié. »; image; when it was made.
- « Fichiers » (lot L-24): the sandbox's files, its shared folder first (`/projet`), else
  `/root`. The folder's path, « Dossier parent », « Envoyer un fichier… » (the portal's
  chooser; `podman cp` into the folder, then read again); its entries, folders first, each its
  second line (« Dossier », « Il y a 3 min · 2 Ko »): a folder opens on a click, a file or a
  folder is copied to the downloads folder (`XDG_DOWNLOAD_DIR`, else `~/Downloads`, else the
  home folder) by « Télécharger » or a click, under a name no file has there (« notes (2).txt
  »). One copy at a time, a spinner meanwhile (« Envoi… », « Copie… »), then « Copié dans
  ~/Téléchargements/notes.txt. » or the refusal. The guest lists the folder with the image's
  `stat` (`Engine::files`, 2000 entries at most, 300 shown); a stopped sandbox says « Démarre
  le bac à sable pour parcourir ses fichiers. » with « Démarrer ».
- Files dropped from Evidence (lot L-33), said under the bar: « Ou glisse des fichiers ici
  depuis Evidence : ils sont copiés dans ce dossier. » A drag that carries a `text/uri-list` is
  accepted as a copy while a running sandbox shows its « Fichiers » and no copy is under way
  (`App::takes_files`, told to the thread after each update), refused otherwise: the compositor
  glides it back. Its local files (`file://`, decoded, no `..`, 10 000 at most) are sent one
  after the other (`Engine::put`), then « 2 fichiers envoyés dans ce dossier. » or the refusal,
  and the folder is read again. winit, under iced, receives no drop on Wayland, nor
  `iced_exwlshell`: the Lab now opens its own Wayland connection, gives it to the runtime and to
  `sherlock_ui::text_clipboard`, whose thread holds the data device (the text clipboard of
  Control Room and the bar, which the Lab's fields now use too).
- « Journaux » (lot L-25): what the VM and the image's program wrote (`Engine::logs`: `podman
  logs --timestamps`, its output and errors put back in order), the last 200 lines in the code
  font, each its time, the errors in red; read again with each read of the engine, every 3 s,
  while the tab is open.
- « Instantanés »: the timeline below, read as the tab opens.
- « Réglages »: the folder and the advanced panel of the form, filled from the sandbox. The
  fields are the form's own messages, taken by the page while it is open. « Appliquer » and
  « Annuler les changements », above the fields (lot L-28: in sight however long the
  variables are), once something changed; « Appliquer » checks the spec as the form does, then `Engine::change` makes the sandbox again from its disk, started again if it
  ran (« Application des réglages… »); a refusal is said under the settings, kept as typed.
  Under them (lot L-28), « Variables d'environnement »: one `NAME=value` field each, with its
  « Retirer la variable » and « Ajouter une variable » (64 at most; an empty one is dropped; a
  wrong one, or one of the engine's own, is said before anything is asked), then « Commande de
  démarrage », a shell line run at each start in place of the image's command. Their capture,
  `lab-sandbox-variables-*-tall`, is 900 × 1150 so that both are in it (lot L-37).

**« Terminal »** opens `sherlockos-terminal --sandbox <name> -e sherlockos-sandbox shell <name>`:
Inquiry's tab tinted as a sandbox's, the shell in the VM through its guest. An agent's install
opens the same with `-- /bin/sh -c "<install>; exec bash -l"`: the install shown, then a shell
to start the agent.

**« Instantanés »** opens the card's timeline: a note (« avant la mise à jour ») and « Prendre
un instantané », then the snapshots, latest first, on a rail: each its note, age and size,
« Restaurer » (the sandbox made again from it) and « Cloner » (a new sandbox, `<name>-2`).

The fixtures of the tests and captures are made by `parse_list` from what Podman lists: the
engine itself is tested in its crate, against a fake Podman and a real microVM in the CI.

## The project templates (lot L-14)

« Modèles de projet » holds a small catalog shipped with the Lab: each template's files are in
`desktop/lab/templates/<id>/`, embedded in the program (`include_str!`), so a project is made
without the network. Each row shows the template's icon, name, line and the image of its dev
container, then « Nom et dossier… » and « Créer ».

| Template | Files | Dev container |
| --- | --- | --- |
| « Outil Rust en ligne de commande » (`outil-rust`) | `Cargo.toml`, `src/main.rs`, `README.md`, `.gitignore`, `rust-toolchain.toml` (`stable`) | `rust:1` |
| « Script Python » (`script-python`) | `main.py`, `requirements.txt` (empty), `README.md` (the venv's commands), `.gitignore`, `.tool-versions` (`python 3.13`) | `python:3-slim` |
| « App Node.js en TypeScript » (`app-node`) | `package.json`, `tsconfig.json`, `src/index.ts`, `README.md`, `.gitignore`, `.tool-versions` (`node 22`) | `node:22-slim` |
| « Programme Go » (`programme-go`, lot L-26) | `go.mod` (`go 1.23`), `main.go`, `README.md` (`go run .`), `.gitignore` (the binary) | `golang:1` |
| « Page web statique » (`page-web`) | `index.html`, `style.css`, `script.js`, `README.md` | None |
| « Application Java avec Maven » (`app-java`) | `pom.xml` (Java 21), `src/main/java/app/App.java`, `README.md`, `.gitignore`, `.tool-versions` (`java temurin-21`) | `maven:3-eclipse-temurin-21` |
| « API Spring Boot avec PostgreSQL » (`api-spring`, lot L-14b) | `pom.xml` (Spring Boot 4.2, Java 21: web MVC, JDBC, the PostgreSQL driver, the test starter), `src/main/java/app/App.java` (`GET /` answers with the database's `select version()`), `src/main/resources/application.properties`, `src/test/java/app/AppTest.java`, `compose.yaml`, `Makefile`, `README.md`, `.gitignore`, `.tool-versions` (`java temurin-21`) | `maven:3-eclipse-temurin-21` |
| « API Node.js avec PostgreSQL » (`api-node`, lot L-14b) | `package.json` (`pg`, `npm start`, `npm test` with `node --test`), `src/index.js` (`GET /` on port 3000, as above), `src/db.js`, `test/db.test.js`, `compose.yaml`, `Makefile`, `README.md`, `.gitignore`, `.tool-versions` (`node 22`) | `node:22-slim` |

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
| « Ouvrir dans un bac à sable » (lot L-26) | « Bacs à sable » shown, the form of its language's preset (Rust, Python, Go; Node for Node, the web page and Node with PostgreSQL; none for Java) filled with the project's name (`api_go` → `api-go`) and its folder writable, then made at once, its progress shown; once it runs, Inquiry opens its shell in `/projet` |
| « Fermer » | Nothing: the card goes |

**The two templates with a database (lot L-14b)** keep the app on the machine and put
PostgreSQL in Docker (`docs/containers.md`: `docker compose` is in the Development module), the
same `compose.yaml` in both: one service `db`, `postgres:18`, its data in the named volume
`db-data` (mounted on `/var/lib/postgresql`, the place of PostgreSQL 18's images), a healthcheck
(`pg_isready -U app -d app` every 2 s), its port published on `127.0.0.1` only (`DB_PORT`, 5432
by default, for two projects at once). The app reads `DATABASE_URL` (and, for Spring,
`DATABASE_USER`, `DATABASE_PASSWORD`) and falls back on that dev database; its password,
`dev-only-password`, is marked dev only in each file that holds it, and no other is written. The
`Makefile` (make is in the Development module, just is not) gives Inquiry's recipes (L-15, read
before `package.json`): `run` and `test` start the database first, `db-up` (`docker compose up -d
--wait`, back once the healthcheck passes), `db-down`, `db-reset` (`down -v`, the data deleted).
**« Créer » writes these projects as the others and starts nothing**: no container, no pull, no
download (Maven and npm need the network at the first `make run`). The database is started by
`make db-up` or `make run`, in Inquiry or any terminal; once started, its container is in
« Conteneurs » under the project's compose name. Starting it from the Lab would run a compose
file the user has not read yet, and the Lab speaks to Docker's API, not to compose. The dev
container stays the app's image only: the database is the compose file's.

Decided here: **no sandbox for a project.** A sandbox sees no folder of the machine (ADR 0010,
L-12 above), and a project is a folder: a « Dans un bac à sable » choice would make a sandbox
without the project in it, so there is none. A project is not one of Sherlock's projects either
(ADR 0058): nothing is added to Sherlock's application. The plan's criterion names a Spring and
Postgres template: it is « API Spring Boot avec PostgreSQL » (L-14b), written without the network
like the others (Spring's dependencies come at the first build); the plain Maven one stays for a
project without Spring.

## The tools (lot L-13)

« Outils » shows, for one project, the version of Rust, Node.js, Python and Java it pins and
whether that version is installed; it pins one, and installs the one missing. The project is the
one made last in « Modèles de projet », or the folder « Choisir le projet… » asks of the portal's
chooser (as the templates' form).

**Two managers, both Arch packages of the Development module**, each the standard of its
language, read by the project's own tools outside the Lab too:

| Tool | Manager | Pinned in, read in this order | Installed when |
| --- | --- | --- | --- |
| Rust | rustup (`/usr/bin/cargo` and `rustc` are its proxies) | `rust-toolchain`, `rust-toolchain.toml` (`[toolchain] channel`) | `$RUSTUP_HOME/toolchains/<version>-<arch>-unknown-linux-gnu` is there |
| Node.js, Python, Java | mise | `mise.toml`, `.mise.toml` (`[tools]`), `.tool-versions`, then `.nvmrc`, `.python-version`, `pom.xml` (`maven.compiler.release`, `.source`, `java.version`) | `$MISE_DATA_DIR/installs/<tool>/` holds that version or one under it (`22` is `22.11.0`) |

The Lab reads only the first 64 KiB file that names a tool, and only a plain string; another
form (an inline table, a list) is said as « … nomme cet outil sous une forme que le Labo ne lit
pas ». A version is 1 to 40 ASCII letters, digits, `.`, `_`, `+` and `-`, a letter or a digit
first: anything else, read or typed, is refused before it reaches a command.

| Row | What it shows |
| --- | --- |
| The tool | Its name; « Installée » (green) or « Pas installée » (amber) when a version is pinned |
| Its pin | « Version 22, fixée dans .tool-versions », or « Aucune version fixée » |
| Its manager missing | « rustup (or mise) n'est pas installé. Ajoute le module Développement dans Control Room, page Modules. » |
| « Fixer… » | A field with the version pinned (else the templates' one), « Fixer », « Annuler » |
| « Installer » | When the version pinned is not installed and its manager is there |

**« Fixer »** writes Rust's channel in `rust-toolchain.toml`, the others' line in
`.tool-versions` (under the name the file already gives, `nodejs` or `node`): every other line
is kept, the file is written beside itself then renamed over, never half written, never through
a link. A tool pinned in `mise.toml` or in the old `rust-toolchain` is not edited: « Ce projet
fixe Python dans mise.toml. Change la version dans ce fichier. »

**« Installer »** runs `rustup toolchain install <version>` or `mise install <tool>@<version>`
in the project's folder, as the user (no root, no password: both install in the home folder),
the version as one argument, no shell. Its standard output and error show as they come, in the
code font, the last 200 lines of 500 bytes at most, without escapes. One install at a time;
« Annuler » stops it (`SIGTERM` to its process group, `SIGKILL` 3 s later), « Fermer » takes
the card away. Its end is said: installed, failed with its code, stopped, cancelled.

To use mise's versions in a terminal, the user turns it on once in his shell
(`mise activate`), as the section's line says; rustup's proxies need nothing.

Decided here: **rustup and mise rather than Arch's packages of each version.** Arch ships one
Node.js and one Python at a time, and its JDKs (`jdk21-openjdk`…) are switched for the whole
machine by `archlinux-java`: two projects on two versions need a manager per user. mise reads
asdf's `.tool-versions` and the files of nvm and pyenv; rustup is Rust's own. The managers are
packages, updated with the system; **the versions they install come from their upstreams**
(rust-lang.org, nodejs.org, the Python builds mise uses, the JDK vendors) into the user's home
folder: they are not tested by the CI, not in the snapshots of `@`, and not updated by
`sherlockos-update`. ADR 0060 leaves the Development module's content to its lots; the author may
want this choice in an ADR of its own.

## Packaging

The package `sherlockos-lab` ships `/usr/lib/sherlockos/sherlockos-lab`, its link
`/usr/bin/sherlockos-lab` and `lab.desktop`. It belongs to the module Development (ADR 0060,
`docs/modules.md`): `sherlockos-module-development` depends on it, beside Docker, and on
`rustup` and `mise` for its tools.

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
| `images_are_a_shelf_removed_pruned_and_pulled` | The room, the images from `/system/df` (tagged first, the latest first, a dangling one), a used image not asked; ask, cancel, confirm, one removal at a time, « Supprimé. », a prune's room freed and a refusal; a reference refused before a pull, a pull under way and done |
| `what_a_container_uses_and_docker_s_own_network_stay` | Volumes mounted or not, with their project; networks: Docker's own and one in use never asked, an unused one asked |
| `what_docker_is_asked_to_remove_prune_and_pull` | The requests of a removal, a prune (its room freed), a refusal (409); a pull's progress read, its error line said, the image asked for afterwards |
| `a_compose_project_is_stopped_and_started_again` | The project from its labels, « En cours… »; `docker compose … down` run in its folder with its files (a fake `docker`); gone from the list, the project stays with « Démarrer »; Compose's refusal said; a name Compose could not give never run |
| `a_running_container_shows_its_processor_and_memory` | The memory from one read, the processor from two (250 of 2000 on 4 processors is 50 %) |
| `the_shelves_speak_english_too` | The shelves' texts in English |
| `the_sandboxes_show_their_state_isolation_network_and_usage` | Four sandboxes made by `parse_list` from Podman's listing: the badges, state, network, the processor from two reads (0.36 s in 3 s is 12 %) and the memory, the shared folder, the published port and not the guest's, an agent's installs; each button's message |
| `what_the_engine_lacks_is_said_with_what_to_do` | Read, then Podman missing (nothing offered), then no KVM (« Isolation réduite… », still offered); the empty list's presets open the form on theirs |
| `a_new_sandbox_takes_its_preset_then_what_is_changed` | The form on « Linux vierge »; a preset's network, domains, writable folder and free name; the advanced panel; a wrong port said and not sent; the spec made; a taken name; the form held while it is made; the engine's refusal said; closed once made |
| `a_suspect_file_is_asked_for_and_a_folder_of_secrets_refused` | « Créer » waits for the file; `.ssh` and the home folder refused at once, a project's folder taken |
| `an_action_fits_the_state_and_waits_for_the_engine` | An action that does not fit the state is not sent, « Supprimer » only once confirmed, one at a time, « En cours… »; a refusal said |
| `the_shell_and_an_agent_s_install_open_in_the_terminal` | A fake terminal given `--sandbox <name> -e sherlockos-sandbox shell <name>` for the running one only; the install after `--`; a missing terminal said |
| `the_snapshots_are_a_timeline_to_restore_or_clone` | Read, none, two; their notes, ages and sizes; each button's message; the note taken with the snapshot; closed again |
| `a_gone_sandbox_takes_its_timeline_and_names_stay_free` | A sandbox gone closes its timeline and its usage; the next free name |
| `the_sandboxes_speak_english_too` | The sandboxes' texts in English |
| `a_template_makes_its_project_in_one_click` | « Créer » sends the template, one at a time, « Création… »; the files written with the name, `.gitignore` and the dev container; a fake git run in the folder; the next free name; without git, the project all the same |
| `a_template_with_a_database_brings_its_compose_file_and_recipes` | Both templates with a database in the catalog, « Créer » as for the others; their `compose.yaml` (`postgres:18`, `127.0.0.1`, the named volume, the healthcheck, the dev password marked), the app's config read from the environment with the dev database by default, no other password in any file; the `Makefile`'s targets as Inquiry lists them, `run` and `test` after `db-up`, recipes under tabs; the `.tool-versions` read by « Outils »; the name in `pom.xml`, the Java classes, `package.json` |
| `a_project_is_named_placed_and_never_written_over` | A wrong name not sent; the chooser's folder and its failure; a folder already there left as it was; a name that is a path, a parent that is a file refused |
| `a_project_made_opens_in_the_terminal_and_in_evidence` | Fake programs given `--working-directory <folder>` and `<folder>`; each missing one said |
| `the_templates_speak_english_too` | The templates' texts in English; every default folder name a valid name in both languages |
| `a_project_s_tools_are_read_with_what_is_installed` | Each pin from its file and in order (`.tool-versions` before `.nvmrc`, `pom.xml`), installed or not from fake rustup and mise folders (`22` is `22.11.0`, `3.12` is not `3.11.9`); a form not read and a version refused said; rustup and mise missing, what to do, no « Installer » |
| `the_tools_section_opens_on_the_project_made_or_the_one_chosen` | No project, the one made, the chooser's folder and its failure; another folder's read let go |
| `a_version_is_pinned_in_its_file_and_nothing_else_changes` | A refused version never written; the tool's line only, under its name; `rust-toolchain.toml`'s channel; nothing left of the write; `mise.toml` and `rust-toolchain` not edited; a link and a file too large left as they were |
| `a_missing_version_is_installed_with_its_output_shown` | A fake mise given `install python@3.12` in the project's folder, its two streams shown, its end; one at a time, no pin meanwhile; a fake rustup's failure and code; a program missing |
| `a_cancelled_install_stops_its_command` | The subscription dropped, the fake's process stopped; « Annuler », an end that comes too late |
| `the_tools_speak_english_too` | The tools' texts in English |
| `captures_of_the_lab` | `target/tmp/lab-<reading/absent/stopped/denied/containers/logs/sandboxes/templates/tools>-<dark/light>-<1080p/small>-tiny-skia.png`; `lab-containers-dark-1080p`, `lab-containers-light-small`, `lab-sandboxes-dark-1080p`, `lab-sandboxes-light-small`, `lab-templates-dark-1080p`, `lab-templates-light-small`, `lab-tools-dark-1080p` and `lab-tools-light-small` are references of `visual-check` |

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
not, nor their images). For the templates with a database: `docker compose config` accepts
their `compose.yaml` and `make -n` their `Makefile`; Spring Boot 4.2.0's starters were looked up
on Maven Central and `pg` 8 on npm, but no Maven or npm build ran, no `postgres:18` was pulled,
and the healthcheck, `make run` and `make test` against a real database were not tried.

For the tools: a real rustup or mise (no toolchain was installed on the machine of the
lot: fakes only), a real install's output and its cancel midway (what mise leaves of a version
cut while it is extracted), the activation of mise in Inquiry's shells, the portal's chooser,
the criterion of the plan (two projects on Java 17 and 21 at once) by hand.

`tools.rs` checks a version, the pins read from each file and the lines a pin changes;
`tools/install.rs` the lines of the output and a job's arguments. `templates.rs` checks a project's name and that every template's files are relative and small;
`chooser.rs` the portal's `file://` answers.
