//! What « Manettes » draws (lot J-52), after the board `JeuManettes`: one card per controller,
//! its name, the tag « Utilisée » on the one pressed last, how it is joined and its charge,
//! « Tester la vibration » when it can vibrate; beside them the card « Boutons », the map of the
//! game mode's buttons in the marks of the controller used last. No controller: a sentence that
//! says how to make one appear.

use iced::widget::{Space, button, column, container, row};
use iced::{Alignment, Length};
use sherlock_ui::games::{self as look, text as t};
use sherlock_ui::icon::Icon;
use sherlock_ui::typography;
use system_services::bluetooth;

use super::{Part, label, muted, pressing, title};
use crate::app::controllers::{Found, Pick, Search};
use crate::app::{App, Message, Target};
use crate::input::Input;
use crate::pad::{Controller, Link};

impl App {
    /// The page: the cards on the left, « Boutons » on the right.
    pub(super) fn controllers_page(&self) -> Part<'_> {
        if let Some(search) = &self.pads.search {
            return self.search_page(search);
        }
        let mut cards = column![title(t::CONTROLLERS.get(), look::page_title_size())]
            .spacing(look::SMALL_GAP)
            .width(Length::Fill);
        if self.controllers.is_empty() {
            cards = cards.push(
                column![
                    label(t::NO_CONTROLLER.get(), look::body_size())
                        .font(typography::ui_semibold()),
                    muted(t::NO_CONTROLLER_LINE.get(), look::meta_size()),
                ]
                .spacing(4),
            );
        }
        for pad in &self.controllers {
            cards = cards.push(self.controller_card(pad));
        }
        let pair = Target::Pair(Pick::Open);
        let focused = self.is_focused(&pair);
        cards = cards.push(pressing(
            self.shows_press(&pair),
            button(
                row![
                    sherlock_ui::component::icon(
                        Icon::Bluetooth,
                        look::QUICK_ICON,
                        sherlock_ui::color::palette().text_primary,
                    ),
                    label(t::PAIR_OPEN.get(), look::body_size()).font(typography::ui_medium()),
                ]
                .spacing(look::TIGHT + 2.0)
                .align_y(Alignment::Center),
            )
            .padding([16.0, look::TAB_PADDING + 4.0])
            .on_press(Message::Activate(pair)),
            look::action(focused),
        ));
        row![cards, self.buttons_card()]
            .spacing(look::GAP)
            .align_y(Alignment::Start)
            .into()
    }

    /// One controller: its icon, its name and its tag, « Bluetooth · Batterie 80 % », and
    /// « Tester la vibration ».
    fn controller_card<'a>(&self, pad: &'a Controller) -> Part<'a> {
        let mut name =
            row![label(pad.name.as_str(), look::body_size()).font(typography::ui_semibold())]
                .spacing(look::TIGHT + 2.0)
                .align_y(Alignment::Center);
        if self.pads.is_used(pad) {
            name = name.push(
                container(
                    label(t::CONTROLLER_USED.get(), look::overline_size())
                        .font(typography::ui_semibold()),
                )
                .padding([3.0, 9.0])
                .style(look::tag),
            );
        }
        let mut words = column![name].spacing(4).width(Length::Fill);
        if let Some(line) = self.controller_line(pad) {
            words = words.push(muted(line, look::meta_size()));
        }
        let badge = container(sherlock_ui::component::icon(
            Icon::Gamepad,
            look::CONTROLLER_ICON,
            sherlock_ui::color::palette().text_primary,
        ))
        .center(look::SERVICE_BADGE)
        .style(look::service_badge);
        let mut line = row![badge, words]
            .spacing(look::SMALL_GAP + 4.0)
            .align_y(Alignment::Center);
        if pad.rumble {
            let target = Target::Rumble(pad.device.clone());
            let focused = self.is_focused(&target);
            line = line.push(pressing(
                self.shows_press(&target),
                button(
                    label(t::RUMBLE_TEST.get(), look::meta_size()).font(typography::ui_medium()),
                )
                .padding([12.0, look::TAB_PADDING + 4.0])
                .on_press(Message::Activate(target)),
                look::action(focused),
            ));
        }
        container(line)
            .padding([14.0, look::PANEL_PADDING])
            .width(Length::Fill)
            .center_y(look::PAD_CARD)
            .style(look::panel)
            .into()
    }

    /// « Bluetooth · Batterie 80 % », « USB · Sur secteur »: only what the driver says.
    pub(crate) fn controller_line(&self, pad: &Controller) -> Option<String> {
        let details = self.pads.details(pad);
        let link = details.link.map(|link| match link {
            Link::Usb => t::LINK_USB.get().to_owned(),
            Link::Bluetooth => t::BLUETOOTH.get().to_owned(),
        });
        let power = if details.charging {
            Some(t::ON_POWER.get().to_owned())
        } else {
            pad.battery
                .map(|percent| sherlock_ui::t!("games-battery", percent = percent))
        };
        match (link, power) {
            (Some(link), Some(power)) => Some(sherlock_ui::t!(
                "games-controller-line",
                link = link,
                power = power
            )),
            (one, other) => one.or(other),
        }
    }

    /// « Boutons »: what each button does, in the marks of the controller used last, whatever
    /// the input used now.
    fn buttons_card(&self) -> Part<'_> {
        use look::Button::*;
        let map = [
            (Some(South), t::HINT_SELECT),
            (Some(East), t::HINT_BACK),
            (Some(West), t::BUTTONS_OPTIONS),
            (Some(North), t::SEARCH),
            (Some(Shoulders), t::BUTTONS_SECTIONS),
            (Some(Start), t::HINT_MENU),
            (None, t::BUTTONS_QUICK),
        ];
        let rows = map.into_iter().map(|(button, words)| {
            let mark = match button {
                Some(button) => self.mark_in(Input::Controller, button, false, 1.0),
                None => guide_mark(),
            };
            row![mark, muted(words.get(), look::body_size() - 1.0)]
                .spacing(look::SMALL_GAP)
                .height(look::BUTTONS_ROW)
                .align_y(Alignment::Center)
                .into()
        });
        container(
            column![title(t::BUTTONS.get(), look::section_title_size())]
                .push(Space::new().height(look::TIGHT / 2.0))
                .extend(rows),
        )
        .padding([18.0, look::PANEL_PADDING])
        .width(look::FACTS_WIDTH)
        .style(look::panel)
        .into()
    }
}

