//! « Bacs à sable » (lot L-12): the form of a new sandbox, then the list, one row per sandbox
//! with its state, its network and its actions; « Jeter » asks first.

use docker_engine::sandbox::{self, BASES, Change};
use docker_engine::{Action, Container, State};
use iced::widget::{Column, column, row};
use iced::{Alignment, Element, Length};
use sherlock_ui::component as ui;
use sherlock_ui::lab::{self as look, text as t};
use sherlock_ui::{color, metrics, typography};

use super::containers::{failure_text, list, state_line};
use crate::app::{App, Message};

impl App {
    /// The form when open, then the sandboxes; Docker's state when it does not run.
    pub(super) fn sandboxes_section(&self) -> Element<'_, Message> {
        let Some(sandboxes) = self.listed(true) else {
            return self.engine_notice();
        };
        let mut content = Column::new().spacing(look::PAGE_GAP);
        if let Some(form) = self.form_view() {
            content = content.push(form);
        }
        content = match sandboxes.is_empty() {
            true => content.push(ui::description(t::NO_SANDBOX.get())),
            false => content.push(list(sandboxes, look::NARROW_SANDBOXES, move |c, narrow| {
                self.sandbox_row(c, narrow)
            })),
        };
        content.into()
    }

    /// The name, the image, « Créer » and « Annuler »; under them, what is wrong with the name
    /// or why Docker did not make it, else what a sandbox is.
    fn form_view(&self) -> Option<Element<'_, Message>> {
        let form = self.form.as_ref()?;
        let p = color::palette();
        let free = !form.creating;
        let taken = form.taken(self);
        let ready = free && sandbox::valid_name(&form.name) && !taken;
        let field = ui::text_field(
            t::SANDBOX_NAME.get(),
            &form.name,
            free.then_some(Message::SandboxName as fn(String) -> Message),
        )
        .on_submit_maybe(ready.then_some(Message::CreateSandbox))
        .width(look::NAME_FIELD_WIDTH);
        let base = ui::dropdown(
            BASES.to_vec(),
            Some(form.base),
            Message::SandboxBase,
            look::BASE_MENU_WIDTH,
        );
        let create = match form.creating {
            true => t::CREATING.get(),
            false => t::CREATE.get(),
        };
        let line = row![
            field,
            base,
            ui::primary_button(create, ready.then_some(Message::CreateSandbox)),
            ui::secondary_button(t::CANCEL.get(), free.then_some(Message::CancelSandbox)),
        ]
        .spacing(metrics::GAP_ICON)
        .align_y(Alignment::Center)
        // A narrow window takes the buttons to the next line.
        .wrap()
        .vertical_spacing(metrics::GAP_ICON);
        let said = match (&form.failed, taken) {
            (Some(failure), _) => ui::description(failure_text(failure)).color(p.salmon_text),
            (None, true) => ui::description(t::SANDBOX_NAME_TAKEN.get()).color(p.salmon_text),
            (None, false) if !form.name.is_empty() && !sandbox::valid_name(&form.name) => {
                ui::description(t::SANDBOX_NAME_RULE.get()).color(p.salmon_text)
            }
            _ => ui::description(t::SANDBOX_SEALED.get()),
        };
        Some(
            ui::card(column![line, said].spacing(metrics::GAP_ICON))
                .width(Length::Fill)
                .into(),
        )
    }

    /// A sandbox: its name and image; its state and network; its actions.
    fn sandbox_row<'a>(&'a self, c: &'a Container, narrow: bool) -> Element<'a, Message> {
        let p = color::palette();
        let names = column![
            ui::ellipsis(c.name.as_str()).font(typography::CODE),
            ui::ellipsis(c.image.as_str())
                .size(typography::SMALL_SIZE)
                .color(p.text_secondary),
        ]
        .spacing(2)
        .width(Length::Fill);
        let (tint, said) = match c.state {
            State::Paused => (p.amber.into(), t::SANDBOX_FROZEN.get().to_owned()),
            _ => self.state(c),
        };
        let network = match c.networked {
            true => ui::ellipsis(t::NETWORK_OPEN.get()).color(p.amber_text),
            false => ui::ellipsis(t::NETWORK_CUT.get()).color(p.text_secondary),
        };
        let state = column![state_line(tint, said), network.size(typography::SMALL_SIZE)]
            .spacing(2)
            .width(look::STATE_WIDTH);
        let line = self.row_with_failure(c, names, state, self.sandbox_actions(c), narrow);
        match self.shell_failed.as_deref() == Some(c.id.as_str()) {
            true => column![
                line,
                ui::description(t::SHELL_FAILED.get()).color(p.salmon_text)
            ]
            .into(),
            false => line,
        }
    }

    /// « Terminal », « Figer », the network, « Jeter » while it runs; « Reprendre » frozen;
    /// « Lancer » stopped. « Jeter » asks first; « En cours… » while Docker acts on it.
    fn sandbox_actions<'a>(&'a self, c: &'a Container) -> Element<'a, Message> {
        let id = &c.id;
        let buttons = row![].spacing(metrics::GAP_ICON).align_y(Alignment::Center);
        if self.confirm.as_ref() == Some(id) {
            return buttons
                .push(ui::description(t::throw_away_ask(&c.name)))
                .push(ui::danger_button(
                    t::THROW_AWAY.get(),
                    Some(Message::Change(id.clone(), Change::ThrowAway)),
                ))
                .push(ui::secondary_button(
                    t::CANCEL.get(),
                    Some(Message::CancelThrowAway),
                ))
                .into();
        }
        if self.busy.as_ref() == Some(id) {
            return ui::description(t::WORKING.get()).into();
        }
        let free = self.busy.is_none();
        let press =
            |label: &'a str, message: Message| ui::secondary_button(label, free.then_some(message));
        let change = |change| Message::Change(id.clone(), change);
        let network = match c.networked {
            true => press(t::CUT_NETWORK.get(), change(Change::CutNetwork)),
            false => press(t::OPEN_NETWORK.get(), change(Change::OpenNetwork)),
        };
        let buttons = match c.state {
            State::Running => buttons
                .push(press(t::TERMINAL.get(), Message::Shell(id.clone())))
                .push(press(t::FREEZE.get(), change(Change::Freeze)))
                .push(network),
            State::Paused => buttons
                .push(press(t::THAW.get(), change(Change::Thaw)))
                .push(network),
            _ => buttons.push(press(
                t::LAUNCH.get(),
                Message::Act(id.clone(), Action::Start),
            )),
        };
        buttons
            .push(ui::danger_button(
                t::THROW_AWAY.get(),
                free.then(|| Message::AskThrowAway(id.clone())),
            ))
            .into()
    }
}
