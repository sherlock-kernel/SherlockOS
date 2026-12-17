//! The panel of lot J-36: one component for « Menu », « Options », « Accès rapide » (lot J-46)
//! and later « Trier et filtrer ». It slides in from the right over the dimmed screen, `QUICK_WIDTH`
//! wide and `QUICK_MARGIN` from the edges: its title, its rows (a group's title, a part to
//! choose, a sentence), its hints at the bottom. A click on the dimmed part closes it.

use iced::widget::{Space, button, column, container, mouse_area, opaque, row, scrollable, text};
use iced::{Alignment, Element, Length, Padding};
use sherlock_ui::games as look;
use sherlock_ui::icon::Icon;
use sherlock_ui::theme::palette;
use sherlock_ui::typography;

use super::{label, muted, overline, pressing_if, title};
use crate::app::{App, Message, Target};

type Part<'a> = Element<'a, Message>;

/// The list of a panel.
pub const PANEL_LIST: &str = "games-panel-list";

/// What leads a row.
pub(super) enum Lead {
    Icon(Icon),
    /// An account's initial, on its disc.
    Initial(String),
    /// A row that destroys (« Désinstaller »): its icon and its label in the error's colour.
    Danger(Icon),
    /// A row that cannot do anything here (Discord without flatpak, lot J-49): its icon and its
    /// label greyed.
    Greyed(Icon),
    /// The icon an application gave its item of the notification area (lot G-12b).
    Picture(crate::tray::Icon),
    Nothing,
}

/// What ends a row.
#[derive(PartialEq, Eq)]
pub(super) enum End {
    /// It opens a second page of the panel.
    Chevron,
    /// One choice of a list, chosen or not.
    Chosen(bool),
    /// A switch, on or off: A turns it over.
    Switch(bool),
    /// Running: a green dot before the second line, else before the value (Discord « Ouvert »,
    /// lot J-49).
    Open,
    Nothing,
}

/// A part of the panel to choose.
pub(super) struct Choice {
    /// What it does; `None` while it can do nothing (it is shown, not focused).
    pub target: Option<Target>,
    pub lead: Lead,
    pub label: String,
    /// A second line under the label, in the accent when `true` (« connecté »).
    pub line: Option<(String, bool)>,
    pub value: Option<String>,
    pub end: End,
}

/// A row of the panel.
pub(super) enum Row {
    Group(String),
    Choice(Choice),
    /// A part to choose by holding it, salmon filling it as it is held (lot J-53).
    Held(Choice),
    Help(String),
}

