//! Installing and removing from the sheet (lot ST-05b): the plan made when the sheet opens, shown
//! under the button before the password, the unit started through systemd's D-Bus API, its run
//! followed until its end, the catalog read again, and a removed Flatpak's data deleted when its
//! box asks it. Every call runs off the interface thread.

use std::path::PathBuf;

use app_catalog::{App as Application, Bounds};
use iced::Task;
use sherlock_ui::store::text as t;

use super::{App, Message};
use crate::apply::{self, Failure, Outcome, StartError};
use crate::plan::{self, Plan, PlanError, Verb};
use crate::sheet::{self, Action, Problem, Reading, Running};
use crate::shelf::Shelf;

/// Reads of the state, one every `TICK`, without a word of the run before it is said lost.
pub const PATIENCE: u32 = 60;
/// How often a run's state is read.
pub const TICK: std::time::Duration = std::time::Duration::from_millis(500);

impl App {
    /// The target and verb of the sheet's offer, when it has a button.
    fn sheet_target(&self) -> Option<(String, Verb, String)> {
        let (entry, sheet) = self.sheet_app()?;
        let offer = entry.app.offers.get(sheet.offer)?;
        let verb = sheet::verb(offer)?;
        Some((entry.id().to_owned(), verb, Application::target(offer)?))
    }

    /// Plans the sheet's offer when it has no plan yet: as the user, nothing locked. A removal
    /// of a Flatpak weighs its data too, for the box.
    pub(super) fn plan_sheet(&mut self) -> Task<Message> {
        let Some((id, verb, target)) = self.sheet_target() else {
            return Task::none();
        };
        let Some(sheet) = self.sheet.as_mut().filter(|s| s.plan.is_none()) else {
            return Task::none();
        };
        sheet.plan = Some(Reading::Asked);
        let offer = sheet.offer;
        let paths = self.paths.clone();
        let home = self.home.clone();
        let flatpak = target.starts_with("flathub:");
        Task::perform(
            async move {
                let plan = plan::plan(&paths, verb, &target);
                let data = match (verb, flatpak, home) {
                    (Verb::Remove, true, Some(home)) => {
                        let app = target.trim_start_matches("flathub:");
                        apply::data_dir(&home, app).map(|dir| {
                            let size = apply::weigh(&dir);
                            (dir, size)
                        })
                    }
                    _ => None,
                };
                (plan, data)
            },
            move |(plan, data)| Message::Planned(id.clone(), offer, plan, data),
        )
    }

    pub(super) fn planned(
        &mut self,
        id: String,
        offer: usize,
        plan: Result<Plan, PlanError>,
        data: Option<(PathBuf, u64)>,
    ) -> Task<Message> {
        let Some(sheet) = self
            .sheet
            .as_mut()
            .filter(|s| s.id == id && s.offer == offer)
        else {
            return Task::none();
        };
        sheet.plan = Some(Reading::Read(plan));
        sheet.data_label = data
            .as_ref()
            .map(|(_, bytes)| t::delete_data(&sherlock_ui::texts::size(*bytes)))
            .unwrap_or_default();
        sheet.data = data;
        self.check_network()
    }

    /// While the plan is shown and needs the network: whether the computer is online, asked of
    /// NetworkManager before the password.
    fn check_network(&self) -> Task<Message> {
        let Some(sheet) = &self.sheet else {
            return Task::none();
        };
        let needs = matches!(&sheet.plan, Some(Reading::Read(Ok(plan))) if plan.network);
        if sheet.action != Action::Asked || !needs {
            return Task::none();
        }
        let paths = self.paths.clone();
        Task::perform(async move { apply::online(&paths) }, Message::Online)
    }

    /// « Installer » or « Retirer »: the plan shown under the button.
    pub(super) fn ask(&mut self) -> Task<Message> {
        let Some(sheet) = &mut self.sheet else {
            return Task::none();
        };
        sheet.action = Action::Asked;
        sheet.delete_data = false;
        sheet.offline = false;
        // A plan that failed is made again: the network may be back.
        if matches!(&sheet.plan, Some(Reading::Read(Err(_)))) {
            sheet.plan = None;
            return self.plan_sheet();
        }
        self.check_network()
    }

