//! The bar of the search's tokens (lot E-15), under the toolbar while searching: « Type »,
//! « Date » and « Taille », each opening its menu, where the search looks, and a way to
//! forget them all.

use iced::widget::{Row, column, container, space, text};
use iced::{Alignment, Element, Length};

use sherlock_ui::component as ui;
use sherlock_ui::evidence as more;
use sherlock_ui::texts::evidence as t;
use sherlock_ui::{color, metrics, typography};

use crate::app::{App, Message, Token};
use crate::filter::Scope;

/// The window's width from which the line says that a sentence became the tokens.
const SENTENCE_SAID_FROM: f32 = 1000.0;

impl App {
    pub(super) fn filter_bar(&self) -> Element<'_, Message> {
        if !self.filter_bar_shown() {
            return space().height(0).into();
        }
        let filters = &self.filters;
        let tokens = [
            (Token::Kind, !filters.kinds.is_empty()),
            (Token::Date, filters.date.is_some()),
            (Token::Size, filters.size.is_some()),
            (Token::Tag, !filters.tags.is_empty()),
        ];
        let mut line = Row::new()
            .spacing(metrics::GAP_TIGHT)
            .align_y(Alignment::Center);
        for (token, set) in tokens {
            line = line.push(ui::chip(
                self.token_label(token),
                set,
                Some(Message::TokenMenu(token)),
            ));
        }
        // Narrow, a sentence read leaves « Effacer » to « Chercher tel quel » and Escape.
        let wide = self.size.width >= SENTENCE_SAID_FROM;
        if filters.any() && (wide || self.understood.is_none()) {
            line = line.push(ui::chip(
                t::FILTER_CLEAR,
                false,
                Some(Message::ClearFilters),
            ));
        }
        // A sentence read as these tokens (lot SH-11): said where the line has room, and
        // undone.
        if self.understood.is_some() {
            if wide {
                line = line.push(
                    text(t::SENTENCE_READ.get())
                        .size(typography::small_size())
                        .color(color::palette().text_tertiary)
                        .wrapping(text::Wrapping::None),
                );
            }
            line = line.push(ui::chip(
                t::SENTENCE_AS_TYPED,
                false,
                Some(Message::SearchAsTyped),
            ));
        }
        let scope = ui::segmented(vec![
            (
                t::SCOPE_FOLDER.get(),
                filters.scope == Scope::Folder,
                Some(Message::SetScope(Scope::Folder)),
            ),
            (
                t::SCOPE_SUBFOLDERS.get(),
                filters.scope == Scope::Subfolders,
                Some(Message::SetScope(Scope::Subfolders)),
            ),
        ]);
        let line = line
            .push(space().width(Length::Fill))
            .push(container(scope).width(more::SCOPE_WIDTH));
        column![
            container(line)
                .height(more::FILTER_BAR_HEIGHT)
                .padding([0.0, metrics::TOOLBAR_PADDING])
                .align_y(Alignment::Center),
            ui::divider(),
        ]
        .into()
    }
}
