//! What the Games interface changes in Steam's files (ADR 0062), always with the client stopped
//! (`client::Client::stop`): a game removed or moved to another library, the Proton version
//! chosen for a game, a prefix put aside for Proton to make it again. A manifest is never
//! written here: the client writes its own when it installs a game (`steam://install`, #862).

use std::io;
use std::path::{Path, PathBuf};

use crate::steam::Manifest;
use crate::vdf::{self, Document, Vdf};

#[derive(Debug, thiserror::Error)]
pub enum Error {
    #[error("{0}: {1}")]
    Io(String, io::Error),
    #[error("the game is already in {0}")]
    Exists(String),
    #[error("{0} is not a file of Steam this interface can change")]
    Format(String),
}

fn io(path: &Path) -> impl FnOnce(io::Error) -> Error + '_ {
    move |error| Error::Io(path.display().to_string(), error)
}

/// Writes `text` to `path` whole or not at all: a temporary file renamed over it.
pub(crate) fn write_whole(path: &Path, text: &str) -> Result<(), Error> {
    let tmp = path.with_extension("sherlockos-tmp");
    std::fs::write(&tmp, text).map_err(io(&tmp))?;
    std::fs::rename(&tmp, path).map_err(io(path))
}

/// The manifest's path of `appid` in `library`.
pub fn manifest_path(library: &Path, appid: u32) -> PathBuf {
    library.join(format!("steamapps/appmanifest_{appid}.acf"))
}

/// What a game leaves when removed: its folder, its manifest, its partial download. Its prefix
/// and its shader cache stay (the saves of the prefix, the next install's shaders).
pub fn uninstall(manifest: &Manifest) -> Result<(), Error> {
    let steamapps = manifest.library.join("steamapps");
    for folder in [
        manifest.folder(),
        steamapps
            .join("downloading")
            .join(manifest.appid.to_string()),
        steamapps.join("temp").join(manifest.appid.to_string()),
    ] {
        match std::fs::remove_dir_all(&folder) {
            Err(error) if error.kind() != io::ErrorKind::NotFound => {
                return Err(io(&folder)(error));
            }
            _ => {}
        }
    }
    let path = manifest_path(&manifest.library, manifest.appid);
    std::fs::remove_file(&path).map_err(io(&path))
}

/// Moves a game to `library`: a rename on the same file system, a copy (with `progress` called
/// with the bytes copied) then the removal otherwise. The manifest moves last: until then the
/// client still finds the game where it was.
pub fn move_to(
    manifest: &Manifest,
    library: &Path,
    progress: &mut dyn FnMut(u64),
) -> Result<(), Error> {
    let from = manifest.folder();
    let to = library.join("steamapps/common").join(&manifest.installdir);
    let new_manifest = manifest_path(library, manifest.appid);
    if to.exists() || new_manifest.exists() {
        return Err(Error::Exists(library.display().to_string()));
    }
    let common = library.join("steamapps/common");
    std::fs::create_dir_all(&common).map_err(io(&common))?;
    match std::fs::rename(&from, &to) {
        Ok(()) => {}
        Err(error) if error.raw_os_error() == Some(libc::EXDEV) => {
            let mut copied = 0;
            if let Err(error) = copy_tree(&from, &to, &mut copied, progress) {
                // The half copy goes; the game stays whole where it was.
                let _ = std::fs::remove_dir_all(&to);
                return Err(error);
            }
            std::fs::remove_dir_all(&from).map_err(io(&from))?;
        }
        Err(error) => return Err(io(&from)(error)),
    }
    let old_manifest = manifest_path(&manifest.library, manifest.appid);
    std::fs::copy(&old_manifest, &new_manifest).map_err(io(&new_manifest))?;
    std::fs::remove_file(&old_manifest).map_err(io(&old_manifest))
}

fn copy_tree(
    from: &Path,
    to: &Path,
    copied: &mut u64,
    progress: &mut dyn FnMut(u64),
) -> Result<(), Error> {
    let meta = std::fs::symlink_metadata(from).map_err(io(from))?;
    if meta.file_type().is_symlink() {
        let target = std::fs::read_link(from).map_err(io(from))?;
        std::os::unix::fs::symlink(target, to).map_err(io(to))
    } else if meta.is_dir() {
        std::fs::create_dir(to).map_err(io(to))?;
        for entry in std::fs::read_dir(from).map_err(io(from))? {
            let entry = entry.map_err(io(from))?;
            copy_tree(&entry.path(), &to.join(entry.file_name()), copied, progress)?;
        }
        Ok(())
    } else {
        let bytes = std::fs::copy(from, to).map_err(io(to))?;
        *copied += bytes;
        progress(*copied);
        Ok(())
    }
}

