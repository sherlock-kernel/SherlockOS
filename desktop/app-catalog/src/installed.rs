//! What the system holds (ADR 0065, lot ST-02): the packages of pacman's local database and the
//! Flatpak applications of the system's and the user's installations, read on the disk as
//! `pacman -Q` and `flatpak list` read them, without running either.

use std::collections::HashSet;
use std::fs;
use std::io::Read;
use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};

use crate::merge::flatpak_app_id;
use crate::{Component, Source};

/// The most entries read from pacman's local database (a desktop system holds about 1,500).
const MAX_PACKAGES: usize = 50_000;
/// The most bytes read from one package's `desc`: `%NAME%` comes first.
const MAX_DESC: u64 = 4096;

/// Where an application is installed.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum Installation {
    /// For every account: a pacman package, a Flatpak of the system installation, one of our
    /// programs.
    System,
    /// A Flatpak of the user's installation: « Pour ton compte seulement ».
    User,
}

/// What is installed.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Installed {
    /// The names of pacman's installed packages.
    pub packages: HashSet<String>,
    /// The system's Flatpak installation (`/var/lib/flatpak`).
    pub flatpak_system: Option<PathBuf>,
    /// The user's (`~/.local/share/flatpak`).
    pub flatpak_user: Option<PathBuf>,
}

impl Installed {
    /// Reads what is installed under `root` (`/` on a system) and in `home`'s user
    /// installation. A database that cannot be read counts as empty.
    pub fn read(root: &Path, home: Option<&Path>) -> Self {
        Self {
            packages: pacman_packages(&root.join("var/lib/pacman/local")),
            flatpak_system: Some(root.join("var/lib/flatpak")),
            flatpak_user: home.map(|home| home.join(".local/share/flatpak")),
        }
    }

    /// Where a component is installed from its own source, if it is: an Arch package by its
    /// name, a Flatpak by its reference's deployment (`<installation>/app/<id>/<arch>/<branch>/active`,
    /// the system's first). Our own programs are installed when their metainfo file is there,
    /// which is how they were read.
    pub fn of(&self, component: &Component) -> Option<Installation> {
        match &component.source {
            Source::SherlockOs => Some(Installation::System),
            Source::Arch { .. } => component
                .pkgname
                .as_ref()
                .filter(|name| self.packages.contains(*name))
                .map(|_| Installation::System),
            Source::Flathub => {
                flatpak_app_id(component)?;
                let bundle = component.bundle.as_deref()?;
                let deployed = |installation: &Option<PathBuf>| {
                    installation
                        .as_ref()
                        .is_some_and(|dir| dir.join(bundle).join("active").exists())
                };
                if deployed(&self.flatpak_system) {
                    Some(Installation::System)
                } else if deployed(&self.flatpak_user) {
                    Some(Installation::User)
                } else {
                    None
                }
            }
        }
    }
}

/// The names in pacman's local database: one folder `<name>-<version>-<release>` per package,
/// its name read from its `desc` (`%NAME%` then the name), the folder's name otherwise
/// unreliable (names hold dashes).
fn pacman_packages(local: &Path) -> HashSet<String> {
    let mut names = HashSet::new();
    let Ok(entries) = fs::read_dir(local) else {
        return names;
    };
    for entry in entries.flatten().take(MAX_PACKAGES) {
        let mut text = String::new();
        let read = fs::File::open(entry.path().join("desc"))
            .and_then(|file| file.take(MAX_DESC).read_to_string(&mut text));
        if read.is_err() {
            continue;
        }
        let mut lines = text.lines();
        if lines.any(|line| line == "%NAME%")
            && let Some(name) = lines.next().filter(|name| valid_package(name))
        {
            names.insert(name.to_owned());
        }
    }
    names
}

/// A package's name as Arch writes them: `[a-z0-9@._+-]`, not starting with `-` or `.`.
fn valid_package(name: &str) -> bool {
    !name.is_empty()
        && name.len() <= 128
        && !name.starts_with(['-', '.'])
        && name
            .bytes()
            .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b"@._+-".contains(&b))
}
