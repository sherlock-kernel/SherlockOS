//! The store's index (ADR 0065, lot ST-02): every catalog read and merged once, kept in
//! `$XDG_CACHE_HOME/sherlockos/store/index.json`, read again only when a catalog's file changed.
//! The installed state is never cached: it is read at each load.

use std::fs;
use std::io::{Read, Write};
use std::path::{Path, PathBuf};
use std::time::{SystemTime, UNIX_EPOCH};

use serde::{Deserialize, Serialize};

use crate::installed::Installed;
use crate::merge::{App, merge};
use crate::{
    Bounds, CatalogFile, Source, arch_catalogs, flathub_system_catalog, flathub_user_catalog,
    flatpak_arch, metainfo_dir, read_catalog, read_metainfo,
};

/// Changed when the index's shape changes: an older index is read again from the catalogs.
const FORMAT: u32 = 2;
/// The most bytes read from the cached index.
const MAX_INDEX: u64 = 256 << 20;
/// The most of our metainfo files read.
const MAX_METAINFO_FILES: usize = 256;
/// The prefix of our programs' AppStream ids: the other metainfo files in `/usr/share/metainfo`
/// are Arch's packages', already in Arch's catalog.
const OURS: &str = "org.sherlockos.";

/// Where the catalogs, the installations and the cache are.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Locations {
    /// `/` on a system; a temporary folder in the tests.
    pub root: PathBuf,
    /// The user's home folder: his Flatpak installation and catalog.
    pub home: Option<PathBuf>,
    /// flatpak's name of the machine's architecture.
    pub arch: String,
    /// The index's folder; `None` reads the catalogs at each load.
    pub cache: Option<PathBuf>,
}

impl Locations {
    /// The system's: `/`, `$HOME`, `$XDG_CACHE_HOME/sherlockos/store` (`~/.cache` without it).
    pub fn system() -> Self {
        let home = std::env::var_os("HOME")
            .map(PathBuf::from)
            .filter(|home| home.is_absolute());
        let cache = std::env::var_os("XDG_CACHE_HOME")
            .map(PathBuf::from)
            .filter(|dir| dir.is_absolute())
            .or_else(|| home.as_ref().map(|home| home.join(".cache")))
            .map(|dir| dir.join("sherlockos/store"));
        Self {
            root: PathBuf::from("/"),
            home,
            arch: flatpak_arch().to_owned(),
            cache,
        }
    }

    /// Every catalog, in the sources' order: Arch's repositories, Flathub's of the system, then
    /// the user's.
    pub fn catalogs(&self) -> Vec<CatalogFile> {
        let mut files = arch_catalogs(&self.root);
        files.push(flathub_system_catalog(&self.root, &self.arch));
        if let Some(home) = &self.home {
            files.push(flathub_user_catalog(home, &self.arch));
        }
        files
    }

    /// Our programs' metainfo files, by name.
    fn our_metainfo(&self) -> Vec<PathBuf> {
        let Ok(entries) = fs::read_dir(metainfo_dir(&self.root)) else {
            return Vec::new();
        };
        let mut files: Vec<PathBuf> = entries
            .flatten()
            .map(|entry| entry.path())
            .filter(|path| {
                path.file_name()
                    .and_then(|name| name.to_str())
                    .is_some_and(|name| {
                        name.starts_with(OURS)
                            && (name.ends_with(".metainfo.xml") || name.ends_with(".appdata.xml"))
                    })
            })
            .take(MAX_METAINFO_FILES)
            .collect();
        files.sort();
        files
    }
}

/// The store's applications.
#[derive(Debug, Clone, Default)]
pub struct Catalog {
    /// Merged, sorted by name, each offer marked installed or not.
    pub apps: Vec<App>,
    /// A catalog was cut short by a bound.
    pub truncated: bool,
    /// The catalogs that could not be read, and why (a missing one is not an error: Flathub's
    /// before its first refresh, a user without a Flatpak installation).
    pub errors: Vec<String>,
    /// When Flathub's catalog of the system was last written: its age is shown past a week.
    pub flathub_updated: Option<SystemTime>,
    /// The applications came from the cached index.
    pub from_cache: bool,
}

/// What the cache holds.
#[derive(Serialize, Deserialize)]
struct Index {
    key: String,
    apps: Vec<App>,
    truncated: bool,
    errors: Vec<String>,
}

