//! What the desktop does to its files (lot DK-02): rename, the trash, paste, new folders and
//! documents, undo. Evidence's operations (`evidence::ops`, `trash`, `undo`), run off the
//! interface thread; nothing is ever deleted for good. No iced here: tested on folders.

use std::ffi::{OsStr, OsString};
use std::path::{Path, PathBuf};

use evidence::ops;
use evidence::transfer::Mode;
use evidence::trash::Trash;
use evidence::undo::Step;
use sherlock_ui::desktop::text as t;

/// Most templates the « Nouveau document » submenu lists.
pub const TEMPLATES_MAX: usize = 12;

/// What an operation did: the step that undoes it, the items to select, what to say.
#[derive(Debug, Clone, PartialEq)]
pub struct Done {
    pub step: Option<Step>,
    pub select: Vec<PathBuf>,
    /// Said in a toast with « Annuler »; nothing for a rename or a creation, which show.
    pub said: Option<String>,
    /// A rename: the place of the old name goes to the new one.
    pub renamed: Option<(OsString, OsString)>,
    /// The new item is renamed at once (« Nouveau dossier »).
    pub rename_now: bool,
}

impl Done {
    fn new(step: Step, select: Vec<PathBuf>) -> Self {
        Self {
            step: Some(step),
            select,
            said: None,
            renamed: None,
            rename_now: false,
        }
    }
}

/// The error of an operation, as the user reads it.
pub fn reason(error: &ops::Error) -> String {
    t::failed(&error.to_string())
}

fn name_of(path: &Path) -> String {
    path.file_name()
        .map(|n| n.to_string_lossy().into_owned())
        .unwrap_or_default()
}

/// Renames `path` to `name`, in its folder.
pub fn rename(path: &Path, name: &str) -> Result<Done, String> {
    let renamed = ops::rename(path, name).map_err(|e| reason(&e))?;
    if renamed == path {
        return Ok(Done {
            step: None,
            select: vec![renamed],
            said: None,
            renamed: None,
            rename_now: false,
        });
    }
    let old = path.file_name().map(OsStr::to_owned).unwrap_or_default();
    let new = renamed.file_name().map(OsStr::to_owned).unwrap_or_default();
    Ok(Done {
        renamed: Some((old, new)),
        ..Done::new(
            Step::Renamed {
                from: path.to_path_buf(),
                to: renamed.clone(),
            },
            vec![renamed],
        )
    })
}

/// Puts `paths` in the trash; never deletes them for good, even where there is no trash.
pub fn trash(trash: Option<&Trash>, paths: &[PathBuf]) -> Result<Done, String> {
    let trash = trash.ok_or_else(|| t::NO_TRASH.get().to_owned())?;
    let mut ids = Vec::new();
    for path in paths {
        match trash.put(path) {
            Ok(id) => ids.push(id),
            Err(error) => {
                // What went already stays undoable: the step is kept with the error said.
                if ids.is_empty() {
                    return Err(reason(&error));
                }
                tracing::warn!(%error, ?path, "not put in the trash");
                break;
            }
        }
    }
    let count = ids.len();
    let first = paths.first().map(|p| name_of(p)).unwrap_or_default();
    Ok(Done {
        said: Some(t::trashed(count, &first)),
        ..Done::new(Step::Trashed(ids), Vec::new())
    })
}

/// Pastes `paths` into `dest`: copied, or moved when they were cut. A name already taken keeps
/// both, « nom (copie) », as Evidence's « Garder les deux ».
pub fn paste(mode: Mode, paths: &[PathBuf], dest: &Path) -> Result<Done, String> {
    let first = paths.first().map(|p| name_of(p)).unwrap_or_default();
    match mode {
        Mode::Copy => {
            let report = ops::copy_into(paths, dest).map_err(|e| reason(&e))?;
            let count = report.paths.len();
            Ok(Done {
                said: Some(t::copied(count, &first)),
                ..Done::new(Step::Made(report.paths.clone()), report.paths)
            })
        }
        Mode::Cut => {
            let report = move_all(paths, dest)?;
            let count = report.moved.len();
            Ok(Done {
                said: (count > 0).then(|| t::moved(count, &first)),
                ..Done::new(evidence::undo::moved(&report), report.paths)
            })
        }
    }
}

/// Moves `paths` into `dest`, a name already taken keeping both. One already there stays.
fn move_all(paths: &[PathBuf], dest: &Path) -> Result<ops::Report, String> {
    let mut report = ops::Report::default();
    for source in paths {
        if source.parent() == Some(dest) {
            report.paths.push(source.clone());
            continue;
        }
        let is_dir = std::fs::symlink_metadata(source)
            .map_err(|e| reason(&e.into()))?
            .is_dir();
        let name = source
            .file_name()
            .ok_or_else(|| reason(&ops::Error::Io(std::io::ErrorKind::InvalidInput.into())))?;
        let target = dest.join(ops::free_name(dest, name, is_dir));
        ops::move_path(source, &target, &mut report).map_err(|e| reason(&e))?;
        report.moved.push((source.clone(), target.clone()));
        report.paths.push(target);
    }
    Ok(report)
}

