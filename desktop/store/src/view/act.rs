//! The sheet's button and what comes under it (lot ST-05b): « Installer » in green or
//! « Retirer » in salmon (ADR 0065); once clicked, the plan before the password: what is added
//! and its size, what goes, what stays, the box of a Flatpak's data; then the run, its end, or
//! why it went wrong, in words.

use app_catalog::Offer;
use iced::widget::{Column, column, row};
use iced::{Alignment, Element, Length};
use sherlock_ui::component as ui;
use sherlock_ui::store::text as t;
use sherlock_ui::{color, metrics, texts, typography};

use crate::app::Message;
use crate::apply::{Failure, Step};
use crate::plan::{Kept, Plan, PlanError, Refusal, Verb};
use crate::sheet::{self, Action, Problem, Reading, Sheet};

/// The button of the sheet's head; none for what the store never installs nor removes, and
/// while the plan is shown or a run goes on (the plan has its own).
pub fn button<'a>(offer: &Offer, sheet: &Sheet) -> Option<Element<'a, Message>> {
    let verb = sheet::verb(offer)?;
    let busy = matches!(
        sheet.action,
        Action::Asked | Action::Starting(_) | Action::Running(_)
    );
    if busy {
        return None;
    }
    Some(match verb {
        Verb::Add => ui::primary_button(t::INSTALL.get(), Some(Message::Ask)).into(),
        Verb::Remove => ui::danger_button(t::REMOVE.get(), Some(Message::Ask)).into(),
    })
}

/// The size and the version, for the details, from the plan.
pub fn size(plan: &Plan) -> Option<String> {
    if plan.items.is_empty() {
        return None;
    }
    Some(match plan.verb? {
        Verb::Add => t::size_add(&texts::size(plan.download), &texts::size(plan.disk)),
        Verb::Remove => t::size_remove(&texts::size(plan.freed)),
    })
}

/// The version of `package` in the plan: Arch's packages say it, Flatpak references do not.
pub fn version<'a>(plan: &'a Plan, package: Option<&str>) -> Option<&'a str> {
    let package = package?;
    plan.items
        .iter()
        .find(|item| item.name == package)
        .and_then(|item| item.version.as_deref())
}

/// What comes under the head: the plan to confirm, the run, its end; nothing at rest.
pub fn panel(sheet: &Sheet) -> Option<Element<'_, Message>> {
    let p = color::palette();
    match &sheet.action {
        Action::Idle => None,
        Action::Asked => Some(ui::card(asked(sheet)).width(Length::Fill).into()),
        Action::Starting(_) => Some(waiting(t::WAITING_PASSWORD.get().to_owned())),
        Action::Running(running) => {
            let step = match running.step {
                None => t::STEP_STARTING.get(),
                Some(Step::Check) => t::STEP_CHECK.get(),
                Some(Step::Install) => t::STEP_INSTALL.get(),
                Some(Step::Remove) => t::STEP_REMOVE.get(),
                Some(Step::Flatpak) => t::STEP_FLATPAK.get(),
            };
            Some(
                column![
                    waiting(step.to_owned()),
                    ui::description(t::CLOSING_IS_FINE.get())
                ]
                .spacing(metrics::GAP_TIGHT)
                .into(),
            )
        }
        Action::Done(Verb::Add) => Some(ui::body(t::DONE_ADD.get()).color(p.accent_text).into()),
        Action::Done(Verb::Remove) => {
            Some(ui::body(t::DONE_REMOVE.get()).color(p.accent_text).into())
        }
        Action::Failed(problem) => Some(ui::warning(problem_words(problem))),
    }
}

/// A spinner and its words.
fn waiting<'a>(words: String) -> Element<'a, Message> {
    row![ui::spinner(metrics::ICON_SIZE), ui::body(words)]
        .spacing(metrics::GAP_ICON)
        .align_y(Alignment::Center)
        .into()
}