impl App {
    /// « Appairer une manette Bluetooth » (lot J-52b): what to do, then the controllers found
    /// around, A pairing one; the agent's code to confirm when it asks.
    fn search_page<'a>(&'a self, search: &'a Search) -> Part<'a> {
        let mut page = column![
            title(t::PAIR_OPEN.get(), look::page_title_size()),
            muted(t::PAIR_LINE.get(), look::body_size()),
        ]
        .spacing(look::SMALL_GAP)
        .max_width(look::PAGE_WIDTH);
        if let Some(failure) = search.failure {
            page = page.push(
                label(failure.get(), look::meta_size() + 1.0)
                    .color(sherlock_ui::color::palette().amber_text),
            );
        }
        if let Some((asked, _)) = &search.asked {
            let code = match asked {
                bluetooth::Asked::Confirm(code)
                | bluetooth::Asked::Type(code)
                | bluetooth::Asked::Show(code) => code,
            };
            let confirm = Target::Pair(Pick::Confirm);
            let focused = self.is_focused(&confirm);
            let card = column![
                title(
                    sherlock_ui::t!("games-pair-code", code = code.as_str()),
                    look::section_title_size()
                ),
                muted(t::PAIR_CODE_LINE.get(), look::meta_size()),
                pressing(
                    self.shows_press(&confirm),
                    button(
                        label(t::PAIR_CONFIRM.get(), look::body_size())
                            .font(typography::ui_medium())
                    )
                    .padding([12.0, look::TAB_PADDING + 4.0])
                    .on_press(Message::Activate(confirm)),
                    look::action(focused)
                ),
            ]
            .spacing(look::TIGHT + 2.0);
            return page
                .push(
                    container(card)
                        .padding(look::PANEL_PADDING)
                        .width(Length::Fill)
                        .style(look::panel),
                )
                .into();
        }
        let state = match &search.found {
            Found::Absent => sherlock_ui::games_notice::text::BLUETOOTH,
            _ => t::PAIR_SEARCHING,
        };
        page = page.push(muted(state.get(), look::meta_size()));
        for device in search.found() {
            let target = Target::Pair(Pick::Device(device.path.clone()));
            let focused = self.is_focused(&target);
            let doing = if search.busy.as_deref() == Some(device.path.as_str()) {
                t::PAIR_PAIRING
            } else {
                t::PAIR_HINT
            };
            page = page.push(pressing(
                self.shows_press(&target),
                button(
                    row![
                        sherlock_ui::component::icon(
                            Icon::Gamepad,
                            look::QUICK_ICON,
                            sherlock_ui::color::palette().text_primary,
                        ),
                        label(device.name.as_str(), look::body_size())
                            .font(typography::ui_semibold())
                            .width(Length::Fill),
                        muted(doing.get(), look::meta_size()),
                    ]
                    .spacing(look::SMALL_GAP)
                    .align_y(Alignment::Center),
                )
                .padding([16.0, look::PANEL_PADDING])
                .width(Length::Fill)
                .on_press(Message::Activate(target)),
                look::action(focused),
            ));
        }
        page.into()
    }
}

/// The guide button's dot, in a mark like the others'.
fn guide_mark<'a>() -> Part<'a> {
    let ink = look::mark_ink(false, 1.0);
    container(
        iced::widget::svg(iced::widget::svg::Handle::from_memory(
            look::GUIDE_SVG.as_bytes(),
        ))
        .width(look::GLYPH_SHAPE)
        .height(look::GLYPH_SHAPE)
        .style(move |_, _| iced::widget::svg::Style {
            color: Some(ink.into()),
        }),
    )
    .center_y(look::BUTTON_GLYPH)
    .padding([0.0, look::GLYPH_PADDING])
    .style(look::mark(false, false, 1.0))
    .into()
}
