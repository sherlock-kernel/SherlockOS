//! « Propriétés » (lot E-29): a sheet over the window with an item's kind, size, place, dates
//! and owner, and who may read, write and run it, changed at once. A folder's size is counted
//! off the interface thread and stops when the sheet closes.

use std::path::PathBuf;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};

use iced::Task;

use super::{App, Message};
use crate::properties::{self, Access, Info, Who};

/// The open sheet.
#[derive(Debug, Clone)]
pub struct Properties {
    pub info: Info,
    /// The item's kind, as the listing says it.
    pub kind: String,
    /// A folder's size and items, once counted.
    pub counted: Option<(u64, usize)>,
    /// Set when the sheet closes: the count stops.
    pub stop: Arc<AtomicBool>,
    /// Why the last change was refused.
    pub error: Option<String>,
}

impl App {
    /// Opens the sheet on the item selected.
    pub(super) fn open_properties(&mut self) -> Task<Message> {
        let Some(entry) = self.selection.focus().and_then(|i| self.entries.get(i)) else {
            return Task::none();
        };
        let info = match properties::read(&entry.path) {
            Ok(info) => info,
            Err(error) => {
                self.notice = Some(super::Notice {
                    text: crate::ops::Error::Io(error).to_string(),
                    error: true,
                });
                return Task::none();
            }
        };
        let stop = Arc::new(AtomicBool::new(false));
        let count = info.is_dir.then(|| {
            let (path, stop) = (info.path.clone(), stop.clone());
            Task::perform(
                async move {
                    let counted = properties::folder_size(&path, &stop);
                    (path, counted)
                },
                |(path, counted)| Message::PropertiesCounted(path, counted),
            )
        });
        self.properties = Some(Properties {
            kind: entry.labels.kind.clone(),
            info,
            counted: None,
            stop,
            error: None,
        });
        count.unwrap_or_else(Task::none)
    }

    pub(super) fn close_properties(&mut self) {
        if let Some(sheet) = self.properties.take() {
            sheet.stop.store(true, Ordering::Relaxed);
        }
    }

    pub(super) fn properties_counted(&mut self, path: PathBuf, counted: (u64, usize)) {
        if let Some(sheet) = &mut self.properties
            && sheet.info.path == path
        {
            sheet.counted = Some(counted);
        }
    }

    /// Who may do what, chosen in the sheet.
    pub(super) fn set_access(&mut self, who: Who, access: Access) {
        if let Some(sheet) = &self.properties {
            let mode = properties::with_access(sheet.info.mode, who, access, sheet.info.is_dir);
            self.apply_mode(mode);
        }
    }

    pub(super) fn set_executable(&mut self, on: bool) {
        if let Some(sheet) = &self.properties {
            let mode = properties::with_executable(sheet.info.mode, on);
            self.apply_mode(mode);
        }
    }

    /// One `chmod`, at once: the sheet shows what the disk now says.
    fn apply_mode(&mut self, mode: u32) {
        let Some(sheet) = &mut self.properties else {
            return;
        };
        tracing::info!(mode = format!("{mode:o}"), "permissions changed");
        match properties::set_mode(&sheet.info.path, mode) {
            Ok(()) => {
                sheet.error = None;
                if let Ok(info) = properties::read(&sheet.info.path) {
                    sheet.info = info;
                }
            }
            Err(error) => sheet.error = Some(crate::ops::Error::Io(error).to_string()),
        }
    }
}
