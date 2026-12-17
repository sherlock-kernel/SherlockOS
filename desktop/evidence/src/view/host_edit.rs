//! The sheet « Modifier… » of a saved server and the question before removing one (lot E-43).

use iced::widget::{Column, column, container, opaque, row, space};
use iced::{Alignment, Element, Length};
use sherlock_ui::component as ui;
use sherlock_ui::texts::evidence as t;
use sherlock_ui::{color, metrics, theme, typography};

use crate::app::{App, HOST_NAME_FIELD, HostField, HostMessage, HostSheet, Message};
use crate::hosts::SavedHost;

/// As wide as the sheet « Se connecter à un serveur… ».
const SHEET_WIDTH: f32 = 460.0;
/// The port's field.
const PORT_WIDTH: f32 = 96.0;

fn send(message: HostMessage) -> Message {
    Message::Host(message)
}

/// A field under its label; Enter saves.
fn labelled<'a>(label: &'a str, value: &'a str, field: HostField) -> Element<'a, Message> {
    column![
        ui::body(label)
            .size(typography::small_size())
            .color(color::palette().text_secondary),
        ui::text_field(label, value, None)
            .on_input(move |text| send(HostMessage::Input(field, text)))
            .on_submit(send(HostMessage::Save)),
    ]
    .spacing(metrics::GAP_TIGHT)
    .into()
}

impl App {
    pub(crate) fn host_sheet<'a>(&'a self, sheet: &'a HostSheet) -> Element<'a, Message> {
        let name = column![
            ui::body(t::HOST_NAME.get())
                .size(typography::small_size())
                .color(color::palette().text_secondary),
            ui::text_field(t::HOST_NAME.get(), &sheet.name, None)
                .id(HOST_NAME_FIELD)
                .on_input(|text| send(HostMessage::Input(HostField::Name, text)))
                .on_submit(send(HostMessage::Save)),
        ]
        .spacing(metrics::GAP_TIGHT);
        let mut card = column![
            ui::body(t::host_edit_title(&sheet.title))
                .font(typography::ui_semibold())
                .size(typography::card_title_size()),
            ui::description(t::HOST_EDIT_HINT),
            name,
            labelled(t::HOST_GROUP.get(), &sheet.group, HostField::Group),
        ]
        .spacing(metrics::PREVIEW_GAP);
        // The machine of an SSH host saved here; one written by hand keeps its file's.
        if sheet.ssh && sheet.by_hand {
            card = card.push(ui::description(t::HOST_BY_HAND));
        } else if sheet.ssh {
            card = card
                .push(
                    row![
                        container(labelled(
                            t::CONNECT_HOST.get(),
                            &sheet.machine,
                            HostField::Machine
                        ))
                        .width(Length::Fill),
                        container(labelled(
                            t::CONNECT_PORT.get(),
                            &sheet.port,
                            HostField::Port
                        ))
                        .width(PORT_WIDTH),
                    ]
                    .spacing(metrics::BUTTON_STACK_GAP),
                )
                .push(labelled(t::LOGIN_USER.get(), &sheet.user, HostField::User));
        }
        // Its bookmarks, renamed in place; their paths stay the server's.
        if !sheet.bookmarks.is_empty() {
            let mut marks = Column::new()
                .spacing(metrics::GAP_TIGHT)
                .push(ui::section_label(t::HOST_BOOKMARKS.get()));
            for (i, mark) in sheet.bookmarks.iter().enumerate() {
                marks = marks.push(
                    row![
                        container(
                            ui::text_field(t::HOST_NAME.get(), &mark.name, None)
                                .on_input(move |text| {
                                    send(HostMessage::Input(HostField::Bookmark(i), text))
                                })
                                .on_submit(send(HostMessage::Save)),
                        )
                        .width(Length::FillPortion(2)),
                        container(
                            ui::ellipsis(mark.path.clone())
                                .font(typography::code())
                                .size(typography::code_small_size())
                                .color(color::palette().text_tertiary),
                        )
                        .width(Length::FillPortion(3)),
                    ]
                    .spacing(metrics::GAP_ICON)
                    .align_y(Alignment::Center),
                );
            }
            card = card.push(marks);
        }
        let favourite = row![
            ui::toggle(sheet.favourite, Some(|on| send(HostMessage::Favourite(on)))),
            ui::description(t::HOST_FAVOURITE),
        ]
        .spacing(metrics::GAP_ICON)
        .align_y(Alignment::Center);
        card = card.push(favourite);
        if let Some(error) = &sheet.error {
            card = card.push(ui::description(error.as_str()).color(color::palette().salmon_text));
        }
        let card = card.push(
            row![
                ui::danger_button(
                    t::HOST_REMOVE.get(),
                    Some(send(HostMessage::AskRemove(sheet.alias.clone())))
                ),
                space::horizontal(),
                ui::secondary_button(t::CANCEL.get(), Some(send(HostMessage::Cancel))),
                ui::primary_button(t::HOST_SAVE.get(), Some(send(HostMessage::Save))),
            ]
            .spacing(metrics::BUTTON_STACK_GAP),
        );
        let panel = ui::floating_panel(card, SHEET_WIDTH);
        opaque(container(panel).center(Length::Fill).style(theme::scrim))
    }

    /// The question before a saved server leaves the vault, Inquiry's list with it.
    pub(crate) fn remove_host_dialog<'a>(&'a self, host: &'a SavedHost) -> Element<'a, Message> {
        let card = column![
            ui::body(t::host_remove_question(&host.name))
                .font(typography::ui_semibold())
                .size(typography::card_title_size()),
            ui::description(t::HOST_REMOVE_DETAIL),
            row![
                space::horizontal(),
                ui::secondary_button(t::CANCEL.get(), Some(send(HostMessage::RemoveCancel))),
                ui::danger_button(
                    t::HOST_REMOVE_CONFIRM.get(),
                    Some(send(HostMessage::RemoveConfirm))
                ),
            ]
            .spacing(metrics::BUTTON_STACK_GAP),
        ]
        .spacing(metrics::PREVIEW_GAP);
        let panel = ui::floating_panel(card, metrics::DIALOG_WIDTH);
        opaque(container(panel).center(Length::Fill).style(theme::scrim))
    }
}
