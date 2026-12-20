# Memory full

Lot Q-330. When memory runs out, SherlockOS stops an application, says which one, and warns
before it has to; the session itself (the compositor, the shell, the session bus, the sound, the
keyring, the portals) is never what goes.

## Why

On 19/12 the owner's PC (31 GiB of memory, 31 GiB of zram, an 8 GiB swap file) ran out of memory
twice, a Wine installer and a parallel build at once. No userspace OOM killer ran; the kernel's
chose by `oom_score_adj` and size. The user's systemd manager gives its services 200 (its own 100
plus 100), the applications started from the session had 0: the kernel stopped dbus-broker,
pipewire, wireplumber and gnome-keyring first, and the Wayland session ended with them.

## The benchmark

| | Fedora, Ubuntu | GNOME | macOS | SherlockOS |
| --- | --- | --- | --- | --- |
| Who stops | systemd-oomd, on swap (90 %) and on the pressure of `user@.service` (50 %, 20 s) | the same | the system, on memory pressure | systemd-oomd, the same limits, on the applications' slice first |
| What is spared | nothing in particular | nothing | the system's processes | the session: scope avoided, its processes and vital services at -900 |
| Before | nothing | a « low memory » warning on some versions | « Votre système manque de mémoire d'application », the heaviest applications with « Forcer à quitter » | « Mémoire presque saturée », the heaviest application named, « Fermer … » |
| After | a line in the journal | nothing | the dialog stays | « Mémoire saturée : Firefox a été arrêtée pour garder le système réactif » |

## What is installed

`sherlockos-base` (`distro/packages/sherlockos/memory`):

| File | Installed as | What it does |
| --- | --- | --- |
| `oomd.conf` | `/usr/lib/systemd/oomd.conf.d/50-sherlockos.conf` | `SwapUsedLimit=90%`, `DefaultMemoryPressureLimit=60%`, `DefaultMemoryPressureDurationSec=20s` |
| `root-slice.conf` | `system/-.slice.d/50-sherlockos-memory.conf` | `ManagedOOMSwap=kill`: past 90 % of swap, the cgroup that holds the most is stopped |
| `user-service.conf` | `system/user@.service.d/50-sherlockos-memory.conf` | The user's manager at -900; its pressure watched at 80 %, a backstop |
| `user-manager.conf` | `/usr/lib/systemd/user.conf.d/50-sherlockos-memory.conf` | `DefaultOOMScoreAdjust=200`: the manager's other services as on Arch |
| `app-slice.conf` | `user/app.slice.d/50-sherlockos-memory.conf` | `ManagedOOMMemoryPressure=kill` at 50 %: the applications, first |
| `session-scope.conf` | `system/session-.scope.d/50-sherlockos-memory.conf` | `ManagedOOMPreference=avoid` on the session's scope |
| `vital.conf` | `user/<unit>.d/50-sherlockos-memory.conf` | -900 and `ManagedOOMPreference=avoid` for dbus-broker (or dbus-daemon), pipewire, pipewire-pulse, wireplumber, gnome-keyring-daemon, the portals, the accessibility bus |
| | `system/multi-user.target.wants/systemd-oomd.service`, `sockets.target.wants/systemd-oomd.socket` | systemd-oomd on; a mask in `/etc` still wins |

`sherlockos-greeter` installs `greetd.conf` as a drop-in of `greetd.service` and of
`sherlockos-greetd@.service`: the session greetd starts is at -900, and so is all it starts (the
compositor, the shell's programs, the session's own bus and keyring, `sherlockos-memory-watch`).

The applications go back up to 300: `mime_apps::launch` runs each one through `choom -n 300` in its
scope (`docs/app-logs.md`), and the Games interface gives the launchers and games it starts the
same score (`quick::as_application`). A build or an installer started from a terminal inherits the
terminal's 300. Raising a score needs no privilege; going under the manager's needs one, which is
why the manager itself is at -900.

Installed systems: the migration `0020-memory` starts systemd-oomd at once (`docs/updates.md`); the
scores take effect at the next login.

## sherlockos-memory-watch

`desktop/memory-watch`, started by `sherlockos-session` in both modes.

- **Before.** Every 2 seconds it reads `/proc/meminfo` and the `full avg10` of the user's manager's
  `memory.pressure` (what oomd reads). Memory is tight at 75 % of swap used (oomd: 90 %), a
  pressure of 20 % (oomd: 50 % for 20 s), or less than 10 % of memory and swap left; it is calm
  again under 60 %, 5 % and above 20 %. Tight, it names the heaviest scope or service `app-…` of
  `app.slice` (`memory.current` + `memory.swap.current`) in a critical notification:
  « Mémoire presque saturée — Firefox utilise 12,4 Go. Fermez-la pour libérer de la mémoire :
  sinon le système arrêtera l'application la plus lourde. », with « Fermer Firefox » (which stops
  its unit, `systemctl --user stop`) and « Ignorer ». Calm again, the warning is withdrawn;
  ignored and still tight, it comes back after 5 minutes.
- **After.** It follows the user's journal for the two messages of systemd's catalog, oomd's kill
  (`d989611b…`) and the kernel's (`fe6faa94…`), and shows « Mémoire saturée — Firefox a été
  arrêtée pour garder le système réactif », replacing the warning. The name comes from the unit:
  our scopes and Flatpak's name a desktop entry, a service its unit. One notification per unit a
  minute.

## Tests

`cargo test -p memory-watch` (the thresholds on the owner's figures, the warning's state, the
heaviest scope in a cgroup tree, the journal's lines, the names, the texts in both languages),
`cargo test -p mime-apps` (`choom` in the scope's command, the score read back in the application),
`cargo test -p games-app score` (a game's score), `distro/update/tests/test-migration-memory.sh`.
