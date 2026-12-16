# The Lab, second version: what the others do, what we lack

Lots L-21 to L-27. The author tried the Lab of lots L-16 to L-20 on his laptop: « le labo est toujours
éclaté, les VM mettent 15 ans à s'allumer et en plus l'interface est éclatée, on peut rien y
faire, je veux un truc complet ». L-21 dealt with the time (`docs/sandboxes.md`, « How long it
takes »). This page compares the rest with three programs people use for the same jobs, and
lists what the Lab gets, lot by lot (« Where it stands », at the end).

Read on their own sites and documentation on 2026-12-15; they are data here, not a model to copy.

| | Docker Desktop 4 | OrbStack 2 | GNOME Boxes 48 | The Lab before L-22 |
| --- | --- | --- | --- | --- |
| What a unit is | A container (an image run), a Compose project | A Linux machine (a distribution in a light VM) or a container | A virtual machine (QEMU, libvirt) | A sandbox (a krun microVM from an OCI image) or a Docker container |
| The list | A table: name, image, state, CPU %, ports as links, last started, actions on the row | Rows with state and a dot, the machine's distribution, its address | A grid of live thumbnails, or a list | Cards, all the actions as buttons on each |
| One unit opened | A page with tabs: Logs, Inspect, Bind mounts, Exec, Files, Stats | A page: info, terminal, files, the logs of a container | Its window (the screen), its Properties (resources, devices, snapshots) | Nothing: everything on the card |
| Terminal | Exec tab, in the window | One click, the machine's shell (`orb`), or ssh | The VM's console | Inquiry opened, only if it already runs; no word otherwise |
| Files | Files tab: browse, edit, delete, import and export by drag and drop | The machine's files mounted on the host (`~/OrbStack/<machine>`) | A file dropped on the window is sent to the VM | None, besides `/projet` and the suspect file |
| Ports | Each published port a link to open | Every port reachable on `<name>.orb.local` without publishing | No | Each published port with « Ouvrir dans le navigateur » |
| Logs | Live, searchable, with time stamps | Live for containers | No | For containers only (a read every 3 s) |
| Snapshots | No (commit an image by hand) | No | Take, revert, rename, delete | Take, restore, clone, under « Instantanés » |
| Settings after creation | No (made again) | CPU and memory for all machines | RAM, disk, devices, shared folders | None in the Lab (`Engine::change` existed, unused) |
| Actions | Start, stop, pause, restart, delete; a progress for each | Start, stop, restart, delete, clone, export and import | Pause, resume, force off, clone, delete with « Annuler » | Start, stop, « Figer », delete; « En cours… » with no step said |
| Making one | Run an image (pull with a progress per layer), a Dockerfile, Compose | A distribution from a list, ~2 s once there | From a list of downloads (with a progress), an ISO | Seven presets; a pull with no progress, the window frozen in « Création… » |
| Templates of one's own | Docker Hub, Dockerfiles, Dev Environments (removed) | No | No | No |
| Projects | Dev Environments (removed in 2024), « docker init » | No | No | Templates that write a folder; no sandbox for it |
| Empty, loading and error states | Each view says what to do | Yes | Yes | Partly: a « Lecture… » line, failures in Podman's English |
| Without virtualization | Refuses to start, with a page on BIOS settings | Refuses on Intel Macs without Hypervisor.framework | Says KVM is missing | « Isolation réduite » card, nothing on how to turn KVM on |

## What we take

- **A list that is a list.** One row per sandbox: its state as a dot and a word, its uptime,
  processor and memory live, the network as a badge, its folder and ports; the row opens it. The
  actions that matter at once (start or stop, terminal) on the row; the rest on its page. As
  Docker Desktop's table, and the Lab's own containers already.
- **A page per sandbox, with tabs.** « Vue d'ensemble », « Terminal », « Fichiers », « Ports »,
  « Journaux », « Instantanés », « Réglages ». Docker Desktop's container page and Boxes'
  properties in one.
- **The terminal at the first click.** A stopped sandbox is started for it, with the start said;
  Inquiry opens on its shell (an embedded terminal would duplicate Inquiry's emulation, its
  blocks and Sherlock's help).
- **Files.** Browse the sandbox's disk through its guest, send a file in (a button and a drop
  from Evidence), take one out. Docker Desktop's Files tab; Boxes' drop.
- **Live logs.** What the image's command and the guest write, followed, as Docker Desktop.
- **Settings after creation.** Processors, memory, disk, network and its domains, the folder,
  environment variables, the start command: applied by `Engine::change`, the disk kept, with a
  restart when it runs. Boxes does it; Docker Desktop does not.
- **Every action said.** Start, stop, « Figer », restart, delete with its confirmation,
  duplicate, export to a file and import back (OrbStack), each with its step and its failure in
  French.
- **Presets of one's own.** From any image or a Dockerfile, and « Enregistrer comme modèle »
  from a sandbox as it is (its disk committed); shown with the built-in ones.
- **Projects that run.** A template makes the folder, a sandbox of its language with the folder
  shared, and opens the editor or the terminal there: the starter projects Docker's removed Dev
  Environments promised.
- **No KVM said with the way to turn it on**, as Docker Desktop: the firmware's setting (Intel
  VT-x, AMD SVM), then the reduced isolation that still works.

## What we leave

- Docker Desktop's image scanning, Kubernetes, extensions: out of the Lab's purpose.
- OrbStack's `*.orb.local` names: a resolver of our own on the host, for little more than the
  published ports give.
- Boxes' live thumbnails: a sandbox shows no screen (ADR 0069, « Graphical applications »).
- A warm pool of VMs started ahead: a microVM is ready in about a second once its image is there
  (L-21's measures); the time was in the images, which are now prepared ahead.

## Where it stands

| What | Lot | State |
| --- | --- | --- |
| The time: images pulled with their progress, stop at once, the guest's first answer without its 100 ms wait, budgets in CI | L-21, L-22 | Done (`docs/sandboxes.md`, « How long it takes ») |
| The creation's steps and the presets prepared ahead, « Prête » or « À télécharger » on each | L-22 | Done |
| A page per sandbox: « Vue d'ensemble », « Réglages » (processors, memory, disk, network, folder) applied, « Instantanés » | L-23 | Done |
| « Fichiers »: browse, send, download; a drop from Evidence | L-24, L-33 | Done |
| « Journal » live, « Dupliquer », no KVM said with its cause and the way | L-25 | Done |
| Projects in sandboxes, the Go preset and template | L-26 | Done |
| A container's terminal, details and removal | L-27 | Done |
| Environment variables and the start command in « Réglages » | L-28 | Done |
| Export to a file and import back | L-29 | Done |
| Presets of one's own: « Enregistrer comme modèle » | L-30 | Done |
| A sandbox of any registry's image, kept as a model | L-31 | Done |
| Presets of one's own from a Dockerfile | L-36 | Done |
| Sherlock reaches the user's sandboxes: listed, a command asked each time | L-32 | Done |
| Sherlock's own throwaway sandboxes as microVMs (`creer_bac` on the engine) | L-34, L-35 | Done |

