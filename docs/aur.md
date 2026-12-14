# The AUR packages the user installed

SherlockOS updates what its repositories hold (`docs/updates.md`). A package the user built from
the AUR himself (with `makepkg`, yay or paru) is **foreign**: no sync database knows it, and
`sherlockos-update` never touched it. ADR 0067 decides how SherlockOS updates it: it finds its
updates, shows the user what changed in its recipe and who changed it, and builds and installs
the update only once he confirmed. This page says how; it grows with the lots AU-01 to AU-04.

## Layout

| Path | Installed as | Content |
| --- | --- | --- |
| `distro/update/sherlockos-update-aur` | `/usr/lib/sherlockos/sherlockos-update-aur` | The functions of `sherlockos-update aur`, sourced by `sherlockos-update` |
| `distro/update/sherlockos-aur-check.service`, `.timer` | `/usr/lib/systemd/user/` | The check, in each user's service manager; the timer enabled for every user by the package |
| `distro/update/sherlockos-aur-build@.service` | `/usr/lib/systemd/user/` | The build of one base, in the user's service manager, in its sandbox |
| `distro/update/sherlockos-aur@.service` | `/usr/lib/systemd/system/` | The dependencies (`deps-…`) or the install (`install-…`) of one base, as root |
| `distro/update/50-sherlockos-aur.rules` | `/usr/share/polkit-1/rules.d/` | Starting it asks the administrator's password, kept a few minutes; only for the user's own build |
| `distro/update/tests/test-aur.sh` | | The tests, in the Arch container (`just test-update`) |

## The check: `sherlockos-update aur check`

Run **as the user**, never as root (status 2): `--scheduled` by the timer, `--now` by Control
Room's « Rechercher des mises à jour ».

1. **One at a time**: a lock in the user's state folder; taken, status 75.
2. **Not too often**: the timer runs every hour, but the AUR is asked only when its last answer is
   20 hours old, and an hour after an attempt that failed. Asked by the user, it is asked again
   10 minutes after the last attempt at the soonest. After an answer 429, nothing is asked for 6
   hours, even by the user. Not asked: status 75, the last list stays.
