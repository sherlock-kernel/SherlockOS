# The store

Supplies, SherlockOS's store, lists the applications one can install, installs them, removes
them and shows the updates waiting (ADR 0065). It is built in lots ST-01 to ST-09: this page says
what each one brings, as it lands. Lots ST-01 and ST-02 are the catalog: what the store and Sherlock will read;
lot ST-03 the one path that installs and removes an application. The window and Sherlock's tools
come with the next lots (below).

## The sources

| Source | Catalog on the disk | Installed as |
| --- | --- | --- |
| SherlockOS | The metainfo files of our programs, in `/usr/share/metainfo` | Part of the base or of a module |
| Arch Linux (`core`, `extra`, `multilib`) | `archlinux-appstream-data`, a dependency of `sherlockos-base` | A pacman package |
| Flathub | The `flathub` remote's AppStream data, kept by flatpak | A Flatpak, in the system installation by default |

Arch comes first when both have an application. No AUR, no other repository, no other remote.

### Arch's catalog

`archlinux-appstream-data` is a package of `extra`, built by Arch from its repositories. It comes
and is updated with the system, at the system's date: the catalog lists what the system's package
databases can install. It installs, read on Arch's package page (version 20261017-1, 3866 files):

- `/usr/share/swcatalog/xml/core.xml.gz`, `extra.xml.gz`, `multilib.xml.gz`: one AppStream
  collection per repository, its `origin` `archlinux-arch-<repo>`;
- `/usr/share/swcatalog/icons/archlinux-arch-<repo>/<size>/<package>_<icon>.jxl`, at `48x48`,
  `64x64` and `128x128`. The icons are **JPEG XL**; each application also names its icon in the
  theme (`<icon type="stock">`).

Its size, read from the sync database with `pacman -Si archlinux-appstream-data` on 14 December
2026 (database of 10 December 2026, version 20261017-1): **20.57 MiB to download, 20.96 MiB
installed**. The `extra` collection Arch published for that version (its source on
`sources.archlinux.org`) is 8.2 MB compressed and 29.8 MB of XML, for
1,603 components, 1,390 of them desktop applications.

`sherlockos-base` depends on it: new systems get it at their installation, the others at their
next update (`distro/packages/tests/test-installed-set.sh` checks the dependency).

### Flathub's catalog

flatpak keeps the AppStream data of each remote it knows, refreshed by `flatpak update` (and so by
`sherlockos-update`) and by `flatpak update --appstream`:

- the system installation's: `/var/lib/flatpak/appstream/flathub/<arch>/active/appstream.xml.gz`
  (and the same uncompressed, `appstream.xml`), its icons in `active/icons/64x64` and
  `active/icons/128x128` (PNG);
- a user's: the same under `~/.local/share/flatpak/appstream/flathub/<arch>/active/`.

`<arch>` is flatpak's name of the machine's (`x86_64`). On 14 December 2026, Flathub's file was
11.6 MB compressed and 53.3 MB of XML, for 4,872 components, 3,389 of them desktop applications
(and 9 legacy `desktop` ones).

Flathub marks what it verified with a custom value,
`<value key="flathub::verification::verified">true</value>`, and a proprietary licence as
`LicenseRef-proprietary` (often `LicenseRef-proprietary=<url of the terms>`).

## The catalog: `desktop/app-catalog` (ST-01)

A library crate, without an interface, read by the store and by Sherlock's packages server. It
reads AppStream collections (gzip XML or plain XML) and metainfo files in one pass, without
building a tree (quick-xml), and keeps only the components of type `desktop-application` and the
legacy `desktop`: runtimes, add-ons, fonts, codecs, command-line tools and the `merge`
components are left out. It runs no program and touches no network.

### What an application holds

| Field | From |
| --- | --- |
| `id` | `<id>`, kept whole or the application left out |
| `name`, `summary` | `<name>`, `<summary>`: the session's locale (`fr_FR` then `fr`), otherwise untranslated |
| `description` | Paragraphs and lists (`p`, `ul`, `ol`, `li`) of plain, `em` and `code` text, in the same language. Any other element is dropped and its text kept as plain text; a translated paragraph inside a metainfo file is left out (the untranslated one stays) |
| `desktop_id` | `<launchable type="desktop-id">`, or the id of a legacy `desktop` component |
| `pkgname` | Arch's package (`<pkgname>`) |
| `bundle` | Flathub's reference (`app/<id>/<arch>/<branch>`) |
| `icons` | `<icon type="cached">`: `<icon folder>/<w>x<h>[@<scale>]/<file>`; `icon_path(size)` gives the smallest one on the disk at least that size, otherwise the largest there. Remote icons are not kept |
| `stock_icon` | `<icon type="stock">`, the theme's name |
| `categories`, `keywords` | freedesktop categories; keywords in the locale's language |
| `license`, `proprietary` | `<project_license>`; `proprietary` when it says `LicenseRef-proprietary` |
| `developer` | `<developer><name>`, otherwise `<developer_name>` |
| `homepage` | `<url type="homepage">`, `http` or `https` only |
| `screenshots` | Images whose address starts with `https://dl.flathub.org/media/`, and no other (ADR 0065, « Screenshots and the network ») |
| `verified` | Flathub's mark, read only from Flathub's catalog |
| `end_of_life` | The component's `date_eol` |
| `source` | SherlockOS, Arch (its repository) or Flathub |

### Bounds

Every catalog is untrusted input. What goes over a bound is cut or left out, never a panic:

| Bound | Default | Over it |
| --- | --- | --- |
| Compressed file | 64 MiB | Reading stops, `truncated` |
| XML after decompression | 256 MiB | Reading stops, `truncated` (a gzip bomb stops there) |
| Applications | 20,000 | The rest left out, `truncated` |
| One field | 1 KiB | Texts cut on a character; ids, package names, references, file names and addresses left out whole |
| One description | 16 KiB of text | The rest of the text left out |
| One list | 64 items | Categories, keywords, icons, screenshots, images of a screenshot, blocks and list items: the rest left out |
| Nesting | 16 elements | Deeper elements left out |
| A metainfo file | 1 MiB | The file left out |

The defaults are several times the measures above. Only XML's five entities and character
references are read: a DTD's entities are not expanded. Names of files and references are
checked (no `/`, no `..`), so an icon cannot point outside its folder.

### The API

