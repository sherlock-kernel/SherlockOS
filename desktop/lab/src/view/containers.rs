//! « Conteneurs » (lot L-11): the list, one card per container with its state, ports and
//! actions; a container's logs in place of the list.

use docker_engine::{Action, Container, Failure, Port, State};
use iced::widget::{Column, Space, column, container, row, text};
use iced::{Alignment, Color, Element, Length};
use sherlock_ui::component as ui;
use sherlock_ui::lab::{self as look, text as t};
use sherlock_ui::{color, metrics, theme, typography};

use crate::app::{App, LOGS, Logs, Message};

impl App {
    /// The logs open, while Docker runs.
    pub(super) fn open_logs(&self) -> Option<&Logs> {
        self.listed().and(self.logs.as_ref())
    }

    /// The containers, running first, in one scrolling card; or a line when there is none.
    pub(super) fn container_list<'a>(
        &'a self,
        containers: Vec<&'a Container>,
    ) -> Element<'a, Message> {
        if containers.is_empty() {
            return ui::description(t::NO_CONTAINER.get()).into();
        }
        list(containers, look::NARROW_LIST, move |c, narrow| {
            self.container_row(c, narrow)
        })
    }

    /// A container: its name, image and project; its state and ports; its actions. Docker's
    /// refusal of the last action, under it.
    fn container_row<'a>(&'a self, c: &'a Container, narrow: bool) -> Element<'a, Message> {
        let p = color::palette();
        let mut about = vec![c.image.as_str()];
        about.extend(c.project.as_deref());
        let names = column![
            ui::ellipsis(c.name.as_str()).font(typography::code()),
            ui::ellipsis(about.join(" · "))
                .size(typography::small_size())
                .color(p.text_secondary),
        ]
        .spacing(2)
        .width(Length::Fill);

        let (tint, said) = self.state(c);
        let mut state = column![state_line(tint, said)]
            .spacing(2)
            .width(look::STATE_WIDTH);
        if !c.ports.is_empty() {
            let ports: Vec<String> = c.ports.iter().map(port).collect();
            state = state.push(
                ui::ellipsis(ports.join(", "))
                    .font(typography::code())
                    .size(typography::code_small_size())
                    .color(p.text_secondary),
            );
        }
        if let Some(usage) = self.docker.usage.get(&c.id).filter(|_| c.state.running()) {
            let last = usage.last;
            state = state.push(
                ui::ellipsis(t::sbx_usage(usage.cpu, last.memory, last.limit))
                    .size(typography::small_size())
                    .color(p.text_secondary),
            );
        }
        let row = self.row_with_failure(c, names, state, self.actions(c), narrow);
        let p = color::palette();
        let mut shown = column![row];
        if self.container_shell_failed.as_deref() == Some(c.id.as_str()) {
            shown = shown.push(ui::description(t::SHELL_FAILED.get()).color(p.salmon_text));
        }
        match &self.details {
            Some((id, read)) if *id == c.id => shown.push(details(&c.id, read.as_ref())).into(),
            _ => shown.into(),
        }
    }

    /// A container's state: its dot's tint and what is said.
    pub(super) fn state(&self, c: &Container) -> (Color, String) {
        let p = color::palette();
        match c.state {
            State::Running => (
                p.accent.into(),
                c.started.map_or_else(
                    || t::CONTAINER_RUNNING.get().to_owned(),
                    |at| t::running_since(self.now - at),
                ),
            ),
            State::Paused => (p.amber.into(), t::CONTAINER_PAUSED.get().to_owned()),
            State::Restarting => (p.amber.into(), t::CONTAINER_RESTARTING.get().to_owned()),
            State::Exited => (p.text_tertiary.into(), t::CONTAINER_EXITED.get().to_owned()),
            State::Created => (
                p.text_tertiary.into(),
                t::CONTAINER_CREATED.get().to_owned(),
            ),
            State::Other => (p.text_tertiary.into(), t::CONTAINER_OTHER.get().to_owned()),
        }
    }

    /// A row of the list: its names, its state, its actions (under them when `narrow`), and
    /// Docker's refusal of the last action on it.
    pub(super) fn row_with_failure<'a>(
        &'a self,
        c: &'a Container,
        names: impl Into<Element<'a, Message>>,
        state: impl Into<Element<'a, Message>>,
        actions: Element<'a, Message>,
        narrow: bool,
    ) -> Element<'a, Message> {
        let (names, state) = (names.into(), state.into());
        let line: Element<'a, Message> = match narrow {
            false => row![names, state, actions]
                .spacing(metrics::GAP_ROW)
                .align_y(Alignment::Center)
                .height(look::ROW_HEIGHT)
                .into(),
            true => column![
                row![names, state]
                    .spacing(metrics::GAP_ROW)
                    .align_y(Alignment::Center)
                    .height(look::ROW_HEIGHT),
                actions,
            ]
            .spacing(metrics::GAP_TIGHT)
            .padding(iced::Padding::ZERO.bottom(metrics::GAP_ICON))
            .into(),
        };
        let failure = self
            .failed
            .as_ref()
            .filter(|(id, _)| *id == c.id)
            .map(|(_, f)| f);
        match failure {
            // What happened in our words; Docker's own, for who asks (lot UX-08).
            Some(failure) => column![
                line,
                ui::failure(
                    failure_text(failure),
                    failure_raw(failure),
                    self.failure_details,
                    Message::FailureDetails,
                )
            ]
            .padding(iced::Padding::ZERO.bottom(metrics::GAP_ICON))
            .into(),
            None => line,
        }
    }

    /// « Terminal » while it runs, « Démarrer » or « Arrêter », « Redémarrer » while it runs,
    /// « Journal », « Inspecter », « Supprimer » asking first; « En cours… » while Docker acts
    /// on it, and nothing else pressable meanwhile.
    fn actions<'a>(&'a self, c: &'a Container) -> Element<'a, Message> {
        let logs = ui::secondary_button(t::LOGS.get(), Some(Message::Logs(c.id.clone())));
        if self.remove_ask.as_deref() == Some(c.id.as_str()) {
            return row![
                ui::description(t::ct_remove_ask(&c.name)),
                ui::danger_button(
                    t::SBX_REMOVE.get(),
                    Some(Message::Act(c.id.clone(), Action::Remove))
                ),
                ui::secondary_button(t::CANCEL.get(), Some(Message::CancelRemoveContainer)),
            ]
            .spacing(metrics::GAP_ICON)
            .align_y(Alignment::Center)
            .wrap()
            .vertical_spacing(metrics::GAP_ICON)
            .into();
        }
        if self.busy.as_deref() == Some(c.id.as_str()) {
            return row![ui::description(t::WORKING.get()), logs]
                .spacing(metrics::GAP_ICON)
                .align_y(Alignment::Center)
                .into();
        }
        let free = self.busy.is_none();
        let act = |label: &'a str, action| {
            ui::secondary_button(label, free.then(|| Message::Act(c.id.clone(), action)))
        };
        let mut buttons = row![].spacing(metrics::GAP_ICON).align_y(Alignment::Center);
        buttons = match c.state.running() {
            true => buttons
                .push(ui::secondary_button(
                    t::TERMINAL.get(),
                    Some(Message::ContainerShell(c.id.clone())),
                ))
                .push(act(t::STOP.get(), Action::Stop))
                .push(act(t::RESTART.get(), Action::Restart)),
            false => buttons.push(act(t::START.get(), Action::Start)),
        };
        buttons
            .push(logs)
            .push(ui::secondary_button(
                t::CT_INSPECT.get(),
                Some(Message::Details(c.id.clone())),
            ))
            .push(ui::danger_button(
                t::SBX_REMOVE.get(),
                free.then(|| Message::AskRemoveContainer(c.id.clone())),
            ))
            .wrap()
            .vertical_spacing(metrics::GAP_ICON)
            .into()
    }

    /// Over the logs: their title and line, « Suivre » and « Retour ».
    pub(super) fn logs_heading<'a>(&'a self, logs: &'a Logs) -> Element<'a, Message> {
        let controls = row![
            ui::checkbox(t::FOLLOW.get(), logs.follow, Some(Message::Follow)),
            ui::secondary_button(t::BACK.get(), Some(Message::CloseLogs)),
        ]
        .spacing(metrics::GAP_ROW)
        .align_y(Alignment::Center);
        super::heading(
            t::logs_title(&logs.name),
            t::logs_line(look::LOG_TAIL),
            Some(controls.into()),
        )
    }

    /// The last lines, in the code font, kept at their end while followed.
    pub(super) fn logs_view<'a>(&'a self, logs: &'a Logs) -> Element<'a, Message> {
        let p = color::palette();
        let shown: Element<'a, Message> = match &logs.lines {
            None => ui::description(t::LOGS_READING.get()).into(),
            Some(Ok(lines)) if lines.is_empty() => ui::description(t::LOGS_EMPTY.get()).into(),
            Some(Ok(lines)) => text(lines.join("\n"))
                .font(typography::code())
                .size(typography::code_small_size())
                .line_height(text::LineHeight::Absolute(
                    typography::code_line_height().into(),
                ))
                .color(p.text_code)
                .into(),
            Some(Err(failure)) => ui::description(failure_text(failure))
                .color(p.salmon_text)
                .into(),
        };
        let (vertical, horizontal) = metrics::CODE_BLOCK_PADDING;
        let mut area = sherlock_ui::scroll::scroll(
            container(shown)
                .width(Length::Fill)
                .padding([vertical, horizontal]),
        )
        .id(LOGS)
        .height(Length::Fill);
        if logs.follow {
            area = area.anchor_bottom();
        }
        container(area)
            .width(Length::Fill)
            .height(Length::Fill)
            .style(theme::code_block)
            .into()
    }
}

