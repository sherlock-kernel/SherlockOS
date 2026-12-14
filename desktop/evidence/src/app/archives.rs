//! Archives on the side of the application (lot E-28): « Extraire ici », « Extraire dans un
//! dossier » and « Compresser » in the menu, the preview's « Extraire » button, a double click
//! on an archive no other application opens, and the sheet that asks an archive's password.
//! The work is `crate::archive`'s, off the interface thread, with the status bar's progress and
//! « Arrêter »; Ctrl+Z puts what was made in the trash.

use std::path::PathBuf;
use std::sync::Arc;

use iced::Task;
use iced::widget::operation;
use sherlock_ui::texts::evidence as texts;

use super::{App, Message, Notice, Recorded};
use crate::undo::Step;

/// The sheet that asks an archive's password.
#[derive(Debug, Clone)]
pub struct AskPassword {
    pub archive: PathBuf,
    pub into_folder: bool,
    pub password: String,
    /// The last one given was wrong.
    pub wrong: bool,
}

/// The id of the password's field.
pub const PASSWORD_FIELD: &str = "archive-password";

/// What an extraction or a compression gave: what was made, or why not (`Some(wrong)`: a
/// password is wanted).
pub type Made = Result<PathBuf, (Option<bool>, String)>;

impl App {
    /// The archives among the selected items, when they all are.
    pub(crate) fn selected_archives(&self) -> Vec<PathBuf> {
        let selected = self.selected_paths();
        if !selected.is_empty() && selected.iter().all(|p| crate::archive::is_archive(p)) {
            selected
        } else {
            Vec::new()
        }
    }

    /// Extracts each archive selected beside itself.
    pub(super) fn extract_selected(&mut self, into_folder: bool) -> Task<Message> {
        let tasks: Vec<_> = self
            .selected_archives()
            .into_iter()
            .map(|archive| self.extract(archive, into_folder, None))
            .collect();
        Task::batch(tasks)
    }

    /// Extracts `archive` beside itself, off the interface thread.
    pub(super) fn extract(
        &mut self,
        archive: PathBuf,
        into_folder: bool,
        password: Option<String>,
    ) -> Task<Message> {
        let Some(dest) = archive.parent().map(PathBuf::from) else {
            return Task::none();
        };
        let progress = Arc::new(crate::transfer_job::Progress::default());
        self.progress = Some(progress.clone());
        self.busy += 1;
        let name = archive
            .file_name()
            .map(|n| crate::pathbar::visible(&n.to_string_lossy()).into_owned())
            .unwrap_or_default();
        self.notice = Some(Notice {
            text: texts::extracting(&name),
            error: false,
        });
        tracing::info!(archive = %archive.display(), into_folder, "extraction");
        let from = archive.clone();
        Task::perform(
            async move {
                crate::archive::extract(&from, &dest, into_folder, password.as_deref(), progress)
                    .map_err(|error| {
                        let wanted = match error {
                            crate::archive::Error::Password { wrong } => Some(wrong),
                            _ => None,
                        };
                        (wanted, error.to_string())
                    })
            },
            move |made| Message::Extracted(archive.clone(), into_folder, made),
        )
    }

    /// Makes a zip of the selection in the folder shown.
    pub(super) fn compress_selected(&mut self) -> Task<Message> {
        let selected = self.selected_paths();
        let Some(dest) = self.current_dir() else {
            return Task::none();
        };
        if selected.is_empty() || selected.iter().any(|p| p.parent() != Some(dest.as_path())) {
            return Task::none();
        }
        let progress = Arc::new(crate::transfer_job::Progress::default());
        self.progress = Some(progress.clone());
        self.busy += 1;
        self.notice = Some(Notice {
            text: texts::compressing(selected.len()),
            error: false,
        });
        Task::perform(
            async move {
                crate::archive::compress(&selected, &dest, progress)
                    .map_err(|error| (None, error.to_string()))
            },
            Message::Compressed,
        )
    }

    /// An extraction or a compression is over.
    pub(super) fn archive_done(
        &mut self,
        made: Made,
        archive: Option<(PathBuf, bool)>,
    ) -> Task<Message> {
        match made {
            Ok(path) => self.handle(Message::Stepped(
                Ok((texts::DONE.get().to_owned(), vec![path.clone()])),
                Some(Step::Made(vec![path])),
                Recorded::Done,
            )),
            Err((Some(wrong), _)) => {
                let Some((archive, into_folder)) = archive else {
                    return Task::none();
                };
                tracing::info!(wrong, "the archive asks for its password");
                self.ask_password = Some(AskPassword {
                    archive,
                    into_folder,
                    password: String::new(),
                    wrong,
                });
                let done = self.handle(Message::Done(Ok((String::new(), Vec::new()))));
                Task::batch([done, operation::focus(PASSWORD_FIELD)])
            }
            Err((None, text)) => self.handle(Message::Done(Err(text))),
        }
    }

    /// The password sheet's field, its « Extraire » and its « Annuler ».
    pub(super) fn password_input(&mut self, text: String) {
        if let Some(ask) = &mut self.ask_password {
            ask.password = text;
        }
    }

    pub(super) fn password_submit(&mut self) -> Task<Message> {
        let Some(ask) = self.ask_password.take() else {
            return Task::none();
        };
        self.extract(ask.archive, ask.into_folder, Some(ask.password))
    }
}
