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
`test-package.sh` checks the files installed, the timer enabled for every user, the user units
accepted by `systemd-analyze verify`.
