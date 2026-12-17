//! The pictures of the desktop's items (lot DK-01), found as Evidence finds them and never on
//! the interface thread: the icon of each file's type from SherlockOS's theme
//! (`evidence::icons::TypeIcons`), SherlockOS's folders, and the thumbnails of photos, PDFs and
//! videos from the freedesktop cache that Evidence fills (`evidence::thumbs`), turned upright
//! and HEIC included. Thumbnails are asked for the items shown only, a few at a time: a
//! desktop of thousands of files never waits for them.

use std::collections::{HashMap, HashSet, VecDeque};
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::SystemTime;

use evidence::icons::{AppIcon, TypeIcons};
use evidence::listing::{Entry, Kind};
use iced::widget::image::Handle;
use sherlock_ui::folder::Folder;
use sherlock_ui::icon::Icon;

/// Thumbnails made at the same time at most, as Evidence.
pub const JOBS: usize = 3;
/// Thumbnails kept in memory at most: more than a screen of cells holds.
pub const KEPT: usize = 400;
/// Names typed in one pass at most.
pub const BATCH: usize = 500;

/// What finds the types and their icons, read once off the interface thread.
#[derive(Debug)]
pub struct Finder {
    pub icons: TypeIcons,
    pub mime: mime_apps::MimeDb,
}

impl Finder {
    /// Reads the file types and SherlockOS's theme.
    pub fn load(home: &Path) -> Self {
        let dirs = mime_apps::Dirs::from_env(home);
        let data: Vec<PathBuf> = dirs.data().cloned().collect();
        let theme = icon_theme::user_theme(&dirs.config_home);
        Self {
            icons: TypeIcons::new(&data, Some(home), theme.as_deref()),
            mime: mime_apps::MimeDb::load(&dirs),
        }
    }
}

/// What one pass found: the key of each file, the icon of each key, the folders' pictures.
#[derive(Debug, Clone, Default)]
pub struct Found {
    pub keys: Vec<(PathBuf, String)>,
    pub icons: Vec<(String, Option<AppIcon>)>,
    pub folders: Vec<(Folder, AppIcon)>,
    /// The pictures of the places shown beside the files (lot DK-04), by their theme name.
    pub places: Vec<(String, AppIcon)>,
    /// The files of those icons, which the picture of a drag reads (lot DK-03).
    pub files: Vec<(String, PathBuf)>,
    pub folder_files: Vec<(Folder, PathBuf)>,
}

/// Types `paths` and finds the icons of the keys not `known`.
pub fn find(finder: &Finder, paths: Vec<PathBuf>, known: &HashSet<String>) -> Found {
    let mut found = Found::default();
    let mut asked = HashSet::new();
    for path in paths {
        let mime = finder.mime.type_of(&path, false);
        let key = TypeIcons::key(&path, &mime);
        if !known.contains(&key) && asked.insert(key.clone()) {
            let icon = finder.icons.icon(&key, &finder.mime);
            if let Some((file, _)) = &icon {
                found.files.push((key.clone(), file.clone()));
            }
            found.icons.push((key.clone(), icon.map(|(_, icon)| icon)));
        }
        found.keys.push((path, key));
    }
    found
}

/// The theme names of the places' pictures (`places::Place::icon_name`).
pub const PLACES: [&str; 9] = [
    "user-home",
    "user-trash",
    "user-trash-full",
    "drive-removable-media-usb",
    "drive-removable-media",
    "drive-harddisk",
    "media-flash",
    "media-optical",
    "network-server",
];

/// SherlockOS's pictures of the folders, and of the places.
pub fn folders(finder: &Finder) -> Found {
    let found: Vec<_> = Folder::ALL
        .iter()
        .filter_map(|f| Some((*f, finder.icons.folder(*f)?)))
        .collect();
    let places = PLACES
        .iter()
        .filter_map(|name| Some(((*name).to_owned(), finder.icons.place(name)?.1)))
        .collect();
    Found {
        places,
        folder_files: found
            .iter()
            .map(|(f, (file, _))| (*f, file.clone()))
            .collect(),
        folders: found.into_iter().map(|(f, (_, icon))| (f, icon)).collect(),
        ..Found::default()
    }
}

/// A file as it was when its thumbnail was asked: a change makes another one.
pub type Key = (PathBuf, Option<SystemTime>);

