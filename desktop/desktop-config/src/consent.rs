//! The tools Sherlock may run without asking again, `<config dir>/sherlock-allowed.conf` (lot
//! A-59): each one the user chose « Toujours autoriser » for in the compositor's consent window
//! (ADR 0031), at the level it was asked at. The compositor writes a line there and reads the
//! file at each request; Control Room's Sherlock page lists them and takes them back.
//!
//! ```text
//! # Sherlock's tools allowed without asking, one per line: the level, then the tool.
//! action create_reminder
//! action mcp__github__create_issue
//! ```
//!
//! Only the level `action` is ever kept or honored: a destructive tool is asked each time, its
//! « Autoriser » held, whatever this file says (a line with another level is ignored, then
//! dropped at the next write).

use std::{
    ffi::OsString,
    io,
    path::{Path, PathBuf},
};

/// Name of the file, in the desktop's configuration folder.
pub const FILE: &str = "sherlock-allowed.conf";

/// Tools kept at most: a longer file is read up to here.
pub const MAX_TOOLS: usize = 256;

/// Characters of a tool's name at most, as the consent window shows it.
pub const MAX_TOOL: usize = 128;

/// The only level kept: an action, which changes something that can be undone.
pub const ACTION: &str = "action";

const HEADER: &str = "# Sherlock's tools allowed without asking, one per line: the level, then the tool.\n\
# Written by the consent window's « Toujours autoriser », taken back in Control Room › Sherlock.\n";

/// A tool's name as kept: printable, without a space, `MAX_TOOL` characters at most.
pub fn valid_tool(tool: &str) -> bool {
    !tool.is_empty()
        && tool.chars().count() <= MAX_TOOL
        && tool.chars().all(|c| !c.is_whitespace() && !c.is_control())
}

/// The tools allowed without asking, in the order they were allowed.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Allowed {
    tools: Vec<String>,
}

impl Allowed {
    /// What can be read of `text`: the lines `action <tool>`; anything else is left out.
    pub fn parse(text: &str) -> Self {
        let mut tools: Vec<String> = Vec::new();
        for line in text.lines() {
            let line = line.trim();
            if line.is_empty() || line.starts_with('#') {
                continue;
            }
            let mut words = line.split_whitespace();
            let (Some(level), Some(tool), None) = (words.next(), words.next(), words.next()) else {
                continue;
            };
            if level == ACTION && valid_tool(tool) && !tools.iter().any(|t| t == tool) {
                tools.push(tool.to_owned());
                if tools.len() == MAX_TOOLS {
                    break;
                }
            }
        }
        Self { tools }
    }

    /// The file at `path`; nothing allowed without one. The caller asks each tool when it
    /// cannot be read.
    pub fn read(path: &Path) -> io::Result<Self> {
        match mime_apps::read_bounded(path, mime_apps::MAX_SETTINGS_SIZE) {
            Ok(text) => Ok(Self::parse(&text)),
            Err(err) if err.kind() == io::ErrorKind::NotFound => Ok(Self::default()),
            Err(error) => Err(error),
        }
    }

    /// Writes the file whole, or not at all.
    pub fn write(&self, path: &Path) -> io::Result<()> {
        mime_apps::write_atomically(path, &self.text())
    }

    pub fn text(&self) -> String {
        let mut text = String::from(HEADER);
        for tool in &self.tools {
            text.push_str(ACTION);
            text.push(' ');
            text.push_str(tool);
            text.push('\n');
        }
        text
    }

    /// Whether `tool`, asked at `level`, runs without asking: an action kept here.
    pub fn allows(&self, tool: &str, level: &str) -> bool {
        level == ACTION && self.tools.iter().any(|t| t == tool)
    }

    /// Keeps `tool` at `level`; `false`, nothing kept, for any level but an action, a name
    /// that cannot be kept, or a full list.
    pub fn allow(&mut self, tool: &str, level: &str) -> bool {
        if level != ACTION || !valid_tool(tool) {
            return false;
        }
        if self.tools.iter().any(|t| t == tool) {
            return true;
        }
        if self.tools.len() >= MAX_TOOLS {
            return false;
        }
        self.tools.push(tool.to_owned());
        true
    }

    /// Takes `tool` back: it is asked again.
    pub fn revoke(&mut self, tool: &str) {
        self.tools.retain(|t| t != tool);
    }

    pub fn tools(&self) -> &[String] {
        &self.tools
    }

    pub fn is_empty(&self) -> bool {
        self.tools.is_empty()
    }
}

/// `<config dir>/sherlock-allowed.conf`.
pub fn config_file(var: impl Fn(&str) -> Option<OsString>) -> Option<PathBuf> {
    crate::config_dir(var).map(|dir| dir.join(FILE))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_actions_are_kept_and_honored() {
        let text = "# mine\naction create_reminder\ndestructive empty_trash\nread list_files\n\
                    action two words\naction create_reminder\n  action mcp__github__create_issue  \n";
        let allowed = Allowed::parse(text);
        assert_eq!(
            allowed.tools(),
            ["create_reminder", "mcp__github__create_issue"]
        );
        assert!(allowed.allows("create_reminder", "action"));
        // Never at another level, even for a tool kept as an action.
        assert!(!allowed.allows("create_reminder", "destructive"));
        assert!(!allowed.allows("empty_trash", "destructive"));
        assert!(!allowed.allows("send_mail", "action"));
    }

    #[test]
    fn a_tool_is_allowed_then_taken_back() {
        let mut allowed = Allowed::default();
        assert!(allowed.allow("create_reminder", "action"));
        assert!(allowed.allow("create_reminder", "action"), "already there");
        assert!(!allowed.allow("empty_trash", "destructive"));
        assert!(!allowed.allow("bad name", "action"));
        assert!(!allowed.allow(&"x".repeat(MAX_TOOL + 1), "action"));
        assert_eq!(allowed.tools(), ["create_reminder"]);
        let text = allowed.text();
        assert!(text.ends_with("\naction create_reminder\n"), "{text}");
        assert_eq!(Allowed::parse(&text), allowed);
        allowed.revoke("create_reminder");
        assert!(allowed.is_empty() && !allowed.allows("create_reminder", "action"));
        let mut full = Allowed::default();
        for i in 0..MAX_TOOLS {
            assert!(full.allow(&format!("tool_{i}"), "action"));
        }
        assert!(!full.allow("one_more", "action"));
    }

    #[test]
    fn the_file_is_read_and_written() {
        let dir =
            std::env::temp_dir().join(format!("desktop-config-allowed-{}", std::process::id()));
        let path = dir.join(FILE);
        assert!(Allowed::read(&path).unwrap().is_empty());
        let mut allowed = Allowed::default();
        allowed.allow("create_reminder", "action");
        allowed.write(&path).unwrap();
        assert_eq!(Allowed::read(&path).unwrap(), allowed);
        let _ = std::fs::remove_dir_all(&dir);
    }
}