/// A port as Docker's `ps` writes it: `8080→80/tcp` when published, `5432/tcp` otherwise.
pub fn port(port: &Port) -> String {
    let kind = if port.udp { "udp" } else { "tcp" };
    match port.public {
        Some(public) => format!("{public}→{}/{kind}", port.private),
        None => format!("{}/{kind}", port.private),
    }
}

/// `items` in one scrolling card, a row each, divided; narrower than `narrow_at`, a row puts its
/// actions under its name and state.
pub(super) fn list<'a>(
    items: Vec<&'a Container>,
    narrow_at: f32,
    row: impl Fn(&'a Container, bool) -> Element<'a, Message> + 'a,
) -> Element<'a, Message> {
    iced::widget::responsive(move |size| {
        let narrow = size.width < narrow_at;
        let mut rows = Column::new().spacing(look::ROW_GAP);
        for (n, c) in items.iter().enumerate() {
            if n > 0 {
                rows = rows.push(ui::divider());
            }
            rows = rows.push(row(c, narrow));
        }
        sherlock_ui::scroll::scroll(ui::card(rows).width(Length::Fill))
            .height(Length::Fill)
            .into()
    })
    .into()
}

/// A state's dot and what is said of it.
pub(super) fn state_line<'a>(tint: Color, said: String) -> Element<'a, Message> {
    let dot = container(Space::new())
        .width(look::DOT)
        .height(look::DOT)
        .style(look::dot(tint));
    row![dot, ui::ellipsis(said).size(typography::small_size())]
        .spacing(metrics::GAP_ICON)
        .align_y(Alignment::Center)
        .into()
}