/// Bytes of a folder, links not followed: what a move copies.
pub fn size(path: &Path) -> u64 {
    let Ok(meta) = std::fs::symlink_metadata(path) else {
        return 0;
    };
    if meta.is_dir() {
        std::fs::read_dir(path)
            .map(|entries| entries.flatten().map(|e| size(&e.path())).sum())
            .unwrap_or(0)
    } else {
        meta.len()
    }
}

/// Chooses the Proton version of `appid` in `config.vdf` (`None`: Steam's default), as the
/// client writes it.
pub fn choose_tool(config: &Path, appid: u32, tool: Option<&str>) -> Result<(), Error> {
    let mut doc = match std::fs::read_to_string(config) {
        Ok(text) => vdf::parse(&text).ok_or_else(|| Error::Format(config.display().to_string()))?,
        Err(error) if error.kind() == io::ErrorKind::NotFound => {
            Document::new("InstallConfigStore", Vdf::map())
        }
        Err(error) => return Err(io(config)(error)),
    };
    let mapping = doc
        .value
        .map_mut("Software")
        .map_mut("Valve")
        .map_mut("Steam")
        .map_mut("CompatToolMapping");
    let id = appid.to_string();
    match tool {
        Some(name) => {
            let entry = mapping.map_mut(&id);
            entry.set("name", Vdf::Text(name.to_owned()));
            entry.set("config", Vdf::Text(String::new()));
            entry.set("priority", Vdf::Text("250".into()));
        }
        None => mapping.remove(&id),
    }
    if let Some(parent) = config.parent() {
        std::fs::create_dir_all(parent).map_err(io(parent))?;
    }
    write_whole(config, &vdf::write(&doc))
}

/// One of Steam's settings in the account's `localconfig.vdf` that the game mode turns off, the
/// user's own value kept for the desktop. Its names were read in the client's `steamui.so`, its
/// place found by changing it in the client's settings.
pub struct Quieted {
    /// The maps that hold it in the file, under `UserLocalConfigStore`.
    parents: &'static [&'static str],
    /// Its key there.
    key: &'static str,
    /// Beside the file: the user's own value, kept while the game mode turns the setting off
    /// (empty: Steam's default).
    kept: &'static str,
    /// What it is, for the log.
    pub name: &'static str,
}

/// « When I connect or disconnect a controller: Show Toast », on by default (issue #956): the
/// Games interface says it itself (« Manettes »), and Steam's toast would show over the game,
/// drawn by its overlay.
pub const CONTROLLER_TOASTS: Quieted = Quieted {
    parents: &["system"],
    key: "ControllerConnectNotificationToast",
    kept: "sherlockos-controller-toasts",
    name: "Steam's toasts for controllers",
};

/// « Guide button focuses Steam », on by default (issue #975): the guide button opens the Quick
/// Access menu in the game mode, and Steam opened its Big Picture over the Games interface, its
/// overlay over a game, at the same press.
pub const GUIDE_BUTTON: Quieted = Quieted {
    parents: &[],
    key: "Controller_CheckGuideButton",
    kept: "sherlockos-guide-button",
    name: "Steam's guide button",
};

/// The settings the game mode turns off.
pub const QUIETED: [&Quieted; 2] = [&CONTROLLER_TOASTS, &GUIDE_BUTTON];

impl Quieted {
    fn kept(&self, config: &Path) -> PathBuf {
        config.with_file_name(self.kept)
    }

    /// Its keys from the top of the file.
    fn path(&self) -> Vec<&'static str> {
        self.parents.iter().copied().chain([self.key]).collect()
    }

    /// The map that holds it, made when missing.
    fn map<'a>(&self, doc: &'a mut Document) -> &'a mut Vdf {
        self.parents
            .iter()
            .fold(&mut doc.value, |map, parent| map.map_mut(parent))
    }
}

