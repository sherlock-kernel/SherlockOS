//! The file picker's bar (lot D-75), between the listing and the status bar: the name to save
//! under, the application's filter and choices, « Ouvrir en lecture seule », then « Annuler »
//! and the button that accepts. And the question asked before a file is replaced.

use iced::widget::{Row, column, container, opaque, row, space};
use iced::{Alignment, Element, Length};

use file_chooser::Mode;
use sherlock_ui::component as ui;
use sherlock_ui::texts::evidence as t;
use sherlock_ui::theme;
use sherlock_ui::{color, metrics, typography};

use crate::app::{App, Message, PICK_NAME, PickMessage, Picking};

/// The width of a filter's or a choice's list.
const LIST_WIDTH: f32 = 200.0;

/// An entry of a list: shown by its label, told apart by its index.
#[derive(Debug, Clone)]
struct Labeled {
    index: usize,
    label: String,
}

impl PartialEq for Labeled {
    fn eq(&self, other: &Self) -> bool {
        self.index == other.index
    }
}

impl std::fmt::Display for Labeled {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(&self.label)
    }
}

fn send(message: PickMessage) -> Message {
    Message::Pick(message)
}

impl App {
    /// The title bar's text in the picker: its title, and who asks.
    pub(super) fn pick_title(&self, picking: &Picking) -> Row<'_, Message> {
        let mut line = row![ui::body(picking.title()).font(typography::UI_SEMIBOLD)]
            .spacing(metrics::GAP_ICON)
            .align_y(Alignment::Center);
        if let Some(app) = file_chooser::short_app_name(&picking.request.app_id) {
            // `zen` of `app.zen_browser.zen`, named as a name: « Zen ».
            let mut chars = app.chars();
            let named: String = chars
                .next()
                .map(|c| c.to_uppercase().chain(chars).collect())
                .unwrap_or_default();
            line = line.push(ui::body(t::pick_for(&named)).color(color::palette().text_tertiary));
        }
        line
    }

    /// The picker's bar, under the listing.
    pub(super) fn pick_bar<'a>(&'a self, picking: &'a Picking) -> Element<'a, Message> {
        let mut rows = column![].spacing(metrics::GAP_ICON);
        if picking.mode() == Mode::Save {
            let field = ui::text_field(
                t::PICK_NAME_PLACEHOLDER.get(),
                &picking.name,
                Some(|name| send(PickMessage::Name(name))),
            )
            .id(PICK_NAME)
            .on_submit(send(PickMessage::NameSubmit))
            .width(Length::Fill);
            rows = rows.push(
                row![ui::body(t::PICK_NAME.get()), field]
                    .spacing(metrics::GAP_ICON)
                    .align_y(Alignment::Center),
            );
        }
        let mut line = Row::new()
            .spacing(metrics::GAP_ICON)
            .align_y(Alignment::Center);
        let filters = &picking.request.filters;
        if !filters.is_empty() && !picking.wants_folders() {
            let entries: Vec<Labeled> = filters
                .iter()
                .enumerate()
                .map(|(index, f)| Labeled {
                    index,
                    label: f.name.clone(),
                })
                .collect();
            let chosen = picking.filter.and_then(|i| entries.get(i).cloned());
            line = line.push(ui::body(t::PICK_FILTER.get())).push(ui::dropdown(
                entries,
                chosen,
                |l: Labeled| send(PickMessage::Filter(l.index)),
                LIST_WIDTH,
            ));
        }
        for (i, choice) in picking.request.choices.iter().enumerate() {
            let value = picking.values.get(i).cloned().unwrap_or_default();
            if choice.is_check() {
                let on = value == "true";
                let next = if on { "false" } else { "true" };
                line = line.push(ui::checkbox_sending(
                    &choice.label,
                    on,
                    Some(send(PickMessage::Choice(i, next.to_owned()))),
                ));
                continue;
            }
            let entries: Vec<Labeled> = choice
                .options
                .iter()
                .enumerate()
                .map(|(index, (_, label))| Labeled {
                    index,
                    label: label.clone(),
                })
                .collect();
            let chosen = choice
                .options
                .iter()
                .position(|(id, _)| *id == value)
                .and_then(|i| entries.get(i).cloned());
            let ids: Vec<String> = choice.options.iter().map(|(id, _)| id.clone()).collect();
            line = line.push(ui::body(&choice.label)).push(ui::dropdown(
                entries,
                chosen,
                move |l: Labeled| {
                    let id = ids.get(l.index).cloned().unwrap_or_default();
                    send(PickMessage::Choice(i, id))
                },
                LIST_WIDTH,
            ));
        }
        if picking.mode() == Mode::Open && !picking.request.directory {
            line = line.push(ui::checkbox(
                t::PICK_READ_ONLY.get(),
                picking.read_only,
                Some(|on| send(PickMessage::ReadOnly(on))),
            ));
        }
        if picking.mode() == Mode::SaveFiles {
            line = line.push(
                ui::body(t::pick_files(picking.request.files.len()))
                    .color(color::palette().text_tertiary),
            );
        }
        let accept = self.pick_can_accept().then_some(send(PickMessage::Accept));
        line = line
            .push(space::horizontal())
            .push(ui::secondary_button(
                t::CANCEL.get(),
                Some(send(PickMessage::Cancel)),
            ))
            .push(ui::primary_button(&picking.accept, accept));
        rows = rows.push(line);
        container(rows)
            .width(Length::Fill)
            .padding([metrics::GAP_ICON, metrics::TOOLBAR_PADDING])
            .into()
    }

    /// « "rapport.pdf" existe déjà dans ce dossier. » before a save replaces it.
    pub(super) fn pick_replace_dialog(&self) -> Option<Element<'_, Message>> {
        let target = self.picking.as_ref()?.replace.as_ref()?;
        let name = target
            .file_name()
            .map(|n| n.to_string_lossy().into_owned())
            .unwrap_or_default();
        let actions = row![
            space::horizontal(),
            ui::secondary_button(t::CANCEL.get(), Some(send(PickMessage::Replace(false)))),
            ui::danger_button(t::REPLACE.get(), Some(send(PickMessage::Replace(true)))),
        ]
        .spacing(metrics::BUTTON_STACK_GAP);
        let card = column![
            ui::body(t::already_exists(&crate::pathbar::visible(&name)))
                .font(typography::UI_SEMIBOLD)
                .size(typography::CARD_TITLE_SIZE),
            ui::description(t::PICK_REPLACE_DETAIL),
            actions,
        ]
        .spacing(metrics::PREVIEW_GAP);
        let panel = ui::floating_panel(card, metrics::DIALOG_WIDTH * 1.2);
        Some(opaque(
            container(panel).center(Length::Fill).style(theme::scrim),
        ))
    }
}