/// The pictures known.
#[derive(Debug)]
pub struct Pictures {
    pub finder: Option<Arc<Finder>>,
    keys: HashMap<PathBuf, String>,
    icons: HashMap<String, Option<AppIcon>>,
    folders: HashMap<Folder, AppIcon>,
    places: HashMap<String, AppIcon>,
    files: HashMap<String, PathBuf>,
    folder_files: HashMap<Folder, PathBuf>,
    /// A pass of names under way.
    pub busy: bool,
    ready: VecDeque<(Key, Handle)>,
    making: HashSet<Key>,
    none: HashSet<Key>,
    /// Photos, PDFs and videos show their content (lot DK-04, `previews` of `desktop.conf`).
    pub previews: bool,
}

impl Default for Pictures {
    fn default() -> Self {
        Self {
            finder: None,
            keys: HashMap::new(),
            icons: HashMap::new(),
            folders: HashMap::new(),
            places: HashMap::new(),
            files: HashMap::new(),
            folder_files: HashMap::new(),
            busy: false,
            ready: VecDeque::new(),
            making: HashSet::new(),
            none: HashSet::new(),
            previews: true,
        }
    }
}

/// How an item is drawn.
#[derive(Debug, Clone)]
pub enum Picture {
    Thumbnail(Handle),
    Themed(AppIcon),
    Folder(Folder),
    Glyph(Icon),
}

impl Pictures {
    /// The picture of `entry`, `face` being its folder's face: its thumbnail once made, its
    /// type's icon once found, a glyph meanwhile.
    pub fn of(&self, entry: &Entry, face: Folder) -> Picture {
        if let Some(handle) = self.thumbnail(entry).filter(|_| self.previews) {
            return Picture::Thumbnail(handle.clone());
        }
        if entry.kind == Kind::Folder {
            return match self.folders.get(&face) {
                Some(icon) => Picture::Themed(icon.clone()),
                None => Picture::Folder(face),
            };
        }
        let key = self.keys.get(&entry.path);
        match key
            .and_then(|key| self.icons.get(key))
            .and_then(Option::as_ref)
        {
            Some(icon) => Picture::Themed(icon.clone()),
            None => Picture::Glyph(
                key.and_then(|key| evidence_family(key))
                    .unwrap_or_else(|| entry.icon()),
            ),
        }
    }

    /// The picture of a place: SherlockOS's, its glyph until it is read.
    pub fn place(&self, place: &crate::places::Place) -> Picture {
        match self.places.get(place.icon_name()) {
            Some(icon) => Picture::Themed(icon.clone()),
            None => Picture::Glyph(place.glyph()),
        }
    }

    /// `entry` as the picture of a drag draws it (lot DK-03): the file of its icon, its glyph
    /// meanwhile, its folder's face, a photo's thumbnail.
    pub fn drag_item(&self, entry: &Entry, face: Folder) -> evidence::drag_image::Item {
        let folder = entry.kind == Kind::Folder;
        let key = self.keys.get(&entry.path);
        evidence::drag_image::Item {
            glyph: match folder {
                true => Icon::Folder,
                false => key
                    .and_then(|key| evidence_family(key))
                    .unwrap_or_else(|| entry.icon()),
            },
            folder: folder.then_some(face),
            type_icon: match folder {
                true => self.folder_files.get(&face).cloned(),
                false => key.and_then(|key| self.files.get(key)).cloned(),
            },
            tint: match folder {
                true => sherlock_ui::color::palette().blue_light,
                false => sherlock_ui::color::palette().text_secondary,
            },
            photo: (self.previews && entry.is_image()).then(|| entry.path.clone()),
        }
    }

    fn thumbnail(&self, entry: &Entry) -> Option<&Handle> {
        self.ready
            .iter()
            .find(|((p, m), _)| *p == entry.path && *m == entry.modified)
            .map(|(_, h)| h)
    }

    /// The files of `entries` not typed yet, a pass at most; none while a pass runs.
    pub fn untyped(&self, entries: &[Entry]) -> Vec<PathBuf> {
        if self.busy {
            return Vec::new();
        }
        entries
            .iter()
            .filter(|e| e.kind != Kind::Folder && !self.keys.contains_key(&e.path))
            .map(|e| e.path.clone())
            .take(BATCH)
            .collect()
    }

    /// The keys whose icon is known.
    pub fn known(&self) -> HashSet<String> {
        self.icons.keys().cloned().collect()
    }