/// `localconfig.vdf` read whole, every map closed: a file cut short is never written back.
/// `None` without the file (no account yet: the client makes it).
fn read_whole(config: &Path) -> Result<Option<Document>, Error> {
    let text = match std::fs::read_to_string(config) {
        Ok(text) => text,
        Err(error) if error.kind() == io::ErrorKind::NotFound => return Ok(None),
        Err(error) => return Err(io(config)(error)),
    };
    let format = || Error::Format(config.display().to_string());
    if !vdf::complete(&text) {
        return Err(format());
    }
    vdf::parse(&text).map(Some).ok_or_else(format)
}

/// The game mode turns `setting` off, the user's value kept the first time, for the desktop.
/// With the client stopped: it writes the file when it stops. `true` when the file was written.
pub fn quiet(config: &Path, setting: &Quieted) -> Result<bool, Error> {
    let Some(mut doc) = read_whole(config)? else {
        return Ok(false);
    };
    let current = doc.value.text_at(&setting.path()).map(str::to_owned);
    if current.as_deref() == Some("0") {
        return Ok(false);
    }
    let kept = setting.kept(config);
    if !kept.exists() {
        std::fs::write(&kept, current.unwrap_or_default()).map_err(io(&kept))?;
    }
    setting
        .map(&mut doc)
        .set(setting.key, Vdf::Text("0".into()));
    write_whole(config, &vdf::write(&doc))?;
    Ok(true)
}

/// Outside the game mode, the user's own value of `setting` back, as the game mode found it.
/// With the client stopped. `true` when the file was written.
pub fn restore(config: &Path, setting: &Quieted) -> Result<bool, Error> {
    let kept = setting.kept(config);
    let value = match std::fs::read_to_string(&kept) {
        Ok(value) => value,
        Err(error) if error.kind() == io::ErrorKind::NotFound => return Ok(false),
        Err(error) => return Err(io(&kept)(error)),
    };
    let Some(mut doc) = read_whole(config)? else {
        std::fs::remove_file(&kept).map_err(io(&kept))?;
        return Ok(false);
    };
    let map = setting.map(&mut doc);
    match value.trim() {
        "" => map.remove(setting.key),
        value => map.set(setting.key, Vdf::Text(value.to_owned())),
    }
    write_whole(config, &vdf::write(&doc))?;
    std::fs::remove_file(&kept).map_err(io(&kept))?;
    Ok(true)
}

/// The prefix of `appid` in `library`.
pub fn prefix(library: &Path, appid: u32) -> PathBuf {
    library.join("steamapps/compatdata").join(appid.to_string())
}

