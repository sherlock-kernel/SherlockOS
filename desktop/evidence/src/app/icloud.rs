//! iCloud Drive in Evidence (lot IC-07): the account followed, the entries of the menu.

use iced::Task;
use sherlock_ui::texts::evidence as texts;

use super::{App, Command, Location, MenuItem, Message};
use crate::icloud::{Account, Ask, FileState, Standing};
use crate::listing::Kind;

impl App {
    /// Whether the folder shown is in iCloud Drive.
    pub(crate) fn in_icloud(&self) -> bool {
        matches!(&self.location, Location::Folder(dir) if crate::icloud::is_icloud(dir))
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