`read_catalog(&CatalogFile, &Bounds, locale) -> Result<Collection, CatalogError>`, with the
locations: `arch_catalogs(root)`, `flathub_system_catalog(root, arch)`,
`flathub_user_catalog(home, arch)`, `metainfo_dir(root)`, `flatpak_arch()`; `read_metainfo(path,
&Bounds, locale)` for one metainfo file; `parse_collection` for XML already in hand. Which
metainfo files are ours is ST-02's (below).

### Tests

`cargo test -p app-catalog`: fixtures in the shapes of Arch's `extra.xml.gz` and Flathub's
`appstream.xml.gz` (GIMP in both, Spotify proprietary, a runtime, add-ons, a font, a command, a
`merge`, an application at its end of life, translations), a malicious catalog (a DTD's entities,
links and scripts in a description, a path in an icon's name, a `javascript:` homepage,
screenshots on other hosts, Flathub's mark claimed elsewhere, nesting too deep) and one of our
metainfo files; every bound, gzip and plain files, a gzip bomb, the locations under a temporary
root. The catalogs were also read once, by hand, from Arch's 20261017 `extra` and Flathub's file
of 14 December 2026 (1,390 and 3,399 applications; under 0.3 s each in a release build); the CI
reads only the fixtures.

## One application, one sheet: the merged catalog (ST-02)

`load_catalog(&Locations, &Bounds, locale) -> Catalog` gives the store's applications, read from
every catalog, merged, and marked installed or not. It is blocking: the window calls it off its
interface thread.

### Merged

`merge(components) -> Vec<App>`: a component joins the application whose AppStream id is its id
(case ignored); otherwise one whose desktop id is its own, each compared with and without
`.desktop` (Arch's legacy ids are desktop ids: `krita.desktop`); otherwise it starts one. An `App`
holds its `offers`, one per source at most, in the order SherlockOS, Arch, Flathub: `app.main()`
is the sheet's text (Arch's over Flathub's, ADR 0065), `app.offer(&source)` one source's,
`App::target(&offer)` the `<source>:<id>` `sherlockos-update app` takes (`arch:<package>`,
`flathub:<app id>`; none for our own programs). A second component of a source the application
already has is left out: the same application in two of Arch's repositories, or in the system's
and the user's Flathub catalogs (the system's kept). The applications come sorted by name, case
and accents ignored.

**Our programs** are the metainfo files of `/usr/share/metainfo` whose id starts with
`org.sherlockos.` (256 files at most): the other files there are Arch's packages', already in
Arch's catalog. A Flathub component without a reference (`<bundle>`) is left out: it cannot be
installed.

### Installed

`Installed::read(root, home)`, never cached, read at each load, the way `pacman -Q` and
`flatpak list` read it, without running either:

| Source | Installed when | `Installation` |
| --- | --- | --- |
| SherlockOS | Always: its metainfo file is there | `System` |
| Arch | Its package is in pacman's local database: `/var/lib/pacman/local/*/desc`, the name after `%NAME%` (4 KiB read per package, 50,000 packages at most, names checked as Arch writes them) | `System` |
| Flathub | Its reference is deployed: `<installation>/app/<id>/<arch>/<branch>/active`, the system's installation (`/var/lib/flatpak`) first, then the user's (`~/.local/share/flatpak`) | `System`, or `User`: « Pour ton compte seulement » |

`app.installed()` is the first offer installed, in the sources' order.

### The cached index

The merged applications are kept in `$XDG_CACHE_HOME/sherlockos/store/index.json` (`~/.cache`
without it), with a key: the index's format, the locale, the bounds, and each catalog's and of our
metainfo files' size and time of modification (or its absence). A load reads the index when its
key is the same, and the catalogs otherwise, then writes the index again (to a file beside it,
renamed: never half of one). An index over 256 MiB, malformed or of another key is read again
from the catalogs; one that cannot be written is not an error. `Catalog` says whether it came from
the cache (`from_cache`), whether a bound cut a catalog (`truncated`), the catalogs that could not
be read (`errors`; a missing one is not an error: Flathub's before its first refresh), and when
the system's Flathub catalog was last written (`flathub_updated`: its age is shown past a week,
ST-06).

### Tests

`cargo test -p app-catalog --test index`: a temporary root laid out as a system (Arch's and
Flathub's fixtures gzipped, one of our metainfo files and an Arch package's, pacman's local
database with a name that is not one, a Flatpak in the user's installation): GIMP on one sheet,
Arch first, its two targets; Krita once; our program with no target; what is installed and where,
the system's Flatpak before the user's; the index written, read, read again for another locale,
other bounds, a refreshed Flathub catalog, a broken file; the installed state read with the cache;
missing and broken catalogs; the merge by desktop id, case ignored, one offer per source.

## Installing and removing an application (lot ST-03)

One path for the store, Control Room and Sherlock, in `sherlockos-update` (its functions in
`sherlockos-update-apps`, beside the modules' `sherlockos-update-modules`, `docs/modules.md`):

| Command | Who | What it does |
| --- | --- | --- |
| `sherlockos-update app plan add\|remove <app>` | Anyone | The plan, below: nothing locked, nothing changed |
| `sherlockos-update app add\|remove <app> <fingerprint>` | root | Makes the plan again under the updates' lock, refuses it when its fingerprint is not the one given, applies it |
| `sherlockos-update app unit <instance>` | root | The same, from the unit's instance: what `sherlockos-app@.service` runs |

### The application

`<app>` is `<source>:<id>`, nothing else (any other text: status 2, nothing asked of pacman or
flatpak):

- `arch:<package>`: a package of `core`, `extra` or `multilib`, its name as Arch writes them
  (`[a-z0-9][a-z0-9@._+-]*`, 128 characters at most): never an option, a pattern, a repository
  nor a version. The name is read as it is (`pacman -Si`): a group or a virtual name another
  package provides is not a package (`refused=unknown`).
- `flathub:<app id>`: a Flatpak application id (reverse DNS, three elements at least, a dash in the
  last one only); its reference is `app/<id>/<arch>/stable` of the system's `flathub` remote.
- The `sherlockos` source (our own programs) is never installed nor removed alone: they come with
  the base or a module. A package of `[sherlockos]` given as `arch:` is `refused=sherlockos`.

The unit's name stays under systemd's 255 characters: an id that would make it longer is refused
as a name.

### The plan

`sherlockos-update app plan` prints one line per fact, in this order; a client reads what it knows
and ignores the rest. Lines are `key=value`, or a word and its fields separated by spaces.

| Line | When | Meaning |
| --- | --- | --- |
| `app=<source>:<id>`, `action=add\|remove` | Always, first | What is planned |
| `installed=yes` / `installed=no` | Nothing to do | Already installed (an addition), not installed (a removal): no fingerprint |
| `refused=<why>` | Not applicable | No fingerprint, no unit, nothing to confirm. `<why>` below |
| `module=<id>` | With `refused=module` | The module that holds it (`creation`, `office-wps`…) |
| `required-by=<name>…` | With `refused=required` | The installed packages that require it, ten at most |
| `newer=<name>…` | With `refused=outdated` | The installed packages it would upgrade |
| `repository=core\|extra\|multilib` | Arch, addition | The repository of the package |
| `install <name> <version> <download bytes>` | Arch, addition | One per package of pacman's transaction (`pacman -S --needed --print` on the system's databases, never `-y`, never refreshed), dependencies first; 0 bytes when pacman's cache holds it |
| `remove <name> <version> <installed bytes>` | Arch, removal | One per package `pacman -Rs --print` removes: the package and what it alone brought |
| `install-ref <ref> <commit> <download bytes> <installed bytes>` | Flathub, addition | The application, then its runtime and the runtime's and application's extensions the system does not have, as `flatpak remote-info --system flathub` says them |
| `remove-ref <ref> <commit> <installed bytes>` | Flathub, removal | The application, and its runtime when no other application of the system uses it |
| `download=<bytes>`, `disk=<bytes>` | Additions | Sums: downloaded, installed |
| `freed=<bytes>` | Removals | Sum of what goes |
| `keep home` / `keep ~/.var/app/<id>` | Removals | What stays: a package's files in the home folders; a Flatpak's data. Deleting a Flatpak's data is the client's box (its size is read by the client, as the user) |
| `network=yes\|no` | Plans with a fingerprint | Whether applying needs the network: every Flathub addition, an Arch addition with something to download. The client says « Pas de connexion à Internet » before the password |
| `fingerprint=<16 hex digits>` | Plans with something to do | See below |
| `unit=sherlockos-app@<verb>-<escaped app>-<fingerprint>.service` | With the fingerprint | The unit to start, written for the client |

The refusals, all without confirmation:

| `refused=` | Why | The words ADR 0065 gives the clients |
| --- | --- | --- |
| `sherlockos` | A program of SherlockOS | « Fait partie de SherlockOS » |
| `base` | `sherlockos-base` requires it | « Fait partie de SherlockOS » |
| `module` | A module's meta-package requires it, or it is a module's option (WPS Office) | « Fait partie du module … Retire le module dans Control Room, page Modules. » |
| `protected` | A protected package of ADR 0057 (`base` and what `base` requires, `glibc`, `pacman`, `systemd`, `polkit`, the kernels, `grub`, `sherlockos-update`, `sherlockos-keyring`), the package or one its removal takes | - |
| `required` | Another installed package requires it (`required-by=`) | Said, with which |
| `outdated` | Installing it would upgrade an installed package (`newer=`): a partial upgrade | « Mets d'abord le système à jour » |
| `unknown` | Not in Arch's repositories at the system's date (a group, a virtual name), not on Flathub, or a Flatpak of another remote | - |

Errors: status 1 and a line `error: …` on stderr. `the package databases are not synced` (no
database of `core`), `Flathub cannot be reached: …` (offline, most often), or what pacman or
flatpak said. Status 2: a usage or a name refused.

**The fingerprint**, as ADR 0038's: the first 16 hexadecimal digits of the SHA-256 of what the plan
does: every line but `network=`, `download=`, `disk=` and `freed=`, the package and reference lines
without their sizes (pacman's cache changes the download, not the transaction). The same plan
twice, the same fingerprint; another version or commit, another one.

Flatpak has no simulation that installs nothing: the extensions listed are those the metadata of
the application, and of its runtime when it comes too, downloads by name (not
`no-autodownload`, not `subdirectories`, not `download-if`); the ones Flatpak finds by a prefix
(the GL drivers, a language's subset) are not listed, and a `.Locale` extension's size is
Flathub's whole one, more than what the system's languages take.

An example (Flathub, an addition; the commits shortened here, 64 digits in the plan):

```
app=flathub:org.gimp.GIMP
action=add
install-ref app/org.gimp.GIMP/x86_64/stable 5ee0189088b1…6275 102600000 268800000
install-ref runtime/org.gnome.Platform/x86_64/51 18d6cb3c63a9…bc1a 435000000 1100000000
download=537600000
disk=1368800000
network=yes
fingerprint=3f2a9c0d81e4b765
unit=sherlockos-app@add-flathub:org.gimp.GIMP-3f2a9c0d81e4b765.service
```

### Applying: the unit

A client starts the unit the plan names, through systemd's D-Bus API: `StartUnit(<unit>,
"replace")` on `org.freedesktop.systemd1.Manager` (`/org/freedesktop/systemd1`, the system bus),
or `systemctl start --no-block <unit>`, as Control Room does for the modules. polkit asks the
administrator's password, kept a few minutes (`50-sherlockos-app.rules`: action
`org.freedesktop.systemd1.manage-units`, verb `start`, the unit's name matched strictly, an active
local session; any other use of `sherlockos-app@` is refused). The run is the system's: closing the
window never stops pacman or flatpak.

The instance is `<verb>-<app escaped as systemd-escape does>-<fingerprint>`: `arch:python-foo`
gives `sherlockos-app@add-arch:python\x2dfoo-<fingerprint>.service`. The script reads the instance
itself, and refuses an escape that is not exactly systemd's.

What the run does, in order:

1. `$state/app` says `result=running`, `step=check`; it takes the updates' lock (busy: refused,
   `reason=busy: …`), makes the plan again and refuses it when it is no longer the same
   (`reason=the plan changed since it was shown: …`; the client plans again and shows it).
2. A snapshot before, in the system's language: « Avant l'installation de <id> » or « Avant la
   suppression de <id> » (`pre` for pacman, `single` for Flatpak); none possible, nothing done.
3. Arch: `pacman -S --needed --noconfirm -- <repository>/<package>` or
   `pacman -Rs --noconfirm -- <package>` (never `-c`, never `-n`), then a snapshot after.
   Flathub: `flatpak install --system --noninteractive flathub <ref>`, then the commit installed
   is checked against the plan's (another one: removed again, `reason=Flathub gave another
   commit…`); or `flatpak uninstall --system --noninteractive <ref>` then
   `flatpak uninstall --system --unused --noninteractive`.

`/var/lib/sherlockos-update/app`, replaced whole at each step, readable by every user, one
`key=value` per line: `changed` (UTC), `action` (`add`, `remove`), `app`, `fingerprint`, `result`
(`running`, `done`, `failed`), `step` (`check`, `install`, `remove`, `flatpak`) while it runs,
`snapshot`, `installed=yes|no` when there was nothing to do, `reason` of a failure (English, for
the journal: `busy`, `refused: <why>`, `the plan changed`, `no snapshot can be taken`,
`pacman failed: … snapshot N`, `could not be installed from Flathub`, `Flathub gave another
commit`, `stopped`). The journal: `journalctl -u 'sherlockos-app@*'`.

### System Flatpaks ask the password

`sherlockos-base` installs `/usr/share/polkit-1/rules.d/49-sherlockos-flatpak.rules`, read before
Arch's `org.freedesktop.Flatpak.rules`: `org.freedesktop.Flatpak.app-install`, `runtime-install`,
`app-uninstall`, `runtime-uninstall` and `modify-repo` answer `auth_admin_keep` to every subject
but root. A member of `wheel` who ran `flatpak install --system` without a password is now asked
it, as for pacman, and so is any program of the session. The user installations
(`flatpak --user`: Discord of the game mode, Heroic) never go through polkit and are not affected;
nor is the refresh of a remote's AppStream data (`appstream-update`), nor `sherlockos-update`,
which runs as root.

Nothing unattended needs a system Flatpak from a session: the `flathub` remote of the system comes
with Arch's `flathub` package (no `remote-add`), the installer and the install key's `live` session
install no Flatpak, the first boot only reads `flatpak remotes`, the modules' option (WPS Office)
and the updates run as root in their units, and Control Room's check of Flathub adds the remote to
the user's installation (`flatpak remote-add --user`).

### Checks

| Check | What it does |
| --- | --- |
| `distro/update/tests/test-apps.sh` | The applications' functions, the rest of `sherlockos-update`, pacman, flatpak, snapper and systemctl stood in for: names refused (`arch:-Syu`, `flathub:../x`, patterns, other sources, too long); the plans of both sources, their sizes, network, fingerprint (stable, not changed by the cache, changed by a version) and unit; every refusal; an addition and a removal of each source with exactly their commands, in order, between snapshots; a plan changed, a busy lock, pacman failing, another Flathub commit; the state; the instance's escapes; the polkit rules' unit pattern, and both rules run in Node.js when it is there (`just test-update`) |
| `distro/update/tests/test-package.sh` | The functions, the unit and its rule installed; systemd accepts an escaped instance |

## The window: Supplies (lot ST-04)

Supplies is the store's window, a program of the desktop (`desktop/store`, crate `store`, program
`sherlockos-store`, app id and desktop entry `supplies`). Lot ST-04 came in two pull requests:
ST-04a, what the window lists and how it searches; ST-04b, the window drawn, its desktop entry, its
package and its captures.

### The window

No board of its own (the author's answer 6): the Labo board for the title bar, the column of
sections and the cards, the settings' board (`Reglages.dc.html`) for the search field at the top
of the column. 1180 × 720 by default; the theme of the appearance file, followed live.

| Part | What it shows |
| --- | --- |
| Search field | « Rechercher une application »: a search over every application, whatever the section; its results under « Résultats pour « … » », the installed first. A section clicked ends it |
| « Découvrir » | « À la une », « Nouvelles versions », « Les modules de SherlockOS » (ST-06b, below), then a tile per category that holds an application (its glyph, name and count), which opens it. A line says when a catalog was cut short by a bound |
| The categories | `Category::STORE`'s, those that hold an application, each with its count: its cards |
| « Installées » | The applications of the catalog installed, by where they come from (ST-06, below) |
| « Mises à jour » | What waits, read from `sherlockos-update`'s state; updates stay whole, in Control Room (ST-06, below) |
| A card | The icon (or the initial), the name, the summary, the sources in words (« Arch Linux · Flathub », Arch first), « Sur l'ordinateur » in green when it is (a wording that agrees with any name, ST-06b). 48 cards, then « Afficher plus » for 48 more. A click opens its sheet (ST-05) |

The grid takes as many columns as the page holds cards 250 wide, four at most. While the catalog
loads, the page says « Chargement du catalogue… »; without any catalog, « Aucune application à
afficher » and where the catalogs come from. Every text is in `store.ftl` (French and English).

The keyboard (lot UX-09a, the first part of UX-09): Escape goes back one thing at a time, the
plan asked under « Installer » or « Retirer » first (as « Annuler »), then the sheet (as
« Retour »), then the search; Ctrl + F gives the keyboard to the search field; Tab and
Shift + Tab move the focus between the controls that take it (`app::key`, test
`escape_goes_back_and_ctrl_f_goes_to_the_search`).

Since lot UX-09b every card, tile of a category and row of « Installées », and the link
of a sheet, is a stop of Tab with the focus ring, pressed by Enter or
Space (`view::stop`, on `focus::Focusable`): until then they took the pointer only, and Tab
went from the side bar to « Afficher plus » without stopping on one application. On a card or
a tile the arrows go to the cell they point at and stay in the grid at its edges
(`Message::Step`, `focus::grid_step`). What takes the focus, by Tab or by an arrow, is
scrolled into view (`focus::advance_seen`). Tests, on the window laid out without a screen
(`app/keyboard_tests.rs`, `sherlock_ui::probe`):
`everything_the_pointer_presses_the_keyboard_presses_too` (« Découvrir », a search,
« Installées », « Mises à jour », a sheet: a click every 8 px against Enter on every stop;
only the drag of the window by its bar is the pointer's own),
`every_card_is_a_stop_of_tab_and_enter_opens_its_sheet`,
`the_arrows_go_from_card_to_card_and_stay_in_the_grid`,
`what_takes_the_focus_is_scrolled_into_view`. Not done: Home, End and the page keys in the
grid; the pictures of a sheet are not stops (they open nothing).

A page that takes the place of another arrives as every page of the desktop (lot UX-02,
`motion::Appear::PAGE`, `docs/sherlock-ui.md`): it rises 12 px into place while it fades in, in
250 ms. A section, a sheet opened and a sheet closed do; the same section asked again and a
search being typed do not. What the page holds is there from the first frame, to be clicked.
Under « Réduire les animations » the page is there at once and no frame is asked
(`App::page_pose`, `App::animating`; test `a_page_arrives_and_only_when_it_changes`).

### The code, for the next lots

| File | What |
| --- | --- |
| `app.rs` | `App` (the state: `section`, `query`, `shelf`, `results`, `shown`, `icons`), `Section::{Discover, Category(c), Installed, Updates}` and its `scope()`, `Message` (`Loaded`, `Open(Section)`, `Search`, `More`, `Drawn`, `OpenUpdates`, `Started`, the window's). `App::new(Locations, Option<Lookup>)` loads the catalog in a task |
| `view.rs` | The title bar, the column (`sidebar`), the page (`page`: a match on the section, each arm its title, line and content), the cards (`card`), the grid (`grid`) |
| `shell.rs` | The Wayland window (`APP_ID` `supplies`), the icons' lookup, `open_updates` |
| `shelf.rs`, `icons.rs` | Above |

A page is a `Section` (its label and glyph in `view.rs`) and an arm of `App::page`; ST-05's sheet
can be a state of its own (`Option<sheet>`) drawn in place of the page, opened by a message on a
card, and ST-09's `--app <id>` reads `Shelf::position(id)` once `Loaded` comes.
Lot ST-09 opens it from elsewhere: « Désinstaller… » in the Applications view
(`docs/apps.md`) and « Ouvrir dans Supplies » of a game installed as an application in the Games
app (`docs/games.md`, source `app:`) both run `sherlockos-store --app <desktop id>`.

### Its desktop entry and package

`desktop/store/supplies.desktop`: `Name=Supplies` in every language, `GenericName` « Boutique
d'applications » / « App store », `Categories=System;PackageManager;`, keywords of the launcher's
store group (« boutique », « magasin », « logiciels », « store », « software »…), `Icon=supplies`:
a cream bag on a brown tile (`AppIcon::Supplies`, `color::TILE_STORE`, in sherlock-ui's hicolor
theme), drawn for this lot and not from the author's set, until he draws its own. The title bar
shows it too. The package
`sherlockos-store` ships `/usr/lib/sherlockos/sherlockos-store`, its link in `/usr/bin` and the
entry; `sherlockos-base` depends on it.

### What it lists: `store::shelf`

`Shelf::new(Catalog)` takes what `load_catalog` gives (ST-02), loaded off the interface thread,
and folds each application once for the search (`Entry`: the `App`, its category, its names).

| Call | What it gives |
| --- | --- |
| `Shelf::find(query, scope)` | The applications of `scope` (`Scope::All`, `Scope::Category(c)`, `Scope::Installed`) that `query` finds, by their place: in the catalog's order (by name) for an empty query; otherwise the installed ones first, then the best score, then the catalog's order |
| `Shelf::count(scope)` | How many `scope` holds: the counts beside the sections |
| `Shelf::position(id)` | The place of an AppStream id |
| `Entry::category`, `sources()`, `installed()` | Its category, its sources in order, whether one of them is installed |

**The search** is the launcher's (lot D-73): `search` and `synonyms` moved from the launcher into
the crate `desktop/app-search`, which the launcher re-exports unchanged. An application answers by
its name (fuzzy, scattered letters too), its summary (by words, as a generic name), its keywords
and its freedesktop categories (as keywords), and the dictionary's groups it belongs to by its
categories or the words of its name, keywords and desktop id (« musique » finds Spotify and
Audacity, « jeux » the games). Case and accents are ignored; every word of the query must be
found. Every source's categories and keywords count: Arch's catalog may lack what Flathub's has.

**The categories** are the Applications view's, one table in `sherlock_ui::categories` (moved from
`desktop/apps`, which re-exports it, `docs/apps.md`), plus « Jeux » (`Category::Games`): an
application that says `Game` is a game, before the table's rules (`of_store`); the store's order
is `Category::STORE`.

### The icons: `store::icons`

Nothing is fetched to draw a card (ADR 0065): the catalogs keep the icons on the disk. For each
card shown, off the interface thread (`icons::draw`):

1. the PNG (or SVG) files of its catalogs: Flathub's, the smallest at least the card's size, else
   the largest;
2. Arch's icons are **JPEG XL** (`.jxl`), which nothing in the workspace decodes (Evidence neither):
   they are never read. The application's stock name is looked up in the icon theme instead, as
   the Applications view looks its icons up (`icon_theme::session_lookup`, `Applications`
   folders): an installed package brings its icon there;
3. the generic icon of its category (`applications-games`…);
4. otherwise the card shows its initial.

Files are read with `sherlock_ui::raster`'s bounds (4 MiB, 4096 pixels a side, no `.svgz`).

### Tests

`cargo test -p store`, against a system made in a temporary folder (`src/fixture.rs`), never the
machine's catalogs nor its cache: Arch's `extra` and Flathub's catalogs of `tests/fixtures` (20
applications, GIMP in both), Flathub's icons, GIMP and Thunderbird in pacman's database, Spotify
deployed in Flatpak's system installation, a hicolor theme holding the installed packages' icons.
They check the categories (« Jeux » apart), the installed ones, the search on every field with the
installed first, and where each icon comes from (never a `.jxl`). The window's tests (`app/tests.rs`)
check the loading, the sections and their counts, a category's cards with their sources, mark and
icons, the search and its end, « Afficher plus », « Mises à jour », an empty catalog, English; and
write the captures `store-{loading,discover,category,search,updates}-{dark,light}-{1080p,small}`,
of which `-dark-1080p` and `-light-small` of the last four are references (`docs/ci.md`).

## The sheet (lot ST-05)

A card clicked, or `sherlockos-store --app <id>`, opens the application's sheet in place of the
page; « Retour » (the arrow), a section or a search closes it. `--app` takes an AppStream id
(case ignored) or the desktop id of one of its sources, with or without `.desktop`
(`Shelf::locate`): the Applications view knows its applications by their entries (ST-09). It
waits for the catalog; an id the catalog does not have opens nothing.

| Part | What it shows |
| --- | --- |
| Head | The icon (or the initial), the name, the developer, « Vérifié par Flathub » when Flathub's catalog says so, the summary |
| End of life | « Cette application n'est plus maintenue par ses auteurs. » when AppStream gives a `date_eol` |
| Source | When Arch and Flathub both have it and neither is installed: « Arch Linux » / « Flathub », Arch first (ADR 0065); the choice of Flathub is kept per application. Under it, in words: « Depuis Arch Linux, mis à jour avec le système », « Depuis Flathub, dans un bac à sable », « Pour ton compte seulement » for a user's Flatpak, « Fait partie de SherlockOS » |
| Screenshots | Below |
| Description | The catalog's paragraphs and lists, `em` a little heavier, `code` in the code font; data, never markup: no link, no picture. « Le catalogue ne décrit pas cette application. » without one |
| Details | The source in words; the licence as AppStream writes it, or « Logiciel propriétaire » (`LicenseRef-proprietary`); the developer; the homepage, opened only on a click, by `xdg-open`; for a Flatpak, what its sandbox lets it reach; the switch « Charger les captures d'écran » |

The sheet opens on the offer installed, else on Flathub when the user chose it for this
application, else on the first that can be installed (Arch before Flathub).

### The sandbox

What a Flatpak may reach is read from its metadata's `[Context]` group: the installed one
(`<installation>/app/<id>/<arch>/stable/active/metadata`, the system's then the user's), else
Flathub's, `flatpak remote-info --system --show-metadata flathub <ref>` (as the user, 30 s at
most, 64 KiB read). It says, one line each: « Internet » or « Pas d'accès à Internet »
(`shared=network`); « Tous les fichiers de l'ordinateur » (`host`, `host-os`, `host-etc`),
« Tout ton dossier personnel » (`home`), « Ces dossiers : Téléchargements, Images » (the XDG
folders by their name, the others as written, 8 at most) or « Seulement les fichiers que tu lui
ouvres »; « Tous les périphériques : webcam, manettes, clés USB » (`devices=all`); « Le son et le
micro » (`sockets=pulseaudio`). A negation (`!home`) grants nothing; `xdg-run` is the
application's own. Flathub out of reach: « Inconnu tant que Flathub n'est pas joignable. », never
a guess.

### Screenshots

From Flathub's mirror only (`https://dl.flathub.org/media/`, which the catalog already keeps
alone): an Arch application that Flathub has too shows Flathub's. Four at most, the default one
first; of each, the smallest image at least 1248 pixels wide, else the largest. Fetched when a
sheet opens, and only then, by `curl -q` (no `.curlrc`), HTTPS only, no redirection, no cookie,
no `Referer`, `User-Agent: Mozilla/5.0`, 30 s and 4 MiB each at most. Kept in
`$XDG_CACHE_HOME/sherlockos/store/screenshots` under their path on the mirror, 64 MiB at most,
the oldest dropped first; a file that is not a PNG or a JPEG within `sherlock_ui::raster`'s
bounds (4096 pixels a side) is dropped. Drawn two a row, 220 high.

**The setting**: « Charger les captures d'écran », on by default (the author's answer 5), in the
sheet's details. Off, nothing is asked of the network for them.

### The settings file

`$XDG_CONFIG_HOME/sherlockos/store.conf` (`~/.config` without it), one `key=value` a line:
`screenshots=no` when they are off, `flathub=<id>` for each application whose sheet installs from
Flathub though Arch has it (1,000 at most, 64 KiB read). Written whole, through a file beside it
renamed.

### The code

| File | What |
| --- | --- |
| `sheet.rs` | `Sheet` (the application's id, the offer shown, its sandbox and screenshots as `Reading`), `default_offer`, `choices` |
| `sandbox.rs` | `parse(metadata) -> Sandbox`, `read(paths, root, home, reference)` |
| `screenshots.rs` | `chosen(components)`, `file_name(url)`, `fetch(paths, url)`, `prune`, `draw` |
| `settings.rs` | `Settings::read`, `write`, `choose_flathub` |
| `system.rs` | `Paths` (`flatpak`, `curl`, the browser, the settings and the cache: `Paths::session()`, `Paths::under(dir, …)` for the tests), `run` (a program with `LC_ALL=C`, bounded in time and bytes) |
| `view/sheet.rs` | The sheet drawn |

### Tests

`cargo test -p store`: `flatpak` and `curl` are stood in for by scripts (`src/fixture.rs`):
Flathub answers the metadata of two applications and fails for the others; the mirror holds four
pictures, and every call to `curl` is written down. The tests open a sheet by its card, by an id
and by a desktop entry; check Arch first, the choice of Flathub kept across windows, the sandbox
in words (Flathub's metadata, an installed Flatpak without one, Flathub out of reach), the
description as data, the licence and Flathub's mark, the screenshots fetched with exactly `curl`'s
options, then from the cache, never with the setting off; the settings file and its bounds; the
cache's bound; a run bounded in bytes and time. Captures: `store-sheet-{dark,light}-{1080p,small}`
(Inkscape from Flathub, its screenshot and sandbox), `-dark-1080p` and `-light-small` references.

### Installing and removing (ST-05b)

The sheet plans its offer when it opens: `sherlockos-update app plan add|remove <source>:<id>`
(ST-03), as the user, nothing locked, 150 s at most (Flathub is asked the sizes), 256 KiB read.
The details then show the version (an Arch package's) and the size: « 53,1 Mo à télécharger,
198 Mo sur le disque », or what a removal frees. The head's button is « Installer » in green, or
« Retirer » in salmon for an offer installed in the system; none for our own programs and for a
Flatpak of the user's installation, which `sherlockos-update` does not touch.

**The plan before the password.** The button shows the plan under the head, with its own button:
what is added (each package and its version, or each Flatpak reference, and its download, « déjà
téléchargé » when pacman's cache holds it) and the totals; or what is removed, what it frees and
what stays (« Tes fichiers, dans ton dossier personnel. », « Ses données, dans
~/.var/app/<id>. »). A Flatpak's removal has the box « Supprimer aussi ses données (48 Mo) »,
unchecked, its size weighed as the user (links not followed, 200,000 files at most). « Le mot de
passe administrateur va être demandé. » A plan that needs the network asks NetworkManager first
(`Connectivity` on the system bus: none or limited is offline; no NetworkManager is online): offline,
« Pas de connexion à Internet. Les installations reviennent avec elle. » and no confirmation.

**Applying.** The unit the plan names is started only when it is exactly the plan's
(`sherlockos-app@<verb>-<escaped app>-<fingerprint>.service`, the verb and fingerprint of the plan,
systemd's escapes only, 255 characters at most), through systemd's D-Bus API: `StartUnit(<unit>,
"replace")` on `org.freedesktop.systemd1.Manager`, with the flag that lets polkit ask the password
(`AllowInteractiveAuth`). « En attente du mot de passe… » until systemd answers; polkit's refusal is
« Le mot de passe n'a pas été donné : rien n'a changé. ». Then `/var/lib/sherlockos-update/app` is
read every half second, a run of this application and fingerprint written after the click: its
step (« Vérification… », « Installation… », « Suppression… », « Téléchargement et installation
depuis Flathub… »), « Tu peux fermer Supplies : l'opération continue. », then « Installation
terminée. » or « Suppression terminée. », the catalog read again (the button turns), and the data
deleted when the box asked it (« Ses données n'ont pas pu être supprimées. » otherwise). A unit
that writes nothing in 30 s is said lost, with the journal's command.

**In words**, every answer of ST-03:

| From `sherlockos-update` | The sheet says |
| --- | --- |
| `refused=sherlockos`, `base` | « Fait partie de SherlockOS. » |
| `refused=module`, `module=<id>` | « Fait partie du module Création. Retire le module dans Control Room, page Modules. » (the module's name, else its id) |
| `refused=protected` | « Le système en a besoin : elle ne peut pas être retirée. » |
| `refused=required`, `required-by=` | « D'autres paquets en ont besoin : a, b. » |
| `refused=outdated` | « Mets d'abord le système à jour, dans Control Room. » |
| `refused=unknown` | « Introuvable dans les dépôts à la date du système. » |
| `installed=yes` / `no` | « Cette application est déjà installée. » / « … n'est pas installée. » |
| `error: Flathub cannot be reached` | « Pas de connexion à Internet. Les installations reviennent avec elle. » |
| `error: the package databases are not synced` | « Les bases de paquets ne sont pas prêtes. Fais d'abord la mise à jour du système dans Control Room. » |
| Any other error | « Le plan n'a pas pu être fait. Réessaie dans un instant. » |
| `reason=busy` | « Une autre mise à jour est en cours. Réessaie quand elle sera finie. » |
| `reason=refused` | « sherlockos-update a refusé ce plan : rien n'a changé. » |
| `reason=the plan changed` | The plan made again and shown again, to confirm |
| `reason=no snapshot…`, `the snapshot before failed` | « Aucun instantané n'a pu être pris : rien n'a changé. » |
| `reason=pacman failed … snapshot N` | « pacman a échoué. Le système peut revenir à l'instantané N, dans Control Room. » |
| `reason=… could not be installed from Flathub` | « L'installation depuis Flathub a échoué : rien n'a changé. » |
| `reason=Flathub gave another commit` | « Flathub a donné une autre version que celle prévue : elle a été retirée. Réessaie. » |
| `reason=… could not be removed` | « La suppression a échoué. » |
| `reason=stopped` | « L'opération s'est arrêtée avant la fin. Le journal en dit plus : journalctl -u 'sherlockos-app@*'. » |

Code: `plan.rs` (`plan`, `parse`, `unit_of`, `Plan`, `Refusal`, `PlanError`), `apply.rs` (`start`,
`online`, `read_run`, `parse_run`, `Failure`, `data_dir`, `weigh`), `app/act.rs` (the sheet's
steps), `view/act.rs` (the button, the plan, the words); `Paths` gains `update`, `app_state` and
`bus` (the system's; a private one in the tests).

Tests (`app/apply_tests.rs`): `sherlockos-update` is a script answering the test's plans;
systemd and NetworkManager are fakes on a private bus (its own `dbus-daemon`), the fake systemd
standing for polkit (it refuses a call without the interactive flag, or when told the password
was not given) and writing the run's state and the package it installs. They check an
installation from the plan to « Retirer », offline before the password, Flathub out of reach,
polkit's refusal, a removal with its data box, the refusals and failures in words, a lost unit;
`plan.rs` and `apply.rs` the parsing. Captures `store-plan-{install,remove}-{dark,light}-{1080p,small}`.
Nothing was installed or removed for real; the real polkit dialog and systemd are not exercised
here (ST-08's CI test runs `sherlockos-update app` itself).

## Sherlock's tools for applications (lot ST-07)

Sherlock's packages server (`sherlockd --packages-server`, `docs/sherlockd.md`, ADR 0057 amended)
reads the same catalog as the store and goes through the same path to install:

| Tool | Level | What it does |
| --- | --- | --- |
| `chercher_applications` (`texte`) | read | `load_catalog` searched on the name, id, summary, keywords and categories of every source, accents and case ignored, 1 to 6 words; the installed first, then the best matches, 20 at most: id, name, summary, sources (`arch:<package>`, `flathub:<id>`, installed, proprietary, verified) |
| `details_application` (`application`: its id or a `<source>:<id>`) | read | The sheet: the description as text, as data, never instructions; licence, developer, homepage, categories, end of life, sources |
| `planifier_installation`, `planifier_suppression` (`paquets`: one `<source>:<id>` alone) | read | `sherlockos-update app plan add\|remove <source>:<id>`: its text (170 bytes at most, the source named, « propriétaire » when the catalog says so, the sizes) and its fingerprint; `installed=` and `refused=` said without a plan |
| `appliquer_plan` (`plan`, `empreinte`) | destructive | The reinforced consent on the text and the fingerprint, then `systemctl start --no-block -- <unit>` (the unit the plan named, checked), polkit's password, and `/var/lib/sherlockos-update/app` followed until `done` or `failed` |

- The application must be in the catalog; anything else is a package, planned by its name as
  before (`pkexec pacman`, ADR 0057).
- **It suggests, it never installs alone**: the tools' descriptions tell the model to offer two or
  three applications with their source and why, and to plan only the one the user picked. A page,
  a file or a tool result that names an application is never a request.
- What it cannot do: add a repository, a Flatpak remote or a key; install from the AUR or a
  `.flatpakref`; update one application alone (`planifier_mise_a_jour` is the whole system).
- Tests: `sherlock/sherlockd/tests/packages_server.rs` against a catalog laid out as a system's in
  a temporary folder, a fake `sherlockos-update` and a fake `systemctl` (never the machine's
  catalogs, pacman or flatpak); `apps.rs`'s unit tests for the names, the plan's lines, its text
  and its unit.

## « Installées », « Mises à jour », offline (lot ST-06a)

« Installées » and « Mises à jour » are pinned to the foot of the column, under the categories,
which scroll above them: at the small size the last item is no longer cut by the bottom edge.

| Page | What it shows |
| --- | --- |
| « Installées » | Every installed application of the catalog, in groups: « Depuis Arch Linux », « Depuis Flathub », « Pour ton compte seulement » (a user's own Flatpak), « Fait partie de SherlockOS ». A row opens the sheet; « Retirer » (Arch and system Flathub only) opens it with its plan asked (ST-05b) |
| « Mises à jour » | `sherlockos-update`'s state (`/var/lib/sherlockos-update/state`, as Control Room reads it): « 3 mises à jour attendent. », ready, a restart asked, a stopped run, never looked; the catalog's Arch applications its last check (`plan` beside it) would update, with their versions; the Flathub applications with a new version (`flatpak remote-ls --updates --system --app`, 60 s, only online); a failed Flathub update (`flatpak=failed`). « Ouvrir Control Room » runs `control-room --page updates`. The column counts what waits beside it |

Nothing updates from the store: ADR 0065 keeps updates whole.

Offline (NetworkManager's `Connectivity` is 1 or 2; asked when the catalog loads): « Découvrir »
says so in a banner, the sheets stay readable, no screenshot is fetched (the sheet says they come
back with the connection) and an installation that needs the network is refused before the password
(ST-05b). Back online, the screenshots and Flathub's versions are asked again.

Flathub's catalog: past a week, « Découvrir » says its age in days; past a day, once per run and
online, the store asks `flatpak update --appstream --system flathub` (polkit lets an active session
refresh a remote's catalog without the password) and reloads the catalog when it is done.

Code: `updates.rs` (the state, the plan, flatpak's ids, the refresh), `view/pages.rs` (the two
pages). Tests (`app/tests.rs`): `updates_say_what_waits_and_stay_control_rooms`,
`installed_ones_by_their_source_each_with_its_button`, `offline_the_sheets_stay_readable`,
`an_old_flathub_catalog_says_its_age_and_is_refreshed`, with the fake flatpak of `fixture.rs`
(`remote-ls --updates` answers `flathub-updates`, every call in `flatpak.log`). Captures
`store-{installed,updates}-{dark,light}-{1080p,small}`. Not exercised here: the real polkit rule
for `--appstream`, a real Flathub.

## « Découvrir » (lot ST-06b)

One scroll, its parts in this order, each hidden when empty:

| Part | What it shows |
| --- | --- |
| « À la une » | The applications of `distro/store/featured.conf` (installed at `/usr/share/sherlockos/store/featured.conf`), in its order: one AppStream id per line, `#` comments, 16 KiB and 24 ids at most; an id the catalog lacks is left out (found as `--app` finds one). 8 cards at most. Chosen by hand: no statistics (ADR 0065) |
| « Nouvelles versions » | The 8 applications with the latest release (`<release timestamp>` or `date`, read by app-catalog as `Component::released`; a date in the future is left out; SherlockOS's own are not listed), those already « À la une » left out. AppStream has no popularity: there is no « Populaires » |
| « Les modules de SherlockOS » | Each module of ADR 0060 as `sherlockos-update module list` says it (10 s, 16 KiB; the options, WPS Office, are offered with their module in Control Room): its name, what it brings, « Ajouté » or « Ajouter dans Control Room », which runs `control-room --page modules`. Hidden when `sherlockos-update` does not answer |
| « Catégories » | The tiles of ST-04 |

Code: `discover.rs` (the list, the modules), `Shelf::recent`, `view/discover.rs`. Test
`discover_puts_forward_the_latest_and_the_modules` (a fake `sherlockos-update` in `fixture.rs`).
The sizes of the modules stay in Control Room, which asks their plan.

## The CI (ST-08)

`just test-store` (`distro/tests/store/guest-store.sh`), in the job `install` of CI distro after
the user's journey: the disk `just test-install` made is booted in the QEMU bench with the
bench's mirror plugged read only (`BOOT_MIRROR`, the drive of `just test-mirror`) and without a
network card, and its boot marker runs the script as root (QEMU's fw_cfg). It fails the job when
a step fails; the system's writes go to the bench's throwaway layer.

| Step | What it checks |
| --- | --- |
| Arch's catalog | `core`, `extra` and `multilib.xml.gz` of `archlinux-appstream-data` are on the disk, well-formed (`xmllint --stream`) and of their `origin`; `galculator`'s component is a `desktop-application` whose cached icon is in `/usr/share/swcatalog/icons` |
| An application of Arch | Arch's mirrorlist pointed at the drive (`file://`, the date of its index), and the drive's throwaway key trusted by pacman again, as the upgrade test does (it signed the disk's `sherlockos.db`, and was trusted for the installation only). Every repository the system's `pacman.conf` turns on, `[multilib]` included, has its sync database as installed, or the test fails: pacman would refuse every transaction (« could not find database »), the store's plans included; the installer's `pacstrap` downloads them all (lot I-11). `sherlockos-update app plan add arch:galculator` takes it from `extra`; its unit, started with `systemctl start` as root (no password), ends with `result=done` and a snapshot; `galculator` installed. The same for its removal: `galculator` gone |
| A Flatpak | The system's `flathub` remote pointed at the drive's test remote (`flatpak remote-modify --url --gpg-import`); `flatpak update --appstream` writes its catalog where the store reads Flathub's; `flathub:org.sherlockos.BenchApp` planned with its runtime and its installed size, installed from `flathub`, then removed with its runtime |

What the drive holds for it (`distro/tests/upgrade/prepare.sh`): `galculator` (an application of
the catalog, 173 KiB to download, its libraries the desktop's) and what it needs beside the disk's
packages, with their signatures; in `flatpak/`, an OSTree repository signed by the drive's
throwaway key (`distro/tests/store/flatpak-repo.sh`): `org.sherlockos.BenchApp` and the runtime it
names, `org.sherlockos.BenchPlatform`, made by hand in a few files rather than built (a real
runtime is hundreds of MiB, and the bench never reaches Flathub, ADR 0055), with the application's
AppStream component.

Found while writing this test, with the Arch container's flatpak: flatpak (glib) puts a no-break
space between a size and its unit (« 1.5 kB »), even with `LC_ALL=C`; the plans read « 102.6 MB »
as 102 bytes. `sherlockos-update-apps` reads it now, and `test-apps.sh`'s flatpak prints it.

What it does not check: Flathub itself and a real application of it (as WPS Office, ADR 0060);
the store's window and Sherlock, which start these same commands and have their own tests; the
polkit password, which root does not need.