    /// Takes what a pass found.
    pub fn found(&mut self, found: Found) {
        if !found.folders.is_empty() || !found.places.is_empty() {
            self.places.extend(found.places);
            self.folders.extend(found.folders);
            self.folder_files.extend(found.folder_files);
            return;
        }
        self.busy = false;
        self.keys.extend(found.keys);
        self.icons.extend(found.icons);
        self.files.extend(found.files);
    }

    /// The thumbnails to ask among `shown`, nearest first, while fewer than `JOBS` are made.
    pub fn to_make<'a>(&mut self, shown: impl IntoIterator<Item = &'a Entry>) -> Vec<Key> {
        let mut asked = Vec::new();
        if !self.previews {
            return asked;
        }
        for entry in shown {
            if self.making.len() >= JOBS {
                break;
            }
            let key = (entry.path.clone(), entry.modified);
            if evidence::thumbs::source(&entry.path).is_none() || self.knows(&key) {
                continue;
            }
            self.making.insert(key.clone());
            asked.push(key);
        }
        asked
    }

    fn knows(&self, key: &Key) -> bool {
        self.making.contains(key)
            || self.none.contains(key)
            || self.ready.iter().any(|(k, _)| k == key)
    }

    /// Keeps a thumbnail made, or that none can be.
    pub fn made(&mut self, key: Key, handle: Option<Handle>) {
        self.making.remove(&key);
        match handle {
            Some(handle) => {
                self.ready.retain(|(k, _)| k.0 != key.0);
                self.ready.push_back((key, handle));
                while self.ready.len() > KEPT {
                    self.ready.pop_front();
                }
            }
            None => {
                self.none.insert(key);
            }
        }
    }
}

/// The glyph of a type's family while its icon is missing, as Evidence's.
fn evidence_family(key: &str) -> Option<Icon> {
    match key.split('/').next()? {
        "image" => Some(Icon::Image),
        "audio" => Some(Icon::Music),
        "video" => Some(Icon::Video),
        _ => None,
    }
}

/// The freedesktop cache of thumbnails, `$XDG_CACHE_HOME/thumbnails`, which Evidence fills.
pub fn cache(home: &Path) -> PathBuf {
    std::env::var_os("XDG_CACHE_HOME")
        .map(PathBuf::from)
        .filter(|p| p.is_absolute())
        .unwrap_or_else(|| home.join(".cache"))
        .join("thumbnails")
}

#[cfg(test)]
mod tests {
    use super::*;

    fn entry(name: &str, kind: Kind) -> Entry {
        let dir = std::env::temp_dir();
        let mut e = Entry::read(&dir, false).unwrap();
        e.name = name.to_owned();
        e.path = dir.join(name);
        e.kind = kind;
        e
    }

    #[test]
    fn thumbnails_are_asked_a_few_at_a_time_and_once() {
        let mut pictures = Pictures::default();
        let photos: Vec<Entry> = (0..10)
            .map(|i| entry(&format!("p{i}.jpg"), Kind::File))
            .collect();
        let asked = pictures.to_make(&photos);
        assert_eq!(asked.len(), JOBS);
        assert!(
            pictures.to_make(&photos).is_empty(),
            "none while three are made"
        );
        pictures.made(asked[0].clone(), None);
        let next = pictures.to_make(&photos);
        assert_eq!(next.len(), 1);
        assert_ne!(next[0], asked[0], "one that cannot be is not asked again");
        // A text has no thumbnail to make.
        let mut pictures = Pictures::default();
        assert!(pictures.to_make(&[entry("a.txt", Kind::File)]).is_empty());
    }

    #[test]
    fn a_file_shows_a_glyph_until_its_icon_is_found() {
        let mut pictures = Pictures::default();
        let photo = entry("p.jpg", Kind::File);
        assert!(matches!(
            pictures.of(&photo, Folder::Plain),
            Picture::Glyph(_)
        ));
        assert_eq!(pictures.untyped(std::slice::from_ref(&photo)).len(), 1);
        pictures.busy = true;
        assert!(pictures.untyped(std::slice::from_ref(&photo)).is_empty());
        pictures.found(Found {
            keys: vec![(photo.path.clone(), String::from("image/jpeg"))],
            icons: vec![(String::from("image/jpeg"), None)],
            ..Found::default()
        });
        assert!(!pictures.busy);
        assert!(matches!(
            pictures.of(&photo, Folder::Plain),
            Picture::Glyph(Icon::Image)
        ));
        let folder = entry("Projet", Kind::Folder);
        assert!(matches!(
            pictures.of(&folder, Folder::Plain),
            Picture::Folder(Folder::Plain)
        ));
    }
}
