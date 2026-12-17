//! The section « Paquets AUR » of « Mises à jour » (ADR 0067, lot AU-02): what the AUR has for
//! the packages the user installed himself, each recipe's changes since the installed version, its
//! maintainer and what changed of him; then the update of one, once confirmed (`aur.rs`).

use iced::widget::{Column, Row, column, container, row, text};
use iced::{Alignment, Element, Length};
use sherlock_ui::component as ui;
use sherlock_ui::control_room::{self as cr, texts as t};
use sherlock_ui::theme::{self, Tone};
use sherlock_ui::{color, metrics, typography};

use crate::app::{App, Message};
use crate::aur::{Failure, Kind, Msg, Outcome, Package, Plan, Refusal, Stage, State, Waiting};
use crate::search::Setting;
use crate::updates::Msg as Updates;

/// Lines of a diff drawn in the page: the rest is in its file.
pub(crate) const SHOWN_LINES: usize = 600;

fn aur(message: Msg) -> Message {
    Message::Updates(Updates::Aur(message))
}

/// What the head of the section says.
pub(crate) fn summary(state: Option<&State>, checking: bool) -> String {
    let Some(state) = state.filter(|_| !checking) else {
        return match checking {
            true => t::AUR_CHECKING.get().to_owned(),
            false => t::AUR_NOT_CHECKED.get().to_owned(),
        };
    };
    let mut lines = vec![match state.outcome {
        Some(Outcome::Available) if !state.packages.is_empty() => {
            t::aur_available(state.packages.len())
        }
        Some(Outcome::None) => t::AUR_NONE.get().to_owned(),
        Some(Outcome::Offline) => t::AUR_OFFLINE.get().to_owned(),
        Some(Outcome::RateLimited) => t::AUR_RATE_LIMITED.get().to_owned(),
        Some(Outcome::Error) => t::AUR_ERROR.get().to_owned(),
        Some(_) => t::AUR_UP_TO_DATE.get().to_owned(),
        None => t::AUR_NOT_CHECKED.get().to_owned(),
    }];
    if !state.unknown.is_empty() {
        lines.push(t::aur_unknown(
            state.unknown.len(),
            &state.unknown.join(", "),
        ));
    }
    if let Some(helper) = &state.helper {
        lines.push(t::aur_helper(helper));
    }
    lines.join("\n")
}

/// What a package's line says under its versions: the maintainer and the warnings.
pub(crate) fn notes(package: &Package, waiting: Option<Waiting>) -> Vec<(String, bool)> {
    let mut notes = Vec::new();
    // The automatic option left it to the user: why first.
    if let Some(why) = waiting {
        let why = match why {
            Waiting::Maintainer => t::AUR_WHY_MAINTAINER,
            Waiting::Flagged => t::AUR_WHY_FLAGGED,
            Waiting::Hosts => t::AUR_WHY_HOSTS,
            Waiting::Dependencies => t::AUR_WHY_DEPENDENCIES,
            Waiting::Recipe => t::AUR_WHY_RECIPE,
            Waiting::Build => t::AUR_WHY_BUILD,
            Waiting::Install => t::AUR_WHY_INSTALL,
        };
        notes.push((t::aur_waiting(why.get()), true));
    }
    match (&package.maintainer, &package.previous) {
        (Some(name), Some(previous)) => notes.push((t::aur_new_maintainer(name, previous), true)),
        (Some(name), None) => notes.push((t::aur_maintainer(name), false)),
        (None, _) => notes.push((t::AUR_ORPHAN.get().to_owned(), true)),
    }
    if package.out_of_date {
        notes.push((t::AUR_OUT_OF_DATE.get().to_owned(), true));
    }
    if !package.new_hosts.is_empty() {
        notes.push((t::aur_new_hosts(&package.new_hosts.join(", ")), true));
    }
    if package.diff_missing {
        notes.push((t::AUR_NO_DIFF.get().to_owned(), true));
    } else if package.history_missing {
        notes.push((t::AUR_HISTORY_MISSING.get().to_owned(), true));
    }
    notes
}

/// Why a plan is refused, in a sentence.
pub(crate) fn refusal(refusal: &Refusal) -> String {
    match refusal {
        Refusal::Unknown => t::AUR_REFUSED_UNKNOWN.get().to_owned(),
        Refusal::NoRecipe => t::AUR_REFUSED_NO_RECIPE.get().to_owned(),
        Refusal::Arch => t::AUR_REFUSED_ARCH.get().to_owned(),
        Refusal::Nothing => t::AUR_REFUSED_NOTHING.get().to_owned(),
        Refusal::BaseDevel => t::AUR_REFUSED_BASE_DEVEL.get().to_owned(),
        Refusal::AurFirst(name) => t::aur_refused_first(name),
        Refusal::AurDependency(name) => t::aur_refused_dependency(name),
        Refusal::Outdated => t::AUR_REFUSED_OUTDATED.get().to_owned(),
    }
}

