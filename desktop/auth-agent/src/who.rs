//! Which application asks: polkit names a process (`Asked::subject`), the sheet shows the
//! application it belongs to, with its name and its icon.
//!
//! The process is rarely the application itself: Control Room asks through `pkexec`, whose
//! subject is its parent; a command typed in Inquiry is asked by `systemctl`, a child of the
//! shell, itself a child of the terminal. So the process and its parents are tried in turn,
//! `DEPTH` at most, each against the installed applications with the rules the dock names a
//! window by (`mime_apps::identity::owner`): the sandbox, the scope the session started the
//! application in, its program.
//!
//! What is shown is a hint, never a proof: a program can start under any name. The action and
//! the command, which polkit itself gives, are in the details of the sheet.

use std::path::PathBuf;

use icon_theme::Lookup;
use mime_apps::identity::{Candidate, Proc, WindowKeys, owner};
use mime_apps::{DesktopEntry, Dirs};

/// The parents tried after the process itself: a command in a shell in a terminal is three
/// away from its application, a wrapper script one more.
pub const DEPTH: usize = 6;

/// The side the icon is looked up at, in pixels, and its scale: the sheet's `auth::ICON`,
/// sharp on a screen at scale 2.
const ICON_SIZE: (u32, u32) = (64, 2);

/// The application that asks.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Asker {
    /// Its name, in the user's language.
    pub name: String,
    /// Its icon file, when its theme has one.
    pub icon: Option<PathBuf>,
}

/// The installed applications, and where their processes and icons are read.
#[derive(Debug, Default)]
pub struct Apps {
    pub entries: Vec<DesktopEntry>,
    pub proc: Proc,
    /// The folders of `PATH`: an `Exec` line names its program by its name alone.
    pub path: Vec<PathBuf>,
    pub icons: Option<Lookup>,
}

impl Apps {
    /// The session's: its desktop entries, `/proc`, its icon themes.
    pub fn of_session() -> Self {
        let home = std::env::var_os("HOME").map_or_else(PathBuf::new, PathBuf::from);
        let dirs = Dirs::from_env(&home);
        let data: Vec<PathBuf> = dirs.data().cloned().collect();
        let theme = icon_theme::user_theme(&dirs.config_home);
        let icons = icon_theme::session_lookup(&data, Some(&home), theme.as_deref())
            .context("Applications");
        Self {
            entries: mime_apps::read_applications(&dirs, &launcher::locales()),
            proc: Proc::default(),
            path: std::env::var_os("PATH")
                .map(|p| std::env::split_paths(&p).collect())
                .unwrap_or_default(),
            icons: Some(icons),
        }
    }

    /// The application the process `pid` belongs to, or one of its parents'.
    pub fn asker(&self, pid: u32) -> Option<Asker> {
        let candidates: Vec<Candidate> = self
            .entries
            .iter()
            .map(|entry| Candidate {
                id: entry.id.strip_suffix(".desktop").unwrap_or(&entry.id),
                wm_class: None,
                exec: Some(&entry.exec),
                no_display: entry.no_display,
            })
            .collect();
        let mut pid = pid;
        for _ in 0..=DEPTH {
            // Never pid 1 nor the kernel: every process descends from them.
            if pid <= 1 {
                return None;
            }
            let process = self.proc.process(pid);
            let keys = WindowKeys {
                pid: Some(pid),
                ..WindowKeys::default()
            };
            if let Some(found) = owner(&keys, Some(&process), &candidates, &self.path) {
                let entry = &self.entries[found];
                let icon = self
                    .icons
                    .as_ref()
                    .zip(entry.icon.as_deref())
                    .and_then(|(icons, name)| icons.find(name, ICON_SIZE.0, ICON_SIZE.1));
                return Some(Asker {
                    name: system_services::names::shown(&entry.name),
                    icon,
                });
            }
            pid = self.proc.parent(pid)?;
        }
        None
    }
}
