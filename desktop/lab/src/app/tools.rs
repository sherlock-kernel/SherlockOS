//! « Outils » (lot L-13): a project chosen (the one made last, or through the folder chooser),
//! its tools read in a task, a version pinned, and the missing one installed while its output
//! shows. One install at a time; « Annuler » stops it.

use std::collections::VecDeque;
use std::path::PathBuf;

use iced::{Subscription, Task};
use sherlock_ui::lab::text as t;

use super::{App, Message};
use crate::tools::install::{self, End, Event, Job};
use crate::tools::{self, Env, PinFailure, Pinned, Report, Tool};

/// The section's state.
#[derive(Debug)]
pub struct Tools {
    pub env: Env,
    /// The project shown, and what was read of it.
    pub folder: Option<PathBuf>,
    pub report: Option<Report>,
    /// The folder chooser is open; it did not open.
    pub choosing: bool,
    pub chooser_failed: bool,
    /// The version typed for a tool, while its form is open; why the last pin was not written.
    pub editing: Option<(Tool, String)>,
    pub pin_failed: Option<(Tool, PinFailure)>,
    /// The install under way or the last one.
    pub run: Option<Run>,
    runs: u64,
}

/// An install: what it installs, its last lines, how it ended.
#[derive(Debug)]
pub struct Run {
    pub tool: Tool,
    pub version: String,
    pub job: Job,
    pub lines: VecDeque<String>,
    pub end: Option<End>,
}

impl Tools {
    pub fn new() -> Self {
        Self {
            env: Env::from_env(),
            folder: None,
            report: None,
            choosing: false,
            chooser_failed: false,
            editing: None,
            pin_failed: None,
            run: None,
            runs: 0,
        }
    }

    /// An install runs: the project and the pins wait for it.
    pub fn running(&self) -> bool {
        self.run.as_ref().is_some_and(|r| r.end.is_none())
    }

    /// The install under way, as a subscription: dropped, it stops the command.
    pub fn subscription(&self) -> Subscription<Message> {
        match self.run.as_ref().filter(|r| r.end.is_none()) {
            Some(run) => {
                Subscription::run_with(run.job.clone(), install::run).map(Message::Installing)
            }
            None => Subscription::none(),
        }
    }
}

impl Default for Tools {
    fn default() -> Self {
        Self::new()
    }
}

impl App {
    pub(super) fn update_tools(&mut self, message: Message) -> Task<Message> {
        let tools = &mut self.tools;
        match message {
            Message::ChooseProject if !tools.choosing && !tools.running() => {
                tools.choosing = true;
                tools.chooser_failed = false;
                let start = tools
                    .folder
                    .clone()
                    .unwrap_or_else(|| self.projects.home.clone());
                let title = t::CHOOSE_PROJECT_TITLE.get().to_owned();
                return Task::perform(crate::chooser::folder(title, start), Message::ProjectChosen);
            }
            Message::ProjectChosen(chosen) => {
                tools.choosing = false;
                match chosen {
                    Ok(Some(folder)) if !tools.running() => return self.read_tools(folder),
                    Ok(_) => {}
                    Err(error) => {
                        tracing::warn!(%error, "the folder chooser did not open");
                        tools.chooser_failed = true;
                    }
                }
            }
            Message::ToolsRead(report) => {
                if tools.folder.as_ref() == Some(&report.folder) {
                    tools.report = Some(*report);
                }
            }
            Message::EditPin(tool) if !tools.running() => {
                let current = tools.report.as_ref().and_then(|r| {
                    r.rows
                        .iter()
                        .find(|row| row.tool == tool)
                        .and_then(|row| match &row.pinned {
                            Pinned::Version { version, .. } => Some(version.clone()),
                            _ => None,
                        })
                });
                let version = current.unwrap_or_else(|| tool.suggested().to_owned());
                tools.editing = Some((tool, version));
                tools.pin_failed = None;
            }
            Message::PinVersion(version) => {
                if let Some((_, typed)) = tools.editing.as_mut() {
                    *typed = version.chars().take(tools::MAX_VERSION + 1).collect();
                }
            }
            Message::CancelPin => tools.editing = None,
            Message::SetPin => {
                let (Some((tool, version)), Some(folder)) =
                    (tools.editing.clone(), tools.folder.clone())
                else {
                    return Task::none();
                };
                if tools.running() || !tools::valid_version(&version) {
                    return Task::none();
                }
                // A few lines of a small file: written here, as the click's answer.
                match tools::pin(&folder, tool, &version) {
                    Ok(_) => {
                        tools.editing = None;
                        tools.pin_failed = None;
                    }
                    Err(failure) => tools.pin_failed = Some((tool, failure)),
                }
                return self.read_tools(folder);
            }
            Message::Install(tool) if !tools.running() => {
                let Some(report) = &tools.report else {
                    return Task::none();
                };
                let Some(Pinned::Version { version, .. }) = report
                    .rows
                    .iter()
                    .find(|r| r.tool == tool)
                    .map(|r| &r.pinned)
                else {
                    return Task::none();
                };
                tools.runs += 1;
                let Some(job) =
                    Job::new(tools.runs, &tools.env, tool, version, report.folder.clone())
                else {
                    return Task::none();
                };
                tools.run = Some(Run {
                    tool,
                    version: version.clone(),
                    job,
                    lines: VecDeque::new(),
                    end: None,
                });
            }
            Message::Installing(event) => {
                let Some(run) = tools.run.as_mut().filter(|r| r.end.is_none()) else {
                    return Task::none();
                };
                match event {
                    Event::Line(line) => {
                        if run.lines.len() == sherlock_ui::lab::INSTALL_TAIL {
                            run.lines.pop_front();
                        }
                        run.lines.push_back(line);
                    }
                    Event::Ended(end) => {
                        run.end = Some(end);
                        let folder = run.job.folder.clone();
                        return self.read_tools(folder);
                    }
                }
            }
            Message::CancelInstall => {
                if let Some(run) = tools.run.as_mut().filter(|r| r.end.is_none()) {
                    run.end = Some(End::Cancelled);
                }
            }
            Message::CloseInstall if !tools.running() => tools.run = None,
            _ => {}
        }
        Task::none()
    }

    /// The section opened: the project made last when none was chosen, read again.
    pub(super) fn open_tools(&mut self) -> Task<Message> {
        let folder = self
            .tools
            .folder
            .clone()
            .or_else(|| self.projects.made.as_ref().map(|m| m.folder.clone()));
        match folder {
            Some(folder) if !self.tools.running() => self.read_tools(folder),
            _ => Task::none(),
        }
    }

    /// Reads the project in `folder` off the interface thread.
    fn read_tools(&mut self, folder: PathBuf) -> Task<Message> {
        let tools = &mut self.tools;
        if tools.folder.as_ref() != Some(&folder) {
            tools.report = None;
            tools.editing = None;
            tools.pin_failed = None;
        }
        tools.folder = Some(folder.clone());
        let env = tools.env.clone();
        Task::perform(async move { tools::read(&folder, &env) }, |report| {
            Message::ToolsRead(Box::new(report))
        })
    }
}
