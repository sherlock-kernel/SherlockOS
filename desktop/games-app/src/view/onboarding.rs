//! What the onboarding draws (lots J-34 and J-50): over the desktop's discs, the steps' line,
//! then « Tes comptes » and its cards, « Ta manette » and its buttons to try, « Trois boutons à
//! connaître »; and the frame around a service's own sign-in window: our title, what to do, the
//! place the compositor centers the window on, our hints.

use iced::widget::{Space, button, column, container, pin, row, stack, text};
use iced::{Alignment, Element, Length, Padding};
use sherlock_ui::games::{self as look, text as t};
use sherlock_ui::icon::Icon;
use sherlock_ui::theme::palette;
use sherlock_ui::typography;

use super::{label, muted, pressing, title};
use crate::app::{App, Message, Target};
use crate::onboarding::{Choice, Onboarding, Presence, Service, Step, Wait};
use crate::quick::{DiscordState, Panel};

type Part<'a> = Element<'a, Message>;

fn icon<'a>(glyph: Icon, size: f32, color: sherlock_ui::color::Color) -> Part<'a> {
    sherlock_ui::component::icon(glyph, size, color).into()
}

/// The generic icon of a service: never its maker's logo.
pub(super) fn service_icon(service: Service) -> Icon {
    match service {
        Service::Steam => Icon::Gamepad,
        Service::Discord => Icon::Microphone,
    }
}

pub(super) fn presence_words(presence: Presence) -> &'static str {
    match presence {
        Presence::Absent => t::ABSENT.get(),
        Presence::Installing => t::INSTALLING.get(),
        Presence::SignedOut => t::SIGNED_OUT.get(),
        Presence::Installed => t::INSTALLED_APP.get(),
        Presence::Open => t::OPEN.get(),
        Presence::SignedIn => t::SIGNED_IN.get(),
    }
}

impl App {
    /// The onboarding, or a service's frame, across the screen.
    pub(super) fn onboarding_view(&self) -> Part<'_> {
        let entered = self.motion.entered();
        let rise = (1.0 - entered) * look::SCREEN_RISE;
        let (top, page, hints): (Part<'_>, Part<'_>, Part<'_>) =
            match (&self.connecting, &self.onboarding) {
                (Some((service, _)), _) => (
                    self.connect_heading(*service),
                    self.connect_frame(*service),
                    self.connect_hints(*service),
                ),
                (None, Some(onboarding)) => (
                    self.steps_line(onboarding),
                    self.step_page(onboarding),
                    self.onboarding_hints(onboarding),
                ),
                (None, None) => return Space::new().into(),
            };
        let body = column![
            container(top)
                .center_x(Length::Fill)
                .height(look::HEADER_HEIGHT),
            container(page).center(Length::Fill),
            container(hints)
                .height(look::FOOTER_HEIGHT)
                .align_y(Alignment::Center),
        ]
        .spacing(look::GAP)
        .padding(Padding {
            top: look::TOP + rise,
            bottom: look::TOP,
            left: self.margin(),
            right: self.margin(),
        });
        let mut layers = stack![
            container(Space::new().width(Length::Fill).height(Length::Fill)).style(look::screen),
            self.discs(),
            body,
        ]
        .width(Length::Fill)
        .height(Length::Fill);
        if entered < 1.0 {
            layers = layers.push(
                container(Space::new().width(Length::Fill).height(Length::Fill))
                    .style(look::veil(1.0 - entered)),
            );
        }
        if let Some(band) = self.discord_band() {
            layers = layers.push(band);
        }
        layers.into()
    }