/// What a drop does with its files (lot DK-03).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Bring {
    Copy,
    Move,
    /// Symbolic links to them: Alt, or Ctrl+Shift, held.
    Link,
}

impl From<evidence::dnd::Action> for Bring {
    fn from(action: evidence::dnd::Action) -> Self {
        match action {
            evidence::dnd::Action::Copy => Self::Copy,
            evidence::dnd::Action::Move => Self::Move,
            evidence::dnd::Action::Link => Self::Link,
        }
    }
}

/// The disk an item is on.
fn device(path: &Path) -> Option<u64> {
    use std::os::unix::fs::MetadataExt;
    std::fs::symlink_metadata(path).ok().map(|m| m.dev())
}

/// Files dropped on the desktop or on one of its folders, `dest`: copied, moved, or linked.
/// A move from another disk is a copy, as on macOS, unless `forced` (Shift held). A folder is
/// never put inside itself. Said in a toast when they went into a folder, `into` being its
/// name; dropped on the desktop, they show where they land.
pub fn bring(
    bring: Bring,
    paths: &[PathBuf],
    dest: &Path,
    forced: bool,
    into: Option<&str>,
) -> Result<Done, String> {
    let paths: Vec<PathBuf> = paths
        .iter()
        .filter(|p| !dest.starts_with(p))
        .cloned()
        .collect();
    let first = paths.first().map(|p| name_of(p)).unwrap_or_default();
    let elsewhere =
        device(dest).is_some_and(|disk| paths.iter().any(|p| device(p).is_some_and(|d| d != disk)));
    let bring = match bring {
        Bring::Move if elsewhere && !forced => Bring::Copy,
        other => other,
    };
    let (step, made, count) = match bring {
        Bring::Copy => {
            let report = ops::copy_into(&paths, dest).map_err(|e| reason(&e))?;
            let count = report.paths.len();
            (Step::Made(report.paths.clone()), report.paths, count)
        }
        Bring::Link => {
            let report = ops::link_into(&paths, dest).map_err(|e| reason(&e))?;
            let count = report.paths.len();
            (Step::Made(report.paths.clone()), report.paths, count)
        }
        Bring::Move => {
            let report = move_all(&paths, dest)?;
            let count = report.moved.len();
            (evidence::undo::moved(&report), report.paths, count)
        }
    };
    let said = into.filter(|_| count > 0).map(|folder| match bring {
        Bring::Copy => t::copied_into(count, &first, folder),
        Bring::Move => t::moved_into(count, &first, folder),
        Bring::Link => t::linked_into(count, &first, folder),
    });
    let select = match into {
        // Gone into the folder: nothing to select on the desktop.
        Some(_) => Vec::new(),
        None => made,
    };
    Ok(Done {
        said,
        // Nothing moved (already there): nothing to undo.
        step: (count > 0).then_some(step),
        ..Done::new(Step::Made(Vec::new()), select)
    })
}

/// « Nouveau dossier », renamed at once.
pub fn new_folder(dir: &Path) -> Result<Done, String> {
    let path = ops::new_folder(dir).map_err(|e| reason(&e))?;
    Ok(Done {
        rename_now: true,
        ..Done::new(Step::Made(vec![path.clone()]), vec![path])
    })
}

/// « Document texte »: « Nouveau document.txt », empty, renamed at once.
pub fn new_text(dir: &Path) -> Result<Done, String> {
    for n in 1..1000 {
        let path = dir.join(format!("{}.txt", t::new_document_name(n)));
        match std::fs::File::options()
            .write(true)
            .create_new(true)
            .open(&path)
        {
            Ok(_) => {
                return Ok(Done {
                    rename_now: true,
                    ..Done::new(Step::Made(vec![path.clone()]), vec![path])
                });
            }
            Err(error) if error.kind() == std::io::ErrorKind::AlreadyExists => {}
            Err(error) => return Err(reason(&error.into())),
        }
    }
    Err(reason(&ops::Error::InvalidName))
}

/// A document from the template `template`, under its name (« nom (copie) » when taken),
/// renamed at once.
pub fn new_from_template(template: &Path, dir: &Path) -> Result<Done, String> {
    let report = ops::copy_into(std::slice::from_ref(&template.to_path_buf()), dir)
        .map_err(|e| reason(&e))?;
    Ok(Done {
        rename_now: true,
        ..Done::new(Step::Made(report.paths.clone()), report.paths)
    })
}

/// The templates of the templates folder (`XDG_TEMPLATES_DIR`), files only, by name, at most
/// `TEMPLATES_MAX`.
pub fn templates(dir: Option<&Path>) -> Vec<PathBuf> {
    let Some(dir) = dir else {
        return Vec::new();
    };
    let Ok(read) = std::fs::read_dir(dir) else {
        return Vec::new();
    };
    let mut found: Vec<PathBuf> = read
        .filter_map(Result::ok)
        .filter(|e| e.file_type().is_ok_and(|t| t.is_file()))
        .map(|e| e.path())
        .filter(|p| !name_of(p).starts_with('.'))
        .collect();
    found.sort();
    found.truncate(TEMPLATES_MAX);
    found
}

