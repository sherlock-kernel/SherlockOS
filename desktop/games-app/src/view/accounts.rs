//! What the account menu draws (issue #868): a sheet over the screen, as the game's sheets,
//! with Steam's card (the account signed in, and where to change it or sign out), Discord's
//! card, « Revoir la présentation » and « Fermer »; the controller's hints under it.

use iced::widget::{Space, button, column, container, row, text};
use iced::{Alignment, Element, Length, Padding};
use sherlock_ui::games::{self as look, text as t};
use sherlock_ui::theme::palette;
use sherlock_ui::typography;

use super::onboarding::{presence_words, service_icon};
use super::{label, muted, title};
use crate::app::accounts::{Action, Menu};
use crate::app::{App, Message, Target};
use crate::onboarding::{Presence, Service};

type Part<'a> = Element<'a, Message>;

/// A button of a card: what it says, whether it is the one to press.
struct Choice<'a> {
    words: &'a str,
    main: bool,
}

impl App {
    /// The menu over a veil, its hints where the page's are.
    pub(super) fn account_layer<'a>(&'a self, menu: &'a Menu) -> Part<'a> {
        container(
            column![
                Space::new().height(Length::Fill),
                container(self.account_sheet(menu)).center_x(Length::Fill),
                Space::new().height(Length::Fill),
                self.footer(),
            ]
            .spacing(look::GAP),
        )
        .padding(Padding {
            top: look::TOP,
            bottom: look::TOP,
            left: look::MARGIN,
            right: look::MARGIN,
        })
        .width(Length::Fill)
        .height(Length::Fill)
        .style(look::scrim)
        .into()
    }

    fn account_sheet<'a>(&'a self, menu: &'a Menu) -> Part<'a> {
        let presentation = Target::Account(Action::Presentation);
        let close = Target::Back;
        let line = |target: Target, words: &'a str, style: super::Style| -> Part<'a> {
            button(label(words, look::BODY_SIZE).font(typography::UI_MEDIUM))
                .padding(look::CHOICE_PADDING)
                .width(Length::Fill)
                .on_press(Message::Activate(target))
                .style(style)
                .into()
        };
        container(
            column![
                title(t::ACCOUNTS.get(), look::SECTION_TITLE_SIZE),
                self.steam_card(menu),
                self.discord_card(),
                line(
                    presentation.clone(),
                    t::ACCOUNT_PRESENTATION.get(),
                    Box::new(look::choice(false, self.is_focused(&presentation))),
                ),
                line(
                    close.clone(),
                    t::HINT_CLOSE.get(),
                    Box::new(look::action(self.is_focused(&close))),
                ),
            ]
            .spacing(look::TIGHT + 4.0),
        )
        .padding(look::SHEET_PADDING)
        .width(look::SHEET_WIDTH)
        .style(look::sheet)
        .into()
    }

    /// Steam: the account signed in by its persona name; its change and its sign-out are in
    /// Steam's own window, which the button opens.
    fn steam_card<'a>(&'a self, menu: &'a Menu) -> Part<'a> {
        let presence = self.presence(Service::Steam).unwrap_or(Presence::SignedOut);
        let state = match (presence, &menu.persona) {
            (Presence::SignedIn, Some(name)) => {
                sherlock_ui::t!("games-account-signed-in-as", name = name.as_str())
            }
            _ => presence_words(presence).to_owned(),
        };
        let (choice, note) = match presence {
            Presence::SignedIn => (
                Choice {
                    words: t::ACCOUNT_STEAM_MANAGE.get(),
                    main: false,
                },
                Some(t::ACCOUNT_STEAM_WHERE.get()),
            ),
            Presence::Absent => (
                Choice {
                    words: t::INSTALL.get(),
                    main: false,
                },
                None,
            ),
            _ => (
                Choice {
                    words: t::SIGN_IN_BUTTON.get(),
                    main: true,
                },
                None,
            ),
        };
        self.account_card(Service::Steam, state, presence.fine(), Some(choice), note)
    }

    /// Discord: installed or not, running or not; opened, shown or installed from here.
    fn discord_card(&self) -> Part<'_> {
        let presence = self.presence(Service::Discord).unwrap_or(Presence::Absent);
        let choice = match presence {
            Presence::Installing => None,
            Presence::Absent => Some(Choice {
                words: t::INSTALL.get(),
                main: false,
            }),
            // Its window over the screen hides from here too (lot Q-220).
            Presence::Open if self.discord_panel == crate::quick::Panel::Shown => Some(Choice {
                words: t::DISCORD_HIDE.get(),
                main: false,
            }),
            Presence::Open => Some(Choice {
                words: t::SHOW.get(),
                main: false,
            }),
            _ => Some(Choice {
                words: t::ACCOUNT_OPEN.get(),
                main: true,
            }),
        };
        self.account_card(
            Service::Discord,
            presence_words(presence).to_owned(),
            presence.fine(),
            choice,
            None,
        )
    }

    /// A service's card: its icon, its name and its state, then its button and what to know;
    /// a spinner while it installs.
    fn account_card<'a>(
        &self,
        service: Service,
        state: String,
        fine: bool,
        choice: Option<Choice<'a>>,
        note: Option<&'a str>,
    ) -> Part<'a> {
        let p = sherlock_ui::color::palette();
        let state = row![
            container(Space::new().width(look::DOT).height(look::DOT)).style(look::presence(fine)),
            sherlock_ui::component::ellipsis(state)
                .size(look::META_SIZE)
                .width(Length::Fill)
                .style(|theme| text::Style {
                    color: Some(palette(theme).text_secondary.into()),
                }),
        ]
        .spacing(look::TIGHT)
        .align_y(Alignment::Center);
        let top = row![
            container(sherlock_ui::component::icon(
                service_icon(service),
                look::SERVICE_ICON,
                p.text_primary,
            ))
            .center(look::SERVICE_BADGE)
            .style(look::service_badge),
            column![
                label(service.name(), look::PLAY_SIZE).font(typography::UI_SEMIBOLD),
                state
            ]
            .spacing(4)
            .width(Length::Fill),
        ]
        .spacing(look::SMALL_GAP)
        .align_y(Alignment::Center);
        let target = Target::Account(match service {
            Service::Steam => Action::Steam,
            Service::Discord => Action::Discord,
        });
        let action: Part<'a> = match choice {
            Some(choice) => {
                let focused = self.is_focused(&target);
                let button =
                    button(label(choice.words, look::BODY_SIZE).font(typography::UI_SEMIBOLD))
                        .padding(look::ACTION_PADDING)
                        .on_press(Message::Activate(target));
                if choice.main {
                    button.style(look::play(focused)).into()
                } else {
                    button.style(look::action(focused)).into()
                }
            }
            None => sherlock_ui::component::spinner(look::QUICK_ICON),
        };
        let mut below = column![action].spacing(look::TIGHT);
        if let Some(note) = note {
            below = below.push(muted(note, look::META_SIZE));
        }
        container(
            column![
                top,
                row![
                    Space::new().width(look::SERVICE_BADGE),
                    below.width(Length::Fill)
                ]
                .spacing(look::SMALL_GAP),
            ]
            .spacing(look::SMALL_GAP),
        )
        .padding(look::PANEL_PADDING)
        .width(Length::Fill)
        .style(look::panel)
        .into()
    }
}
