//! « Toujours autorisées » on the Sherlock page (lot A-59): the actions Sherlock runs without
//! asking, each chosen with « Toujours autoriser » in the compositor's consent window
//! (`desktop_config::consent`), and each taken back with « Retirer »: he asks for it again. The
//! file is read when the page opens and changed as it is when written, off the interface
//! thread: a tool allowed meanwhile stays.

use std::path::PathBuf;

use desktop_config::consent::Allowed as File;
use iced::Task;

use crate::app::Message;

/// What the card shows.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Allowed {
    /// The file, `None` without a home folder.
    pub path: Option<PathBuf>,
    /// Its tools once read.
    pub tools: Option<Vec<String>>,
    /// The last read or change failed.
    pub problem: bool,
}

/// A change of the card.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Change {
    Read(Result<Vec<String>, String>),
    Revoke(String),
    Written(Result<Vec<String>, String>),
}

fn allowed(change: Change) -> Message {
    Message::Allowed(change)
}

impl Allowed {
    pub fn at(path: Option<PathBuf>) -> Self {
        Self {
            path,
            ..Self::default()
        }
    }

    /// Reads the tools again, off the interface thread.
    pub fn read(&self) -> Task<Message> {
        let Some(path) = self.path.clone() else {
            return Task::none();
        };
        Task::perform(
            async move {
                File::read(&path)
                    .map(|file| file.tools().to_vec())
                    .map_err(|e| e.to_string())
            },
            |read| allowed(Change::Read(read)),
        )
    }

    pub fn update(&mut self, change: Change) -> Task<Message> {
        match change {
            Change::Read(read) | Change::Written(read) => {
                self.problem = read.is_err();
                self.tools = Some(read.unwrap_or_default());
                Task::none()
            }
            Change::Revoke(tool) => {
                let Some(path) = self.path.clone() else {
                    return Task::none();
                };
                Task::perform(
                    async move {
                        let mut file = File::read(&path).map_err(|e| e.to_string())?;
                        file.revoke(&tool);
                        file.write(&path).map_err(|e| e.to_string())?;
                        Ok(file.tools().to_vec())
                    },
                    |written| allowed(Change::Written(written)),
                )
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_tool_taken_back_is_gone_from_the_file_and_the_others_stay() {
        let dir = std::env::temp_dir().join(format!("cr-allowed-{}", std::process::id()));
        let path = dir.join(desktop_config::consent::FILE);
        let mut file = File::default();
        file.allow("create_reminder", "action");
        file.allow("mcp__github__create_issue", "action");
        file.write(&path).unwrap();
        let mut card = Allowed::at(Some(path.clone()));
        // What the tasks do, run here.
        let mut read = File::read(&path).unwrap();
        let _ = card.update(Change::Read(Ok(read.tools().to_vec())));
        assert_eq!(card.tools.as_ref().map(Vec::len), Some(2));
        read.revoke("create_reminder");
        read.write(&path).unwrap();
        let _ = card.update(Change::Written(Ok(read.tools().to_vec())));
        assert_eq!(
            card.tools.as_deref(),
            Some(&["mcp__github__create_issue".to_owned()][..])
        );
        assert!(
            !File::read(&path)
                .unwrap()
                .allows("create_reminder", "action")
        );
        let _ = card.update(Change::Written(Err("disk full".into())));
        assert!(card.problem);
        let _ = std::fs::remove_dir_all(&dir);
    }
}