/// What a failure says, and its cause when the units wrote one.
pub(crate) fn failure(failure: &Failure, log: &str) -> String {
    let (text, reason) = match failure {
        Failure::Plan => (t::AUR_FAILED_PLAN.get().to_owned(), ""),
        Failure::Refused => (t::AUR_FAILED_REFUSED.get().to_owned(), ""),
        Failure::Dependencies(reason) => {
            (t::AUR_FAILED_DEPENDENCIES.get().to_owned(), reason.as_str())
        }
        Failure::Build(reason) => (t::aur_failed_build(log), reason.as_str()),
        Failure::Install(reason) => (t::AUR_FAILED_INSTALL.get().to_owned(), reason.as_str()),
    };
    match reason.is_empty() {
        true => text,
        false => format!("{text}\n{}", t::aur_reason(reason)),
    }
}

/// The colour of a diff's line.
fn tint(kind: Kind) -> color::Color {
    let palette = color::palette();
    match kind {
        Kind::File => palette.text_primary,
        Kind::Hunk => palette.blue_light,
        Kind::Added => palette.accent_text,
        Kind::Removed => palette.salmon_text,
        Kind::Context => palette.text_code,
    }
}

impl App {
    /// The section, when there is something to say: an AUR package installed, or a check that
    /// could not answer.
    pub(crate) fn aur_card(&self, width: f32) -> Option<Element<'_, Message>> {
        let view = &self.updates.aur;
        let state = view.read.as_ref();
        if state.is_none_or(|s| s.outcome == Some(Outcome::None)) && !view.checking {
            return None;
        }
        let checking: Element<'_, Message> = match view.checking {
            true => ui::spinner(metrics::SPINNER),
            false => {
                let count = state.map_or(0, |s| s.packages.len());
                ui::body(count.to_string()).into()
            }
        };
        let help = summary(state, view.checking);
        let mut rows = vec![self.row(Setting::Aur, width, help, checking, false)];
        // The automatic option (AU-04): pkexec, the administrator's password, as the settings.
        if let Some((settings, _)) = &self.updates.read {
            let writing = self.updates.writing.is_some();
            let on_toggle: Option<fn(bool) -> Message> = (!writing).then_some(|on| {
                Message::Updates(crate::updates::Msg::Set(crate::updates::Pair::AurAuto(on)))
            });
            let help = match self.updates.refused {
                Some((crate::updates::Pair::AurAuto(_), crate::updates::Refusal::Refused)) => {
                    t::UPDATE_REFUSED.get()
                }
                Some((crate::updates::Pair::AurAuto(_), crate::updates::Refusal::Failed)) => {
                    t::UPDATE_FAILED.get()
                }
                _ => t::AUR_AUTO_HELP.get(),
            };
            let toggle = ui::toggle(settings.aur_auto, on_toggle);
            rows.push(self.row(Setting::AurAuto, width, help, toggle.into(), false));
        }
        for package in state.map_or(&[][..], |s| &s.packages) {
            rows.push(self.aur_package(package));
        }
        let rows = rows
            .into_iter()
            .map(|row| container(row).padding([cr::LIST_ROW_PADDING, 0.0]).into())
            .collect();
        Some(self.card(None, rows))
    }

    /// A package: its versions, its maintainer and warnings, its changes, its update.
    fn aur_package<'a>(&'a self, package: &'a Package) -> Element<'a, Message> {
        let view = &self.updates.aur;
        let mut head = Row::new()
            .spacing(metrics::GAP_INLINE)
            .align_y(Alignment::Center)
            .push(
                ui::body(t::package_line(
                    &package.name,
                    &package.installed,
                    &package.version,
                ))
                .font(typography::ui_medium())
                .width(Length::Fill),
            );
        if package.maintainer_changed() {
            head = head.push(ui::badge(
                t::AUR_NEW_MAINTAINER_BADGE.get(),
                Tone::Warning,
                false,
            ));
        }
        let mut block = Column::new().spacing(metrics::GAP_ICON).push(head);
        let waiting = view.read.as_ref().and_then(|s| {
            s.waiting
                .iter()
                .find(|(base, version, _)| *base == package.base && *version == package.version)
                .map(|(_, _, why)| *why)
        });
        let notes = notes(package, waiting).into_iter().map(|(note, warning)| {
            let colour = match warning {
                true => color::palette().amber_text,
                false => color::palette().text_secondary,
            };
            ui::body(note)
                .size(typography::small_size())
                .color(colour)
                .into()
        });
        block = block.push(Column::with_children(notes).spacing(metrics::GAP_TIGHT));
        let open = view.open.as_ref().filter(|(base, _)| *base == package.base);
        let flow = view.flow.as_ref().filter(|(base, _)| *base == package.base);
        let mut buttons = Row::new().spacing(metrics::GAP_INLINE);
        if !package.diff_missing {
            let label = match open.is_some() {
                true => t::AUR_HIDE_CHANGES.get(),
                false => t::AUR_SHOW_CHANGES.get(),
            };
            let toggle = aur(Msg::Toggle(package.base.clone()));
            buttons = buttons.push(ui::secondary_button(label, Some(toggle)));
        }
        if flow.is_none() && !package.diff_missing {
            let plan = (!view.busy()).then(|| aur(Msg::Plan(package.base.clone())));
            buttons = buttons.push(ui::secondary_button(t::AUR_UPDATE.get(), plan));
        }
        block = block.push(buttons);
        if let Some((_, lines)) = open {
            block = block.push(self.aur_diff(package, lines));
        }
        if let Some((_, stage)) = flow {
            block = block.push(self.aur_stage(package, stage));
        }
        block.into()
    }

    /// The recipe's changes since the installed version, coloured as `git diff` colours them.
    fn aur_diff<'a>(&self, package: &Package, lines: &'a [(Kind, String)]) -> Element<'a, Message> {
        let drawn = lines.iter().take(SHOWN_LINES).map(|(kind, line)| {
            let font = match kind {
                Kind::File => typography::code_bold(),
                _ => typography::code(),
            };
            text(line.as_str())
                .font(font)
                .size(typography::code_small_size())
                .color(tint(*kind))
                .wrapping(text::Wrapping::WordOrGlyph)
                .into()
        });
        let mut column = Column::with_children(drawn);
        if lines.len() > SHOWN_LINES || package.diff_cut {
            let path = self
                .updates
                .aur
                .paths
                .cache
                .join(&package.base)
                .join("diff");
            let note = t::aur_diff_cut(&path.display().to_string());
            column = column.push(
                ui::body(note)
                    .size(typography::small_size())
                    .color(color::palette().text_secondary),
            );
        }
        let (vertical, horizontal) = metrics::CODE_BLOCK_PADDING;
        container(column)
            .padding([vertical, horizontal])
            .width(Length::Fill)
            .style(theme::code_block)
            .into()
    }

    /// The update under way, or the plan waiting for its confirmation.
    fn aur_stage<'a>(&'a self, package: &'a Package, stage: &'a Stage) -> Element<'a, Message> {
        let view = &self.updates.aur;
        let working = |line: &'static str| -> Element<'a, Message> {
            row![ui::spinner(metrics::SPINNER), ui::body(line)]
                .spacing(metrics::GAP_ICON)
                .align_y(Alignment::Center)
                .into()
        };
        let close = |label: &'static str| ui::secondary_button(label, Some(aur(Msg::Cancel)));
        match stage {
            Stage::Planning => working(t::AUR_PLANNING.get()),
            Stage::Dependencies(_) => working(t::AUR_STEP_DEPENDENCIES.get()),
            Stage::Building(_) => working(t::AUR_STEP_BUILD.get()),
            Stage::Installing(_) => working(t::AUR_STEP_INSTALL.get()),
            Stage::Done => column![ui::body(t::AUR_DONE.get()), close(t::AUR_CLOSE.get())]
                .spacing(metrics::GAP_ICON)
                .into(),
            Stage::Failed(why) => {
                let log = view.paths.cache.join(&package.base).join("build.log");
                column![
                    ui::body(failure(why, &log.display().to_string()))
                        .color(color::palette().salmon_text),
                    close(t::AUR_CLOSE.get()),
                ]
                .spacing(metrics::GAP_ICON)
                .into()
            }
            Stage::Planned(plan) => self.aur_plan(package, plan),
        }
    }

    /// What the update does, and « Construire et installer ».
    fn aur_plan<'a>(&'a self, package: &'a Package, plan: &'a Plan) -> Element<'a, Message> {
        let view = &self.updates.aur;
        let mut block = Column::new().spacing(metrics::GAP_ICON);
        if let Some(why) = &plan.refused {
            block = block.push(ui::body(refusal(why)).color(color::palette().amber_text));
            return block
                .push(ui::secondary_button(
                    t::AUR_CLOSE.get(),
                    Some(aur(Msg::Cancel)),
                ))
                .into();
        }
        let version = match plan.version.is_empty() {
            true => package.version.as_str(),
            false => plan.version.as_str(),
        };
        let mut help = vec![t::aur_plan_help(&package.name, version)];
        if !plan.dependencies.is_empty() {
            help.push(t::aur_plan_dependencies(
                plan.dependencies.len(),
                &sherlock_ui::texts::size(plan.download),
            ));
            let lines = plan
                .dependencies
                .iter()
                .map(|(name, version)| format!("{name} {version}"));
            help.push(
                super::updates::listed(String::new(), lines)
                    .trim_start()
                    .to_owned(),
            );
        }
        block = block.push(ui::body(help.join("\n")));
        let changed = package.maintainer_changed();
        if changed {
            block = block.push(ui::checkbox(
                t::AUR_ACKNOWLEDGE.get(),
                view.acknowledged,
                Some(|on| aur(Msg::Acknowledge(on))),
            ));
        }
        let confirm = (!changed || view.acknowledged).then(|| aur(Msg::Confirm));
        block
            .push(
                row![
                    ui::primary_button(t::AUR_CONFIRM.get(), confirm),
                    ui::secondary_button(t::AUR_CANCEL.get(), Some(aur(Msg::Cancel))),
                ]
                .spacing(metrics::GAP_INLINE),
            )
            .into()
    }
}