3. **The foreign packages**: `pacman -Qm`, the names and versions checked; a `<name>-debug`
   beside its `<name>` (made by `makepkg`'s `debug` option) is left out. None: the AUR is not
   asked at all, `result=none`.
4. **The RPC**: `https://aur.archlinux.org/rpc/v5/info?arg[]=…`, a hundred names a request, ten
   requests at most (a thousand packages), 30 seconds and 4 MiB each, https only, a generic
   User-Agent, no cookie. The answer must be the RPC's (`version` 5, `multiinfo`); each result's
   name, base, version and maintainer are checked against Arch's rules, a result that does not
   pass is left out. No answer: `result=offline`; 429: `result=rate-limited`; another status or an
   answer that cannot be read: `result=error`. In all three the last list and the date of the last
   answer stay, status 69.
5. **The versions**: an update is a version of the AUR newer than the one installed (`vercmp`). A
   version installed newer than the AUR's (a `-git` package built later) is not an update:
   `-git` packages are not rebuilt by their version.
6. **The diff**, for each package base with an update: its git repository
   (`https://aur.archlinux.org/<base>.git`, a bare clone kept in the cache, fetched again, two
   minutes at most, https only); the commit whose `.SRCINFO` gives the installed version, looked
   for among the 200 last commits that changed it; `git diff` from it to the tip: the `PKGBUILD`,
   then `.SRCINFO`, then the other files, 256 KiB at most (`diff-cut` beyond). Not found: the whole
   recipe, from an empty tree (`history-missing`). The repository not reached: no diff
   (`diff-missing`). Nothing of the recipe is run: `.SRCINFO` is read as text.
7. **The hosts**: the hosts of the `source` lines of the new `.SRCINFO` that the installed
   version's did not have (`newhosts=`).
8. **The maintainer**: compared with the one the user approved (root's
   `/var/lib/sherlockos-update/aur/approved`, written by the install, AU-03), else with the first
   one this check saw (`seen`): different, `maintainer-changed` with `previous=`. No maintainer:
   `orphan`. Flagged out of date on the AUR: `outofdate`.

Status: 0 nothing to update, 10 updates, 69 the AUR not reached (the last list kept), 75 not
asked, 2 run as root.

### What it writes

As the user; nothing outside his home. The cache is always `~/.cache`, whatever `XDG_CACHE_HOME`
says: root's units and the build's unit look for it there.

| Path | Content |
| --- | --- |
| `$XDG_STATE_HOME/sherlockos/aur/state` (`~/.local/state`) | The state, below, replaced whole |
| `$XDG_STATE_HOME/sherlockos/aur/seen` | `<base> <maintainer>`: the first maintainer seen of each base |
| `~/.cache/sherlockos/aur/<base>/git` | The base's bare git repository |
| `~/.cache/sherlockos/aur/<base>/diff` | The diff of the recipe since the installed version |
| `~/.cache/sherlockos/aur/<base>/from` | `from=<commit>`: the commit of the installed version, when found |

The state, one line each:

| Line | Content |
| --- | --- |
| `checked=` | The last answer of the AUR, UTC |
| `tried=` | The last attempt, UTC |
| `limited=` | The last answer 429, UTC |
| `result=` | `none`, `up-to-date`, `available`, `offline`, `rate-limited`, `error` |
| `reason=` | Why, for the last three |
| `count=` | The updates |
| `helper=` | `yay` or `paru` when one is installed (`yay`, `yay-bin`, `yay-git`, `paru`…) |
| `package name= installed= version= base= maintainer= flags= [previous=] [commit=] [newhosts=]` | An update; `maintainer=-` for none; `flags=` a list among `orphan`, `outofdate`, `maintainer-changed`, `history-missing`, `diff-cut`, `diff-missing`, or `-` |
| `current name= installed= base= maintainer= flags=` | A package up to date |
| `unknown name= installed=` | A foreign package the AUR does not know: removed from Arch's repositories after the system's date, or built from elsewhere. Never offered |

The values hold no space: each was checked against its pattern.

## The update of one base

Nothing below starts by itself: Control Room runs it once the user read the diff and confirmed
(AU-02). Four steps, each with its own record, each started from the session.

### The plan: `sherlockos-update aur plan <base>`, as the user

From the state's line of the base (refused, `refused=unknown`, without one: no update listed), its
commit (`refused=no-recipe` without), the `.SRCINFO` of that commit, read as text:

| Line | Content |
| --- | --- |
| `base=`, `commit=`, `maintainer=`, `version=` | What is updated, to what |
| `package <name> <version> <arch>` | Each package of the base that is installed (`pacman -Qqm`): a split package's others are not added. `arch` is `any` or `x86_64`, else `refused=arch`; none installed, `refused=nothing` |
| `host <host>` | The hosts of its sources |
| `key <fingerprint>` | The PGP keys of `validpgpkeys`, fetched into the build's own keyring |
| `dep <spec>` | A dependency (`depends`, `makedepends`, `checkdepends` and their `_x86_64`) that `pacman -T` says is not satisfied, found in the system's databases |
| `install <repo> <name> <version> <size>` | What pacman would install for them: `pacman -S --needed --asdeps --print`, never `-y` |
| `download=` | Their bytes |
| `fingerprint=` | The update's: SHA-256 of the `base=`, `commit=`, `package` and `dep` lines, 16 digits |
| `deps_fingerprint=`, `deps_unit=` | The dependencies': of the `base=` and `install` lines (without sizes); `sherlockos-aur@deps-<user>-<base escaped>-<it>.service` |
| `build_unit=` | `sherlockos-aur-build@<base escaped>.service` |
| `install_unit=` | `sherlockos-aur@install-<user>-<base escaped>-<fingerprint>.service` |

Refusals, with nothing to confirm: `refused=base-devel` (no `makepkg` or `fakeroot`);
`refused=aur-first` and `first=<base>` (a dependency is an AUR package installed whose own update
is listed: that one first, Control Room lists it first); `refused=aur-dependency` and
`dependency=<name>` (a dependency is neither in the repositories nor an AUR package installed:
SherlockOS never installs a new AUR package); `refused=outdated` and `newer=` (pacman would bring a
package the system has in another version: a partial upgrade, the system's update first).

The plan is written to `~/.cache/sherlockos/aur/<base>/plan`, for the build and for root.

### The dependencies: `sherlockos-aur@deps-…`, as root

Started through systemd (polkit: the password, only for the user's own instance). It takes the
updates' lock (75, busy), finds the user's folder (`getent passwd`, a uid from 1000 to 59999), reads
his plan (a regular file of his, not a link, 1 MiB at most), resolves its `dep` lines again with
pacman and refuses when the fingerprint of what it would install is not the instance's, or when a
package of it is installed in another version. Then a snapshot « Avant les dépendances de <base> »,
`pacman -S --needed --asdeps --noconfirm`, the snapshot after, and the names installed kept in
`/var/lib/sherlockos-update/aur/deps-<base>`.

### The build: `sherlockos-aur-build@<base>`, as the user

A unit of the user's service manager, running `sherlockos-update aur build <base>`: never as root
(status 2), the plan read again and its fingerprint checked; the commit's files extracted with
`git archive` into `src` (no `.git`); the keys fetched (`gpg --recv-keys` from
`keyserver.ubuntu.com`, two minutes); then `makepkg --cleanbuild --noconfirm --noprogressbar
--nocolor` in `src`, with `HOME`, `BUILDDIR`, `PKGDEST`, `SRCDEST`, `LOGDEST` and `GNUPGHOME` in the
base's folder. Never `-s`, `-i` nor `-y`: a dependency missing fails it. Each package of the plan
must be in `out`, by its name, version and architecture. Its record, `status` in the base's folder:
`result=` `running`, `built` or `failed`, `step=` `checkout`, `keys`, `build` or `done`, `reason=`,
`fingerprint=`, `files=`; what makepkg says in `build.log`.

The unit's sandbox (ADR 0067): `ProtectHome=tmpfs` with only `~/.cache/sherlockos/aur/<base>`
bound in, `ProtectSystem=strict`, `InaccessiblePaths=%t` (the runtime folder: no session bus, no
Wayland, no PipeWire), `PrivateTmp`, `PrivateDevices`, `NoNewPrivileges`, `RestrictSUIDSGID`, the
kernel's tunables, modules and logs, the control groups, the clock and the host name protected;
`DISPLAY`, `WAYLAND_DISPLAY`, `DBUS_SESSION_BUS_ADDRESS`, `XAUTHORITY`, `SSH_AUTH_SOCK` unset;
`Nice=10`, idle I/O, 4 hours at most. The network stays. **Not yet tried on a real machine**:
whether `makepkg`, `fakeroot` and `gpg` work in it.

### The install: `sherlockos-aur@install-…`, as root

The lock, the user's plan as above, its fingerprint the instance's. Already at the planned
versions: done, nothing else. For each `package` line: not one of ADR 0057's protected packages nor
ours, in no sync database, an AUR package installed here (`pacman -Qqm`); its file in `out` (a
regular file of the user, not a link) copied to `/var/lib/sherlockos-update/aur/stage/<base>`
(0700), its `.PKGINFO` read with `bsdtar`: the name, the version and the architecture of the plan.
Then a snapshot « Avant la mise à jour AUR de <base> », `pacman -U --noconfirm` of root's copies, each
version checked, the dependencies of `deps-<base>` that `pacman -Qdtq` lists removed (`pacman -R`,
its makedepends), the snapshot after, and the base **approved**: `<base> <maintainer> <hosts>` in
`/var/lib/sherlockos-update/aur/approved`, which the check compares the maintainer with.

Root's record, `/var/lib/sherlockos-update/aur/run`: `changed=`, `action=` (`deps`, `install`),
`base=`, `user=`, `fingerprint=`, `result=` (`running`, `done`, `failed`), `step=`, `reason=`,
`snapshot=`.

Journals: `journalctl --user -u 'sherlockos-aur-build@*'`, `journalctl -u 'sherlockos-aur@*'`,
`/var/log/pacman.log`.

## In Control Room, and the notification

« Mises à jour » shows the section « Paquets AUR » (lot AU-02, `docs/control-room.md`): the
updates, their diffs, the maintainers and their warnings, the plan and its confirmation, then the
three units in turn, each started from the session when the previous record says done. The
timer's check (never the user's own `--now`) notifies a list it has not notified yet:
`sherlockos-update-notify aur <count>`, « Mises à jour AUR disponibles », whose « Voir » opens
`control-room --page updates`; the list's fingerprint (names and versions) is kept in
`notified` beside the state.

## The automatic option: `aur_auto=yes`

Off as shipped. Control Room's toggle « Mettre à jour automatiquement les paquets AUR déjà
approuvés » writes `aur_auto` in `/etc/sherlockos/update.conf` through
`pkexec sherlockos-update-settings` (the administrator's password), and says beside it what it gives
up: the changes are no longer read first, a maintainer who turns bad is not stopped.

`sherlockos-aur-auto.timer` (root, 05:00 and up to an hour later, caught up at the next start)
runs `sherlockos-update aur auto`, which stops at once while the option is off. On, it takes the
updates' lock, asks the AUR itself for the foreign packages (the same batched request as the
check), and for each base of `/var/lib/sherlockos-update/aur/approved` with a newer version:

| Condition | Otherwise, `reason=` |
| --- | --- |
| The maintainer is the approved one | `maintainer` |
| The AUR does not flag it out of date | `flagged` |
| Its recipe, fetched by root into `/var/lib/sherlockos-update/aur/auto/<base>`, gives that version for this machine | `recipe` |
| The hosts of its sources are all approved ones | `hosts` |
| `pacman -T` finds every dependency already satisfied (nothing new from the repositories nor the AUR), and base-devel is there | `dependencies` |
| `sherlockos-aur-autobuild@<base>` built it | `build` |
| The install, the same as a confirmed one's (`.PKGINFO` against the plan, snapshots, `pacman -U`) | `install` |

The build is `sherlockos-aur-autobuild@<base>.service`: `DynamicUser=yes`, a user of no account,
never root nor the user, with root's plan and recipe bound read only
(`/run/sherlockos-aur-recipe`), copied into its own cache `/var/cache/sherlockos-aur-auto/<base>`,
then the same `makepkg --cleanbuild` as the user's build, in the same sandbox (no home, the system
read only, no device, no new privileges). Root reads the packages from there, copies and checks
them, installs them as for the user (`action=auto` in `run`).

`/var/lib/sherlockos-update/aur/automatic`: `checked=`, then `updated base= version=` and
`waiting base= version= reason=` lines. Control Room says a waiting update's reason under it
(« Pas mis à jour automatiquement : son mainteneur a changé. »). The users of the active sessions
are told: `sherlockos-update-notify aur-updated <count>` (« Paquets AUR mis à jour »), and
`aur-waiting <count>` (« Des mises à jour AUR t'attendent », with « Voir ») once per list.

## What the AUR learns

Once a day at most, the names of the foreign packages of the machine, from its address, with
`SherlockOS-update` as User-Agent: what yay tells it too. Nothing when there is none.

## yay and paru

SherlockOS never touches their caches, their configuration nor their database. The check says one
is installed (`helper=`); a version they installed is read by the next check like any other.

## Tests

`test-aur.sh`, in the Arch container, as a user, with a fake RPC server on the loopback (Python's
`http.server`, which logs each request and can answer 429, 500 or what is not JSON), the bases'
git repositories by `file://`, `pacman -Qm` stood in for and the real `vercmp`: nothing asked
without foreign packages; an update, a package up to date, a name the AUR does not know, a
`-debug` left out, yay seen; a hundred names a request; not asked again before 20 hours by the
timer nor before 10 minutes by the user; the diff since the installed version, the `PKGBUILD`
first, cut at 256 KiB, the whole recipe when the version is not in the history; a new host; the
maintainer changed, against the first seen and against root's approvals; an orphan flagged out of
date; offline, 429 (and nothing asked for 6 hours) and an answer that cannot be read keeping the
last list; a maintainer or a version that cannot be read left out; refused as root.
The plan: the package, its dependencies resolved, the host, the maintainer, the units by the base
escaped, the same fingerprint twice; refused without an update, for a partial upgrade, for an AUR
dependency not installed, and after an AUR dependency's own update. Root's dependencies: another
fingerprint refused with nothing installed, an instance not escaped or of a user of no account
refused, busy while pacman runs, then installed `--asdeps` between two snapshots. The build:
`makepkg --cleanbuild` and nothing else, in the base's folder, the commit's files without `.git`; a
plan changed after, makepkg failing, a key that cannot be fetched: failed, at their step; never as
root. Root's install: another fingerprint, a link in place of the package, a `.PKGINFO` of another
version, a name of the repositories, a package not installed here: refused with nothing installed;
then installed from root's copy between two snapshots, the makedepends removed, the dependency
kept, the base approved; again: nothing done. The polkit rule run by Node.js: the password for the
user's own `deps` and `install`, no for another user's, not active, not local, another verb, a name
not escaped. The build unit's sandbox properties.
`test-package.sh` checks the files installed, the timer enabled for every user, the units
accepted by `systemd-analyze verify`.