/// Loads the store's applications: from the cached index when no catalog changed since it was
/// written, otherwise from the catalogs, and the index written again. Blocking: a window calls
/// it off its interface thread.
pub fn load_catalog(locations: &Locations, bounds: &Bounds, locale: &str) -> Catalog {
    let catalogs = locations.catalogs();
    let metainfo = locations.our_metainfo();
    let key = cache_key(&catalogs, &metainfo, bounds, locale);
    let cached = locations
        .cache
        .as_deref()
        .and_then(|dir| read_index(dir, &key));
    let from_cache = cached.is_some();
    let index = cached.unwrap_or_else(|| {
        let index = build(&catalogs, &metainfo, bounds, locale, key);
        if let Some(dir) = &locations.cache {
            // A cache that cannot be written is read from the catalogs next time.
            let _ = write_index(dir, &index);
        }
        index
    });
    let installed = Installed::read(&locations.root, locations.home.as_deref());
    let mut apps = index.apps;
    for app in &mut apps {
        app.mark(&installed);
    }
    let flathub = flathub_system_catalog(&locations.root, &locations.arch);
    Catalog {
        apps,
        truncated: index.truncated,
        errors: index.errors,
        flathub_updated: fs::metadata(&flathub.path)
            .and_then(|meta| meta.modified())
            .ok(),
        from_cache,
    }
}

fn build(
    catalogs: &[CatalogFile],
    metainfo: &[PathBuf],
    bounds: &Bounds,
    locale: &str,
    key: String,
) -> Index {
    let mut components = Vec::new();
    let mut truncated = false;
    let mut errors = Vec::new();
    for path in metainfo {
        match read_metainfo(path, bounds, locale) {
            Ok(Some(component)) if component.id.starts_with(OURS) => components.push(component),
            Ok(_) => {}
            Err(error) => errors.push(format!("{}: {error}", path.display())),
        }
    }
    for file in catalogs {
        if !file.path.exists() {
            continue;
        }
        match read_catalog(file, bounds, locale) {
            Ok(collection) => {
                truncated |= collection.truncated;
                components.extend(collection.components);
            }
            Err(error) => errors.push(format!("{}: {error}", file.path.display())),
        }
    }
    // A Flathub catalog names only Flathub's applications; ours only ours.
    components.retain(|component| match component.source {
        Source::Flathub => component.bundle.is_some(),
        _ => true,
    });
    Index {
        key,
        apps: merge(components),
        truncated,
        errors,
    }
}

/// What the index was built from: the format, the locale, the bounds, and each file's size and
/// time of modification (or its absence).
fn cache_key(
    catalogs: &[CatalogFile],
    metainfo: &[PathBuf],
    bounds: &Bounds,
    locale: &str,
) -> String {
    let mut key = format!("{FORMAT}\n{locale}\n{bounds:?}\n");
    for path in catalogs
        .iter()
        .map(|file| file.path.as_path())
        .chain(metainfo.iter().map(PathBuf::as_path))
    {
        let stamp = fs::metadata(path).ok().map(|meta| {
            let modified = meta
                .modified()
                .ok()
                .and_then(|time| time.duration_since(UNIX_EPOCH).ok())
                .map_or(0, |time| time.as_nanos());
            format!("{} {modified}", meta.len())
        });
        key.push_str(&format!(
            "{} {}\n",
            path.display(),
            stamp.as_deref().unwrap_or("absent")
        ));
    }
    key
}

fn index_path(dir: &Path) -> PathBuf {
    dir.join("index.json")
}

fn read_index(dir: &Path, key: &str) -> Option<Index> {
    let mut text = Vec::new();
    fs::File::open(index_path(dir))
        .ok()?
        .take(MAX_INDEX + 1)
        .read_to_end(&mut text)
        .ok()?;
    if text.len() as u64 > MAX_INDEX {
        return None;
    }
    let index: Index = serde_json::from_slice(&text).ok()?;
    (index.key == key && index.apps.iter().all(|app| !app.offers.is_empty())).then_some(index)
}

/// Written to a file beside it, then renamed: a store opened meanwhile reads the old index or
/// the new one, never half of one.
fn write_index(dir: &Path, index: &Index) -> std::io::Result<()> {
    fs::create_dir_all(dir)?;
    let temporary = dir.join(format!("index.json.{}", std::process::id()));
    let result = (|| {
        let mut file = fs::File::create(&temporary)?;
        file.write_all(&serde_json::to_vec(index).map_err(std::io::Error::other)?)?;
        file.sync_all()?;
        fs::rename(&temporary, index_path(dir))
    })();
    if result.is_err() {
        let _ = fs::remove_file(&temporary);
    }
    result
}
