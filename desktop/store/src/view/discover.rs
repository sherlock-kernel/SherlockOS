//! « Découvrir » (lots ST-04 and ST-06b): the lines of the catalog's state, the applications
//! SherlockOS puts forward, the latest released, the modules, then a tile per category. One
//! scroll for the whole page; each part's columns follow its width.

use iced::widget::{Column, column, container, responsive, row, space};
use iced::{Alignment, Element, Length};
use sherlock_ui::categories::Category;
use sherlock_ui::component as ui;
use sherlock_ui::modules::Module;
use sherlock_ui::scroll::scroll;
use sherlock_ui::store::{self as look, text as t};
use sherlock_ui::{color, metrics, typography};

use super::{category_tile, columns, flathub_age, rows};
use crate::app::{App, Message};
use crate::shelf::{Scope, Shelf};

impl App {
    pub(super) fn discover<'a>(&'a self, shelf: &'a Shelf) -> Element<'a, Message> {
        responsive(move |size| {
            let mut page = Column::new().spacing(look::SHEET_GAP);
            if !self.online {
                page = page.push(ui::warning(t::OFFLINE_BANNER.get()));
            }
            if shelf.truncated {
                page = page.push(ui::warning(t::TRUNCATED.get()));
            }
            if let Some(days) = flathub_age(shelf) {
                page = page.push(ui::description(t::flathub_age(days)));
            }
            let cards = columns(size.width, look::CARD_MIN_WIDTH);
            for (heading, indexes) in [
                (t::FEATURED.get(), &self.featured),
                (t::RECENT.get(), &self.recent),
            ] {
                let items: Vec<Element<'a, Message>> = indexes
                    .iter()
                    .filter_map(|&index| shelf.get(index))
                    .map(|entry| self.card(entry))
                    .collect();
                if !items.is_empty() {
                    page = page.push(part(heading, rows(cards, items)));
                }
            }
            if let Some(modules) = self.discover.modules.as_ref().filter(|m| !m.is_empty()) {
                let tiles = modules
                    .iter()
                    .map(|&(module, installed)| module_tile(module, installed))
                    .collect();
                let mut part_of =
                    column![rows(columns(size.width, look::TILE_MIN_WIDTH * 1.5), tiles)]
                        .spacing(metrics::GAP_TIGHT);
                if self.open_failed {
                    part_of = part_of.push(
                        ui::description(t::OPEN_FAILED.get()).color(color::palette().salmon_text),
                    );
                }
                page = page.push(part(t::MODULES.get(), part_of));
            }
            let tiles: Vec<Element<'a, Message>> = Category::STORE
                .into_iter()
                .map(|c| (c, shelf.count(Scope::Category(c))))
                .filter(|(_, count)| *count > 0)
                .map(|(category, count)| category_tile(category, count))
                .collect();
            page = page.push(part(
                t::CATEGORIES.get(),
                rows(columns(size.width, look::TILE_MIN_WIDTH), tiles),
            ));
            scroll(page).into()
        })
        .into()
    }
}

/// A part of the page under its heading.
fn part<'a>(heading: &str, content: impl Into<Element<'a, Message>>) -> Element<'a, Message> {
    column![ui::nav_section(heading), content.into()]
        .spacing(metrics::GAP_TIGHT)
        .into()
}

/// A module: its name, what it brings, and « Ajouté » or the way to Control Room, where modules
/// are added (ADR 0060: its plan, the password, the progress).
fn module_tile<'a>(module: Module, installed: bool) -> Element<'a, Message> {
    let p = color::palette();
    let state: Element<'a, Message> = match installed {
        true => ui::description(t::MODULE_INSTALLED.get())
            .color(p.accent_text)
            .into(),
        false => ui::secondary_button(t::MODULE_ADD.get(), Some(Message::OpenModules)).into(),
    };
    let content = column![
        ui::body(module.name().get()).font(typography::UI_SEMIBOLD),
        ui::description(module.about().get()),
        space().height(Length::Fill),
        row![space::horizontal(), state].align_y(Alignment::Center),
    ]
    .spacing(metrics::GAP_TIGHT);
    ui::card(container(content).height(look::MODULE_HEIGHT))
        .width(Length::Fill)
        .into()
}
