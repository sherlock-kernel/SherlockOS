//! The commands a paired phone may run (ADR 0079, lot AN-11), `<config dir>/phone-commands.conf`,
//! listed by the user, none by default: one a line, the name the phone shows, then the command,
//! run by `/bin/sh -c` in the home folder, as KDE Connect's « Run command ».
//!
//! ```text
//! # The name on the phone = the command.
//! Lock the screen = loginctl lock-session
//! Sleep = systemctl suspend
//! ```
//!
//! The same `key = value` lines as `phone.conf` (comments with `#`); the name is everything
//! before the first `=`. `sherlockos-android` reads the file again when it changes.

use std::{
    ffi::OsString,
    io,
    path::{Path, PathBuf},
};

/// Name of the file, in the desktop's configuration folder.
pub const FILE: &str = "phone-commands.conf";
/// The most commands kept, the longest name and command, in bytes.
pub const MAX_COMMANDS: usize = 64;
pub const MAX_NAME: usize = 64;
pub const MAX_COMMAND: usize = 4096;

/// A command the phone may run.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Command {
    /// What the phone shows, and how it asks for it.
    pub name: String,
    pub command: String,
}

/// The commands of `text`, in their order. A line without `=`, with an empty name or command,
/// or too long is left out; a name given twice keeps its last command.
pub fn parse(text: &str) -> Vec<Command> {
    let mut commands: Vec<Command> = Vec::new();
    for (_, pair) in crate::conf::pairs(text) {
        let Ok((name, command)) = pair else {
            continue;
        };
        if name.is_empty()
            || command.is_empty()
            || name.len() > MAX_NAME
            || command.len() > MAX_COMMAND
            || name.chars().any(char::is_control)
        {
            continue;
        }
        commands.retain(|c| c.name != name);
        if commands.len() < MAX_COMMANDS {
            commands.push(Command {
                name: name.to_owned(),
                command: command.to_owned(),
            });
        }
    }
    commands
}

/// The commands of the file; a missing file is none.
pub fn read(path: &Path) -> io::Result<Vec<Command>> {
    match mime_apps::read_bounded(path, mime_apps::MAX_SETTINGS_SIZE) {
        Ok(text) => Ok(parse(&text)),
        Err(err) if err.kind() == io::ErrorKind::NotFound => Ok(Vec::new()),
        Err(err) => Err(err),
    }
}

/// `<config dir>/phone-commands.conf`.
pub fn config_file(var: impl Fn(&str) -> Option<OsString>) -> Option<PathBuf> {
    crate::config_dir(var).map(|dir| dir.join(FILE))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn none_by_default_and_each_line_a_command() {
        assert!(parse("").is_empty());
        let missing = std::env::temp_dir().join("desktop-config-no-phone-commands.conf");
        assert!(read(&missing).unwrap().is_empty());
        let commands = parse(
            "# mine\nVerrouiller l'écran = loginctl lock-session\nno equal sign\n = nameless\n\
             empty =\nVeille = systemctl suspend\nVeille = systemctl hibernate\n\
             Somme = echo $((1 + 1)) = 2\n",
        );
        let names: Vec<&str> = commands.iter().map(|c| c.name.as_str()).collect();
        assert_eq!(names, ["Verrouiller l'écran", "Veille", "Somme"]);
        assert_eq!(commands[1].command, "systemctl hibernate");
        assert_eq!(commands[2].command, "echo $((1 + 1)) = 2");
    }
}
