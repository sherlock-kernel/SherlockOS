//! iCloud Drive in Evidence (lot IC-07): the account followed, the entries of the menu. Photos
//! iCloud (lot IC-09): read only, its own entries, nothing written there.

use std::path::PathBuf;

use iced::Task;
use sherlock_ui::texts::evidence as texts;

use super::{App, Command, Location, MenuItem, Message, Notice};
use crate::icloud::{Account, Ask, FileState, Standing};
use crate::listing::Kind;

impl App {
    /// Whether the folder shown is in iCloud Drive or Photos iCloud.
    pub(crate) fn in_icloud(&self) -> bool {
        matches!(&self.location, Location::Folder(dir) if crate::icloud::is_icloud(dir))
    }

    /// Whether the folder shown is in Photos iCloud.
    pub(crate) fn in_photos(&self) -> bool {
        matches!(&self.location, Location::Folder(dir) if crate::icloud::is_photos(dir))
    }

    /// The user's Pictures folder: where « Copier dans Images » puts photos.
    pub(crate) fn pictures(&self) -> Option<PathBuf> {
        self.config
            .faces
            .iter()
            .find(|(_, face)| *face == sherlock_ui::folder::Folder::Pictures)
            .map(|(path, _)| path.clone())
    }

    /// Whether `command` would write in the folder shown or its items: refused in Photos
    /// iCloud, which is read only, with the way out said (lot IC-09).
    pub(super) fn refused_in_photos(&mut self, command: &Command) -> bool {
        let writes = matches!(
            command,
            Command::Rename
                | Command::Duplicate
                | Command::Compress
                | Command::ExtractHere
                | Command::ExtractFolder
                | Command::Cut
                | Command::Paste
                | Command::NewFolder
                | Command::Trash
                | Command::ToggleTag(_)
        );
        if !writes || !self.in_photos() {
            return false;
        }
        self.notice = Some(Notice {
            text: texts::ICLOUD_PHOTOS_READ_ONLY.get().to_owned(),
            error: false,
        });
        true
    }

    /// Photos iCloud's menu on a selection (lot IC-09): what reads, what copies out, iCloud's
    /// entries; nothing that writes there (cut, paste, rename, duplicate, compress, tags,
    /// delete), and « Copier dans Images » after « Copier », as iCloud for Windows' download.
    pub(super) fn photos_menu(&self, items: Vec<MenuItem>) -> Vec<MenuItem> {
        let mut kept: Vec<MenuItem> = Vec::new();
        for item in items {
            let writes = match &item {
                MenuItem::Action { command, .. } => matches!(
                    command,
                    Command::Cut
                        | Command::Paste
                        | Command::Rename
                        | Command::Duplicate
                        | Command::Compress
                        | Command::ExtractHere
                        | Command::ExtractFolder
                        | Command::Trash
                ),
                MenuItem::Disabled(label) => *label == texts::PASTE.get(),
                MenuItem::Tags(_) => true,
                _ => false,
            };
            if writes {
                continue;
            }
            let copy = matches!(
                &item,
                MenuItem::Action {
                    command: Command::Copy,
                    ..
                }
            );
            kept.push(item);
            if copy && self.pictures().is_some() {
                kept.push(MenuItem::action(
                    texts::ICLOUD_PHOTOS_COPY_TO_PICTURES.get(),
                    None,
                    Command::CopyToPictures,
                ));
            }
        }
        tidy(kept)
    }

    /// The selection copied into the Pictures folder, through the transfers' queue.
    pub(super) fn copy_to_pictures(&mut self, paths: Vec<PathBuf>) -> Task<Message> {
        match self.pictures() {
            Some(pictures) if !paths.is_empty() => {
                self.bring(pictures, crate::dnd::Action::Copy, paths, false)
            }
            _ => Task::none(),
        }
    }

    /// The account changed: its section and its banner follow, and the folder shown is read
    /// again when iCloud Drive comes or goes under it.
    pub(super) fn icloud_changed(&mut self, account: Account) -> Task<Message> {
        let before = self.icloud;
        self.icloud = account;
        if before.standing == account.standing || !self.in_icloud() {
            return Task::none();
        }
        // Signed out: the mount is gone, and the card takes the listing's place.
        if self.icloud_card_shown() {
            self.all.clear();
            self.refilter();
        } else {
            self.folder_changed = true;
        }
        Task::none()
    }

    /// The entries of the selection in iCloud Drive, as the Finder has them: « Télécharger
    /// maintenant » while one is in iCloud only, « Conserver le téléchargement » ticked
    /// when all are kept, « Libérer de l'espace » while one is downloaded. A folder may hold
    /// both: all three are offered for it.
    pub(super) fn icloud_items(&self) -> Vec<MenuItem> {
        if !self.in_icloud() || self.selection.is_empty() {
            return Vec::new();
        }
        let selected: Vec<_> = self
            .selection
            .iter()
            .filter_map(|i| self.entries.get(i))
            .collect();
        let folder = selected.iter().any(|e| e.kind == Kind::Folder);
        let state = |e: &&crate::listing::Entry| e.cloud.unwrap_or(FileState::Local);
        let in_cloud = folder || selected.iter().map(state).any(|s| !s.present());
        let here = folder || selected.iter().map(state).any(FileState::present);
        let kept = selected.iter().map(state).all(|s| s == FileState::Kept);
        // Apple out of reach: nothing can be downloaded now.
        let reachable = self.icloud.standing == Standing::Ready;
        let download = match in_cloud && reachable {
            true => MenuItem::action(
                texts::ICLOUD_DOWNLOAD.get(),
                None,
                Command::ICloud(Ask::Download),
            ),
            false => MenuItem::Disabled(texts::ICLOUD_DOWNLOAD.get()),
        };
        let free_up = match here {
            true => MenuItem::action(
                texts::ICLOUD_FREE_UP.get(),
                None,
                Command::ICloud(Ask::FreeUp),
            ),
            false => MenuItem::Disabled(texts::ICLOUD_FREE_UP.get()),
        };
        // Photos iCloud keeps nothing by choice: it is a view of the library.
        if self.in_photos() {
            return vec![download, free_up];
        }
        vec![
            download,
            MenuItem::Action {
                label: texts::ICLOUD_KEEP.get(),
                keys: None,
                command: Command::ICloud(Ask::Keep(!kept)),
                danger: false,
                checked: kept,
            },
            free_up,
        ]
    }
}

/// The menu without a separator first, last or after another.
fn tidy(items: Vec<MenuItem>) -> Vec<MenuItem> {
    let mut tidied: Vec<MenuItem> = Vec::with_capacity(items.len());
    for item in items {
        let separator = matches!(item, MenuItem::Separator);
        if separator
            && tidied
                .last()
                .is_none_or(|i| matches!(i, MenuItem::Separator))
        {
            continue;
        }
        tidied.push(item);
    }
    if tidied
        .last()
        .is_some_and(|i| matches!(i, MenuItem::Separator))
    {
        tidied.pop();
    }
    tidied
}