impl App {
    /// The panel titled `heading`, `under` it in a smaller line (the game of « Options »).
    pub(super) fn panel_of<'a>(
        &'a self,
        heading: &'a str,
        under: Option<String>,
        rows: Vec<Row>,
    ) -> Part<'a> {
        self.panel_rows(heading, under, rows, None, false)
    }

    /// The panel titled `heading` with `rows`, over the dimmed screen, with what goes `left` of
    /// it (the keyboard of a game's name, lot G-10): « Menu », tighter below `PANEL_SHORT` of
    /// height so that its rows show whole at 1280 by 720 (lot J-53).
    pub(super) fn panel_beside<'a>(
        &'a self,
        heading: &'a str,
        rows: Vec<Row>,
        left: Option<Part<'a>>,
    ) -> Part<'a> {
        let compact = self.logical().height < look::PANEL_SHORT;
        self.panel_rows(heading, None, rows, left, compact)
    }

    /// The panel titled `heading`, `under` it, with `rows`, and what goes `left` of it; their
    /// gaps and the panel's padding above and below tighter when `compact`.
    fn panel_rows<'a>(
        &'a self,
        heading: &'a str,
        under: Option<String>,
        rows: Vec<Row>,
        left: Option<Part<'a>>,
        compact: bool,
    ) -> Part<'a> {
        let (gap, group_gap) = if compact {
            (look::PANEL_GAP_SHORT, look::PANEL_GROUP_GAP_SHORT)
        } else {
            (look::TIGHT, look::TIGHT)
        };
        let mut list = column![].spacing(gap);
        for part in rows {
            list = list.push(match part {
                Row::Group(words) => container(overline(&words))
                    .padding(Padding {
                        top: group_gap,
                        left: look::TIGHT / 2.0,
                        ..Padding::ZERO
                    })
                    .into(),
                Row::Choice(choice) => self.panel_choice(choice),
                Row::Held(choice) => self.panel_held(choice),
                Row::Help(words) => container(muted(words, look::meta_size()))
                    .padding([look::TIGHT / 2.0, look::TIGHT / 2.0])
                    .into(),
            });
        }
        let hints = self.hint_bar(self.hints().into_iter().map(|h| (h.button, h.words.get())));
        let mut top = column![title(heading, look::section_title_size())].spacing(2);
        if let Some(under) = under {
            top = top.push(
                sherlock_ui::component::ellipsis(under)
                    .size(look::meta_size())
                    .style(|theme| text::Style {
                        color: Some(palette(theme).text_secondary.into()),
                    }),
            );
        }
        let body = self.panel_body(top.into(), list, PANEL_LIST, None, hints.into(), compact);
        self.panel_over(body, left, look::scrim, Message::Activate(Target::Back))
    }

    /// The inside of a panel: its `top`, its `list` (named `list_id`) scrolling when it is
    /// longer than the screen, a part `pinned` under it that never scrolls, its `hints` at the
    /// bottom; less padding above and below when `compact`.
    pub(super) fn panel_body<'a>(
        &self,
        top: Part<'a>,
        list: iced::widget::Column<'a, Message>,
        list_id: &'static str,
        pinned: Option<Part<'a>>,
        hints: Part<'a>,
        compact: bool,
    ) -> Part<'a> {
        let mut body = column![
            top,
            scrollable(list)
                .direction(scrollable::Direction::Vertical(
                    scrollable::Scrollbar::hidden(),
                ))
                .id(list_id)
                .height(Length::Fill),
        ]
        .spacing(look::SMALL_GAP);
        if let Some(pinned) = pinned {
            body = body.push(pinned);
        }
        let body = body.push(
            container(hints)
                .height(look::FOOTER_HEIGHT)
                .center_y(look::FOOTER_HEIGHT),
        );
        let side = look::PANEL_PADDING + 4.0;
        let ends = if compact {
            look::PANEL_PADDING_SHORT
        } else {
            side
        };
        container(body)
            .padding([ends, side])
            .width(look::QUICK_WIDTH)
            .height(Length::Fill)
            .into()
    }

    /// A panel's `body` on the right over the screen dimmed by `veil`, sliding in; `left` of
    /// it, centred, what goes with it (the keyboard of a Wi-Fi password). A click on the veil
    /// sends `close`.
    pub(super) fn panel_over<'a>(
        &self,
        body: Part<'a>,
        left: Option<Part<'a>>,
        veil: fn(&iced::Theme) -> container::Style,
        close: Message,
    ) -> Part<'a> {
        let panel = container(body).style(look::sheet);
        // It comes in from `PANEL_SLIDE` further right.
        let slide = (1.0 - self.motion.panel_in()) * look::PANEL_SLIDE;
        let veil = mouse_area(
            container(Space::new().width(Length::Fill).height(Length::Fill))
                .width(Length::Fill)
                .height(Length::Fill)
                .style(veil),
        )
        .on_press(close);
        // What goes with the panel, centred on its left, `GAP` from it.
        let side: Part<'a> = match left {
            Some(left) => row![
                opaque(container(left).center(Length::Fill)),
                Space::new().width(look::GAP)
            ]
            .into(),
            None => Space::new().width(Length::Fill).into(),
        };
        iced::widget::stack![
            veil,
            container(row![
                side,
                opaque(panel),
                Space::new().width((look::QUICK_MARGIN - slide).max(0.0)),
            ])
            .padding(Padding {
                top: look::QUICK_MARGIN,
                bottom: look::QUICK_MARGIN,
                ..Padding::ZERO
            })
        ]
        .into()
    }

    /// A part to choose: what leads it, its label and its line, its value, what ends it.
    fn panel_choice<'a>(&self, choice: Choice) -> Part<'a> {
        let focused = choice.target.as_ref().is_some_and(|t| self.is_focused(t));
        let press = choice.target.clone().map(Message::Activate);
        self.choice_row(choice, press, focused)
    }

    /// A part to choose by holding it, as « Quitter le jeu » of « Accès rapide » is.
    fn panel_held<'a>(&self, choice: Choice) -> Part<'a> {
        let focused = choice.target.as_ref().is_some_and(|t| self.is_focused(t));
        let held = self.held();
        let share = (held * 1000.0) as u16;
        let fill: Part<'a> = if held > 0.0 {
            row![
                container(Space::new().width(Length::Fill).height(Length::Fill))
                    .width(Length::FillPortion(share.max(1)))
                    .style(look::hold_fill),
                Space::new()
                    .width(Length::FillPortion(1000 - share.min(999)))
                    .height(Length::Fill),
            ]
            .into()
        } else {
            Space::new().into()
        };
        mouse_area(iced::widget::stack![
            self.choice_row(choice, None, focused),
            fill
        ])
        .on_press(Message::HoldPowerOff)
        .on_release(Message::HoldEnd)
        .into()
    }

    /// A part to choose that sends `press` (none: shown, not chosen), ringed when `focused`.
    pub(super) fn choice_row<'a>(
        &self,
        choice: Choice,
        press: Option<Message>,
        focused: bool,
    ) -> Part<'a> {
        let p = sherlock_ui::color::palette();
        let held = choice.target.as_ref().is_some_and(|t| self.shows_press(t))
            || (focused && self.just_selected());
        let danger = matches!(choice.lead, Lead::Danger(_));
        let greyed = matches!(choice.lead, Lead::Greyed(_));
        let lead: Option<Part<'a>> = match choice.lead {
            Lead::Icon(icon) => {
                Some(sherlock_ui::component::icon(icon, look::QUICK_ICON, p.text_primary).into())
            }
            Lead::Danger(icon) => {
                Some(sherlock_ui::component::icon(icon, look::QUICK_ICON, p.salmon_text).into())
            }
            Lead::Greyed(icon) => {
                Some(sherlock_ui::component::icon(icon, look::QUICK_ICON, p.text_secondary).into())
            }
            Lead::Picture(crate::tray::Icon::Pixels(handle)) => Some(
                iced::widget::image(handle)
                    .width(look::QUICK_ICON)
                    .height(look::QUICK_ICON)
                    .into(),
            ),
            Lead::Picture(crate::tray::Icon::Drawing(handle)) => Some(
                iced::widget::svg(handle)
                    .width(look::QUICK_ICON)
                    .height(look::QUICK_ICON)
                    .into(),
            ),
            Lead::Initial(initial) => Some(
                container(label(initial, look::body_size()).font(typography::ui_semibold()))
                    .center(look::AVATAR)
                    .style(look::avatar)
                    .into(),
            ),
            Lead::Nothing => None,
        };
        let mut words = column![
            sherlock_ui::component::ellipsis(choice.label)
                .size(look::body_size())
                .font(typography::ui_medium())
                .style(move |theme| text::Style {
                    color: if danger {
                        Some(palette(theme).salmon_text.into())
                    } else {
                        greyed.then(|| palette(theme).text_secondary.into())
                    },
                })
        ]
        .spacing(2)
        // With a value on its right, the label keeps its whole width and the value is the one
        // cut with « … »: « Carte graphique » stays whole beside a long value (issue #977).
        .width(if choice.value.is_some() {
            Length::Shrink
        } else {
            Length::Fill
        });
        let two_lines = choice.line.is_some();
        let dot = || {
            container(Space::new().width(look::DOT).height(look::DOT)).style(look::presence(true))
        };
        if let Some((line, accent)) = choice.line {
            let line = text(line).size(look::meta_size()).style(move |theme| {
                let p = palette(theme);
                text::Style {
                    color: Some(
                        if accent {
                            p.accent_text
                        } else {
                            p.text_secondary
                        }
                        .into(),
                    ),
                }
            });
            words = if choice.end == End::Open {
                words.push(
                    row![dot(), line]
                        .spacing(look::TIGHT)
                        .align_y(Alignment::Center),
                )
            } else {
                words.push(line)
            };
        }
        let mut content = row![]
            .spacing(look::PANEL_ROW_GAP)
            .align_y(Alignment::Center);
        if let Some(lead) = lead {
            content = content.push(lead);
        }
        content = content.push(words);
        if choice.end == End::Open && !two_lines {
            content = content.push(dot());
        }
        if let Some(value) = choice.value {
            content = content.push(Space::new().width(Length::Fill));
            content = content.push(
                sherlock_ui::component::ellipsis(value)
                    .size(look::body_size())
                    .style(|theme| text::Style {
                        color: Some(palette(theme).text_secondary.into()),
                    }),
            );
        }
        match choice.end {
            End::Chevron => {
                content = content.push(sherlock_ui::component::icon(
                    Icon::Chevron,
                    look::QUICK_ICON - 4.0,
                    p.text_secondary,
                ));
            }
            End::Chosen(true) => {
                content = content.push(sherlock_ui::component::icon(
                    Icon::Check,
                    look::QUICK_ICON,
                    p.accent_text,
                ));
            }
            End::Switch(on) => {
                content = content.push(
                    container(sherlock_ui::animated::switch(on, press.is_some()))
                        .width(sherlock_ui::metrics::TOGGLE_WIDTH)
                        .height(sherlock_ui::metrics::TOGGLE_HEIGHT),
                );
            }
            End::Chosen(false) | End::Open | End::Nothing => {}
        }
        let height = if two_lines {
            Length::Shrink
        } else if self.logical().height < look::PANEL_SHORT {
            Length::Fixed(look::PANEL_ROW_SHORT)
        } else {
            Length::Fixed(look::PANEL_ROW)
        };
        let inner = if two_lines {
            container(content)
        } else {
            container(content).center_y(Length::Fill)
        };
        let enabled = press.is_some();
        let button = button(inner)
            .padding([
                if two_lines { look::TIGHT + 2.0 } else { 0.0 },
                look::QUICK_CELL_PADDING,
            ])
            .width(Length::Fill)
            .height(height)
            .on_press_maybe(press);
        pressing_if(enabled, held, button, look::panel_row(focused))
    }
}