/// Puts the prefix aside as `<appid>.sherlockos-<stamp>`: Proton makes a new one at the next
/// start; the old one is never removed here. Returns where it went, `None` without a prefix.
pub fn repair_prefix(library: &Path, appid: u32, stamp: &str) -> Result<Option<PathBuf>, Error> {
    let prefix = prefix(library, appid);
    if !prefix.exists() {
        return Ok(None);
    }
    let mut aside = prefix.with_file_name(format!("{appid}.sherlockos-{stamp}"));
    let mut n = 2;
    while aside.exists() {
        aside = prefix.with_file_name(format!("{appid}.sherlockos-{stamp}-{n}"));
        n += 1;
    }
    std::fs::rename(&prefix, &aside).map_err(io(&prefix))?;
    Ok(Some(aside))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn dir(tag: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!("games-ops-{tag}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(dir.join("a/steamapps/common")).unwrap();
        std::fs::create_dir_all(dir.join("b/steamapps")).unwrap();
        dir
    }

    fn installed(root: &Path) -> Manifest {
        let library = root.join("a");
        // As the client writes it once a game is installed.
        std::fs::write(
            manifest_path(&library, 620),
            "\"AppState\" { \"appid\" \"620\" \"name\" \"Portal 2\" \"StateFlags\" \"4\" \
             \"installdir\" \"Portal 2\" }",
        )
        .unwrap();
        let game = library.join("steamapps/common/Portal 2");
        std::fs::create_dir_all(game.join("bin")).unwrap();
        std::fs::write(game.join("bin/portal2"), vec![7u8; 4096]).unwrap();
        std::os::unix::fs::symlink("bin/portal2", game.join("run")).unwrap();
        let text = std::fs::read_to_string(manifest_path(&library, 620)).unwrap();
        Manifest::parse(&text, &library).unwrap()
    }

    #[test]
    fn moves_then_removes() {
        let root = dir("move");
        let manifest = installed(&root);
        assert_eq!(size(&manifest.folder()), 4096 + "bin/portal2".len() as u64);
        let mut seen = 0;
        move_to(&manifest, &root.join("b"), &mut |bytes| seen = bytes).unwrap();
        let moved = root.join("b/steamapps/common/Portal 2");
        assert!(moved.join("bin/portal2").is_file());
        assert!(!manifest.folder().exists());
        assert!(!manifest_path(&root.join("a"), 620).exists());
        let text = std::fs::read_to_string(manifest_path(&root.join("b"), 620)).unwrap();
        let manifest = Manifest::parse(&text, &root.join("b")).unwrap();
        let _ = seen;

        std::fs::create_dir_all(prefix(&root.join("b"), 620)).unwrap();
        uninstall(&manifest).unwrap();
        assert!(!moved.exists());
        assert!(!manifest_path(&root.join("b"), 620).exists());
        // The prefix stays.
        assert!(prefix(&root.join("b"), 620).is_dir());
        std::fs::remove_dir_all(&root).unwrap();
    }

    /// Issue #956: the game mode turns Steam's controller toasts off in the account's settings,
    /// the rest of the file kept, and the desktop puts the user's value back; a file cut short is
    /// left alone, and without the file there is nothing to do.
    #[test]
    fn turns_off_the_controller_toasts_then_puts_them_back() {
        let root = dir("toasts");
        let config = root.join("localconfig.vdf");
        assert!(!quiet(&config, &CONTROLLER_TOASTS).unwrap());
        assert!(!config.exists());
        // As the client writes it, the setting never changed: Steam's default.
        let file = "\"UserLocalConfigStore\"\n{\n\t\"system\"\n\t{\n\t\t\"PushToTalkKey\"\t\t\"0\"\n\t}\n\t\
                    \"Software\"\n\t{\n\t\t\"Valve\"\n\t\t{\n\t\t\t\"Steam\"\n\t\t\t{\n\t\t\t\t\"apps\"\n\t\t\t\t{\n\t\t\t\t\t\
                    \"620\"\n\t\t\t\t\t{\n\t\t\t\t\t\t\"LaunchOptions\"\t\t\"-novid\"\n\t\t\t\t\t}\n\t\t\t\t}\n\t\t\t}\n\t\t}\n\t}\n}\n";
        std::fs::write(&config, file).unwrap();
        let toasts = || {
            crate::steam::document(&config)
                .unwrap()
                .value
                .text_at(&CONTROLLER_TOASTS.path())
                .map(str::to_owned)
        };
        assert!(quiet(&config, &CONTROLLER_TOASTS).unwrap());
        assert_eq!(toasts().as_deref(), Some("0"));
        let doc = crate::steam::document(&config).unwrap();
        assert_eq!(doc.value.text_at(&["system", "PushToTalkKey"]), Some("0"));
        assert_eq!(
            doc.value
                .text_at(&["Software", "Valve", "Steam", "apps", "620", "LaunchOptions"]),
            Some("-novid")
        );
        // Already off: not written again, the user's value still kept.
        assert!(!quiet(&config, &CONTROLLER_TOASTS).unwrap());
        // The desktop: Steam's default back, the file as the client wrote it.
        assert!(restore(&config, &CONTROLLER_TOASTS).unwrap());
        assert_eq!(std::fs::read_to_string(&config).unwrap(), file);
        assert!(!restore(&config, &CONTROLLER_TOASTS).unwrap());

        // A user who turned them on himself gets his value back.
        std::fs::write(
            &config,
            file.replace(
                "\"PushToTalkKey\"",
                "\"ControllerConnectNotificationToast\"\t\t\"1\"\n\t\t\"PushToTalkKey\"",
            ),
        )
        .unwrap();
        assert!(quiet(&config, &CONTROLLER_TOASTS).unwrap());
        assert_eq!(toasts().as_deref(), Some("0"));
        assert!(restore(&config, &CONTROLLER_TOASTS).unwrap());
        assert_eq!(toasts().as_deref(), Some("1"));

        // Cut short: an error, the file unchanged.
        let cut = &file[..file.len() - 4];
        std::fs::write(&config, cut).unwrap();
        assert!(quiet(&config, &CONTROLLER_TOASTS).is_err());
        assert_eq!(std::fs::read_to_string(&config).unwrap(), cut);
        std::fs::remove_dir_all(&root).unwrap();
    }

    /// Issue #975: « Guide button focuses Steam » sits at the top of the account's settings, where
    /// the client put it when it was turned off in its settings; turned off in the game mode, then
    /// the user's value back, beside the toasts' own.
    #[test]
    fn turns_off_the_guide_button_of_steam_then_puts_it_back() {
        let root = dir("guide");
        let config = root.join("localconfig.vdf");
        let file = "\"UserLocalConfigStore\"\n{\n\t\"system\"\n\t{\n\t\t\"PushToTalkKey\"\t\t\"0\"\n\t}\n\t\
                    \"ControllerTypesUsed\"\t\t\"controller_xbox360,\"\n}\n";
        std::fs::write(&config, file).unwrap();
        for setting in QUIETED {
            assert!(quiet(&config, setting).unwrap(), "{}", setting.name);
        }
        let text = std::fs::read_to_string(&config).unwrap();
        assert!(
            text.contains("\n\t\"Controller_CheckGuideButton\"\t\t\"0\"\n}"),
            "{text}"
        );
        let doc = crate::steam::document(&config).unwrap();
        assert_eq!(doc.value.text_at(&GUIDE_BUTTON.path()), Some("0"));
        assert_eq!(doc.value.text_at(&CONTROLLER_TOASTS.path()), Some("0"));
        assert_eq!(
            doc.value.text_at(&["ControllerTypesUsed"]),
            Some("controller_xbox360,")
        );
        for setting in QUIETED {
            assert!(restore(&config, setting).unwrap(), "{}", setting.name);
        }
        assert_eq!(std::fs::read_to_string(&config).unwrap(), file);

        // A user who turned it off himself keeps it off, on the desktop too.
        let off = file.replace("\n}\n", "\n\t\"Controller_CheckGuideButton\"\t\t\"0\"\n}\n");
        std::fs::write(&config, &off).unwrap();
        assert!(!quiet(&config, &GUIDE_BUTTON).unwrap());
        assert!(!restore(&config, &GUIDE_BUTTON).unwrap());
        assert_eq!(std::fs::read_to_string(&config).unwrap(), off);
        std::fs::remove_dir_all(&root).unwrap();
    }

    #[test]
    fn chooses_a_tool_as_the_client_writes_it() {
        let root = dir("tool");
        let config = root.join("config/config.vdf");
        choose_tool(&config, 620, Some("GE-Proton9-20")).unwrap();
        choose_tool(&config, 7, Some("proton_9")).unwrap();
        assert_eq!(
            crate::proton::chosen(&config, 620).as_deref(),
            Some("GE-Proton9-20")
        );
        choose_tool(&config, 620, None).unwrap();
        assert_eq!(crate::proton::chosen(&config, 620), None);
        assert_eq!(
            crate::proton::chosen(&config, 7).as_deref(),
            Some("proton_9")
        );
        let text = std::fs::read_to_string(&config).unwrap();
        assert!(text.starts_with("\"InstallConfigStore\""));
        assert!(text.contains("\"priority\"\t\t\"250\""));
        std::fs::remove_dir_all(&root).unwrap();
    }

    #[test]
    fn puts_a_prefix_aside() {
        let root = dir("repair");
        let library = root.join("a");
        assert_eq!(repair_prefix(&library, 620, "20261204").unwrap(), None);
        std::fs::create_dir_all(prefix(&library, 620).join("pfx")).unwrap();
        let aside = repair_prefix(&library, 620, "20261204").unwrap().unwrap();
        assert!(aside.ends_with("620.sherlockos-20261204"));
        assert!(aside.join("pfx").is_dir());
        std::fs::create_dir_all(prefix(&library, 620)).unwrap();
        let again = repair_prefix(&library, 620, "20261204").unwrap().unwrap();
        assert!(again.ends_with("620.sherlockos-20261204-2"));
        std::fs::remove_dir_all(&root).unwrap();
    }
}
