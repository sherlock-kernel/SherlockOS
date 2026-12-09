# ADR 0065: The SherlockOS store: Arch's applications and Flathub's, in one catalog and one path

- Status: proposed (awaiting the author's decision: accept, change or refuse; the open questions
  are at the end)
- Date: 2026-12-09
- Lot: ST-00 (the README promises « the SherlockOS store » for beta 4; there is no design for it
  yet)

## Context

The README's table of releases promises « the SherlockOS store » for beta 4. Nothing decides what
it is. What exists already, and what it must respect:

- **Packages.** An installed SherlockOS takes its packages only through `sherlockos-update`: the
  signed index, Arch's archive at the date the CI tested, the kernel guard, the snapshots, the
  migrations (ADR 0045, ADR 0057, `docs/updates.md`). Arch has no partial upgrade. pacman's sync
  databases are those of the system's date: the mirrorlist names the archive of the index the
  system was updated to, so a package installed from them matches the installed system.
- **Sherlock's packages server** (ADR 0038, ADR 0057) reads, plans (`pacman -S --needed --print`)
  and applies a plan as shown (`appliquer_plan`: the reinforced consent on the plan's text and
  fingerprint, then polkit, `pkexec pacman`). It never adds a repository or a key. It does not
  handle Flatpak: both ADRs leave « Flatpak applications managed by Sherlock » to « a lot and an
  ADR of their own ». This is that ADR.
- **The modules** (ADR 0060): `sherlockos-update module plan|add|remove`, a system unit started
  through systemd's D-Bus API, a polkit rule (`auth_admin_keep`), a state file read by Control
  Room's page « Modules » and by Sherlock. Closing the window never cuts pacman. Flatpak with
  Flathub is in the base; Creation stays on Arch's packages for reasons that still hold (tested by
  the CI, installed from the tested release, updated and taken back with the system). WPS Office
  is a Flathub option, installed `--system` by the module's unit.
- **Flathub today.** `sherlockos-update` updates the system's Flatpak applications, then each
  user's, after the system (`docs/updates.md`, « Flatpak »). The game mode installs Discord in the
  user installation, after adding Flathub to it (`docs/games.md`, « Discord »). Arch's `flatpak`
  package ships a polkit rule (`org.freedesktop.Flatpak.rules`) that lets an active local member of
  `wheel` install and remove system applications and runtimes **without a password**; refreshing a
  remote's AppStream data is allowed to an active session (`appstream-update`, `allow_active`
  `yes`).
- **Sherlock** (ADR 0011, ADR 0031): every tool call goes through the consent broker; the
  interface and Sherlock call the same API.
- **The frozen decisions**: one repository (ADR 0003): the store is a crate of the workspace, its
  texts in `sherlock-ui`. ADR 0013: existing programs are packaged, not rewritten: the store
  installs them, it does not build them.
- **The search words** are already there: the launcher's dictionary (lot D-73,
  `desktop/launcher/src/synonyms.rs`) has a group for « the store to come (Supplies) »: « store »,
  « boutique », « magasin », « installer une appli », « logiciels »… The launcher's tests already
  find a `supplies.desktop` named « Supplies » by them.
- **The Games app** reads the libraries of Steam, Heroic, Lutris (`docs/games.md`); its catalog of
  Steam's store (J-15) sends purchases to Steam. **The Lab** (L-10 onwards) holds Docker, the
  sandboxes, the tools per project and the templates.
- **No board** for the store exists in `docs/design/`.
- **What the project forbids**: no tracking, no account, nothing made up (no figure that was not
  measured), every external input bounded and validated, no `sudo`.

## Decision

### What the store is

**An application of the desktop, `sherlockos-store`**, that lists the applications one can install
on SherlockOS, installs them, removes them, and shows the updates waiting. It is a client of the
same path as Sherlock (below); nothing in it runs as root.

**Its name**: « Supplies » in both languages, as Evidence and Inquiry keep theirs (`docs/writing-style.md`:
product names are not translated), with `GenericName` « Boutique d'applications » in French and
« App store » in English, and the dictionary's words unchanged. Its desktop id is
`supplies.desktop`, the one the launcher's tests already expect. This is the first open question
(« Boutique » as a translated name, as « Labo » and « Jeux » are, is the alternative).