    /// Confirmed: the plan shown is started by its unit, polkit asking the password.
    pub(super) fn confirm(&mut self) -> Task<Message> {
        let Some((_, verb, target)) = self.sheet_target() else {
            return Task::none();
        };
        let Some(sheet) = &mut self.sheet else {
            return Task::none();
        };
        let Some(Reading::Read(Ok(plan))) = &sheet.plan else {
            return Task::none();
        };
        let (Some(unit), Some(fingerprint)) = (plan.unit.clone(), plan.fingerprint.clone()) else {
            return Task::none();
        };
        if sheet.action != Action::Asked
            || plan.verb != Some(verb)
            || (plan.network && sheet.offline)
        {
            return Task::none();
        }
        let before = apply::read_run(&self.paths.app_state).map(|run| run.changed);
        // « Starting » until systemd queued it: the password is being asked.
        sheet.action = Action::Starting(Running {
            verb,
            target,
            fingerprint,
            unit: unit.clone(),
            before,
            step: None,
            silent: 0,
        });
        let paths = self.paths.clone();
        Task::perform(async move { apply::start(&paths, &unit) }, Message::Unit)
    }

    /// systemd's answer: the run followed, or why it did not start.
    pub(super) fn unit(&mut self, started: Result<(), StartError>) {
        let Some(sheet) = &mut self.sheet else {
            return;
        };
        let Action::Starting(running) = &sheet.action else {
            return;
        };
        sheet.action = match started {
            Ok(()) => Action::Running(running.clone()),
            Err(StartError::Denied) => Action::Failed(Problem::Denied),
            Err(StartError::Failed) => Action::Failed(Problem::NotStarted),
        };
    }

    /// A read of the run's state: its step, its end.
    pub(super) fn tick(&mut self) -> Task<Message> {
        let run = apply::read_run(&self.paths.app_state);
        let Some(sheet) = &mut self.sheet else {
            return Task::none();
        };
        let Action::Running(running) = &mut sheet.action else {
            return Task::none();
        };
        let ours = run.filter(|run| {
            run.app == running.target
                && run.fingerprint == running.fingerprint
                && Some(&run.changed) != running.before.as_ref()
        });
        let Some(run) = ours else {
            running.silent += 1;
            if running.silent > PATIENCE {
                sheet.action = Action::Failed(Problem::Lost);
            }
            return Task::none();
        };
        running.silent = 0;
        let verb = running.verb;
        match run.outcome {
            Outcome::Running(step) => {
                running.step = step;
                Task::none()
            }
            Outcome::Done => {
                sheet.action = Action::Done(verb);
                let delete = match (verb, sheet.delete_data, &sheet.data) {
                    (Verb::Remove, true, Some((dir, _))) => Some(dir.clone()),
                    _ => None,
                };
                let deleting = match delete {
                    Some(dir) => {
                        Task::perform(async move { delete_data(&dir) }, Message::DataDeleted)
                    }
                    None => Task::none(),
                };
                Task::batch([deleting, self.reload()])
            }
            Outcome::Failed(failure) => {
                let changed = failure == Failure::Changed;
                sheet.action = Action::Failed(Problem::Run(failure));
                if changed {
                    // Planned again, and shown again: nothing was changed.
                    sheet.plan = None;
                    sheet.action = Action::Asked;
                    return self.plan_sheet();
                }
                self.reload()
            }
        }
    }

    /// The catalog read again, with what is installed now.
    pub(super) fn reload(&mut self) -> Task<Message> {
        let locations = self.locations.clone();
        let locale = crate::locale();
        Task::perform(
            async move {
                Shelf::new(app_catalog::load_catalog(
                    &locations,
                    &Bounds::default(),
                    &locale,
                ))
            },
            |shelf| Message::Loaded(Box::new(shelf)),
        )
    }

    /// Whether the sheet follows a run: the state is read every `TICK` then.
    pub fn following(&self) -> bool {
        self.sheet
            .as_ref()
            .is_some_and(|s| matches!(s.action, Action::Running(_)))
    }
}

/// Deletes a Flatpak's data, checked again as a real folder: whether it is gone.
fn delete_data(dir: &std::path::Path) -> bool {
    let real = std::fs::symlink_metadata(dir).is_ok_and(|m| m.is_dir());
    match real && std::fs::remove_dir_all(dir).is_ok() {
        true => true,
        false => {
            tracing::warn!(?dir, "the data was not deleted");
            false
        }
    }
}