/// Docker's own words for a failure, when it gave some: for « Détails ».
pub(super) fn failure_raw(failure: &Failure) -> Option<&str> {
    match failure {
        Failure::Refused(message) => Some(message),
        Failure::Gone | Failure::Silent => None,
    }
}

/// What the Lab says of a failure.
pub(super) fn failure_text(failure: &Failure) -> String {
    match failure {
        Failure::Gone => t::FAILED_GONE.get().to_owned(),
        Failure::Refused(message) => t::failed_refused(message),
        Failure::Silent => t::FAILED_SILENT.get().to_owned(),
    }
}

/// Docker's restart policy in words; one it may add later, as Docker writes it.
fn restart_policy(policy: &str) -> String {
    let said = match policy {
        "no" => t::CT_RESTART_NO,
        "always" => t::CT_RESTART_ALWAYS,
        "unless-stopped" => t::CT_RESTART_UNLESS_STOPPED,
        "on-failure" => t::CT_RESTART_ON_FAILURE,
        other => return other.to_owned(),
    };
    said.get().to_owned()
}

/// A container's details under its row (lot L-27): its image, command, when it was made, its
/// exit, restart policy, mounts, networks and its variables' names.
fn details<'a>(
    id: &str,
    read: Option<&'a Result<docker_engine::inspect::Inspect, Failure>>,
) -> Element<'a, Message> {
    let p = color::palette();
    let said: Element<'_, Message> = match read {
        None => ui::description(t::CT_DETAILS_READING.get()).into(),
        Some(Err(failure)) => ui::description(failure_text(failure))
            .color(p.salmon_text)
            .into(),
        Some(Ok(i)) => {
            let line = |label: &'static str, value: String| {
                row![
                    ui::body(label)
                        .font(typography::ui_medium())
                        .width(look::FIELD_LABEL_WIDTH),
                    ui::description(value).width(Length::Fill),
                ]
                .spacing(metrics::GAP_ROW)
            };
            let none = || t::CT_NONE.get().to_owned();
            let or_none = |items: Vec<String>| match items.is_empty() {
                true => none(),
                false => items.join("\n"),
            };
            // Its identifier as `docker` shows it, twelve digits, with the kit's copy button
            // (lot UX-33b): what a command of `docker` is given.
            let short: String = id.chars().take(12).collect();
            let copy = sherlock_ui::confirm::copy_icon_button(
                sherlock_ui::confirm::COPY.get(),
                Some(Message::Copy(short.clone())),
            );
            let identifier = row![
                ui::body(t::CT_ID.get())
                    .font(typography::ui_medium())
                    .width(look::FIELD_LABEL_WIDTH),
                ui::description(short).font(typography::code()),
                copy,
            ]
            .spacing(metrics::GAP_ROW)
            .align_y(Alignment::Center);
            let mut lines = column![
                identifier,
                line(t::CT_IMAGE.get(), i.image.clone()),
                line(t::CT_COMMAND.get(), i.command.clone()),
                line(
                    t::CT_CREATED.get(),
                    i.created
                        .chars()
                        .take(19)
                        .collect::<String>()
                        .replace('T', " ")
                ),
            ]
            .spacing(metrics::GAP_TIGHT);
            if let Some(code) = i.exit_code {
                lines = lines.push(line(t::CT_EXIT.get(), code.to_string()));
            }
            lines
                .push(line(t::CT_RESTART.get(), restart_policy(&i.restart)))
                .push(line(
                    t::CT_MOUNTS.get(),
                    or_none(
                        i.mounts
                            .iter()
                            .map(|(from, to, rw)| t::ct_mount(from, to, *rw))
                            .collect(),
                    ),
                ))
                .push(line(t::CT_NETWORKS.get(), or_none(i.networks.clone())))
                .push(line(
                    t::CT_VARIABLES.get(),
                    match i.variables.is_empty() {
                        true => none(),
                        false => t::ct_variables(&i.variables.join(", ")),
                    },
                ))
                .into()
        }
    };
    container(said)
        .padding(iced::Padding::ZERO.bottom(metrics::GAP_ICON))
        .width(Length::Fill)
        .into()
}
