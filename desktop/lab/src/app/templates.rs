//! « Modèles de projet » (lot L-14): a project made in one click with the template's name in
//! the projects' folder, or named and placed through the form first; then opened in the
//! terminal or in Evidence. The files are written in a task, off the interface thread.

use std::ffi::OsString;
use std::os::unix::process::CommandExt as _;
use std::path::PathBuf;
use std::process::{Command, Stdio};

use iced::Task;
use sherlock_ui::lab::text as t;

use super::{App, Message};
use crate::templates::{self, Made};

/// The form of a new project: its template, name and parent folder.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ProjectForm {
    pub template: &'static str,
    pub name: String,
    pub parent: PathBuf,
    /// The folder chooser is open; it did not open.
    pub choosing: bool,
    pub chooser_failed: bool,
}

/// What the section shows of the projects: the one being made, the last made, why one was not.
#[derive(Debug, Default)]
pub struct Projects {
    /// The projects' folder by default: `~/Projets` (Evidence's place, `~/Projects` in English).
    pub home: PathBuf,
    pub form: Option<ProjectForm>,
    /// The template whose project is being written.
    pub making: Option<&'static str>,
    pub made: Option<Made>,
    pub failed: Option<(&'static str, templates::Failure)>,
    /// The program that did not open the project last.
    pub open_failed: Option<Opener>,
    /// The programs: the terminal is the App's, Evidence and git here.
    pub files: OsString,
    pub git: OsString,
}

/// What opens a project made.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Opener {
    Terminal,
    Folder,
    /// A sandbox of its language, its folder mounted writable, its terminal opened once it
    /// runs (lot L-26).
    Sandbox,
}

impl Projects {
    pub fn new() -> Self {
        let home = std::env::var_os("HOME")
            .filter(|h| !h.is_empty())
            .map_or_else(|| PathBuf::from("/"), PathBuf::from);
        Self {
            home: home.join(sherlock_ui::texts::evidence::PROJECTS),
            files: "evidence".into(),
            git: "git".into(),
            ..Self::default()
        }
    }
}

impl App {
    pub(super) fn update_templates(&mut self, message: Message) -> Task<Message> {
        let projects = &mut self.projects;
        match message {
            Message::Template(id) => return self.make(id, None),
            Message::Customize(id) => {
                let Some(template) = templates::find(id) else {
                    return Task::none();
                };
                if projects.making.is_none() {
                    projects.failed = None;
                    projects.form = Some(ProjectForm {
                        template: template.id,
                        name: template.folder.get().to_owned(),
                        parent: projects.home.clone(),
                        choosing: false,
                        chooser_failed: false,
                    });
                }
            }
            Message::ProjectName(name) => {
                if let Some(form) = projects.form.as_mut() {
                    form.name = name.chars().take(templates::MAX_NAME + 1).collect();
                    projects.failed = None;
                }
            }
            Message::ChooseParent => {
                let Some(form) = projects.form.as_mut().filter(|f| !f.choosing) else {
                    return Task::none();
                };
                form.choosing = true;
                form.chooser_failed = false;
                let start = form.parent.clone();
                let title = t::CHOOSE_FOLDER_TITLE.get().to_owned();
                return Task::perform(crate::chooser::folder(title, start), Message::ParentChosen);
            }
            Message::ParentChosen(chosen) => {
                if let Some(form) = projects.form.as_mut() {
                    form.choosing = false;
                    match chosen {
                        Ok(Some(parent)) => {
                            form.parent = parent;
                            projects.failed = None;
                        }
                        Ok(None) => {}
                        Err(error) => {
                            tracing::warn!(%error, "the folder chooser did not open");
                            form.chooser_failed = true;
                        }
                    }
                }
            }
            Message::CreateProject => {
                let Some(form) = projects.form.clone() else {
                    return Task::none();
                };
                if !templates::valid_name(&form.name) {
                    return Task::none();
                }
                return self.make(form.template, Some((form.name, form.parent)));
            }
            Message::CancelProject if projects.making.is_none() => projects.form = None,
            Message::ProjectMade(id, result) => {
                projects.making = None;
                match result {
                    Ok(made) => {
                        projects.form = None;
                        projects.open_failed = None;
                        projects.made = Some(made);
                    }
                    Err(failure) => projects.failed = Some((id, failure)),
                }
            }
            Message::OpenProject(Opener::Sandbox) => return self.project_sandbox(),
            Message::OpenProject(opener) => self.open_project(opener),
            Message::CloseMade => {
                projects.made = None;
                projects.open_failed = None;
            }
            _ => {}
        }
        Task::none()
    }

    /// Writes the project of template `id`: named and placed, or with its defaults. One at a
    /// time.
    fn make(&mut self, id: &str, named: Option<(String, PathBuf)>) -> Task<Message> {
        let projects = &mut self.projects;
        let Some(template) = templates::find(id) else {
            return Task::none();
        };
        if projects.making.is_some() {
            return Task::none();
        }
        if named.is_none() {
            projects.form = None;
        }
        projects.making = Some(template.id);
        projects.failed = None;
        let (name, parent) = match named {
            Some((name, parent)) => (Some(name), parent),
            None => (None, projects.home.clone()),
        };
        let git = projects.git.clone();
        Task::perform(
            async move { templates::create(template, &parent, name.as_deref(), &git) },
            move |made| Message::ProjectMade(template.id, made),
        )
    }

    /// Opens the project made in the terminal (`--working-directory`) or in Evidence, in a
    /// process group of its own, reaped on a thread.
    fn open_project(&mut self, opener: Opener) {
        let Some(made) = &self.projects.made else {
            return;
        };
        let mut command = match opener {
            Opener::Terminal => {
                let mut command = Command::new(&self.terminal);
                command.arg("--working-directory").arg(&made.folder);
                command
            }
            Opener::Folder => {
                let mut command = Command::new(&self.projects.files);
                command.arg(&made.folder);
                command
            }
            Opener::Sandbox => return,
        };
        command
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::null());
        sherlock_ui::gpu::for_child(&mut command);
        self.projects.open_failed = match command.process_group(0).spawn() {
            Ok(mut child) => {
                std::thread::spawn(move || child.wait());
                None
            }
            Err(error) => {
                tracing::warn!(%error, ?opener, "the project did not open");
                Some(opener)
            }
        };
    }
}
