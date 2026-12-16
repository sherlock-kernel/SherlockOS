//! What the desktop shows (lot DK-01): the items of the desktop folder, `XDG_DESKTOP_DIR`
//! (« Bureau » in French), read by Evidence's listing, hidden files left out; and the orders
//! of « Ranger par ».

use std::cmp::Ordering;
use std::io;
use std::path::{Path, PathBuf};

use evidence::listing::{self, Column, Entry, Sort};

/// An order of « Ranger par ».
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Arrange {
    Name,
    Kind,
    /// The last changed first.
    Date,
    /// The largest first.
    Size,
}

impl Arrange {
    pub const ALL: [Self; 4] = [Self::Name, Self::Kind, Self::Date, Self::Size];

    /// Its word in the places' file.
    pub fn word(self) -> &'static str {
        match self {
            Self::Name => "name",
            Self::Kind => "kind",
            Self::Date => "date",
            Self::Size => "size",
        }
    }

    pub fn parse(word: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|a| a.word() == word.trim())
    }

    /// Sorts `entries` in this order, the folders first as Evidence lists them.
    pub fn sort(self, entries: &mut [Entry]) {
        let sort = match self {
            Self::Name => Sort {
                column: Column::Name,
                ascending: true,
            },
            Self::Kind => Sort {
                column: Column::Kind,
                ascending: true,
            },
            Self::Date => Sort {
                column: Column::Modified,
                ascending: false,
            },
            Self::Size => Sort {
                column: Column::Size,
                ascending: false,
            },
        };
        listing::sort(entries, sort);
    }
}

/// The desktop folder: `XDG_DESKTOP_DIR` of `user-dirs.dirs` (`user_dirs`), else `Bureau` in
/// the home folder, as Evidence's sidebar finds it.
pub fn folder(home: &Path, user_dirs: Option<&str>) -> PathBuf {
    user_dirs
        .and_then(|content| evidence::places::user_dir(content, "XDG_DESKTOP_DIR", home))
        .unwrap_or_else(|| home.join(sherlock_ui::texts::evidence::DESKTOP.get()))
}

/// The desktop folder of the session.
pub fn session_folder() -> Option<PathBuf> {
    let home = std::env::home_dir()?;
    let user_dirs = evidence::places::read_user_dirs(&home);
    Some(folder(&home, user_dirs.as_deref()))
}

/// The items of `dir`, hidden ones left out, in the order of their names. A missing folder is
/// an empty desktop.
pub fn read(dir: &Path) -> io::Result<Vec<Entry>> {
    let mut entries = match listing::read_dir(dir, false) {
        Ok(entries) => entries,
        Err(err) if err.kind() == io::ErrorKind::NotFound => Vec::new(),
        Err(err) => return Err(err),
    };
    entries.sort_by(|a, b| listing::natural(&a.name, &b.name).then_with(|| a.path.cmp(&b.path)));
    Ok(entries)
}

/// Whether `a` and `b` are the same item as it was read: same name, kind, size and date.
pub fn unchanged(a: &Entry, b: &Entry) -> bool {
    a.path == b.path && a.kind == b.kind && a.size == b.size && a.modified == b.modified
}

/// The order of names, for tests and for the keyboard's type-ahead.
pub fn by_name(a: &Entry, b: &Entry) -> Ordering {
    listing::natural(&a.name, &b.name)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_folder_follows_user_dirs() {
        let home = Path::new("/home/u");
        let dirs = "XDG_DESKTOP_DIR=\"$HOME/Schreibtisch\"\n";
        assert_eq!(
            folder(home, Some(dirs)),
            PathBuf::from("/home/u/Schreibtisch")
        );
        assert_eq!(folder(home, None), PathBuf::from("/home/u/Bureau"));
        // A desktop set to the home folder itself is disabled: the default comes back.
        assert_eq!(
            folder(home, Some("XDG_DESKTOP_DIR=\"$HOME/\"\n")),
            PathBuf::from("/home/u/Bureau")
        );
    }

    #[test]
    fn the_orders_read_back() {
        for arrange in Arrange::ALL {
            assert_eq!(Arrange::parse(arrange.word()), Some(arrange));
        }
        assert_eq!(Arrange::parse("colour"), None);
    }

    #[test]
    fn a_missing_folder_is_an_empty_desktop_and_hidden_files_stay_hidden() {
        let dir = std::env::temp_dir().join(format!("desktop-icons-items-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        assert!(read(&dir).unwrap().is_empty());
        std::fs::create_dir_all(dir.join("Projet")).unwrap();
        std::fs::write(dir.join("b10.txt"), "x").unwrap();
        std::fs::write(dir.join("b2.txt"), "xxxx").unwrap();
        std::fs::write(dir.join(".cache"), "").unwrap();
        let names: Vec<String> = read(&dir).unwrap().into_iter().map(|e| e.name).collect();
        assert_eq!(names, ["b2.txt", "b10.txt", "Projet"]);
        let mut entries = read(&dir).unwrap();
        Arrange::Size.sort(&mut entries);
        let names: Vec<&str> = entries.iter().map(|e| e.name.as_str()).collect();
        assert_eq!(
            names,
            ["Projet", "b2.txt", "b10.txt"],
            "folders first, then the largest"
        );
        std::fs::remove_dir_all(&dir).unwrap();
    }
}
