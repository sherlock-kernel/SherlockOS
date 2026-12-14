# The store

Supplies, SherlockOS's store, lists the applications one can install, installs them, removes
them and shows the updates waiting (ADR 0065). It is built in lots ST-01 to ST-09: this page says
what each one brings, as it lands. Lot ST-01 is the catalog: what the store and Sherlock will read.
The window, the installations and Sherlock's tools come with the next lots (below).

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
metainfo files are ours is ST-02's.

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

## Coming

| Lot | What |
| --- | --- |
| ST-02 | The catalog merged by id and desktop id, the installed state (pacman's local database, `flatpak list`), the cached index |
| ST-03 | `sherlockos-update app plan\|add\|remove`, its unit, polkit rule and state; the base's Flatpak polkit rule |
| ST-04 | The window: sections, search, categories, cards; `supplies.desktop` |
| ST-05 | The sheet: description, source, licence, sandbox, the plan before the password, screenshots from Flathub's mirror |
| ST-06 | « Mises à jour » and « Installées », offline, the modules on the home page |
| ST-07 | Sherlock's tools: `chercher_applications`, `details_application`, the plans of an application |
| ST-08 | The CI: the catalog on the reference disk, an Arch application and a Flatpak installed and removed |
| ST-09 | « Désinstaller… » in the Applications view, installed games in the Games app |