    /// The desktop's large discs, behind everything.
    fn discs(&self) -> Part<'_> {
        let size = self.logical();
        let mut layers = stack![].width(Length::Fill).height(Length::Fill);
        for (i, (share, x, y)) in look::DISCS.into_iter().enumerate() {
            let d = size.height * share;
            layers = layers.push(
                pin(container(Space::new().width(d).height(d)).style(look::disc(i, d)))
                    .x(size.width * x - d / 2.0)
                    .y(size.height * y - d / 2.0)
                    .width(Length::Fill)
                    .height(Length::Fill),
            );
        }
        container(layers).clip(true).into()
    }

    /// « Comptes — Manette — Boutons », the current step in cream.
    fn steps_line(&self, onboarding: &Onboarding) -> Part<'_> {
        let names = [
            (Step::Accounts, t::STEP_ACCOUNTS),
            (Step::Controller, t::STEP_CONTROLLER),
            (Step::Buttons, t::STEP_BUTTONS),
        ];
        let now = onboarding.step.index();
        let mut line = row![].spacing(look::TIGHT + 2.0).align_y(Alignment::Center);
        for (n, (step, name)) in names.into_iter().enumerate() {
            let (done, current) = (step.index() < now, step.index() == now);
            if n > 0 {
                line = line.push(
                    container(Space::new().width(look::STEP_LINE).height(2.0))
                        .style(look::step_line(step.index() <= now)),
                );
            }
            let mark: Part<'_> = if done {
                icon(
                    Icon::Check,
                    look::QUICK_ICON - 4.0,
                    palette_now().text_on_accent,
                )
            } else {
                label((n + 1).to_string(), typography::small_size())
                    .font(typography::ui_semibold())
                    .into()
            };
            let words = label(name.get(), look::meta_size()).font(if current {
                typography::ui_semibold()
            } else {
                typography::ui()
            });
            line = line.push(
                row![
                    container(mark)
                        .center(look::STEP_MARK)
                        .style(look::step_mark(done, current)),
                    if current {
                        words
                    } else {
                        words.style(|theme| text::Style {
                            color: Some(palette(theme).text_secondary.into()),
                        })
                    }
                ]
                .spacing(look::TIGHT)
                .align_y(Alignment::Center),
            );
        }
        line.into()
    }

    fn step_page(&self, onboarding: &Onboarding) -> Part<'_> {
        let content: Part<'_> = match onboarding.step {
            Step::Accounts => self.accounts_page(),
            Step::Controller => self.controller_page(onboarding),
            Step::Buttons => self.buttons_page(),
        };
        container(
            column![content, self.choices(onboarding)]
                .spacing(look::GAP)
                .width(look::ONBOARD_WIDTH),
        )
        .center_y(Length::Fill)
        .into()
    }

    /// A step's title and its line.
    fn heading<'a>(&self, words: String, line: &'a str) -> Part<'a> {
        column![
            title(words, typography::title_size()),
            muted(line, look::body_size())
        ]
        .spacing(look::TIGHT)
        .into()
    }

    /// A big button: the green one, or the dark one.
    fn big<'a>(&self, target: Target, words: &'a str, main: bool) -> Part<'a> {
        let focused = self.is_focused(&target);
        let held = self.shows_press(&target);
        let button = button(label(words, look::play_size()).font(typography::ui_semibold()))
            .height(look::PLAY_HEIGHT)
            .padding(look::PLAY_PADDING)
            .on_press(Message::Activate(target));
        if main {
            pressing(held, button, look::play(focused))
        } else {
            pressing(held, button, look::action(focused))
        }
    }

    /// « Continuer » and « Plus tard », or « Terminer » on the last step.
    fn choices(&self, onboarding: &Onboarding) -> Part<'_> {
        let next = Target::Onboard(Choice::Next);
        let mut line = row![].spacing(look::SMALL_GAP);
        if onboarding.step == Step::Buttons {
            line = line.push(self.big(next, t::ONBOARDING_DONE.get(), true));
        } else {
            line = line
                .push(self.big(next, t::NEXT.get(), true))
                .push(self.big(Target::Onboard(Choice::Later), t::LATER.get(), false));
        }
        line.into()
    }

    /// « Tes comptes »: Steam's and Discord's cards.
    fn accounts_page(&self) -> Part<'_> {
        let cards =
            row(Service::NOW.into_iter().map(|s| self.service_card(s))).spacing(look::SMALL_GAP);
        column![
            self.heading(t::ACCOUNTS.get().to_owned(), t::ACCOUNTS_LINE.get()),
            cards,
        ]
        .spacing(look::GAP)
        .into()
    }

    /// A service's card: its icon, its name, its state, its action.
    fn service_card(&self, service: Service) -> Part<'_> {
        let presence = self.presence(service).unwrap_or(Presence::SignedOut);
        let p = palette_now();
        let state = row![
            container(Space::new().width(look::DOT).height(look::DOT))
                .style(look::presence(presence.fine())),
            muted(
                match self.discord_state() {
                    // Discord's states of lot J-49: why it cannot be installed, how far it is.
                    DiscordState::NoFlatpak | DiscordState::Installing(_)
                        if service == Service::Discord =>
                    {
                        self.discord_words()
                    }
                    _ => presence_words(presence).to_owned(),
                },
                look::meta_size()
            ),
        ]
        .spacing(look::TIGHT)
        .align_y(Alignment::Center);
        let words = column![
            label(service.name(), look::play_size()).font(typography::ui_semibold()),
            state
        ]
        .spacing(4)
        .width(Length::Fill);
        let action: Part<'_> = if crate::app::steps::actionable(service, presence) {
            let target = Target::Connect(service);
            let focused = self.is_focused(&target);
            let words = match presence {
                Presence::Absent => t::INSTALL.get(),
                Presence::Open => t::SHOW.get(),
                _ => t::SIGN_IN_BUTTON.get(),
            };
            let content: Part<'_> = if presence == Presence::Installing {
                sherlock_ui::component::spinner(look::QUICK_ICON)
            } else {
                label(words, look::body_size())
                    .font(typography::ui_semibold())
                    .into()
            };
            let main = matches!(presence, Presence::SignedOut | Presence::Installed);
            let held = self.shows_press(&target);
            let button = button(content)
                .padding(look::ACTION_PADDING)
                .on_press(Message::Activate(target));
            if main {
                pressing(held, button, look::play(focused))
            } else {
                pressing(held, button, look::action(focused))
            }
        } else {
            icon(Icon::Check, look::SERVICE_ICON, p.accent)
        };
        container(
            row![
                container(icon(
                    service_icon(service),
                    look::SERVICE_ICON,
                    p.text_primary
                ))
                .center(look::SERVICE_BADGE)
                .style(look::service_badge),
                words,
                action,
            ]
            .spacing(look::SMALL_GAP + 2.0)
            .align_y(Alignment::Center),
        )
        .padding([0.0, look::PANEL_PADDING])
        .height(look::SERVICE_HEIGHT)
        .width(Length::Fill)
        .align_y(Alignment::Center)
        .style(look::service(self.glow(service)))
        .into()
    }

    /// « Ta manette »: the controller found, its vibration, its buttons lit as they are tried.
    fn controller_page(&self, onboarding: &Onboarding) -> Part<'_> {
        let p = palette_now();
        let heading = self.heading(
            t::CONTROLLER_TITLE.get().to_owned(),
            if self.controllers.is_empty() {
                t::CONTROLLER_MISSING.get()
            } else {
                t::CONTROLLER_LINE.get()
            },
        );
        let Some(pad) = self.controllers.first() else {
            return column![
                heading,
                container(icon(Icon::Gamepad, look::EMPTY_ICON * 1.5, p.text_tertiary))
                    .center_x(Length::Fill)
                    .padding(look::GAP)
            ]
            .spacing(look::GAP)
            .into();
        };
        let kind = match pad.kind {
            crate::pad::Kind::Xbox => t::KIND_XBOX,
            crate::pad::Kind::PlayStation => t::KIND_PLAYSTATION,
            crate::pad::Kind::Nintendo => t::KIND_NINTENDO,
        };
        let mut about = column![
            label(pad.name.clone(), look::body_size()).font(typography::ui_semibold()),
            muted(kind.get(), look::meta_size())
        ]
        .spacing(4)
        .width(Length::Fill);
        if let Some(percent) = pad.battery {
            about = about.push(muted(
                sherlock_ui::t!("games-battery", percent = percent),
                look::meta_size(),
            ));
        }
        let mut card = row![
            icon(Icon::Gamepad, look::CONTROLLER_ICON, p.text_primary),
            about
        ]
        .spacing(look::PANEL_PADDING)
        .align_y(Alignment::Center);
        if pad.rumble {
            let target = Target::Rumble(pad.device.clone());
            let focused = self.is_focused(&target);
            card = card.push(pressing(
                self.shows_press(&target),
                button(
                    label(t::RUMBLE_TEST.get(), look::body_size()).font(typography::ui_medium()),
                )
                .padding(look::ACTION_PADDING)
                .on_press(Message::Activate(target)),
                look::action(focused),
            ));
        }
        use look::Button::*;
        let tried = row([South, East, West, North, Shoulders, Start].map(|b| {
            let lit = onboarding.tried.contains(&b);
            self.try_mark(b, lit)
        }))
        .spacing(look::SMALL_GAP + 4.0)
        .align_y(Alignment::Center);
        column![
            heading,
            container(card)
                .padding(look::PANEL_PADDING)
                .width(Length::Fill)
                .style(look::panel),
            container(tried)
                .center_x(Length::Fill)
                .padding([look::SMALL_GAP, 0.0]),
        ]
        .spacing(look::GAP)
        .into()
    }

    /// A button of the controller used last, large, lit once tried.
    fn try_mark<'a>(&self, button: look::Button, lit: bool) -> Part<'a> {
        let face = look::face(super::family(self.kind), button);
        let p = palette_now();
        let ink = if lit {
            p.text_on_accent
        } else {
            p.text_primary
        };
        let inner: Part<'a> = match (face, look::shape_svg(face)) {
            (_, Some(drawing)) => {
                iced::widget::svg(iced::widget::svg::Handle::from_memory(drawing.as_bytes()))
                    .width(look::TRY_GLYPH / 2.0)
                    .height(look::TRY_GLYPH / 2.0)
                    .style(move |_, _| iced::widget::svg::Style {
                        color: Some(ink.into()),
                    })
                    .into()
            }
            (look::Face::Letters(letters), None) => label(letters, look::play_size())
                .font(typography::ui_semibold())
                .into(),
            _ => Space::new().into(),
        };
        container(inner)
            .center_y(look::TRY_GLYPH)
            .center_x(Length::Shrink)
            .padding([0.0, look::SMALL_GAP + 6.0])
            .style(look::tried(lit))
            .into()
    }

    /// « Trois boutons à connaître »: A, B and the guide button, in the marks of the controller
    /// used last, or as keys (« Entrée », « Échap », « Super ») after the keyboard.
    fn buttons_page(&self) -> Part<'_> {
        let lines = [
            (Some(look::Button::South), t::FIRST_BUTTONS_CHOOSE),
            (Some(look::Button::East), t::FIRST_BUTTONS_BACK),
            (None, t::FIRST_BUTTONS_QUICK),
        ]
        .into_iter()
        .enumerate()
        .map(|(i, (button, words))| {
            let mark = match button {
                Some(button) => self.mark_of(button, false),
                None => self.guide_mark(),
            };
            let line = container(
                row![
                    container(mark).width(look::BUTTONS_MARK),
                    label(words.get(), look::body_size())
                ]
                .spacing(look::SMALL_GAP)
                .align_y(Alignment::Center),
            )
            .height(look::ROW_HEIGHT)
            .align_y(Alignment::Center);
            if i == 0 {
                line.into()
            } else {
                column![
                    container(Space::new().width(Length::Fill).height(1.0)).style(look::divider),
                    line
                ]
                .into()
            }
        });
        column![
            self.heading(
                t::FIRST_BUTTONS.get().to_owned(),
                t::FIRST_BUTTONS_LINE.get()
            ),
            container(column(lines))
                .padding([look::TIGHT, look::PANEL_PADDING])
                .width(Length::Fill)
                .style(look::panel),
        ]
        .spacing(look::GAP)
        .into()
    }

    /// The guide button's mark, a disc in a disc, or « Super » after the keyboard (lot J-55).
    fn guide_mark<'a>(&self) -> Part<'a> {
        if !self.input.now.marks() {
            return container(
                label(t::CAP_GUIDE.get(), look::glyph_size())
                    .font(typography::ui_semibold())
                    .wrapping(text::Wrapping::None),
            )
            .center_y(look::BUTTON_GLYPH)
            .padding([0.0, look::GLYPH_PADDING])
            .style(look::mark(true, true, 1.0))
            .into();
        }
        let ink = look::mark_ink(true, 1.0);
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
        .center(look::BUTTON_GLYPH)
        .style(look::mark(true, false, 1.0))
        .into()
    }

    /// The hints of the onboarding: A chooses, B goes back, or out from the first step.
    fn onboarding_hints(&self, onboarding: &Onboarding) -> Part<'_> {
        let back = if onboarding.step == Step::Accounts {
            t::HINT_CLOSE
        } else {
            t::HINT_BACK
        };
        let mut hints = self.hint_bar([
            (look::Button::South, t::HINT_SELECT.get()),
            (look::Button::East, back.get()),
        ]);
        if let Some(notice) = &self.notice {
            hints = hints
                .push(Space::new().width(Length::Fill))
                .push(muted(notice.as_str(), look::meta_size()));
        }
        hints.into()
    }

    /// Our title over a service's own window, and what to do in it.
    fn connect_heading(&self, service: Service) -> Part<'_> {
        let line = match service {
            Service::Discord => t::CONNECT_DISCORD_LINE,
            _ => t::CONNECT_STEAM_LINE,
        };
        column![
            title(
                sherlock_ui::t!("games-connect-title", service = service.name()),
                look::section_title_size() + 4.0
            ),
            muted(line.get(), look::body_size()),
        ]
        .spacing(4)
        .align_x(Alignment::Center)
        .into()
    }

    /// The place the compositor centers the service's window on: until it maps, a spinner,
    /// or Steam updating itself, or that it does not open (issue #876); under it, that the
    /// password stays with the service. Discord's window shows over the screen instead (lot
    /// Q-220): the slot says where it stands.
    fn connect_frame(&self, service: Service) -> Part<'_> {
        let (w, h) = look::CONNECT_SLOT;
        let name = service.name();
        let spinner = || sherlock_ui::component::spinner(look::EMPTY_ICON / 1.5);
        let discord = match (service, self.discord_panel, self.connecting) {
            (Service::Discord, Panel::Shown, _) => Some(t::CONNECT_DISCORD_SHOWN),
            (Service::Discord, Panel::Hidden, _) => Some(t::CONNECT_DISCORD_HIDDEN),
            (Service::Discord, Panel::Closed, Some((_, since)))
                if since.elapsed() > look::DISCORD_WAIT =>
            {
                Some(t::CONNECT_DISCORD_MISSING)
            }
            _ => None,
        };
        let waiting: Part<'_> = match (discord, self.steam_wait()) {
            (Some(words), _) => text(words.get())
                .size(look::body_size())
                .width(w - 2.0 * look::PANEL_PADDING)
                .align_x(Alignment::Center)
                .into(),
            (None, Some(Wait::Late)) => column![
                icon(Icon::Warning, look::EMPTY_ICON / 1.5, palette_now().amber),
                label(
                    sherlock_ui::t!("games-connect-late", service = name),
                    look::body_size()
                )
                .font(typography::ui_semibold()),
                muted(t::CONNECT_LATE_LINE.get(), look::meta_size()).align_x(Alignment::Center),
            ]
            .spacing(look::SMALL_GAP)
            .align_x(Alignment::Center)
            .max_width(w - 2.0 * look::PANEL_PADDING)
            .into(),
            (None, Some(Wait::Updating(percent))) => column![
                spinner(),
                muted(
                    match percent {
                        Some(percent) => sherlock_ui::t!(
                            "games-connect-updating-percent",
                            service = name,
                            percent = percent
                        ),
                        None => sherlock_ui::t!("games-connect-updating", service = name),
                    },
                    look::body_size()
                ),
                muted(t::CONNECT_UPDATING_LINE.get(), look::meta_size()),
            ]
            .spacing(look::SMALL_GAP)
            .align_x(Alignment::Center)
            .into(),
            _ => column![
                spinner(),
                muted(
                    sherlock_ui::t!("games-connect-waiting", service = name),
                    look::body_size()
                ),
            ]
            .spacing(look::SMALL_GAP)
            .align_x(Alignment::Center)
            .into(),
        };
        let private = row![
            icon(
                Icon::Lock,
                look::QUICK_ICON - 2.0,
                palette_now().text_secondary
            ),
            muted(
                sherlock_ui::t!("games-connect-private", service = service.name()),
                look::meta_size()
            ),
        ]
        .spacing(look::TIGHT)
        .align_y(Alignment::Center);
        column![
            container(waiting).center_x(w).center_y(h).style(look::slot),
            private,
        ]
        .spacing(look::SMALL_GAP)
        .align_x(Alignment::Center)
        .into()
    }

    /// B cancels Steam's sign-in, « Plus tard » once it is late, beside « Réessayer »;
    /// Discord's window stays the user's, A or B end the frame.
    fn connect_hints(&self, service: Service) -> Part<'_> {
        let focused = self.focused().filter(|_| self.input.now.rings());
        let late = self.steam_wait() == Some(Wait::Late);
        let (target, words) = match service {
            Service::Steam if late => (Target::Back, t::LATER.get()),
            Service::Steam => (Target::Back, t::CANCEL.get()),
            _ => (Target::ConnectDone, t::CONNECT_DONE.get()),
        };
        let action = |target: Target, words: &'static str| {
            pressing(
                self.shows_press(&target),
                button(label(words, look::body_size()).font(typography::ui_semibold()))
                    .padding([4.0, look::TAB_PADDING])
                    .on_press(Message::Activate(target.clone())),
                look::action(focused.as_ref() == Some(&target)),
            )
        };
        let mut hints = row![
            self.hint_bar([(look::Button::East, words)]),
            Space::new().width(Length::Fill),
        ]
        .spacing(look::GAP)
        .align_y(Alignment::Center);
        if late {
            hints = hints.push(action(Target::ConnectRetry, t::CONNECT_RETRY.get()));
        }
        hints.push(action(target, words)).into()
    }
}

/// The palette of the theme shown.
fn palette_now() -> &'static sherlock_ui::color::Palette {
    sherlock_ui::color::palette()
}
