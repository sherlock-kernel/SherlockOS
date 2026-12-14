//! The game scheduler while a game runs (issue #875, `docs/game-scheduler.md`): the unit
//! `sherlockos-game-scheduler.service` (`scx_lavd` through sched_ext) started when a game
//! starts and stopped when it ends, through `systemctl` as the user of the session: the
//! module's polkit rule lets that unit alone through, without a password.
//!
//! A mark in `$XDG_RUNTIME_DIR` says the unit runs because this interface started it: only then
//! is it stopped here. It outlives the interface: one started again by the session after a
//! crash stops a scheduler left running without a game, and the session script stops it when the
//! game mode ends. A kernel without sched_ext, a missing `scx_lavd`, another sched_ext
//! scheduler loaded: nothing is started, and why goes to the journal (`journalctl -t
//! sherlockos-game-scheduler`), never on screen.

use std::io::Write;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};

/// The unit of the module Gaming.
pub const UNIT: &str = "sherlockos-game-scheduler.service";
/// The mark's name in `$XDG_RUNTIME_DIR`: the session script reads the same.
pub const MARK: &str = "sherlockos-game-scheduler";
/// The identifier of its lines in the journal.
const IDENTIFIER: &str = "sherlockos-game-scheduler";

/// Where it all is: the system's in `here`, a fake in the tests.
#[derive(Debug, Clone)]
pub struct Machine {
    /// `/sys/kernel/sched_ext`: absent on a kernel without sched_ext.
    pub sched_ext: PathBuf,
    /// The scheduler the unit runs.
    pub program: PathBuf,
    pub systemctl: PathBuf,
    /// The mark; `None` without a runtime folder, and then nothing is started.
    pub mark: Option<PathBuf>,
    /// journald's stream socket; `None` writes to the interface's log only.
    pub journal: Option<PathBuf>,
}

impl Machine {
    pub fn here() -> Self {
        Self {
            sched_ext: PathBuf::from("/sys/kernel/sched_ext"),
            program: PathBuf::from("/usr/bin/scx_lavd"),
            systemctl: PathBuf::from("systemctl"),
            mark: launcher::instance::runtime_dir().map(|dir| dir.join(MARK)),
            journal: Some(PathBuf::from(system_services::journal::SOCKET)),
        }
    }

    fn systemctl(&self, verb: &str) -> bool {
        Command::new(&self.systemctl)
            .args(["--no-ask-password", verb, UNIT])
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .status()
            .is_ok_and(|s| s.success())
    }

    /// What is seen before a game.
    fn seen(&self) -> Seen {
        let state = std::fs::read_to_string(self.sched_ext.join("state"));
        Seen {
            sched_ext: match state {
                Ok(state) => Some(state.trim() == "disabled"),
                Err(_) if self.sched_ext.is_dir() => Some(false),
                Err(_) => None,
            },
            program: self.program.is_file(),
            runtime: self.mark.is_some(),
            active: self.systemctl("is-active"),
            ours: self.ours(),
        }
    }

    fn ours(&self) -> bool {
        self.mark.as_deref().is_some_and(Path::exists)
    }

    /// A line in the interface's log, and in the journal as the scheduler's.
    fn note(&self, warning: bool, text: &str) {
        if warning {
            tracing::warn!("game scheduler: {text}");
        } else {
            tracing::info!("game scheduler: {text}");
        }
        let Some(socket) = &self.journal else {
            return;
        };
        let priority = if warning { 4 } else { 6 };
        let written = system_services::journal::connect(socket, IDENTIFIER)
            .and_then(|mut stream| writeln!(stream, "<{priority}>{text}"));
        if let Err(error) = written {
            tracing::debug!(%error, "the journal is not written");
        }
    }
}

/// What the machine looks like when a game starts.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Seen {
    /// The kernel has sched_ext, and no scheduler is loaded through it; `None` without it.
    pub sched_ext: Option<bool>,
    /// `scx_lavd` is installed.
    pub program: bool,
    /// There is a runtime folder for the mark.
    pub runtime: bool,
    /// The unit runs.
    pub active: bool,
    /// The mark is there: this interface started it.
    pub ours: bool,
}

/// What a game's start does with the scheduler.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Decision {
    /// Started for this game.
    Start,
    /// Started already by this interface before it was started again: still ours to stop.
    Ours,
    /// Left as it is, and why.
    Skip(&'static str),
}

/// The decision at a game's start.
pub fn on_start(seen: Seen) -> Decision {
    if seen.active {
        return if seen.ours {
            Decision::Ours
        } else {
            Decision::Skip("already running, not started by the Games interface: left as it is")
        };
    }
    match seen.sched_ext {
        None => Decision::Skip("the kernel has no sched_ext: the kernel's scheduler runs the game"),
        Some(false) => Decision::Skip("another sched_ext scheduler is loaded: left as it is"),
        Some(true) if !seen.program => {
            Decision::Skip("scx_lavd is not installed: the kernel's scheduler runs the game")
        }
        Some(true) if !seen.runtime => Decision::Skip("no runtime folder to mark it in"),
        Some(true) => Decision::Start,
    }
}

/// The decision at a game's end, or at the interface's start without a game: stopped only
/// when this interface started it.
pub fn on_end(ours: bool) -> bool {
    ours
}

