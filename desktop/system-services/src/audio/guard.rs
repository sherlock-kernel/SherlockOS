//! The microphone's guard (lot Q-296, docs/sound.md): a drop-in of `pipewire-pulse` that keeps
//! Discord, the Chromium browsers and the call applications from changing the level of the
//! microphones with their automatic gain control. WirePlumber saves every change of a device's
//! route, theirs too: the level they raised was the one back after a reboot.
//!
//! The session copies the drop-in to the user's `pipewire-pulse.conf.d` at login while the file
//! there says on (or is missing); Control Room's switch writes it, or a file that says off. A file
//! with neither marker line is the user's own: the session leaves it alone. `pipewire-pulse`
//! reads it when it starts, at the next login.

use std::io;
use std::path::{Path, PathBuf};

/// The drop-in's name, in `pipewire-pulse.conf.d`, and in the package's `pipewire` folder.
pub const FILE: &str = "50-sherlockos-microphone.conf";
/// The drop-in, as the package installs it.
pub const ON: &str = include_str!("../../pipewire/50-sherlockos-microphone.conf");
/// What the file holds once the switch is off: the session no longer writes the drop-in.
pub const OFF: &str = "# sherlockos-microphone-guard: off\n\
# Turned off in Control Room › Son (lot Q-296, docs/sound.md): the applications may change the\n\
# microphone's level. The switch writes the rule back here.\n";
/// The marker lines the session reads.
const MARK_ON: &str = "sherlockos-microphone-guard: on";
const MARK_OFF: &str = "sherlockos-microphone-guard: off";

/// Where the drop-in goes for the user whose configuration folder is `config_home`
/// (`$XDG_CONFIG_HOME`, or `~/.config`).
pub fn path(config_home: &Path) -> PathBuf {
    config_home
        .join("pipewire/pipewire-pulse.conf.d")
        .join(FILE)
}

/// Whether the guard is on: the file says on, holds the quirk, or is not there yet (the session
/// writes it at the next login).
pub fn enabled(path: &Path) -> bool {
    match std::fs::read_to_string(path) {
        Ok(text) if text.contains(MARK_OFF) => false,
        Ok(text) if text.contains(MARK_ON) || text.trim().is_empty() => true,
        Ok(text) => text.contains("block-source-volume"),
        Err(_) => true,
    }
}

/// Turns the guard on or off: writes the drop-in, or the file that says off, through a
/// temporary file renamed over it.
pub fn set(path: &Path, on: bool) -> io::Result<()> {
    let dir = path
        .parent()
        .ok_or_else(|| io::Error::new(io::ErrorKind::InvalidInput, "no folder"))?;
    std::fs::create_dir_all(dir)?;
    let temporary = dir.join(format!(".{FILE}.new"));
    std::fs::write(&temporary, if on { ON } else { OFF })?;
    std::fs::rename(&temporary, path)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn folder(name: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!("guard-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        dir
    }

    #[test]
    fn the_switch_writes_the_rule_or_a_file_that_says_off() {
        let home = folder("switch");
        let file = path(&home);
        assert_eq!(
            file,
            home.join("pipewire/pipewire-pulse.conf.d/50-sherlockos-microphone.conf")
        );
        // Not written yet: on, the session writes it at the next login.
        assert!(enabled(&file));
        set(&file, false).unwrap();
        assert_eq!(std::fs::read_to_string(&file).unwrap(), OFF);
        assert!(!enabled(&file));
        set(&file, true).unwrap();
        assert_eq!(std::fs::read_to_string(&file).unwrap(), ON);
        assert!(enabled(&file));
        // Nothing else left in the folder.
        let names: Vec<_> = std::fs::read_dir(file.parent().unwrap())
            .unwrap()
            .map(|e| e.unwrap().file_name())
            .collect();
        assert_eq!(names, [FILE]);
        // A file of the user's own: on only if it blocks the volume.
        std::fs::write(&file, "pulse.rules = [ ]\n").unwrap();
        assert!(!enabled(&file));
        let _ = std::fs::remove_dir_all(&home);
    }

    #[test]
    fn the_rule_says_on_and_blocks_discord_and_chromium() {
        assert!(
            ON.starts_with("# sherlockos-microphone-guard: on\n"),
            "{ON}"
        );
        assert!(
            OFF.starts_with("# sherlockos-microphone-guard: off\n"),
            "{OFF}"
        );
        assert!(!OFF.contains("block-source-volume"));
        for binary in ["Discord", "chrome", "chromium", "vesktop"] {
            let line = format!("{{ application.process.binary = \"{binary}\" }}");
            assert!(ON.contains(&line), "{binary} missing");
        }
        // Our own programs set the level with pactl: never blocked.
        assert!(!ON.contains("\"pactl\""));
        assert!(ON.contains("quirks = [ block-source-volume ]"));
    }

    /// The drop-in as PipeWire reads it, when `pw-config` is installed: under a configuration
    /// folder of the test's own, never the machine's.
    #[test]
    fn pipewire_reads_the_rule() {
        let dir = folder("pw-config");
        let drop_ins = dir.join("pipewire-pulse.conf.d");
        std::fs::create_dir_all(&drop_ins).unwrap();
        std::fs::write(dir.join("pipewire-pulse.conf"), "").unwrap();
        std::fs::write(drop_ins.join(FILE), ON).unwrap();
        let output = std::process::Command::new("pw-config")
            .args(["-n", "pipewire-pulse.conf", "-r", "merge", "pulse.rules"])
            .env("PIPEWIRE_CONFIG_DIR", &dir)
            .output();
        let _ = std::fs::remove_dir_all(&dir);
        let Ok(output) = output else {
            eprintln!("pw-config is not installed: the rule is not read");
            return;
        };
        let text = String::from_utf8_lossy(&output.stdout);
        // Reformatted as JSON: each key and value quoted, so it was parsed.
        assert!(
            text.contains("\"application.process.binary\": \"Discord\""),
            "{text}"
        );
        assert!(text.contains("\"block-source-volume\""), "{text}");
    }
}
