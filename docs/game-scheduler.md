# The game scheduler

Game mode runs games with `scx_lavd`, a scheduler made for games and interactive programs, loaded
through sched_ext (ADR 0042, lot J-19). The kernels of SherlockOS are Arch's standard ones, both
at least 6.12: sched_ext is part of them, nothing is patched. Outside game mode, the kernel's own
scheduler runs.

## The system side

The `sherlockos-game-scheduler` package (in the module Gaming, `docs/modules.md`; the systems installed before the modules keep it) brings:

| File | Role |
| --- | --- |
| `sherlockos-game-scheduler.service` | Runs `/usr/bin/scx_lavd` (Arch's `scx-scheds`). While it runs, sched_ext schedules with lavd; when it stops, the kernel takes the scheduling back by itself |
| `50-sherlockos-game-scheduler.rules` (polkit) | The user of the active local session may start and stop this unit, without a password; nothing else is opened by it |

By hand: `systemctl start sherlockos-game-scheduler` and `cat /sys/kernel/sched_ext/root/ops`
(`lavd`).

## When it runs

Only while a game runs in game mode (issue #875). The Games interface (`desktop/games-app`,
`scheduler.rs`) starts the unit when it sees a game start, with the power profile and the
paused containers (`surroundings.rs`), and stops it when the game ends. It runs
`systemctl --no-ask-password start|stop sherlockos-game-scheduler.service` as the user of the
session: polkit's rule lets it through, nothing runs as root, no password is asked.

- **A game runs** while Steam's `registry.vdf` names it in `RunningAppID` and Steam's client or
  the game's `reaper` is alive: a client that dies during a game leaves `RunningAppID` behind,
  and its end is the game's end.
- **Started** only when the kernel has sched_ext (`/sys/kernel/sched_ext`), no scheduler is
  loaded through it (`state` says `disabled`), `/usr/bin/scx_lavd` is installed and the unit is
  not running already. Otherwise nothing is started and the reason goes to the journal, never
  on screen: `journalctl -t sherlockos-game-scheduler`.
- **Stopped** only when the interface started it: it writes `$XDG_RUNTIME_DIR/sherlockos-game-scheduler`
  before starting it. A scheduler started by hand is left alone.
- **The interface dies during a game**: the session starts it again. With the game still
  running, the mark says the scheduler is its own, stopped at the game's end; with the game
  over, it is stopped at the interface's first look.
- **The mode ends** (switch to the desktop, logout, the compositor stops): the session script
  (`sherlockos-session`) stops the unit if the mark is there, whatever became of the interface.

Rather than `scx_loader` (Arch's `scx-tools`), which manages every scheduler behind a single
polkit action that cannot tell them apart, the unit lets polkit allow `scx_lavd` alone.

## The test

The boot marker (`docs/image.md`) starts the unit, waits for `/sys/kernel/sched_ext/state` to say
`enabled` with `lavd` in `root/ops`, stops it, waits for `disabled`, and writes both on the
serial port; `BOOT-OK` needs both. The gain for games is measured by J-17, on the author's
machine.