/// A game started.
pub fn start(machine: &Machine) {
    let seen = machine.seen();
    match on_start(seen) {
        Decision::Start => {
            // Marked first: a crash between the two still finds it ours.
            let marked = machine
                .mark
                .as_deref()
                .is_some_and(|mark| std::fs::write(mark, b"").is_ok());
            if marked && machine.systemctl("start") {
                machine.note(false, "started for the game");
            } else {
                if let Some(mark) = &machine.mark {
                    let _ = std::fs::remove_file(mark);
                }
                machine.note(true, "not started: systemctl or polkit refused it");
            }
        }
        Decision::Ours => machine.note(false, "still running for the game"),
        Decision::Skip(why) => machine.note(false, why),
    }
}

/// The game ended, or the interface starts without a game.
pub fn stop(machine: &Machine) {
    if !on_end(machine.ours()) {
        return;
    }
    if machine.systemctl("stop") {
        machine.note(false, "stopped: the kernel's scheduler is back");
    } else {
        machine.note(true, "not stopped: systemctl or polkit refused it");
    }
    if let Some(mark) = &machine.mark {
        let _ = std::fs::remove_file(mark);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const READY: Seen = Seen {
        sched_ext: Some(true),
        program: true,
        runtime: true,
        active: false,
        ours: false,
    };

    #[test]
    fn started_only_on_a_kernel_with_sched_ext_and_scx_lavd() {
        assert_eq!(on_start(READY), Decision::Start);
        for seen in [
            Seen {
                sched_ext: None,
                ..READY
            },
            Seen {
                sched_ext: Some(false),
                ..READY
            },
            Seen {
                program: false,
                ..READY
            },
            Seen {
                runtime: false,
                ..READY
            },
            // Started by hand or by another program: not ours to stop.
            Seen {
                active: true,
                ..READY
            },
        ] {
            assert!(matches!(on_start(seen), Decision::Skip(_)), "{seen:?}");
        }
        // The interface started again during a game: still ours.
        let restarted = Seen {
            active: true,
            ours: true,
            ..READY
        };
        assert_eq!(on_start(restarted), Decision::Ours);
        assert!(on_end(true) && !on_end(false));
    }

    /// A fake machine: `systemctl` a script that writes its verb to `calls` and keeps the
    /// unit's state in `active`.
    fn fake(name: &str, sched_ext: bool, program: bool) -> (Machine, PathBuf) {
        use std::os::unix::fs::PermissionsExt;
        let dir =
            std::env::temp_dir().join(format!("games-scheduler-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(dir.join("run")).unwrap();
        if sched_ext {
            std::fs::create_dir_all(dir.join("sched_ext")).unwrap();
            std::fs::write(dir.join("sched_ext/state"), "disabled\n").unwrap();
        }
        if program {
            std::fs::write(dir.join("scx_lavd"), "").unwrap();
        }
        let systemctl = dir.join("systemctl");
        std::fs::write(
            &systemctl,
            "#!/bin/sh\nd=$(dirname \"$0\")\necho \"$2\" >> \"$d/calls\"\ncase $2 in\n\
             is-active) [ -e \"$d/active\" ] ;;\nstart) : > \"$d/active\" ;;\n\
             stop) rm -f \"$d/active\" ;;\nesac\n",
        )
        .unwrap();
        std::fs::set_permissions(&systemctl, std::fs::Permissions::from_mode(0o755)).unwrap();
        let machine = Machine {
            sched_ext: dir.join("sched_ext"),
            program: dir.join("scx_lavd"),
            systemctl,
            mark: Some(dir.join("run").join(MARK)),
            journal: None,
        };
        (machine, dir)
    }

    fn calls(dir: &Path) -> Vec<String> {
        std::fs::read_to_string(dir.join("calls"))
            .unwrap_or_default()
            .lines()
            .map(str::to_owned)
            .collect()
    }

    /// Issue #875: the unit stayed inactive in the game mode, whatever ran.
    #[test]
    fn a_game_starts_the_scheduler_and_its_end_stops_it() {
        let (machine, dir) = fake("game", true, true);
        start(&machine);
        assert!(dir.join("active").exists(), "started for the game");
        assert!(machine.ours());
        stop(&machine);
        assert!(!dir.join("active").exists(), "stopped at its end");
        assert!(!machine.ours());
        assert_eq!(calls(&dir), ["is-active", "start", "stop"]);
        std::fs::remove_dir_all(&dir).unwrap();
    }

    /// The interface ended during a game and was started again by the session: the scheduler
    /// it had started is still its own to stop, during the game or once it is over.
    #[test]
    fn a_scheduler_left_by_an_interface_that_died_is_stopped() {
        let (machine, dir) = fake("left", true, true);
        start(&machine);
        // The game goes on: the new interface takes it back.
        start(&machine);
        assert!(machine.ours());
        assert_eq!(calls(&dir), ["is-active", "start", "is-active"]);
        // The game is over when it starts: stopped.
        stop(&machine);
        assert!(!dir.join("active").exists());
        std::fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn without_sched_ext_or_scx_lavd_nothing_happens() {
        for (name, sched_ext, program) in [("kernel", false, true), ("program", true, false)] {
            let (machine, dir) = fake(name, sched_ext, program);
            start(&machine);
            stop(&machine);
            assert_eq!(calls(&dir), ["is-active"], "{name}");
            assert!(!dir.join("active").exists() && !machine.ours(), "{name}");
            std::fs::remove_dir_all(&dir).unwrap();
        }
    }

    /// Started by hand (`systemctl start`): never stopped by a game's end.
    #[test]
    fn a_scheduler_started_by_someone_else_is_left_alone() {
        let (machine, dir) = fake("other", true, true);
        std::fs::write(dir.join("active"), "").unwrap();
        start(&machine);
        stop(&machine);
        assert!(dir.join("active").exists());
        assert_eq!(calls(&dir), ["is-active"]);
        std::fs::remove_dir_all(&dir).unwrap();
    }
}
