# The store

Supplies, the store of SherlockOS (ADR 0065): Arch's applications and Flathub's, in one catalog
and one path. Each lot of ADR 0065's table adds its section here.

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

### Checks

| Check | What it does |
| --- | --- |
| `distro/update/tests/test-apps.sh` | The applications' functions, the rest of `sherlockos-update`, pacman, flatpak, snapper and systemctl stood in for: names refused (`arch:-Syu`, `flathub:../x`, patterns, other sources, too long); the plans of both sources, their sizes, network, fingerprint (stable, not changed by the cache, changed by a version) and unit; every refusal; an addition and a removal of each source with exactly their commands, in order, between snapshots; a plan changed, a busy lock, pacman failing, another Flathub commit; the state; the instance's escapes; the polkit rules' unit pattern, and both rules run in Node.js when it is there (`just test-update`) |
| `distro/update/tests/test-package.sh` | The functions, the unit and its rule installed; systemd accepts an escaped instance |