/// The name of a template as its menu shows it: without its extension.
pub fn template_label(path: &Path) -> String {
    path.file_stem()
        .map(|s| s.to_string_lossy().into_owned())
        .unwrap_or_default()
}

/// Undoes `step`: the step that redoes it, and what to select.
pub fn undo(step: &Step, trash: Option<&Trash>) -> Result<(Step, Vec<PathBuf>), String> {
    let back = step.undo(trash).map_err(|e| reason(&e))?;
    let shown = back.shown();
    Ok((back, shown))
}

#[cfg(test)]
mod tests {
    use super::*;

    struct Dir(PathBuf);

    impl Dir {
        fn new(name: &str) -> Self {
            let path =
                std::env::temp_dir().join(format!("desktop-actions-{name}-{}", std::process::id()));
            let _ = std::fs::remove_dir_all(&path);
            std::fs::create_dir_all(&path).unwrap();
            Self(path)
        }
    }

    impl Drop for Dir {
        fn drop(&mut self) {
            let _ = std::fs::remove_dir_all(&self.0);
        }
    }

    #[test]
    fn a_rename_says_the_names_for_the_places_and_undoes() {
        let dir = Dir::new("rename");
        let a = dir.0.join("a.txt");
        std::fs::write(&a, "a").unwrap();
        let done = rename(&a, "b.txt").unwrap();
        let b = dir.0.join("b.txt");
        assert_eq!(done.select, std::slice::from_ref(&b));
        assert_eq!(
            done.renamed,
            Some((OsString::from("a.txt"), OsString::from("b.txt")))
        );
        let (_, shown) = undo(done.step.as_ref().unwrap(), None).unwrap();
        assert_eq!(shown, std::slice::from_ref(&a));
        assert!(a.exists());
        // A name taken is refused, nothing replaced.
        std::fs::write(&b, "b").unwrap();
        assert!(rename(&a, "b.txt").is_err());
        assert_eq!(std::fs::read_to_string(&b).unwrap(), "b");
    }

    #[test]
    fn the_trash_takes_the_items_and_gives_them_back() {
        let dir = Dir::new("trash");
        let bin = Trash::at(&dir.0.join("Trash"));
        let desk = dir.0.join("Bureau");
        std::fs::create_dir_all(&desk).unwrap();
        let a = desk.join("notes.txt");
        std::fs::write(&a, "a").unwrap();
        let done = trash(Some(&bin), std::slice::from_ref(&a)).unwrap();
        assert!(!a.exists());
        assert!(done.said.unwrap().contains("notes.txt"));
        undo(done.step.as_ref().unwrap(), Some(&bin)).unwrap();
        assert!(a.exists());
        // Without a trash, nothing is deleted.
        assert!(trash(None, std::slice::from_ref(&a)).is_err());
        assert!(a.exists());
    }

    #[test]
    fn a_paste_keeps_both_names_and_a_cut_moves() {
        let dir = Dir::new("paste");
        let (from, desk) = (dir.0.join("Documents"), dir.0.join("Bureau"));
        std::fs::create_dir_all(&from).unwrap();
        std::fs::create_dir_all(&desk).unwrap();
        let a = from.join("a.txt");
        std::fs::write(&a, "a").unwrap();
        std::fs::write(desk.join("a.txt"), "taken").unwrap();
        let done = paste(Mode::Copy, std::slice::from_ref(&a), &desk).unwrap();
        assert_eq!(done.select.len(), 1);
        assert_ne!(done.select[0], desk.join("a.txt"));
        assert!(a.exists());
        let done = paste(Mode::Cut, std::slice::from_ref(&a), &desk).unwrap();
        assert!(!a.exists());
        assert_eq!(
            std::fs::read_to_string(desk.join("a.txt")).unwrap(),
            "taken"
        );
        undo(done.step.as_ref().unwrap(), None).unwrap();
        assert!(a.exists());
    }

    #[test]
    fn new_items_take_the_next_free_name() {
        let dir = Dir::new("new");
        let one = new_text(&dir.0).unwrap();
        let two = new_text(&dir.0).unwrap();
        assert!(one.rename_now);
        assert_ne!(one.select, two.select);
        let folder = new_folder(&dir.0).unwrap();
        assert!(folder.select[0].is_dir());
        let models = dir.0.join("Modèles");
        std::fs::create_dir_all(&models).unwrap();
        std::fs::write(models.join("Lettre.odt"), "l").unwrap();
        std::fs::write(models.join(".cachée"), "x").unwrap();
        let found = templates(Some(&models));
        assert_eq!(found, [models.join("Lettre.odt")]);
        assert_eq!(template_label(&found[0]), "Lettre");
        let made = new_from_template(&found[0], &dir.0).unwrap();
        assert_eq!(made.select, [dir.0.join("Lettre.odt")]);
    }
}