/// The plan, before the password: or why there is none, or why it cannot be applied.
fn asked(sheet: &Sheet) -> Element<'_, Message> {
    let cancel = ui::secondary_button(t::CANCEL.get(), Some(Message::Cancel));
    let plan = match &sheet.plan {
        Some(Reading::Read(Ok(plan))) => plan,
        Some(Reading::Read(Err(error))) => {
            return said(plan_error_words(error), cancel.into());
        }
        _ => return said(t::PLANNING.get().to_owned(), cancel.into()),
    };
    if let Some(refusal) = &plan.refused {
        return said(refusal_words(refusal), cancel.into());
    }
    if plan.nothing {
        let words = match plan.verb {
            Some(Verb::Remove) => t::NOT_INSTALLED.get(),
            _ => t::ALREADY_INSTALLED.get(),
        };
        return said(words.to_owned(), cancel.into());
    }
    let verb = plan.verb.unwrap_or(Verb::Add);
    let mut lines = Column::new().spacing(metrics::GAP_TIGHT);
    let (heading, total) = match verb {
        Verb::Add => (
            t::PLAN_ADDED.get(),
            t::plan_total_add(&texts::size(plan.download), &texts::size(plan.disk)),
        ),
        Verb::Remove => (
            t::PLAN_REMOVED.get(),
            t::plan_total_remove(&texts::size(plan.freed)),
        ),
    };
    lines = lines.push(ui::body(heading).font(typography::ui_semibold()));
    for item in &plan.items {
        let mut words = item.name.clone();
        if let Some(version) = &item.version {
            words.push(' ');
            words.push_str(version);
        }
        let size = match (verb, item.bytes) {
            (Verb::Add, 0) => t::PLAN_CACHED.get().to_owned(),
            (_, bytes) => texts::size(bytes),
        };
        lines = lines.push(
            row![ui::body(words).width(Length::Fill), ui::description(size)]
                .spacing(metrics::GAP_ICON),
        );
    }
    lines = lines.push(ui::description(total));
    if !plan.kept.is_empty() {
        lines = lines.push(ui::body(t::PLAN_KEPT.get()).font(typography::ui_semibold()));
        for kept in &plan.kept {
            lines = lines.push(ui::body(match kept {
                Kept::Home => t::KEPT_HOME.get().to_owned(),
                Kept::Data(folder) => t::kept_data(folder),
            }));
        }
        if sheet.data.is_some() {
            lines = lines.push(ui::checkbox(
                sheet.data_label.as_str(),
                sheet.delete_data,
                Some(Message::DeleteData),
            ));
        }
    }
    if plan.network && sheet.offline {
        return said_under(lines, t::OFFLINE.get().to_owned(), cancel.into());
    }
    let Some(_) = plan.unit else {
        return said_under(lines, t::PLAN_FAILED.get().to_owned(), cancel.into());
    };
    let confirm: Element<'_, Message> = match verb {
        Verb::Add => ui::primary_button(t::INSTALL.get(), Some(Message::Confirm)).into(),
        Verb::Remove => ui::danger_button(t::REMOVE.get(), Some(Message::Confirm)).into(),
    };
    column![
        lines,
        ui::description(t::PASSWORD.get()),
        row![cancel, confirm].spacing(metrics::GAP_ICON),
    ]
    .spacing(metrics::GAP_ICON)
    .into()
}

/// A plan that cannot be applied: why, and « Annuler ».
fn said<'a>(words: String, cancel: Element<'a, Message>) -> Element<'a, Message> {
    column![ui::warning(words), cancel]
        .spacing(metrics::GAP_ICON)
        .into()
}

/// The plan, then why it cannot be applied now, and « Annuler ».
fn said_under<'a>(
    lines: Column<'a, Message>,
    words: String,
    cancel: Element<'a, Message>,
) -> Element<'a, Message> {
    column![lines, ui::warning(words), cancel]
        .spacing(metrics::GAP_ICON)
        .into()
}

/// A refusal of `sherlockos-update`, in the words ADR 0065 gives the clients.
pub fn refusal_words(refusal: &Refusal) -> String {
    match refusal {
        Refusal::SherlockOs => t::REFUSED_SHERLOCKOS.get().to_owned(),
        Refusal::Module(id) => {
            let name = sherlock_ui::modules::Module::from_id(id)
                .map(|module| module.name().get().to_owned())
                .unwrap_or_else(|| id.clone());
            t::refused_module(&name)
        }
        Refusal::Protected => t::REFUSED_PROTECTED.get().to_owned(),
        Refusal::Required(names) => t::refused_required(&names.join(", ")),
        Refusal::Outdated => t::REFUSED_OUTDATED.get().to_owned(),
        Refusal::Unknown => t::REFUSED_UNKNOWN.get().to_owned(),
    }
}

pub fn plan_error_words(error: &PlanError) -> String {
    match error {
        PlanError::Offline => t::OFFLINE.get(),
        PlanError::Databases => t::PLAN_DATABASES.get(),
        PlanError::Failed => t::PLAN_FAILED.get(),
    }
    .to_owned()
}

/// What went wrong, in words.
pub fn problem_words(problem: &Problem) -> String {
    match problem {
        Problem::Denied => t::DENIED.get().to_owned(),
        Problem::NotStarted => t::NOT_STARTED.get().to_owned(),
        Problem::Lost => t::LOST.get().to_owned(),
        Problem::DataKept => t::DATA_KEPT.get().to_owned(),
        Problem::Run(failure) => match failure {
            Failure::Busy => t::FAILED_BUSY.get().to_owned(),
            Failure::Refused | Failure::Changed => t::FAILED_REFUSED.get().to_owned(),
            Failure::Snapshot => t::FAILED_SNAPSHOT.get().to_owned(),
            Failure::Pacman(Some(snapshot)) => t::failed_pacman(*snapshot),
            Failure::Pacman(None) => t::FAILED_PACMAN_NO_SNAPSHOT.get().to_owned(),
            Failure::Flathub => t::FAILED_FLATHUB.get().to_owned(),
            Failure::Commit => t::FAILED_COMMIT.get().to_owned(),
            Failure::Removal => t::FAILED_REMOVAL.get().to_owned(),
            Failure::Stopped => t::FAILED_STOPPED.get().to_owned(),
        },
    }
}