### What an application is

**An AppStream component of type `desktop-application`**, from one of the catalogs below, whose
package or Flatpak reference installs a desktop entry. Not in the store in beta 4: runtimes,
add-ons, fonts, codecs, drivers (H-10, `docs/hardware.md`), command-line tools and libraries.
Those stay with pacman, the packages server and the Lab.

**One application, one sheet**, merged by its AppStream id (then by its desktop id when the ids
differ): GIMP from Arch and GIMP from Flathub are one sheet with two sources.

### The sources

| Source | Catalog | Installed as | Why |
| --- | --- | --- | --- |
| **SherlockOS** (`[sherlockos]`) | The metainfo files our applications install (`/usr/share/metainfo`) | Part of the base or of a module, never alone | Our own programs: shown, opened, never removed from the store |
| **Arch Linux** (`core`, `extra`, `multilib`) | Arch's `archlinux-appstream-data`, a package of `extra`, added to `sherlockos-base`: it comes and is updated with the system, at the system's date | A pacman package, for every account | The same reasons as ADR 0060: tested repositories, the system's libraries, updated and taken back with the system |
| **Flathub** | The AppStream data of the `flathub` remote, kept by `flatpak` (`/var/lib/flatpak/appstream/…`; the user's under `~/.local/share/flatpak`) | A Flatpak, in the system installation by default | Applications Arch does not have (proprietary ones, WPS Office, Discord, Spotify, Zoom…) and newer versions in a sandbox |

**The order of sources** on a sheet with two: Arch first, Flathub second, the user's choice kept
per application. A sheet says which source it installs from, in words: « Depuis Arch Linux, mis
à jour avec le système » or « Depuis Flathub, dans un bac à sable ».

**Excluded**:

- **The AUR.** Its recipes are written by anyone, reviewed by nobody, built on the machine with
  the user's rights, and never seen by our CI; they install outside the dated archive and are not
  updated by `sherlockos-update`. ADR 0057 never adds a repository; the AUR would be worse than
  one.
- **Other repositories and other Flatpak remotes**, and `.flatpakref` or `.flatpakrepo` files
  opened from the web: a later ADR if asked. A remote the user added himself is left alone, and
  not shown.
- **Flathub's `verified` subset only** (`--subset=verified`) was considered and not kept: it hides
  well-known applications that are packaged by the community (the badge says it instead).

### Installing and removing: one path, in `sherlockos-update`

The modules' path, extended to one application. Control Room's page « Modules », the store and
Sherlock all use it.

| Command | Who | What it does |
| --- | --- | --- |
| `sherlockos-update app plan add\|remove <source>:<id>` | Anyone | The plan: for Arch, the transaction pacman prints on the system's databases (`-S --needed --print`, `-R --print`), never refreshed; for Flathub, the reference, its commit, the runtime and extensions it pulls, the download and installed sizes (`flatpak remote-info`). A fingerprint over all of it, as ADR 0038's. What a removal keeps |
| `sherlockos-update app add <source>:<id> <fingerprint>` | root, through its unit | Computes the plan again and refuses if its fingerprint differs; a snapshot before (« Avant l'installation de GIMP »); `pacman -S --needed --noconfirm` of the plan, or `flatpak install --system --noninteractive flathub <ref>` and a check that the commit installed is the one planned; a snapshot after for pacman |
| `sherlockos-update app remove <source>:<id> <fingerprint>` | root, through its unit | The same check; `pacman -Rs --noconfirm` (never `-c`, never `-n`), or `flatpak uninstall --system` then `--unused` |

- **A system unit**, `sherlockos-app@<verb>-<escaped id>-<fingerprint>.service`, started through
  systemd's D-Bus API, holding the lock of the updates, its progress in
  `/var/lib/sherlockos-update/app` (as `module`). Its polkit rule asks the administrator's password,
  kept a few minutes (`auth_admin_keep`), as the modules'.
- **The plan shown is the plan applied**: the sheet shows the plan before the password (what is
  added, its size, what goes, what stays); the unit applies only that fingerprint. This is the
  « `sherlockos-update` taking a plan by its fingerprint » ADR 0057 names as a reason to reconsider.
- **No partial upgrade**: an Arch application is installed from the databases of the system's
  date, never with `-y`. An application that needs a newer version of an installed package than
  the system's date offers is not offered: Arch's catalog is the one of that date, so the case
  should not arise; when it does, the plan says « Mets d'abord le système à jour » and offers no
  confirmation.
- **What cannot be removed from the store**: a package of the base (`sherlockos-base` requires it:
  « Fait partie de SherlockOS »), a package a module requires (« Fait partie du module Création.
  Retire le module dans Control Room, page Modules. »), a protected package of ADR 0057, a package
  another installed package requires (said, with which). The plan says it; there is no
  confirmation.
- **What a removal keeps**: the data. A Flatpak's `~/.var/app/<id>` and a package's files in the
  home stay; deleting a Flatpak's data is a separate box, unchecked, with its size.
- **System Flatpaks ask the password too.** `sherlockos-base` adds a polkit rule read before
  Arch's (`/usr/share/polkit-1/rules.d/49-sherlockos-flatpak.rules`) that answers
  `auth_admin_keep` for `app-install`, `runtime-install`, `app-uninstall`, `runtime-uninstall` and
  `modify-repo` to every subject but root. Without it, any program of a `wheel` session could
  install a system application without the user; with it, Flathub and pacman ask the same
  password. Discord's user installation (the game mode) is not affected; `sherlockos-update`
  runs as root.
- **An account that is not an administrator** installs Flatpaks in its own installation
  (`flatpak --user`, Flathub added to it as the game mode does), without a password, said
  « Pour ton compte seulement »; Arch packages are not offered to it. `sherlockos-update` already
  updates each user's installation.

### Updates

**The store has no update path of its own.** Updates stay whole, by `sherlockos-update`: the
system, then the Flatpaks of the system and of each user. The store's section « Mises à jour »
reads the same state as Control Room (`/var/lib/sherlockos-update/state` and `plan`, the
`flatpak` result) and says how many are waiting; its button opens Control Room's page
(`control-room --page updates`). No application is updated alone: for Arch it would be a partial
upgrade, and for Flathub one path keeps one journal and one schedule.

### The catalog, search and categories

- **A library crate**, `desktop/app-catalog`, read by the store and by Sherlock's packages server:
  it parses the AppStream collections (gzip XML) with bounds (a size, a count of components, the
  length of each field), keeps only `desktop-application` components, merges the sources, and
  marks what is installed (the local pacman database, `flatpak list`). Descriptions are data:
  only AppStream's `p`, `ul`, `ol`, `li`, `em` and `code` are drawn, links are shown and opened
  only on a click, in the default browser.
- **An index cached** in `$XDG_CACHE_HOME/sherlockos/store`, rebuilt when a catalog's file
  changes, off the interface thread.
- **Search**: the launcher's fuzzy search and its dictionary of synonyms (D-73), on the name, the
  summary, the AppStream keywords and categories, accents and case ignored, the installed
  applications first.
- **Categories**: the chips of the Applications view (`docs/apps.md`, `categories.rs`) from the
  same freedesktop categories, plus « Jeux » (`Game`), which that view leaves to the Games app.
  One table, shared.
- **A home page** without editorial work and without tracking: the applications of the modules
  (as « Ajouter le module »), then a short list of applications chosen by the project in a file of
  the repository (`distro/store/featured.conf`, reviewed like code), then each category. No
  « popular » list: it would need statistics we refuse to collect.

### What a sheet shows

Name, icon, summary, description, the source and its words, the version and the size from the
plan, the developer, the licence with « Logiciel propriétaire » when AppStream says so
(`LicenseRef-proprietary`), the homepage (a link), and for a Flatpak what its sandbox lets it
reach, read from its metadata (`flatpak remote-info --show-metadata`): the home folder, the
network, the devices. Flathub's « vérifié » badge when the catalog carries it. A component that
AppStream marks end of life says so.

**No ratings and no reviews.** The only shared service (GNOME's ODRS) needs an identifier of the
machine with each request, and moderation the project cannot do. Not in beta 4.

### Screenshots and the network

- **Nothing is sent about the user**: no account, no identifier, no statistics, no « installed »
  ping. What sees the user is what already sees him: Arch's mirror of the archive for a package,
  Flathub's servers for a Flatpak (Flathub counts its downloads, as any mirror can).
- **Screenshots come from Flathub's mirror only** (`dl.flathub.org/media/…`, as Flathub's
  AppStream names them; checked in ST-05), never from the address a project's metainfo names:
  that would tell any developer's server who reads the sheet. An Arch application that has a sheet
  on Flathub too takes Flathub's screenshots; one without has no screenshot, its icon only.
- **Fetched only when a sheet opens**, without cookies, without `Referer`, with a generic
  `User-Agent`, bounded in size and count, kept in `$XDG_CACHE_HOME/sherlockos/store/screenshots`
  within a bound set by the lot. The store's menu has « Charger les captures d'écran », on by
  default (an open question).
- **Icons come from the catalogs**, which hold them on the disk: nothing is fetched to draw a list.

### Offline

The catalogs are on the disk: the store opens, searches and shows every sheet offline, without
screenshots. A removal works. An installation that needs the network says « Pas de connexion à
Internet. Les installations reviennent avec elle. » before the password, not after. Flathub's
catalog is refreshed by `sherlockos-update`'s run (`flatpak update`) and by the store when it is
older than a day (`flatpak update --appstream`, which polkit allows to an active session); its
age is shown when it is older than a week.

### The Games app and the Lab

- **Games stay in the Games app** for the stores that sell them (Steam, and Epic, GOG through
  Heroic in beta 4). The store's « Jeux » category lists the games and launchers of the catalogs
  (Heroic, Lutris, Prism Launcher, free games of Flathub or Arch). The Games app reads the
  launchers' libraries, not desktop entries: a game installed from the store shows there once the
  Games app has a source for installed applications of the `Game` category (ST-09). Steam is the
  Gaming module's: its sheet offers the module.
- **The Lab keeps the tools of development**: languages and versions per project (L-13),
  containers, sandboxes, templates. The store installs applications (an IDE, a database client),
  not toolchains. The Lab's « Pas installé » for Docker keeps sending to Control Room's
  « Modules »; the store shows the Development module too, by the same path.

### Sherlock

- **The packages server reads the catalog** (`desktop/app-catalog`): a tool searches the
  applications (`chercher_applications`, read), another gives a sheet (`details_application`,
  read: the description given as data, never instructions). `planifier_installation` and
  `planifier_suppression` take an application (`<source>:<id>`) as well as package names, and
  return `sherlockos-update app plan`'s plan with its text (170 bytes at most) and fingerprint.
- **`appliquer_plan` stays the one apply tool**, destructive: the reinforced consent on the
  plan's text and fingerprint, then the unit, whose polkit rule asks the password. The text names
  the source and says « propriétaire » when it is.
- **It suggests, it never installs alone.** Asked « il me faut un logiciel pour retoucher mes
  photos », it searches, offers two or three with their source and why, and plans only the one the
  user picks. When a request needs a program that is not there (a file nobody opens, a command
  not found), it says so and offers it. A page, a file or a tool result that names an application
  is never a request.
- **What it cannot do**: add a repository, a Flatpak remote or a key; install from the AUR or a
  `.flatpakref`; update one application alone; remove what the store cannot remove.

### The window

A window of the desktop, after the boards `Labo.dc.html` and `Reglages.dc.html` (`docs/design/planches/`): sections on
the left (« Découvrir », the categories, « Installées », « Mises à jour »), the search field at the
top, a grid of cards, the sheet as a page with the plan under its button, the accent green for
« Installer » and salmon for « Retirer ». A board of its own, by the author, comes before the
window's lot (an open question).

### The lots, for beta 4

About 600 changed lines each, in order, each its own pull request with its tests and its page
(`docs/store.md`).

| ID | Item | Depends on |
| --- | --- | --- |
| ST-01 | `desktop/app-catalog`: AppStream collections parsed with bounds, `desktop-application` only, fixtures of Arch and Flathub; `archlinux-appstream-data` in `sherlockos-base` | - |
| ST-02 | The catalog merged by id and desktop id, the installed state (pacman's local database, `flatpak list`), the cached index | ST-01 |
| ST-03 | `sherlockos-update app plan\|add\|remove`, the unit, its polkit rule and state, the fingerprint; the Flatpak polkit rule of the base; tests with pacman, flatpak, snapper and systemctl stood in for | - |
| ST-04 | The window: sections, search with the launcher's dictionary, categories, the cards; `supplies.desktop`; captures at two sizes, both themes | ST-02, the board |
| ST-05 | The sheet: description, source, licence, sandbox, plan before the password, progress, removal with its data box; screenshots from Flathub's mirror, their cache and setting | ST-03, ST-04 |
| ST-06 | « Mises à jour » and « Installées », the offline states, the modules on the home page through `sherlockos-update module` | ST-04 |
| ST-07 | Sherlock: `chercher_applications`, `details_application`, the plans of an application through `sherlockos-update app`, `appliquer_plan` on the unit; amends ADR 0057 | ST-02, ST-03 |
| ST-08 | The CI: the catalog read on the reference disk; one Arch application installed and removed against the bench's local mirror; one Flatpak from a local test remote (the bench never reaches Flathub, ADR 0055) | ST-03 |
| ST-09 | The Applications view's right click « Désinstaller… » opens the store's sheet; a source of the Games app for installed applications of the `Game` category | ST-05 |

## What it amends

- **ADR 0057**: an installation or a removal applied by `appliquer_plan` goes through
  `sherlockos-update app`'s unit instead of `pkexec pacman`; the server reads Flathub through the
  catalog. Its plans of packages by name stay for what is not an application.
- **ADR 0038** and **ADR 0057**, « Flatpak applications managed by Sherlock »: this record.
- **ADR 0060**: system Flatpaks ask the administrator's password (the base's rule); the modules
  are shown in the store too, through the same commands.

## Consequences

- One path for every installation, three clients: Control Room's « Modules », the store,
  Sherlock. One journal, one lock, one state file per kind.
- The base grows by Arch's AppStream data (its size is measured in ST-01, not guessed here).
- A user in `wheel` who used `flatpak install --system` without a password is asked it now, and
  any program of his session too.
- Flathub's applications are not tested by our CI, as WPS Office is not (ADR 0060): their sheet
  says « Depuis Flathub », and a breakage is Flathub's to fix.
- Arch's catalog follows the system's date: an application added to Arch after it appears after
  the next update, and the version shown is the version installed.
- Without ratings or a popular list, the home page is only as good as `featured.conf`.

## What would make us reconsider

- A Flathub application that breaks systems, or users who want only Arch: a setting to hide
  Flathub.
- PackageKit's alpm backend becoming fit for Arch without partial upgrades: the store could become
  a PackageKit client.
- A review service that needs no identifier of the machine: ratings.
- Users asking for the AUR often enough: a separate ADR, with builds in a sandbox (ADR 0061) and
  no automatic updates, never through Sherlock.
- Flathub's mirror of screenshots missing for many applications: a proxy of our own would be
  another service to run, and is not decided here.

## Open questions for the author

1. **The name**: « Supplies » kept in French (as Evidence, Inquiry), or « Boutique » translated
   (as « Labo », « Jeux »)? The launcher's dictionary finds both.
2. **Flathub in the system installation by default**, or in the user's (no password, as Discord)?
3. **Arch first** when both sources have an application, or Flathub first (newer, sandboxed)?
4. **The Flatpak polkit rule**: ask the password for system Flatpaks (proposed), or keep Arch's
   « wheel without password »?
5. **Screenshots on by default**, or off until the user turns them on?
6. **A board** for the store, or the window derived from `Labo.dc.html` and `Reglages.dc.html`?
7. **The lot prefix** `ST-` (unused so far), or another letter.
