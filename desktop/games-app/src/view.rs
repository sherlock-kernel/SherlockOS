//! What the Games interface draws (lots J-24 and J-27), after the « Mode jeu » board: behind
//! everything the focused game's picture, blurred, sliding a little with the focus; the header
//! with its three sections and its status (lot J-37), or one level down the back button that
//! names where B leads; « Accueil » with « Reprendre » and its side panel « Pendant que tu
//! joues », then its shelves « Récents », « Favoris » and « Lanceurs » that slide to keep the
//! focus in view, the focused cover growing with a glow; the library's grid; the downloads; a
//! game's page over its sharp picture, with its figures and its actions; the sheets over it;
//! placeholders that breathe while the library loads; the controller's hints at the bottom.

use games::source::{Health, Id, LastPlayed, Listed, Played, Runtime, Status};
use iced::widget::{
    Space, button, column, container, float, image, pin, row, scrollable, stack, text,
};
use iced::{Alignment, ContentFit, Element, Length, Padding};
use sherlock_ui::games::{self as look, text as t};
use sherlock_ui::theme::palette;
use sherlock_ui::typography;

use crate::app::{App, Busy, Message, Picture, Screen, Sheet, Tab, Target};
use crate::quick::{self, Item};

mod menu;
mod notice;
mod onboarding;
mod panel;

type Part<'a> = Element<'a, Message>;
/// A button's style chosen at run time.
type Style = Box<dyn Fn(&iced::Theme, button::Status) -> button::Style>;

fn label<'a>(words: impl text::IntoFragment<'a>, size: f32) -> text::Text<'a> {
    text(words).size(size)
}

fn title<'a>(words: impl text::IntoFragment<'a>, size: f32) -> text::Text<'a> {
    text(words).size(size).font(typography::TITLE)
}

/// A secondary text: descriptions, values.
fn muted<'a>(words: impl text::IntoFragment<'a>, size: f32) -> text::Text<'a> {
    text(words).size(size).style(|theme| text::Style {
        color: Some(palette(theme).text_secondary.into()),
    })
}

/// An overline: a section's label, in capitals.
fn overline<'a>(words: &str) -> text::Text<'a> {
    text(words.to_uppercase())
        .size(look::OVERLINE_SIZE)
        .font(typography::UI_SEMIBOLD)
        .style(|theme| text::Style {
            color: Some(palette(theme).text_secondary.into()),
        })
}

impl App {
    /// `pic` filling a `width` by `height` box: cropped to its shape, never drawn outside it.
    fn fill(
        &self,
        pic: &crate::picture::Pic,
        width: f32,
        height: f32,
        radius: f32,
    ) -> image::Image {
        image(self.fitted(pic, width, height, radius))
            .content_fit(ContentFit::Fill)
            .width(width)
            .height(height)
    }

    pub fn view_window(&self, id: iced::window::Id) -> Part<'_> {
        if self.is_quick_window(id) {
            return self.quick_view();
        }
        self.view()
    }

    pub fn view(&self) -> Part<'_> {
        if self.onboarding.is_some() || self.connecting.is_some() {
            return self.onboarding_view();
        }
        let entered = self.motion.entered();
        let rise = (1.0 - entered) * look::SCREEN_RISE;
        let (background, page): (Part<'_>, Part<'_>) = match &self.screen {
            // A message screen replaces everything, the header too: its buttons say the way
            // out, and ≡ opens « Menu » with « Revenir au bureau ».
            Screen::NoSource => (
                self.backdrop(),
                self.message_screen(
                    t::NO_STEAM.get(),
                    t::NO_STEAM_LINE.get(),
                    vec![(Target::Desktop, t::BACK_TO_DESKTOP.get())],
                ),
            ),
            Screen::SignIn => (
                self.backdrop(),
                self.message_screen(
                    t::SIGN_IN.get(),
                    t::SIGN_IN_LINE.get(),
                    vec![
                        (Target::SignIn, t::SIGN_IN_BUTTON.get()),
                        (Target::Desktop, t::BACK_TO_DESKTOP.get()),
                    ],
                ),
            ),
            Screen::LauncherDown => (self.backdrop(), self.launcher_down()),
            Screen::Tab(Tab::Home) => (self.backdrop(), self.home()),
            Screen::Tab(Tab::Library) => (self.backdrop(), self.library_section()),
            Screen::Tab(Tab::Downloads) => (self.backdrop(), self.downloads_page()),
            Screen::Controllers => (
                self.backdrop(),
                column![self.back_button()]
                    .push(self.banner_part())
                    .push(self.controllers_page())
                    .spacing(look::GAP)
                    .into(),
            ),
            Screen::Game(id) => (self.page_picture(id), self.page(id)),
        };
        let mut body = column![].spacing(look::GAP);
        if matches!(self.screen, Screen::Tab(_)) {
            // The banner under the header, across the page (lot J-40).
            body = body.push(self.header()).push(self.banner_part());
        }
        let body = body
            .push(container(page).height(Length::Fill))
            .push(self.footer())
            .padding(Padding {
                top: look::TOP + rise,
                bottom: look::TOP,
                left: look::MARGIN,
                right: look::MARGIN,
            });
        let mut layers = stack![
            container(Space::new().width(Length::Fill).height(Length::Fill)).style(look::screen),
            background,
            body,
        ]
        .width(Length::Fill)
        .height(Length::Fill);
        if let (Screen::Game(_), Some(banner)) = (&self.screen, self.banner_part()) {
            // Under the back button: the page's words are at its bottom.
            layers = layers.push(container(banner).padding(Padding {
                top: look::TOP + look::TAB_HEIGHT + look::SMALL_GAP + rise,
                bottom: 0.0,
                left: look::MARGIN,
                right: look::MARGIN,
            }));
        }
        if entered < 1.0 {
            layers = layers.push(
                container(Space::new().width(Length::Fill).height(Length::Fill))
                    .style(look::veil(1.0 - entered)),
            );
        }
        if self.keyboard.is_some() {
            // The keyboard over a veil, its hints where the page's are.
            layers = layers.push(
                container(
                    column![
                        Space::new().height(Length::Fill),
                        container(self.keyboard_sheet()).center_x(Length::Fill),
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
                .style(look::scrim),
            );
        }
        if let (Screen::Game(id), Some(sheet)) = (&self.screen, self.sheet) {
            layers = layers.push(
                container(self.sheet(id, sheet))
                    .center(Length::Fill)
                    .style(look::scrim),
            );
        }
        if let Some(menu) = &self.account_menu {
            layers = layers.push(self.menu_layer(menu));
        }
        if let Some(band) = self.discord_band() {
            layers = layers.push(band);
        }
        layers.into()
    }

    /// Under Discord's window shown over the screen (lot Q-220), in the band it leaves at the
    /// bottom: that Discord runs on once hidden, that a controller cannot use it, and the button
    /// that hides it; « Terminé » in its sign-in frame, which hides it too.
    fn discord_band(&self) -> Option<Part<'_>> {
        if self.discord_panel != quick::Panel::Shown {
            return None;
        }
        let height = self.logical().height * (1.0 - look::DISCORD_PANEL.1) / 2.0;
        let signing_in = matches!(
            self.connecting,
            Some((crate::onboarding::Service::Discord, _))
        );
        let (words, press) = if signing_in {
            (
                t::CONNECT_DONE.get(),
                Message::Activate(Target::ConnectDone),
            )
        } else {
            (t::DISCORD_HIDE.get(), Message::DiscordPanel(false))
        };
        let hide = button(label(words, look::BODY_SIZE).font(typography::UI_SEMIBOLD))
            .padding([4.0, look::TAB_PADDING])
            .on_press(press)
            .style(look::action(true));
        let line = row![
            sherlock_ui::component::icon(
                sherlock_ui::icon::Icon::Microphone,
                look::QUICK_ICON,
                sherlock_ui::color::palette().text_primary
            ),
            column![
                sherlock_ui::component::ellipsis(t::DISCORD_OVER.get())
                    .size(look::BODY_SIZE)
                    .width(Length::Fill),
                sherlock_ui::component::ellipsis(t::DISCORD_POINTER.get())
                    .size(look::META_SIZE)
                    .color(sherlock_ui::color::palette().text_secondary)
                    .width(Length::Fill),
            ]
            .spacing(2)
            .width(Length::Fill),
            self.mark(look::Button::East),
            hide,
        ]
        .spacing(look::SMALL_GAP)
        .align_y(Alignment::Center);
        Some(
            column![
                Space::new().height(Length::Fill),
                container(line)
                    .padding([0.0, look::MARGIN])
                    .width(Length::Fill)
                    .height(height)
                    .align_y(Alignment::Center)
                    .style(look::screen),
            ]
            .into(),
        )
    }

    /// The focused game's picture, blurred, across the screen; the one before fading out.
    fn backdrop(&self) -> Part<'_> {
        let room = look::PARALLAX_STEP * look::PARALLAX_COLUMNS as f32;
        let size = self.logical();
        let shown = self.motion.backdrop_shown();
        let mut layers = stack![].width(Length::Fill).height(Length::Fill);
        for (game, opacity) in [
            (&self.motion.previous, 1.0 - shown),
            (&self.motion.backdrop, shown),
        ] {
            let Some(pic) = game
                .as_deref()
                .and_then(Id::parse)
                .and_then(|id| self.handle(&id, Picture::Backdrop))
            else {
                continue;
            };
            if opacity <= 0.0 {
                continue;
            }
            let (w, h) = (size.width + 2.0 * room, size.height);
            let picture = self
                .fill(pic, w, h, 0.0)
                .opacity(opacity * look::BACKDROP_OPACITY);
            layers = layers.push(
                pin(picture)
                    .x(self.motion.parallax() - room)
                    .width(Length::Fill)
                    .height(Length::Fill),
            );
        }
        layers = layers.push(
            container(Space::new().width(Length::Fill).height(Length::Fill))
                .style(look::backdrop_scrim),
        );
        container(layers).clip(true).into()
    }

    /// The header of the sections (lot J-37): the three sections between the marks of LB and
    /// RB, the current one in cream, « Téléchargements » with its count; then the search field,
    /// the controller used and its charge, the network, the time, and the round button of
    /// « Menu ». None of it is in the focus path: LB RB, Y and ≡ reach it, and the pointer.
    fn header(&self) -> Part<'_> {
        let chosen = match &self.screen {
            Screen::Tab(tab) => Some(*tab),
            _ => None,
        };
        let mut tabs = row![self.mark(look::Button::Previous)]
            .spacing(look::TABS_PADDING)
            .align_y(Alignment::Center);
        for tab in Tab::ALL {
            let font = if Some(tab) == chosen {
                typography::UI_SEMIBOLD
            } else {
                typography::UI
            };
            let mut words = row![label(tab.label().get(), look::BODY_SIZE).font(font)]
                .spacing(look::TIGHT)
                .align_y(Alignment::Center);
            let count = self.downloads().len();
            if tab == Tab::Downloads && count > 0 {
                words = words.push(
                    container(
                        label(count.to_string(), typography::SMALL_SIZE)
                            .font(typography::UI_SEMIBOLD),
                    )
                    .center(look::BADGE)
                    .style(look::badge),
                );
            }
            tabs = tabs.push(self.focusable(
                Target::Tab(tab),
                words,
                look::tab(Some(tab) == chosen, false),
            ));
        }
        let tabs = container(tabs.push(self.mark(look::Button::Next)))
            .padding([look::TABS_PADDING, look::TIGHT])
            .style(look::tabs);
        let ink = sherlock_ui::color::palette().text_primary;
        let search_words = if self.search.is_empty() {
            t::SEARCH.get().to_owned()
        } else {
            self.search.clone()
        };
        let search = button(
            container(
                row![
                    sherlock_ui::component::icon(
                        sherlock_ui::icon::Icon::Search,
                        18.0,
                        sherlock_ui::color::palette().text_secondary,
                    ),
                    sherlock_ui::component::ellipsis(search_words)
                        .size(look::BODY_SIZE)
                        .width(Length::Fill),
                    self.mark(look::Button::North),
                ]
                .spacing(look::TIGHT)
                .align_y(Alignment::Center),
            )
            .height(look::TAB_HEIGHT)
            .align_y(Alignment::Center),
        )
        .padding([0.0, look::SMALL_GAP])
        .width(look::SEARCH_WIDTH)
        .on_press(Message::Activate(Target::Search))
        .style(look::back(false));
        let mut status = row![].spacing(look::SMALL_GAP).align_y(Alignment::Center);
        // The controller used last, of the family whose marks are drawn.
        if let Some(pad) = self
            .controllers
            .iter()
            .find(|c| c.kind == self.kind)
            .or(self.controllers.first())
        {
            let mut part = row![sherlock_ui::component::icon(
                sherlock_ui::icon::Icon::Gamepad,
                20.0,
                ink
            )]
            .spacing(look::TIGHT)
            .align_y(Alignment::Center);
            if let Some(percent) = pad.battery {
                part = part.push(
                    label(
                        sherlock_ui::t!("games-battery-level", percent = percent),
                        look::BODY_SIZE,
                    )
                    .font(typography::UI_SEMIBOLD),
                );
            }
            status = status.push(part);
        }
        match self.quick.online {
            Some(true) => {
                status = status.push(sherlock_ui::component::icon(
                    sherlock_ui::icon::Icon::Network,
                    20.0,
                    ink,
                ));
            }
            Some(false) => {
                let amber = sherlock_ui::color::palette().amber_text;
                status = status.push(
                    row![
                        sherlock_ui::component::icon(
                            sherlock_ui::icon::Icon::NetworkOff,
                            20.0,
                            amber
                        ),
                        label(t::OFFLINE.get(), look::BODY_SIZE)
                            .font(typography::UI_SEMIBOLD)
                            .color(amber),
                    ]
                    .spacing(look::TIGHT)
                    .align_y(Alignment::Center),
                );
            }
            None => {}
        }
        status = status.push(
            label(self.clock.clone().unwrap_or_else(clock), look::BODY_SIZE)
                .font(typography::UI_SEMIBOLD),
        );
        // The « Menu » panel (lot J-36), named under the pointer and in the hints.
        let menu = iced::widget::tooltip(
            self.focusable(
                Target::Accounts,
                row![
                    sherlock_ui::component::icon(sherlock_ui::icon::Icon::Person, 18.0, ink),
                    self.mark(look::Button::Start),
                ]
                .spacing(look::TIGHT)
                .align_y(Alignment::Center),
                look::back(self.account_menu.is_some()),
            ),
            container(label(t::HINT_MENU.get(), look::META_SIZE))
                .padding(sherlock_ui::metrics::MENU_PADDING)
                .style(sherlock_ui::theme::tooltip),
            iced::widget::tooltip::Position::Bottom,
        );
        row![
            tabs,
            Space::new().width(Length::Fill),
            row![search, status, menu]
                .spacing(look::GAP)
                .align_y(Alignment::Center),
        ]
        .spacing(look::GAP)
        .height(look::HEADER_HEIGHT)
        .align_y(Alignment::Center)
        .into()
    }

    /// The back button of a level below (lot J-37), where the header was: it names where B
    /// leads. Not in the focus path, since B is what it does.
    fn back_button(&self) -> Part<'_> {
        button(
            row![back_icon(), label(self.back_label().get(), look::BODY_SIZE)]
                .spacing(look::TIGHT)
                .align_y(Alignment::Center),
        )
        .padding([12.0, look::TAB_PADDING])
        .on_press(Message::Activate(Target::Back))
        .style(look::back(false))
        .into()
    }

    /// A part the controller can reach: a button whose style rings it when focused.
    fn focusable<'a>(
        &self,
        target: Target,
        content: impl Into<Part<'a>>,
        style: impl Fn(&iced::Theme, button::Status) -> button::Style + 'a,
    ) -> Part<'a> {
        button(
            container(content)
                .height(look::TAB_HEIGHT)
                .align_y(Alignment::Center),
        )
        .padding([0.0, look::TAB_PADDING])
        .on_press(Message::Activate(target))
        .style(style)
        .into()
    }

    /// « Accueil », after the board: « Reprendre » and « Pendant que tu joues », then its shelves.
    /// Once the focus is on a shelf below the first one (or on it, when it does not fit whole
    /// under the hero), the hero leaves room and the shelves come up.
    fn home(&self) -> Part<'_> {
        if !self.loaded {
            return self.skeleton();
        }
        let start = self.grid_start();
        let mut parts = column![].spacing(look::GAP);
        let mut room = self.page_room();
        if self.hero_shown() {
            let hero = match self.hero() {
                Some(game) => self.hero_panel(game),
                None => self.empty_hero(),
            };
            parts = parts.push(
                row![hero, self.side_panel()]
                    .spacing(look::GAP)
                    .height(look::HERO_HEIGHT),
            );
            room -= look::HERO_HEIGHT + look::GAP;
        }
        if room > 0.0 {
            parts = parts.push(self.shelves_part(start, room));
        }
        container(parts).height(Length::Fill).clip(true).into()
    }

    /// The home's shelves, each one line of covers under its title, then the launchers as they
    /// are (ADR 0062, amended by lot J-32); `start` is the row of the first one, `room` the
    /// height they have.
    fn shelves_part(&self, start: usize, room: f32) -> Part<'_> {
        let cell = self.cell_width();
        fn titled<'a>(name: &str, line: Part<'a>) -> Part<'a> {
            column![
                container(title(name.to_owned(), look::SECTION_TITLE_SIZE))
                    .height(look::GRID_TITLE - look::SMALL_GAP)
                    .align_y(Alignment::Center),
                line,
            ]
            .spacing(look::SMALL_GAP)
            .into()
        }
        let shelves = self.shelves();
        let mut lines: Vec<Part<'_>> = Vec::new();
        for (i, (name, games)) in shelves.iter().enumerate() {
            let covers = games.iter().enumerate().map(|(column, game)| {
                let focused = self.focus.row == start + i && self.focus.column == column;
                self.cover(game, cell, focused)
            });
            lines.push(titled(
                name.get(),
                row(covers).spacing(look::GRID_GAP).into(),
            ));
        }
        let launchers = self.launchers();
        if !launchers.is_empty() {
            let row_index = start + shelves.len();
            let tiles = launchers
                .into_iter()
                .enumerate()
                .map(|(column, (key, name))| {
                    let target = Target::Launcher(key);
                    let focused = self.focus.row == row_index && self.focus.column == column;
                    button(
                        row![
                            sherlock_ui::component::icon(
                                sherlock_ui::icon::Icon::Grid,
                                look::QUICK_ICON,
                                sherlock_ui::color::palette().text_primary,
                            ),
                            column![
                                label(name, look::BODY_SIZE).font(typography::UI_SEMIBOLD),
                                muted(t::OPEN_LAUNCHER.get(), look::META_SIZE),
                            ]
                            .spacing(2),
                        ]
                        .spacing(look::TIGHT + 4.0)
                        .align_y(Alignment::Center),
                    )
                    .padding(look::QUICK_CELL_PADDING)
                    .width(cell * 2.0 + look::GRID_GAP)
                    .on_press(Message::Activate(target))
                    .style(look::row(focused))
                    .into()
                });
            lines.push(titled(
                t::LAUNCHERS.get(),
                row(tiles).spacing(look::GRID_GAP).into(),
            ));
        }
        // Moved with the focus (`App::focus_changed`), as the library's grid.
        scrollable(column(lines).spacing(look::GRID_GAP))
            .id(crate::app::GRID)
            .direction(scrollable::Direction::Vertical(
                scrollable::Scrollbar::hidden(),
            ))
            .width(Length::Fill)
            .height(room)
            .into()
    }

    /// The width of a cover of the grid.
    pub fn cell_width(&self) -> f32 {
        (self.logical().width - 2.0 * look::MARGIN - (look::COLUMNS - 1) as f32 * look::GRID_GAP)
            / look::COLUMNS as f32
    }

    /// The height the page has between the header and the hints, under the banner when one
    /// shows.
    pub fn page_room(&self) -> f32 {
        let banner = if self.banner().is_some() {
            sherlock_ui::games_notice::BANNER_HEIGHT + look::GAP
        } else {
            0.0
        };
        self.logical().height
            - 2.0 * look::TOP
            - look::HEADER_HEIGHT
            - look::FOOTER_HEIGHT
            - 2.0 * look::GAP
            - banner
    }

    /// The library's grid under its title, whose lines slide up to keep the focus in view;
    /// `room` is the height it has.
    fn grid_section(&self, room: f32) -> Part<'_> {
        let games = self.grid();
        let start = self.grid_start();
        let heading = row![
            title(t::LIBRARY.get(), look::SECTION_TITLE_SIZE),
            Space::new().width(Length::Fill),
            muted(
                if self.search.is_empty() {
                    sherlock_ui::t!("games-count", count = games.len())
                } else {
                    sherlock_ui::t!("games-search-results", query = self.search.as_str())
                },
                look::META_SIZE
            ),
        ]
        .align_y(Alignment::Center);
        if games.is_empty() {
            let empty = if self.search.is_empty() {
                t::EMPTY.get().to_owned()
            } else {
                sherlock_ui::t!("games-search-empty", query = self.search.as_str())
            };
            return column![heading, muted(empty, look::BODY_SIZE)]
                .spacing(look::SMALL_GAP)
                .into();
        }
        let height = (room - look::GRID_TITLE).max(0.0);
        let cell = self.cell_width();
        let lines = games.chunks(look::COLUMNS).enumerate().map(|(i, line)| {
            let mut cells: Vec<Part<'_>> = line
                .iter()
                .enumerate()
                .map(|(column, game)| {
                    let focused = self.focus.row == start + i && self.focus.column == column;
                    self.cover(game, cell, focused)
                })
                .collect();
            while cells.len() < look::COLUMNS {
                cells.push(Space::new().width(cell).into());
            }
            row(cells).spacing(look::GRID_GAP).into()
        });
        let lines: Vec<Part<'_>> = lines.collect();
        // A scrollable without bars: it lays every line out whole and clips them, and the
        // interface moves it with the focus (`App::focus_changed`), never the user's wheel alone.
        let list = scrollable(column(lines).spacing(look::GRID_GAP))
            .id(crate::app::GRID)
            .direction(scrollable::Direction::Vertical(
                scrollable::Scrollbar::hidden(),
            ))
            .width(Length::Fill)
            .height(height);
        column![heading, list].spacing(look::SMALL_GAP).into()
    }

    /// A cover, its name and its state under it; focused, it grows over its neighbours with a
    /// glow.
    fn cover<'a>(&'a self, game: &'a Listed, width: f32, focused: bool) -> Part<'a> {
        let target = Target::Open(game.id.clone());
        let picture: Part<'a> = match self.handle(&game.id, Picture::Cover) {
            Some(pic) => self
                .fill(pic, width, look::COVER_HEIGHT, look::COVER_RADIUS)
                .into(),
            None => {
                container(title(game.name.as_str(), look::NAME_SIZE).align_x(Alignment::Center))
                    .center(Length::Fill)
                    .padding(look::SMALL_GAP)
                    .into()
            }
        };
        let picture: Part<'a> = match self.progress(&game.id).and_then(fraction) {
            Some(done) => stack![
                picture,
                container(sherlock_ui::component::progress_bar(done))
                    .padding(look::TIGHT + 2.0)
                    .height(Length::Fill)
                    .align_y(Alignment::End)
            ]
            .into(),
            None => picture,
        };
        let picture: Part<'a> = if focused {
            stack![
                picture,
                container(Space::new().width(Length::Fill).height(Length::Fill))
                    .style(look::cover_ring)
            ]
            .into()
        } else {
            picture
        };
        let tile = button(picture)
            .padding(0)
            .width(Length::Fill)
            .height(look::COVER_HEIGHT)
            .on_press(Message::Activate(target))
            .style(look::cover(focused));
        let scale = self.motion.focus_scale();
        let tile: Part<'a> = if focused && scale > 1.0 && self.motion.entered() >= 1.0 {
            float(tile).scale(scale).style(look::glow).into()
        } else {
            tile.into()
        };
        let name = sherlock_ui::component::ellipsis(game.name.as_str())
            .size(look::NAME_SIZE)
            .font(if focused {
                typography::UI_SEMIBOLD
            } else {
                typography::UI_MEDIUM
            })
            .width(Length::Fill);
        let under = row![name, muted(self.state_line(&game.id), look::BADGE_SIZE)]
            .spacing(look::TIGHT)
            .align_y(Alignment::Center);
        column![tile, under]
            .spacing(look::TIGHT + 2.0)
            .width(width)
            .into()
    }

    /// The short state under a cover: Proton or Natif when installed, else where it stands.
    pub(crate) fn state_line(&self, id: &Id) -> String {
        if self.queued(id) {
            return t::QUEUED.get().to_owned();
        }
        if let Some(since) = self.stalled(id) {
            let name = self.source(id).map_or("Steam", |s| s.name());
            return match self.health(id) {
                Health::Stalled => sherlock_ui::t!("games-download-launcher-stalled", name = name),
                Health::Stopped | Health::Crashing => {
                    sherlock_ui::t!("games-download-launcher-stopped", name = name)
                }
                Health::Fine => sherlock_ui::t!(
                    "games-download-stalled",
                    duration = look::duration(since.as_secs())
                ),
            };
        }
        if let Some(progress) = self.progress(id) {
            return match progress.status {
                Status::Downloading if self.paused => t::PAUSED.get().to_owned(),
                Status::Downloading => match fraction(progress) {
                    Some(f) => sherlock_ui::t!("games-percent", value = (f * 100.0).floor() as u32),
                    None => t::QUEUED.get().to_owned(),
                },
                Status::Queued | Status::Installed => t::QUEUED.get().to_owned(),
                Status::Paused => t::PAUSED.get().to_owned(),
                Status::Validating => t::VALIDATING.get().to_owned(),
                Status::Uninstalling => t::UNINSTALLING.get().to_owned(),
                Status::Damaged => t::DAMAGED.get().to_owned(),
            };
        }
        match self.game(id) {
            Some(game) if game.installed => {
                self.runtime(id).unwrap_or(t::INSTALLED.get()).to_owned()
            }
            Some(_) => t::NOT_INSTALLED.get().to_owned(),
            None => String::new(),
        }
    }

    /// Proton or Natif, as the source knows it.
    fn runtime(&self, id: &Id) -> Option<&'static str> {
        let details = self.full.details.get(id)?;
        match details.runtime {
            Runtime::Compat => Some(t::PROTON.get()),
            Runtime::Native => Some(t::NATIVE.get()),
            Runtime::Unknown => None,
        }
    }

    /// The chips of a game, each true now: its runtime and the dedicated card once it is
    /// installed (every game starts on that card, none before it is there), a controller only
    /// while one is plugged in, its Documents linked on its page.
    pub fn chip_words(&self, id: &Id) -> Vec<String> {
        let mut chips: Vec<String> = Vec::new();
        let playable = self.playable(id);
        if playable {
            chips.extend(self.runtime(id).map(str::to_owned));
        }
        if playable && self.dedicated {
            chips.push(match self.cards.1 {
                Some(vendor) => sherlock_ui::t!("games-card-vendor", vendor = vendor),
                None => t::DEDICATED.get().to_owned(),
            });
        }
        if !self.controllers.is_empty() {
            chips.push(t::CONTROLLER_READY.get().to_owned());
        }
        if matches!(self.screen, Screen::Game(_))
            && self
                .full
                .details
                .get(id)
                .is_some_and(|d| d.documents_linked == Some(true))
        {
            chips.push(t::DOCUMENTS_CHIP.get().to_owned());
        }
        chips
    }

    fn chips<'a>(&self, id: &Id) -> Part<'a> {
        let chips = self.chip_words(id);
        row(chips.into_iter().map(|c| {
            container(label(c, look::CHIP_SIZE).font(typography::UI_MEDIUM))
                .padding(look::CHIP_PADDING)
                .style(look::chip)
                .into()
        }))
        .spacing(look::TIGHT)
        .into()
    }

    /// The game's name: its logo when Steam has one, its title otherwise.
    fn name_mark<'a>(&'a self, game: &'a Listed) -> Part<'a> {
        match self.handle(&game.id, Picture::Logo) {
            Some(pic) => image(pic.handle.clone())
                .content_fit(ContentFit::Contain)
                .width(look::LOGO_SIZE.0)
                .height(look::LOGO_SIZE.1)
                .into(),
            None => title(game.name.as_str(), look::HERO_TITLE_SIZE).into(),
        }
    }

    /// « Reprendre »: the last game played, its picture, its buttons. A game not ready yet
    /// (nothing installed) shows under « Commencer » with where it stands, and its page.
    fn hero_panel<'a>(&'a self, game: &'a Listed) -> Part<'a> {
        let play = Target::Play(game.id.clone());
        let details = Target::Open(game.id.clone());
        let ready = self.playable(&game.id);
        let buttons = if ready {
            row![
                button(label(t::PLAY.get(), look::PLAY_SIZE).font(typography::UI_SEMIBOLD))
                    .height(look::PLAY_HEIGHT)
                    .padding(look::PLAY_PADDING)
                    .on_press(Message::Activate(play.clone()))
                    .style(look::play(self.is_focused(&play))),
                button(label(t::OPTIONS.get(), look::BODY_SIZE).font(typography::UI_MEDIUM))
                    .height(look::PLAY_HEIGHT)
                    .padding(look::ACTION_PADDING)
                    .on_press(Message::Activate(details.clone()))
                    .style(look::action(self.is_focused(&details))),
            ]
        } else {
            row![
                button(label(t::DETAILS.get(), look::PLAY_SIZE).font(typography::UI_SEMIBOLD))
                    .height(look::PLAY_HEIGHT)
                    .padding(look::PLAY_PADDING)
                    .on_press(Message::Activate(details.clone()))
                    .style(look::play(self.is_focused(&details))),
            ]
        }
        .spacing(look::TIGHT + 2.0);
        let chips: Part<'a> = if ready {
            self.chips(&game.id)
        } else {
            row![
                container(
                    label(self.state_line(&game.id), look::CHIP_SIZE).font(typography::UI_MEDIUM)
                )
                .padding(look::CHIP_PADDING)
                .style(look::chip),
                self.chips(&game.id),
            ]
            .spacing(look::TIGHT)
            .into()
        };
        let starting = self
            .starting
            .as_ref()
            .filter(|(id, _)| *id == game.id)
            .map(|_| sherlock_ui::t!("games-starting", game = game.name.as_str()));
        let mut words = column![
            overline(if ready { t::RESUME } else { t::START }.get()),
            self.name_mark(game),
            chips,
            buttons,
        ]
        .spacing(look::SMALL_GAP)
        .max_width(look::HERO_WORDS);
        if let Some(line) = starting {
            words = words.push(muted(line, look::META_SIZE));
        }
        let width = self.logical().width - 2.0 * look::MARGIN - look::SIDE_WIDTH - look::GAP;
        let picture: Part<'a> = match self.handle(&game.id, Picture::Hero) {
            Some(pic) => self
                .fill(pic, width, look::HERO_HEIGHT, look::PANEL_RADIUS)
                .into(),
            None => Space::new().width(Length::Fill).height(Length::Fill).into(),
        };
        container(stack![
            picture,
            container(Space::new().width(Length::Fill).height(Length::Fill))
                .style(look::words_scrim),
            container(words)
                .padding(look::HERO_PADDING)
                .height(Length::Fill)
                .align_y(Alignment::End)
        ])
        .width(Length::Fill)
        .height(Length::Fill)
        .style(look::hero)
        .clip(true)
        .into()
    }

    fn empty_hero(&self) -> Part<'_> {
        container(
            column![
                overline(t::START.get()),
                title(t::LIBRARY.get(), look::HERO_TITLE_SIZE),
                muted(t::EMPTY.get(), look::BODY_SIZE),
            ]
            .spacing(look::SMALL_GAP)
            .max_width(look::HERO_WORDS),
        )
        .padding(look::HERO_PADDING)
        .width(Length::Fill)
        .height(Length::Fill)
        .align_y(Alignment::End)
        .style(look::hero)
        .into()
    }

    /// The lines of « Pendant que tu joues », each a state read now: the notifications when the
    /// session bus said whether one would show, the containers paused for the game running (none
    /// otherwise), the card games start on.
    pub fn while_playing(&self) -> Vec<(&'static str, String)> {
        let mut lines = Vec::new();
        if let Some(shown) = self.full.notifications {
            let words = if shown {
                t::NOTIFICATIONS_SHOWN
            } else {
                t::MUTED
            };
            lines.push((t::NOTIFICATIONS.get(), words.get().to_owned()));
        }
        let paused = self.kept.as_ref().map_or(0, |kept| kept.containers.len());
        lines.push((
            t::CONTAINERS.get(),
            if paused == 0 {
                t::NONE_PAUSED.get().to_owned()
            } else {
                sherlock_ui::t!("games-paused-count", count = paused)
            },
        ));
        let card = match (self.dedicated, self.cards) {
            (true, (_, Some(vendor))) => sherlock_ui::t!("games-dedicated-vendor", vendor = vendor),
            (true, (_, None)) => t::DEDICATED.get().to_owned(),
            (false, (Some(vendor), _)) => {
                sherlock_ui::t!("games-integrated-vendor", vendor = vendor)
            }
            (false, (None, _)) => t::INTEGRATED_ONLY.get().to_owned(),
        };
        lines.push((t::GRAPHICS.get(), card));
        lines
    }

    /// « Pendant que tu joues », after the board: `while_playing`, then Sherlock's word, the one
    /// of the Quick Access menu.
    fn side_panel(&self) -> Part<'_> {
        let line = |name: &'static str, words: String| -> Part<'static> {
            column![
                container(Space::new().width(Length::Fill).height(1.0)).style(look::divider),
                row![
                    muted(name, look::BODY_SIZE),
                    Space::new().width(Length::Fill),
                    label(words, look::BODY_SIZE)
                        .font(typography::UI_SEMIBOLD)
                        .style(|theme| text::Style {
                            color: Some(palette(theme).accent_text.into()),
                        }),
                ]
                .height(look::ROW_HEIGHT)
                .align_y(Alignment::Center)
            ]
            .into()
        };
        let mut parts = column![
            title(t::WHILE_PLAYING.get(), look::SECTION_TITLE_SIZE),
            Space::new().height(look::TIGHT),
        ];
        for (name, words) in self.while_playing() {
            parts = parts.push(line(name, words));
        }
        parts = parts.push(Space::new().height(Length::Fill)).push(
            container(label(t::QUICK_SHERLOCK.get(), look::SHERLOCK_SIZE))
                .padding([look::TIGHT + 2.0, look::SMALL_GAP])
                .width(Length::Fill)
                .style(look::sherlock),
        );
        container(parts)
            .padding(look::PANEL_PADDING)
            .width(look::SIDE_WIDTH)
            .height(Length::Fill)
            .style(look::panel)
            .into()
    }

    /// The placeholders of the home screen while the library loads.
    fn skeleton(&self) -> Part<'_> {
        let alpha = self.motion.breath();
        let block = |w: Length, h: f32, r: f32| -> Part<'_> {
            container(Space::new().width(w).height(h))
                .style(look::skeleton(alpha, r))
                .into()
        };
        let covers = (0..self.shelf_capacity()).map(|_| {
            column![
                block(
                    look::SHELF_COVER_WIDTH.into(),
                    look::COVER_HEIGHT,
                    look::COVER_RADIUS
                ),
                block((look::SHELF_COVER_WIDTH * 0.7).into(), look::NAME_SIZE, 6.0),
            ]
            .spacing(look::TIGHT + 2.0)
            .into()
        });
        column![
            row![
                block(Length::Fill, look::HERO_HEIGHT, look::PANEL_RADIUS),
                block(
                    look::SIDE_WIDTH.into(),
                    look::HERO_HEIGHT,
                    look::PANEL_RADIUS
                ),
            ]
            .spacing(look::GAP),
            block(
                (look::SHELF_COVER_WIDTH * 1.2).into(),
                look::SECTION_TITLE_SIZE,
                6.0
            ),
            row(covers).spacing(look::GRID_GAP),
        ]
        .spacing(look::GAP)
        .into()
    }

    /// « Bibliothèque »: its grid.
    fn library_section(&self) -> Part<'_> {
        if !self.loaded {
            return self.skeleton();
        }
        container(self.grid_section(self.page_room()))
            .height(Length::Fill)
            .clip(true)
            .into()
    }

    /// The downloads: the one under way, then the queue, each with its progress.
    fn downloads_page(&self) -> Part<'_> {
        let downloads = self.downloads();
        if downloads.is_empty() {
            return container(muted(t::NO_DOWNLOAD.get(), look::BODY_SIZE))
                .center(Length::Fill)
                .into();
        }
        let mut parts = column![].spacing(look::SMALL_GAP);
        let toggle = if self.paused {
            Target::Continue
        } else {
            Target::Pause
        };
        if self.targets().iter().any(|row| row.contains(&toggle)) {
            let words = if self.paused { t::CONTINUE } else { t::PAUSE };
            let style: Style = if self.paused {
                Box::new(look::play(self.is_focused(&toggle)))
            } else {
                Box::new(look::action(self.is_focused(&toggle)))
            };
            parts = parts.push(
                row![
                    button(label(words.get(), look::BODY_SIZE).font(typography::UI_MEDIUM))
                        .height(look::PLAY_HEIGHT)
                        .padding(look::ACTION_PADDING)
                        .on_press(Message::Activate(toggle))
                        .style(style),
                    muted(t::PAUSE_ALL.get(), look::META_SIZE),
                ]
                .spacing(look::SMALL_GAP)
                .align_y(Alignment::Center),
            );
        }
        for game in downloads {
            parts = parts.push(self.download_row(game));
        }
        container(parts).height(Length::Fill).clip(true).into()
    }

    fn download_row<'a>(&'a self, game: &'a Listed) -> Part<'a> {
        let open = Target::Open(game.id.clone());
        let cancel = Target::CancelDownload(game.id.clone());
        let (w, h) = look::DOWNLOAD_COVER;
        let picture: Part<'a> = match self.handle(&game.id, Picture::Cover) {
            Some(pic) => self.fill(pic, w, h, look::CHIP_RADIUS).into(),
            None => container(Space::new().width(w).height(h))
                .style(look::skeleton(look::SKELETON_ALPHA.1, look::CHIP_RADIUS))
                .into(),
        };
        let mut words = column![
            label(game.name.as_str(), look::BODY_SIZE).font(typography::UI_SEMIBOLD),
            muted(self.state_line(&game.id), look::META_SIZE),
        ]
        .spacing(4)
        .width(Length::Fill);
        if let Some(progress) = self.progress(&game.id)
            && progress.total > 0
        {
            words = words.push(sherlock_ui::component::progress_bar(
                progress.done as f32 / progress.total as f32,
            ));
            words = words.push(muted(self.progress_line(&game.id), look::META_SIZE));
        }
        let main = button(
            row![picture, words]
                .spacing(look::PANEL_PADDING)
                .align_y(Alignment::Center),
        )
        .padding(look::SMALL_GAP)
        .width(Length::Fill)
        .height(look::DOWNLOAD_HEIGHT)
        .on_press(Message::Activate(open.clone()))
        .style(look::row(self.is_focused(&open)));
        let cancel_button =
            button(label(t::CANCEL.get(), look::BODY_SIZE).font(typography::UI_MEDIUM))
                .height(look::PLAY_HEIGHT)
                .padding(look::ACTION_PADDING)
                .on_press(Message::Activate(cancel.clone()))
                .style(look::danger(self.is_focused(&cancel)));
        row![main, cancel_button]
            .spacing(look::SMALL_GAP)
            .align_y(Alignment::Center)
            .into()
    }

    /// « 4,2 Go sur 12,4 Go · 18 Mo/s, encore 7 min ».
    fn progress_line(&self, id: &Id) -> String {
        let Some(progress) = self.progress(id) else {
            return String::new();
        };
        let mut line = sherlock_ui::t!(
            "games-progress",
            done = look::bytes(progress.done),
            total = look::bytes(progress.total)
        );
        if let Some((speed, Some(left))) = self.rate(id)
            && !self.paused
        {
            line = format!(
                "{line} · {}",
                sherlock_ui::t!(
                    "games-speed",
                    speed = look::bytes(speed as u64),
                    left = look::duration(left)
                )
            );
        }
        line
    }

    /// A game's page: its sharp picture at the top, melting into the page.
    fn page_picture(&self, id: &Id) -> Part<'_> {
        let height = self.logical().height * look::PAGE_PICTURE;
        let picture: Part<'_> = match self.handle(id, Picture::Hero) {
            Some(pic) => self.fill(pic, self.logical().width, height, 0.0).into(),
            None => return self.backdrop(),
        };
        column![
            stack![
                picture,
                container(Space::new().width(Length::Fill).height(height)).style(look::page_scrim),
            ],
            Space::new().height(Length::Fill),
        ]
        .into()
    }

    fn page(&self, id: &Id) -> Part<'_> {
        let Some(game) = self.game(id) else {
            return Space::new().into();
        };
        let mut words = column![self.name_mark(game), self.chips(id), self.figures(game)]
            .spacing(look::SMALL_GAP + 4.0)
            .max_width(look::PAGE_WIDTH);
        if self.progress(id).is_some() || self.queued(id) {
            words = words.push(self.status_block(game));
        }
        let targets = self.game_targets(id);
        for line in &targets {
            if line.is_empty() {
                continue;
            }
            words = words.push(
                row(line.iter().map(|target| self.action(game, target.clone())))
                    .spacing(look::TIGHT + 2.0)
                    .wrap()
                    .vertical_spacing(look::TIGHT + 2.0),
            );
        }
        if let Some(busy) = &self.busy {
            words = words.push(self.busy_line(busy));
        }
        if let Some(notice) = &self.notice {
            words = words.push(muted(notice.as_str(), look::BODY_SIZE));
        }
        column![self.back_button(), Space::new().height(Length::Fill), words]
            .spacing(look::SMALL_GAP)
            .into()
    }

    /// The figures of a game: time played, last session, size, compatibility.
    fn figures<'a>(&self, game: &'a Listed) -> Part<'a> {
        let figure = |name: &'static str, value: String| -> Part<'a> {
            column![overline(name), title(value, look::FIGURE_SIZE)]
                .spacing(4)
                .into()
        };
        let played = match &game.playtime {
            Some(Played::Minutes(m)) if *m >= 60 => {
                sherlock_ui::t!("games-hours-played", hours = m / 60)
            }
            Some(Played::Minutes(m)) => sherlock_ui::t!("games-minutes", value = *m),
            Some(Played::Text(text)) => text.clone(),
            None => "—".to_owned(),
        };
        let last = match &game.last_played {
            Some(LastPlayed::Seconds(s)) => when(*s),
            Some(LastPlayed::Text(text)) => text.clone(),
            None => t::NEVER.get().to_owned(),
        };
        let size = match game.size {
            Some(size) if game.installed => look::bytes(size),
            Some(size) => sherlock_ui::t!("games-about", size = look::bytes(size)),
            None => "—".to_owned(),
        };
        let mut figures = vec![
            figure(t::PLAYTIME.get(), played),
            figure(t::LAST_SESSION.get(), last),
            figure(t::SIZE.get(), size),
        ];
        if self.capabilities(&game.id).compat_tools
            && self.runtime(&game.id) == Some(t::PROTON.get())
        {
            figures.push(figure(t::COMPAT.get(), self.tool_short(&game.id)));
        }
        row(figures).spacing(look::FIGURE_GAP).into()
    }

    /// Where a game stands: its download with speed and time left.
    fn status_block<'a>(&self, game: &Listed) -> Part<'a> {
        let mut block = column![label(self.state_line(&game.id), look::BODY_SIZE)]
            .spacing(look::TIGHT)
            .max_width(look::SHEET_WIDTH);
        if let Some(progress) = self.progress(&game.id)
            && progress.total > 0
        {
            block = block.push(sherlock_ui::component::progress_bar(
                progress.done as f32 / progress.total as f32,
            ));
            block = block.push(muted(self.progress_line(&game.id), look::META_SIZE));
            if self.paused {
                block = block.push(muted(t::PAUSE_ALL.get(), look::META_SIZE));
            }
        }
        block.into()
    }

    fn busy_line<'a>(&self, busy: &Busy) -> Part<'a> {
        let mut line = row![
            sherlock_ui::component::spinner(16.0),
            label(busy.label.clone(), look::BODY_SIZE)
        ]
        .spacing(look::TIGHT + 2.0)
        .align_y(Alignment::Center);
        if let Some((done, total)) = &busy.bytes {
            let done = done.load(std::sync::atomic::Ordering::Relaxed);
            line = line.push(muted(
                sherlock_ui::t!(
                    "games-moving",
                    done = look::bytes(done),
                    total = look::bytes(*total)
                ),
                look::META_SIZE,
            ));
        }
        line.into()
    }

    fn action<'a>(&self, game: &Listed, target: Target) -> Part<'a> {
        let focused = self.is_focused(&target);
        let (words, style, big): (String, Style, bool) = match &target {
            Target::Play(_) => (t::PLAY.get().into(), Box::new(look::play(focused)), true),
            Target::Install(_) => (t::INSTALL.get().into(), Box::new(look::play(focused)), true),
            Target::Pause => (
                t::PAUSE.get().into(),
                Box::new(look::action(focused)),
                false,
            ),
            Target::Continue => (
                t::CONTINUE.get().into(),
                Box::new(look::play(focused)),
                true,
            ),
            Target::CancelDownload(_) => (
                t::CANCEL.get().into(),
                Box::new(look::danger(focused)),
                false,
            ),
            Target::Verify(_) => (
                t::VERIFY.get().into(),
                Box::new(look::action(focused)),
                false,
            ),
            Target::OpenIn(id) => (
                sherlock_ui::t!(
                    "games-open-in",
                    launcher = self.source(id).map_or("", |s| s.name())
                ),
                Box::new(look::action(focused)),
                false,
            ),
            Target::Sherlock(_) => (
                t::ASK_SHERLOCK.get().into(),
                Box::new(look::action(focused)),
                false,
            ),
            Target::Favorite(id) => (
                if self.favorites.contains(id) {
                    t::FAVORITE_REMOVE
                } else {
                    t::FAVORITE_ADD
                }
                .get()
                .into(),
                Box::new(look::action(focused)),
                false,
            ),
            Target::Sheet(Sheet::Move) => {
                (t::MOVE.get().into(), Box::new(look::action(focused)), false)
            }
            Target::Sheet(Sheet::Proton) => (
                self.tool_name(&game.id),
                Box::new(look::action(focused)),
                false,
            ),
            Target::Sheet(Sheet::Repair) => (
                t::REPAIR.get().into(),
                Box::new(look::action(focused)),
                false,
            ),
            Target::Sheet(Sheet::Uninstall) => (
                t::UNINSTALL.get().into(),
                Box::new(look::danger(focused)),
                false,
            ),
            _ => (String::new(), Box::new(look::action(focused)), false),
        };
        let busy = self.busy.is_some() && !matches!(target, Target::Play(_));
        let (size, padding) = if big {
            (look::PLAY_SIZE, look::PLAY_PADDING)
        } else {
            (look::BODY_SIZE, look::ACTION_PADDING)
        };
        button(label(words, size).font(if big {
            typography::UI_SEMIBOLD
        } else {
            typography::UI_MEDIUM
        }))
        .height(look::PLAY_HEIGHT)
        .padding(padding)
        .on_press_maybe((!busy).then_some(Message::Activate(target)))
        .style(style)
        .into()
    }

    /// The tool chosen for the game, the source's default otherwise.
    fn tool_short(&self, id: &Id) -> String {
        let chosen = self.source(id).and_then(|s| s.chosen_tool(id));
        chosen
            .and_then(|name| {
                self.full
                    .tools
                    .iter()
                    .find(|t| t.name == name)
                    .map(|t| t.display.clone())
                    .or(Some(name))
            })
            .unwrap_or_else(|| t::PROTON_DEFAULT.get().to_owned())
    }

    /// « Proton : GE-Proton9-20 ».
    fn tool_name(&self, id: &Id) -> String {
        sherlock_ui::t!("games-proton-chosen", tool = self.tool_short(id))
    }

    fn sheet(&self, id: &Id, sheet: Sheet) -> Part<'_> {
        let name = self.game(id).map(|g| g.name.as_str()).unwrap_or_default();
        let (heading, line): (String, Option<String>) = match sheet {
            Sheet::Move => (sherlock_ui::t!("games-move-where", game = name), None),
            Sheet::Proton => (
                t::PROTON_CHOICE.get().to_owned(),
                Some(t::PROTON_LINE.get().to_owned()),
            ),
            Sheet::Repair => (
                t::REPAIR.get().to_owned(),
                Some(t::REPAIR_LINE.get().to_owned()),
            ),
            Sheet::Uninstall => (
                t::UNINSTALL.get().to_owned(),
                Some(t::UNINSTALL_LINE.get().to_owned()),
            ),
            Sheet::Sherlock => return self.sherlock_sheet(name),
            Sheet::Ready => (t::READY_TITLE.get().to_owned(), None),
            Sheet::Install => return self.install_sheet(id, name),
        };
        let mut parts =
            column![title(heading, look::SECTION_TITLE_SIZE)].spacing(look::TIGHT + 4.0);
        if let Some(line) = line {
            parts = parts.push(muted(line, look::BODY_SIZE));
        }
        for warning in &self.warnings {
            let words = match warning {
                crate::app::Warning::Space(free) => {
                    sherlock_ui::t!("games-ready-space", free = look::bytes(*free))
                }
                crate::app::Warning::Driver => t::READY_DRIVER.get().to_owned(),
                crate::app::Warning::Damaged => t::READY_DAMAGED.get().to_owned(),
            };
            parts = parts.push(
                row![
                    sherlock_ui::component::icon(
                        sherlock_ui::icon::Icon::Warning,
                        look::QUICK_ICON,
                        sherlock_ui::color::palette().amber,
                    ),
                    label(words, look::BODY_SIZE)
                ]
                .spacing(look::TIGHT + 2.0)
                .align_y(Alignment::Center),
            );
        }
        let needed = self.game(id).and_then(|g| g.size);
        for line in self.targets() {
            for target in line {
                parts = parts.push(self.sheet_choice(target, needed));
            }
        }
        container(parts)
            .padding(look::SHEET_PADDING)
            .width(look::SHEET_WIDTH)
            .style(look::sheet)
            .into()
    }

    /// « Installer » (issue #897): the size, the libraries with their free space, and what
    /// happens next; then « Installer », or « Continuer dans Steam » when Steam's dialog
    /// has to show.
    fn install_sheet<'a>(&'a self, id: &Id, name: &str) -> Part<'a> {
        use crate::app::install::Choice;
        let needed = self.game(id).and_then(|g| g.size);
        let mut parts = column![title(
            sherlock_ui::t!("games-install-title", game = name),
            look::SECTION_TITLE_SIZE
        )]
        .spacing(look::TIGHT + 4.0);
        if let Some(size) = needed {
            parts = parts.push(muted(
                sherlock_ui::t!("games-install-size", size = look::bytes(size)),
                look::BODY_SIZE,
            ));
        }
        for index in 0..self.full.libraries.len() {
            if let Some((card, _)) = self.library_card(index, needed) {
                parts = parts.push(
                    container(card)
                        .padding(look::CHOICE_PADDING)
                        .width(Length::Fill)
                        .style(look::field),
                );
            }
        }
        let next = match self.install_choice(id) {
            Choice::Unseen => t::INSTALL_LINE,
            Choice::Libraries => t::INSTALL_CHOOSE,
            Choice::NoRoom => t::INSTALL_NO_ROOM,
        };
        parts = parts.push(muted(next.get(), look::BODY_SIZE));
        for line in self.targets() {
            for target in line {
                parts = parts.push(self.sheet_choice(target, needed));
            }
        }
        container(parts)
            .padding(look::SHEET_PADDING)
            .width(look::SHEET_WIDTH)
            .style(look::sheet)
            .into()
    }

    /// A library's name, its free space, whether `needed` fits, and how full it is; whether it
    /// fits.
    fn library_card<'a>(
        &self,
        index: usize,
        needed: Option<u64>,
    ) -> Option<(iced::widget::Column<'a, Message>, bool)> {
        let library = self.full.libraries.get(index)?;
        let path = library.path.display().to_string();
        let name = library.label.clone().unwrap_or(path);
        let mut words = column![label(name, look::BODY_SIZE).font(typography::UI_SEMIBOLD)];
        let mut room = true;
        if let Some(space) = library.space {
            words = words.push(muted(
                sherlock_ui::t!(
                    "games-free",
                    free = look::bytes(space.free),
                    total = look::bytes(space.total)
                ),
                look::META_SIZE,
            ));
            if let Some(needed) = needed
                && needed > space.free
            {
                room = false;
                words = words.push(label(
                    sherlock_ui::t!(
                        "games-not-enough",
                        needed = look::bytes(needed),
                        free = look::bytes(space.free)
                    ),
                    look::META_SIZE,
                ));
            }
            let used = 1.0 - space.free as f32 / space.total.max(1) as f32;
            words = words.push(sherlock_ui::component::progress_bar(used));
        }
        Some((words.spacing(6), room))
    }

    /// Sherlock's « Rendre compatible »: his steps one after the other, then what he found, the
    /// verdict, and the fixes to choose; an anti-cheat that refuses Linux leaves no fix.
    fn sherlock_sheet<'a>(&'a self, name: &str) -> Part<'a> {
        let Some((_, found, since)) = &self.diagnosis else {
            return Space::new().into();
        };
        let elapsed = self.motion.now.saturating_duration_since(*since);
        let steps = [t::STEP_LOG, t::STEP_TOOL, t::STEP_ANTICHEAT, t::STEP_PREFIX];
        let shown = (elapsed.as_millis() / look::STEP_EVERY.as_millis().max(1)) as usize + 1;
        let done = found.is_some() && elapsed >= look::STEPS_SHOWN;
        let mut lines = column![].spacing(look::TIGHT);
        for (i, step) in steps
            .iter()
            .enumerate()
            .take(if done { steps.len() } else { shown })
        {
            let last = i + 1 == shown.min(steps.len());
            let mark: Part<'a> = if done || !last {
                sherlock_ui::component::icon(
                    sherlock_ui::icon::Icon::Check,
                    look::QUICK_ICON,
                    sherlock_ui::color::palette().accent,
                )
                .into()
            } else {
                sherlock_ui::component::spinner(look::QUICK_ICON)
            };
            lines = lines.push(
                row![mark, muted(step.get(), look::BODY_SIZE)]
                    .spacing(look::TIGHT + 2.0)
                    .align_y(Alignment::Center),
            );
        }
        let mut parts = column![
            title(
                sherlock_ui::t!("games-sherlock-looks", game = name),
                look::SECTION_TITLE_SIZE
            ),
            lines
        ]
        .spacing(look::SMALL_GAP);
        if let (true, Some(found)) = (done, found) {
            for cause in &found.causes {
                let words =
                    sherlock_ui::games_compat::cause(cause.kind.key()).map_or("", |t| t.get());
                let mut block = column![
                    row![
                        sherlock_ui::component::icon(
                            sherlock_ui::icon::Icon::Warning,
                            look::QUICK_ICON,
                            sherlock_ui::color::palette().amber,
                        ),
                        label(words, look::BODY_SIZE).font(typography::UI_MEDIUM),
                    ]
                    .spacing(look::TIGHT + 2.0)
                    .align_y(Alignment::Center)
                ]
                .spacing(4);
                if let Some(evidence) = cause.evidence.first() {
                    block = block.push(
                        container(
                            sherlock_ui::component::ellipsis(evidence.as_str())
                                .font(typography::CODE)
                                .size(typography::CODE_SIZE)
                                .width(Length::Fill),
                        )
                        .padding([look::TIGHT - 2.0, look::TIGHT + 2.0])
                        .style(look::field),
                    );
                }
                parts = parts.push(block);
            }
            let verdict =
                sherlock_ui::games_compat::verdict(found.verdict.key()).map_or("", |t| t.get());
            parts = parts.push(
                container(label(verdict, look::SHERLOCK_SIZE))
                    .padding([look::TIGHT + 2.0, look::SMALL_GAP])
                    .width(Length::Fill)
                    .style(look::sherlock),
            );
            for (i, fix) in found.steps.iter().enumerate() {
                let target = Target::Fix(i);
                let focused = self.is_focused(&target);
                let words = sherlock_ui::games_compat::fix(fix.key()).map_or("", |t| t.get());
                if fix.level() == games::compat::Level::Destructive {
                    parts = parts.push(self.held_confirm(focused));
                    continue;
                }
                parts = parts.push(
                    button(label(words, look::BODY_SIZE))
                        .padding(look::CHOICE_PADDING)
                        .width(Length::Fill)
                        .on_press(Message::Activate(target))
                        .style(look::choice(false, focused)),
                );
            }
        }
        let back = Target::Back;
        let back_focused = self.is_focused(&back);
        parts = parts.push(
            button(label(t::CANCEL.get(), look::BODY_SIZE))
                .padding(look::CHOICE_PADDING)
                .width(Length::Fill)
                .on_press(Message::Activate(back))
                .style(look::action(back_focused)),
        );
        container(scrollable(parts).direction(scrollable::Direction::Vertical(
            scrollable::Scrollbar::hidden(),
        )))
        .padding(look::SHEET_PADDING)
        .width(look::SHEET_WIDTH)
        .max_height(look::SHERLOCK_SHEET_HEIGHT)
        .style(look::sheet)
        .into()
    }

    fn sheet_choice<'a>(&self, target: Target, needed: Option<u64>) -> Part<'a> {
        let focused = self.is_focused(&target);
        let content: Part<'a> = match &target {
            Target::Library(index) => {
                let Some((words, room)) = self.library_card(*index, needed) else {
                    return Space::new().into();
                };
                return button(words)
                    .padding(look::CHOICE_PADDING)
                    .width(Length::Fill)
                    .on_press_maybe(room.then_some(Message::Activate(target.clone())))
                    .style(look::choice(false, focused))
                    .into();
            }
            Target::Tool(tool) => {
                let name = match tool {
                    None => t::PROTON_DEFAULT.get().to_owned(),
                    Some(name) => self
                        .full
                        .tools
                        .iter()
                        .find(|t| &t.name == name)
                        .map_or(name.clone(), |t| t.display.clone()),
                };
                label(name, look::BODY_SIZE).into()
            }
            Target::Confirm if matches!(self.sheet, Some(Sheet::Uninstall | Sheet::Repair)) => {
                return self.held_confirm(focused);
            }
            Target::Confirm if self.sheet == Some(Sheet::Install) => {
                let unseen = matches!(&self.screen, Screen::Game(id)
                    if self.install_choice(id) == crate::app::install::Choice::Unseen);
                let words = if unseen {
                    t::INSTALL
                } else {
                    t::INSTALL_IN_STEAM
                };
                label(words.get(), look::BODY_SIZE)
                    .font(typography::UI_SEMIBOLD)
                    .into()
            }
            Target::Confirm => label(t::UNINSTALL_CONFIRM.get(), look::BODY_SIZE)
                .font(typography::UI_SEMIBOLD)
                .into(),
            Target::Back => label(t::CANCEL.get(), look::BODY_SIZE).into(),
            Target::PlayAnyway(_) => label(t::PLAY_ANYWAY.get(), look::BODY_SIZE)
                .font(typography::UI_SEMIBOLD)
                .into(),
            _ => Space::new().into(),
        };
        let style: Style = match target {
            Target::Confirm if self.sheet == Some(Sheet::Uninstall) => {
                Box::new(look::danger(focused))
            }
            Target::Confirm | Target::PlayAnyway(_) => Box::new(look::play(focused)),
            Target::Back => Box::new(look::action(focused)),
            _ => Box::new(look::choice(false, focused)),
        };
        button(content)
            .padding(look::CHOICE_PADDING)
            .width(Length::Fill)
            .on_press(Message::Activate(target))
            .style(style)
            .into()
    }

    /// A screen of one message: its heading, its line, its buttons side by side, the first
    /// one the main one.
    fn message_screen<'a>(
        &self,
        heading: impl text::IntoFragment<'a>,
        line: impl text::IntoFragment<'a>,
        actions: Vec<(Target, &'a str)>,
    ) -> Part<'a> {
        let mut parts = column![
            title(heading, typography::TITLE_SIZE),
            muted(line, look::BODY_SIZE).align_x(Alignment::Center)
        ]
        .spacing(look::SMALL_GAP)
        .max_width(look::SHEET_WIDTH)
        .align_x(Alignment::Center);
        let shown = !actions.is_empty();
        let mut buttons = row![].spacing(look::SMALL_GAP);
        for (i, (target, words)) in actions.into_iter().enumerate() {
            let focused = self.is_focused(&target);
            let style: Style = if i == 0 {
                Box::new(look::play(focused))
            } else {
                Box::new(look::action(focused))
            };
            buttons = buttons.push(
                button(label(words, look::PLAY_SIZE).font(typography::UI_SEMIBOLD))
                    .height(look::PLAY_HEIGHT)
                    .padding(look::PLAY_PADDING)
                    .on_press(Message::Activate(target))
                    .style(style),
            );
        }
        if shown {
            parts = parts.push(buttons);
        }
        container(parts).center(Length::Fill).into()
    }

    /// The background launcher crashed twice in a row or hung (issue #863): what happened, where
    /// its logs are, « Réessayer » and « Plus tard ».
    fn launcher_down(&self) -> Part<'_> {
        let (name, health) = self.trouble().unwrap_or(("Steam", Health::Crashing));
        let (heading, line) = if health == Health::Stalled {
            (
                sherlock_ui::t!("games-launcher-stalled", name = name),
                t::LAUNCHER_STALLED_LINE.get(),
            )
        } else {
            (
                sherlock_ui::t!("games-launcher-crashed", name = name),
                t::LAUNCHER_CRASHED_LINE.get(),
            )
        };
        self.message_screen(
            heading,
            line,
            vec![
                (Target::Retry, t::RETRY.get()),
                (Target::Later, t::LATER.get()),
            ],
        )
    }

    /// The mark of `button` for the input used last.
    fn mark<'a>(&self, button: look::Button) -> Part<'a> {
        self.mark_of(button, false)
    }

    /// The mark of `button` for the input used last: a controller's letters or shape, or the
    /// cap of the key that does the same (lot J-35); cream for the main hint. The marks of the
    /// input before cross-fade out over `input::FADE`.
    fn mark_of<'a>(&self, button: look::Button, main: bool) -> Part<'a> {
        let used = self.input;
        let fade = used.fade(self.motion.now);
        if fade >= 1.0 || used.before.marks() == used.now.marks() {
            return self.mark_in(used.now, button, main, 1.0);
        }
        // The new mark first: it gives the size.
        stack![
            self.mark_in(used.now, button, main, fade),
            self.mark_in(used.before, button, main, 1.0 - fade)
        ]
        .into()
    }

    fn mark_in<'a>(
        &self,
        input: crate::input::Input,
        button: look::Button,
        main: bool,
        opacity: f32,
    ) -> Part<'a> {
        if !input.marks() {
            return container(
                label(look::key_cap(button).get(), typography::SMALL_SIZE)
                    .font(typography::UI_SEMIBOLD)
                    .wrapping(text::Wrapping::None),
            )
            .center_y(look::BUTTON_GLYPH)
            .padding([0.0, look::GLYPH_PADDING])
            .style(look::mark(main, true, opacity))
            .into();
        }
        let face = look::face(family(self.kind), button);
        let inner: Part<'a> = match (face, look::shape_svg(face)) {
            (_, Some(drawing)) => {
                let ink = look::mark_ink(main, opacity);
                iced::widget::svg(iced::widget::svg::Handle::from_memory(drawing.as_bytes()))
                    .width(look::GLYPH_SHAPE)
                    .height(look::GLYPH_SHAPE)
                    .style(move |_, _| iced::widget::svg::Style {
                        color: Some(ink.into()),
                    })
                    .into()
            }
            (look::Face::Letters(letters), None) => label(letters, typography::SMALL_SIZE)
                .font(typography::UI_SEMIBOLD)
                .wrapping(text::Wrapping::None)
                .into(),
            _ => Space::new().into(),
        };
        container(inner)
            .center_y(look::BUTTON_GLYPH)
            .padding([0.0, look::GLYPH_PADDING])
            .style(look::mark(main, false, opacity))
            .into()
    }

    /// A hint bar: each button's mark and what it does, the first one the main one.
    fn hint_bar<'a>(
        &self,
        hints: impl IntoIterator<Item = (look::Button, &'a str)>,
    ) -> iced::widget::Row<'a, Message> {
        hints.into_iter().enumerate().fold(
            row![].spacing(look::HINT_GAP).align_y(Alignment::Center),
            |bar, (i, (button, words))| {
                bar.push(
                    row![self.mark_of(button, i == 0), muted(words, look::HINT_SIZE)]
                        .spacing(look::TIGHT)
                        .align_y(Alignment::Center),
                )
            },
        )
    }

    /// What the buttons do on the focused part, in the marks of the input used last.
    fn footer(&self) -> Part<'_> {
        // A panel open carries its own.
        let hints = self.hint_bar(
            self.hints()
                .into_iter()
                .filter(|_| self.account_menu.is_none())
                .map(|h| (h.button, h.words.get())),
        );
        let mut line = row![hints]
            .align_y(Alignment::Center)
            .height(look::FOOTER_HEIGHT);
        if let (Screen::Tab(_), Some(busy)) = (&self.screen, &self.busy) {
            line = line.push(Space::new().width(Length::Fill));
            line = line.push(self.busy_line(busy));
        } else if let (Screen::Tab(_), Some(notice)) = (&self.screen, &self.notice) {
            line = line.push(Space::new().width(Length::Fill));
            line = line.push(muted(notice.as_str(), look::META_SIZE));
        }
        line.into()
    }

    /// A destructive confirmation: held with the controller, the keyboard or the pointer, its
    /// frame filling as it is held.
    fn held_confirm<'a>(&self, focused: bool) -> Part<'a> {
        let words = match self.sheet {
            Some(Sheet::Repair) => t::HOLD_REPAIR,
            Some(Sheet::Sherlock) => t::HOLD_PREFIX,
            _ => t::HOLD_UNINSTALL,
        };
        let held = self.held();
        let fill: Part<'a> = if held > 0.0 {
            let share = (held * 1000.0) as u16;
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
            Space::new().width(Length::Fill).height(Length::Fill).into()
        };
        let content = stack![
            fill,
            container(
                row![
                    self.mark(look::Button::South),
                    label(words.get(), look::BODY_SIZE).font(typography::UI_SEMIBOLD)
                ]
                .spacing(look::TIGHT + 2.0)
                .align_y(Alignment::Center)
            )
            .padding(look::CHOICE_PADDING)
            .width(Length::Fill)
        ];
        iced::widget::mouse_area(
            container(content)
                .width(Length::Fill)
                .height(look::PLAY_HEIGHT)
                .padding(look::RING)
                .clip(true)
                .style(look::held(focused)),
        )
        .on_press(Message::HoldStart)
        .on_release(Message::HoldEnd)
        .into()
    }

    /// « Manettes »: the controllers plugged in, their maker, their charge, a vibration to try.
    fn controllers_page(&self) -> Part<'_> {
        if self.controllers.is_empty() {
            return container(
                column![
                    sherlock_ui::component::icon(
                        sherlock_ui::icon::Icon::Gamepad,
                        look::EMPTY_ICON,
                        sherlock_ui::color::palette().text_secondary,
                    ),
                    muted(t::NO_CONTROLLER.get(), look::BODY_SIZE),
                ]
                .spacing(look::SMALL_GAP)
                .align_x(Alignment::Center),
            )
            .center(Length::Fill)
            .into();
        }
        let cards = self.controllers.iter().map(|pad| {
            let kind = match pad.kind {
                crate::pad::Kind::Xbox => t::KIND_XBOX,
                crate::pad::Kind::PlayStation => t::KIND_PLAYSTATION,
                crate::pad::Kind::Nintendo => t::KIND_NINTENDO,
            };
            let mut words = column![
                label(pad.name.clone(), look::BODY_SIZE).font(typography::UI_SEMIBOLD),
                muted(kind.get(), look::META_SIZE),
            ]
            .spacing(4)
            .width(Length::Fill);
            if let Some(percent) = pad.battery {
                words = words.push(muted(
                    sherlock_ui::t!("games-battery", percent = percent),
                    look::META_SIZE,
                ));
            }
            let mut line = row![
                sherlock_ui::component::icon(
                    sherlock_ui::icon::Icon::Gamepad,
                    look::CONTROLLER_ICON,
                    sherlock_ui::color::palette().text_primary,
                ),
                words,
            ]
            .spacing(look::PANEL_PADDING)
            .align_y(Alignment::Center);
            if pad.rumble {
                let target = Target::Rumble(pad.device.clone());
                let focused = self.is_focused(&target);
                line = line.push(
                    button(
                        label(t::RUMBLE_TEST.get(), look::BODY_SIZE).font(typography::UI_MEDIUM),
                    )
                    .height(look::PLAY_HEIGHT)
                    .padding(look::ACTION_PADDING)
                    .on_press(Message::Activate(target))
                    .style(look::action(focused)),
                );
            }
            container(line)
                .padding(look::PANEL_PADDING)
                .width(Length::Fill)
                .style(look::panel)
                .into()
        });
        column![
            title(t::CONTROLLERS.get(), look::SECTION_TITLE_SIZE),
            column(cards).spacing(look::SMALL_GAP)
        ]
        .spacing(look::SMALL_GAP)
        .into()
    }

    /// The on-screen keyboard over the page: the text typed, then the keys.
    fn keyboard_sheet(&self) -> Part<'_> {
        let Some(keyboard) = &self.keyboard else {
            return Space::new().into();
        };
        self.keys(keyboard, Some(sherlock_ui::icon::Icon::Search))
    }

    /// A keyboard: its field, its keys.
    fn keys<'a>(
        &self,
        keyboard: &'a crate::osk::Keyboard,
        icon: Option<sherlock_ui::icon::Icon>,
    ) -> Part<'a> {
        let field = container(
            row![
                sherlock_ui::component::icon(
                    icon.unwrap_or(sherlock_ui::icon::Icon::Keyboard),
                    20.0,
                    sherlock_ui::color::palette().text_secondary,
                ),
                label(keyboard.shown(), look::KEY_SIZE),
                container(Space::new().width(2.0).height(look::KEY_SIZE + 4.0)).style(look::caret),
            ]
            .spacing(look::TIGHT + 2.0)
            .align_y(Alignment::Center),
        )
        .padding([0.0, look::SMALL_GAP])
        .height(look::FIELD_HEIGHT)
        .width(Length::Fill)
        .align_y(Alignment::Center)
        .style(look::field);
        let rows = crate::osk::LAYOUT.iter().enumerate().map(|(r, keys)| {
            let cells = keys.iter().enumerate().map(|(c, key)| {
                let target = Target::Key(r, c);
                let focused = keyboard.focus == crate::focus::Focus::at(r, c);
                let (words, portion): (String, u16) = match key {
                    crate::osk::Key::Char(ch) if keyboard.upper => {
                        (ch.to_uppercase().to_string(), 1)
                    }
                    crate::osk::Key::Char(ch) => (ch.to_string(), 1),
                    crate::osk::Key::Shift => ("⇧".to_owned(), 1),
                    crate::osk::Key::Backspace => ("⌫".to_owned(), 1),
                    crate::osk::Key::Space => (t::KEY_SPACE.get().to_owned(), 4),
                    crate::osk::Key::Done => (t::KEY_DONE.get().to_owned(), 2),
                };
                let style: Style = match key {
                    crate::osk::Key::Done => Box::new(look::play(focused)),
                    crate::osk::Key::Shift if keyboard.upper => Box::new(look::tab(true, focused)),
                    _ => Box::new(look::key(focused)),
                };
                button(
                    container(label(words, look::KEY_SIZE).font(typography::UI_MEDIUM))
                        .center(Length::Fill),
                )
                .width(Length::FillPortion(portion))
                .height(look::KEY_HEIGHT)
                .padding(0)
                .on_press(Message::Activate(target))
                .style(style)
                .into()
            });
            row(cells).spacing(look::TIGHT).into()
        });
        container(column![field, column(rows).spacing(look::TIGHT)].spacing(look::SMALL_GAP))
            .padding(look::SHEET_PADDING)
            .width(look::KEYBOARD_WIDTH)
            .style(look::sheet)
            .into()
    }
    /// The Quick Access menu's surface: the game dimmed a little, the menu on the right, and
    /// the keyboard of a Wi-Fi password when one is typed.
    pub fn quick_view(&self) -> Part<'_> {
        let Some(menu) = &self.menu else {
            return Space::new().into();
        };
        let playing = self.quick_running();
        let focused = menu.focused(playing);
        let is = |item: &Item| focused.as_ref() == Some(item);
        let s = &menu.status;
        let mut rows = column![].spacing(look::TIGHT);
        for line in menu.rows(playing) {
            let cells: Vec<Part<'_>> = line
                .iter()
                .map(|item| self.quick_cell(item, is(item), s))
                .collect();
            rows = rows.push(row(cells).spacing(look::TIGHT));
        }
        let battery = s.battery.as_ref().map(|b| {
            let mark = if b.state == system_services::battery::State::Charging {
                sherlock_ui::icon::BatteryMark::Charging
            } else {
                sherlock_ui::icon::BatteryMark::None
            };
            sherlock_ui::component::battery(
                b.percent,
                mark,
                Some(sherlock_ui::t!("games-battery-level", percent = b.percent)),
                sherlock_ui::color::palette().text_primary,
            )
        });
        let mut head = row![
            title(t::QUICK_TITLE.get(), look::SECTION_TITLE_SIZE),
            Space::new().width(Length::Fill),
        ]
        .spacing(look::SMALL_GAP)
        .align_y(Alignment::Center);
        if let Some(battery) = battery {
            head = head.push(battery);
        }
        head = head.push(
            label(self.clock.clone().unwrap_or_else(clock), look::BODY_SIZE)
                .font(typography::UI_SEMIBOLD),
        );
        // Its parts scroll when the networks' list makes them longer than the screen; the
        // header and the hints stay.
        let rows = scrollable(rows)
            .direction(scrollable::Direction::Vertical(
                scrollable::Scrollbar::hidden(),
            ))
            .height(Length::Shrink);
        let mut body = column![head, rows].spacing(look::SMALL_GAP);
        if let Some(notice) = &self.notice {
            body = body.push(muted(notice.as_str(), look::META_SIZE));
        }
        // What the game mode does meanwhile, when read so, and Sherlock's word, as the home's
        // side panel.
        let mut card = column![].spacing(look::TIGHT + 2.0);
        if self.full.notifications == Some(false) {
            card = card.push(
                row![
                    sherlock_ui::component::icon(
                        sherlock_ui::icon::Icon::SoundMuted,
                        look::QUICK_ICON,
                        sherlock_ui::color::palette().text_secondary,
                    ),
                    muted(t::NOTIFICATIONS_MUTED.get(), look::META_SIZE),
                ]
                .spacing(look::TIGHT + 2.0)
                .align_y(Alignment::Center),
            );
        }
        let card = card.push(
            container(label(t::QUICK_SHERLOCK.get(), look::SHERLOCK_SIZE))
                .padding([look::TIGHT + 2.0, look::SMALL_GAP])
                .width(Length::Fill)
                .style(look::sherlock),
        );
        body = body.push(card).push(self.quick_hints());
        // As tall as what it holds, on the right, centred.
        let panel = container(body)
            .padding(look::SHEET_PADDING)
            .width(look::QUICK_WIDTH)
            .style(look::sheet);
        let panel = container(panel).center_y(Length::Fill);
        let left: Part<'_> = match &self.quick_keyboard {
            Some((keyboard, network)) => container(
                column![
                    title(
                        sherlock_ui::t!("games-password-for", network = network.ssid.as_str()),
                        look::SECTION_TITLE_SIZE
                    ),
                    self.keys(keyboard, Some(sherlock_ui::icon::Icon::Lock)),
                ]
                .spacing(look::SMALL_GAP),
            )
            .center(Length::Fill)
            .into(),
            None => Space::new().width(Length::Fill).height(Length::Fill).into(),
        };
        container(row![left, panel].spacing(look::GAP))
            .padding(look::QUICK_MARGIN)
            .width(Length::Fill)
            .height(Length::Fill)
            .style(look::quick_scrim)
            .into()
    }

    /// One part of the menu: its name, its value, ringed when focused.
    fn quick_cell<'a>(&self, item: &Item, focused: bool, s: &quick::Status) -> Part<'a> {
        use sherlock_ui::icon::Icon;
        let on_off = |on: bool| if on { t::ON.get() } else { t::OFF.get() }.to_owned();
        let line = |icon: Icon, name: &'static str, value: String| -> Part<'a> {
            row![
                sherlock_ui::component::icon(
                    icon,
                    look::QUICK_ICON,
                    sherlock_ui::color::palette().text_primary
                ),
                label(name, look::BODY_SIZE).font(typography::UI_MEDIUM),
                Space::new().width(Length::Fill),
                muted(value, look::BODY_SIZE),
            ]
            .spacing(look::TIGHT + 4.0)
            .align_y(Alignment::Center)
            .into()
        };
        let adjustable =
            |icon: Icon, name: &'static str, value: String, share: Option<f32>| -> Part<'a> {
                let mut parts = column![line(icon, name, value)].spacing(look::TIGHT);
                if let Some(share) = share {
                    parts = parts.push(sherlock_ui::component::progress_bar(share));
                }
                parts.into()
            };
        let (content, wide): (Part<'a>, bool) = match item {
            Item::Volume => {
                let sound = s.sound;
                let value = match sound {
                    Some(sound) if sound.muted => t::MUTED_SOUND.get().to_owned(),
                    Some(sound) => format!("{} %", sound.volume),
                    None => "—".to_owned(),
                };
                let share = sound.map(|s| {
                    if s.muted {
                        0.0
                    } else {
                        f32::from(s.volume.min(100)) / 100.0
                    }
                });
                (adjustable(Icon::Sound, t::VOLUME.get(), value, share), true)
            }
            Item::Brightness => {
                let value = s.brightness.map_or("—".to_owned(), |b| format!("{b} %"));
                let share = s.brightness.map(|b| f32::from(b) / 100.0);
                (
                    adjustable(Icon::Brightness, t::BRIGHTNESS.get(), value, share),
                    true,
                )
            }
            Item::Wifi => {
                let value = match &s.wifi {
                    Some(wifi) if !wifi.enabled => t::WIFI_OFF.get().to_owned(),
                    Some(wifi) => wifi
                        .connected()
                        .map_or_else(|| t::ON.get().to_owned(), |n| n.ssid.clone()),
                    None => "—".to_owned(),
                };
                (line(Icon::Network, t::WIFI.get(), value), true)
            }
            Item::Network(i) => {
                let Some(network) = self.menu.as_ref().and_then(|m| m.networks().get(*i)) else {
                    return Space::new().into();
                };
                let mut parts = row![
                    Space::new().width(look::QUICK_ICON),
                    label(network.ssid.clone(), look::BODY_SIZE),
                    Space::new().width(Length::Fill),
                ]
                .spacing(look::TIGHT + 4.0)
                .align_y(Alignment::Center);
                if network.active {
                    parts = parts.push(sherlock_ui::component::icon(
                        Icon::Check,
                        look::QUICK_ICON,
                        sherlock_ui::color::palette().accent,
                    ));
                } else if !matches!(network.security, system_services::network::Security::Open) {
                    parts = parts.push(sherlock_ui::component::icon(
                        Icon::Lock,
                        look::QUICK_ICON,
                        sherlock_ui::color::palette().text_secondary,
                    ));
                }
                (parts.into(), true)
            }
            Item::Bluetooth => (
                line(
                    Icon::Bluetooth,
                    t::BLUETOOTH.get(),
                    on_off(s.bluetooth.unwrap_or(false)),
                ),
                true,
            ),
            Item::Fps => {
                let value = if !s.limiter {
                    t::FPS_MISSING.get().to_owned()
                } else if s.fps == 0 {
                    t::FPS_NONE.get().to_owned()
                } else {
                    sherlock_ui::t!("games-fps-value", fps = s.fps)
                };
                (line(Icon::Chip, t::FPS_LIMIT.get(), value), true)
            }
            Item::Power => {
                use system_services::power::Profile;
                let name = |p: Profile| match p {
                    Profile::Saver => t::POWER_SAVER,
                    Profile::Balanced => t::POWER_BALANCED,
                    Profile::Performance => t::POWER_PERFORMANCE,
                };
                let value = s
                    .power
                    .as_ref()
                    .and_then(|p| p.active)
                    .map_or("—".to_owned(), |p| name(p).get().to_owned());
                (line(Icon::Battery, t::POWER.get(), value), true)
            }
            Item::Screenshot => (self.tool(Icon::Image, t::SCREENSHOT.get()), false),
            Item::Discord => {
                let name = match quick::discord_press(s.discord, self.discord_panel) {
                    _ if self.discord_install.is_some() => t::INSTALLING.get(),
                    quick::DiscordPress::Install => t::DISCORD_INSTALL.get(),
                    quick::DiscordPress::Open => t::DISCORD.get(),
                    quick::DiscordPress::Show => t::DISCORD_SHOW.get(),
                    quick::DiscordPress::Hide => t::DISCORD_HIDE.get(),
                };
                (self.tool(Icon::Microphone, name), false)
            }
            Item::Terminal => (self.terminal_tool(), false),
            Item::Desktop => (self.tool(Icon::Desktop, t::BACK_TO_DESKTOP.get()), false),
            Item::Quit => return self.held_quit(focused),
        };
        let mut cell = button(content)
            .padding(look::QUICK_CELL_PADDING)
            .on_press(Message::QuickItem(item.clone()))
            .style(look::row(focused));
        cell = if wide {
            cell.width(Length::Fill)
        } else {
            cell.width(Length::FillPortion(1))
                .height(look::QUICK_TOOL_HEIGHT)
        };
        cell.into()
    }

    /// The terminal's tool: the icon of SherlockOS's terminal, Inquiry.
    fn terminal_tool<'a>(&self) -> Part<'a> {
        let icon = sherlock_ui::app_icon::AppIcon::Inquiry.at(look::QUICK_ICON, 2.0);
        column![
            iced::widget::svg(iced::widget::svg::Handle::from_memory(icon.as_bytes()))
                .width(look::QUICK_ICON + 4.0)
                .height(look::QUICK_ICON + 4.0),
            label(t::TERMINAL.get(), look::META_SIZE)
                .font(typography::UI_MEDIUM)
                .align_x(Alignment::Center),
        ]
        .spacing(look::TIGHT - 2.0)
        .align_x(Alignment::Center)
        .width(Length::Fill)
        .into()
    }

    /// A tool of the menu: its icon over its name.
    fn tool<'a>(&self, icon: sherlock_ui::icon::Icon, name: &'static str) -> Part<'a> {
        column![
            sherlock_ui::component::icon(
                icon,
                look::QUICK_ICON,
                sherlock_ui::color::palette().text_primary
            ),
            label(name, look::META_SIZE)
                .font(typography::UI_MEDIUM)
                .align_x(Alignment::Center),
        ]
        .spacing(look::TIGHT)
        .align_x(Alignment::Center)
        .width(Length::Fill)
        .into()
    }

    /// « Quitter le jeu », held as the destructive confirmations are.
    fn held_quit<'a>(&self, focused: bool) -> Part<'a> {
        let held = self.held();
        let mut parts = column![
            sherlock_ui::component::icon(
                sherlock_ui::icon::Icon::Power,
                look::QUICK_ICON,
                sherlock_ui::color::palette().salmon_text,
            ),
            label(
                if focused {
                    t::HOLD_QUIT.get()
                } else {
                    t::QUIT_GAME.get()
                },
                look::META_SIZE
            )
            .font(typography::UI_MEDIUM)
            .align_x(Alignment::Center),
        ]
        .spacing(look::TIGHT)
        .align_x(Alignment::Center)
        .width(Length::Fill);
        if held > 0.0 {
            parts = parts.push(sherlock_ui::component::progress_bar(held));
        }
        iced::widget::mouse_area(
            container(parts)
                .padding(look::QUICK_CELL_PADDING)
                .width(Length::FillPortion(1))
                .height(look::QUICK_TOOL_HEIGHT)
                .style(look::held(focused)),
        )
        .on_press(Message::HoldStart)
        .on_release(Message::HoldEnd)
        .into()
    }

    /// The menu's hints: choose, change a value, close.
    fn quick_hints(&self) -> Part<'_> {
        use look::Button::*;
        let hints = if self.quick_keyboard.is_some() && self.input.now.marks() {
            vec![
                (South, t::HINT_SELECT),
                (Start, t::HINT_DONE),
                (East, t::HINT_CLOSE),
            ]
        } else if self.quick_keyboard.is_some() {
            // A physical keyboard types the password: Enter joins.
            vec![(South, t::HINT_DONE), (East, t::HINT_CLOSE)]
        } else if self.holding_needed() {
            vec![(South, t::HINT_HOLD), (East, t::HINT_CLOSE)]
        } else {
            vec![(South, t::HINT_SELECT), (East, t::HINT_CLOSE)]
        };
        self.hint_bar(hints.into_iter().map(|(b, w)| (b, w.get())))
            .into()
    }
}

/// The family of marks of a controller.
fn family(kind: crate::pad::Kind) -> look::Family {
    match kind {
        crate::pad::Kind::Xbox => look::Family::Xbox,
        crate::pad::Kind::PlayStation => look::Family::PlayStation,
        crate::pad::Kind::Nintendo => look::Family::Nintendo,
    }
}

fn back_icon<'a>() -> Part<'a> {
    sherlock_ui::component::icon(
        sherlock_ui::icon::Icon::Back,
        18.0,
        sherlock_ui::color::palette().text_primary,
    )
    .into()
}

/// The share of a download done.
fn fraction(progress: games::source::Progress) -> Option<f32> {
    (progress.total > 0).then(|| progress.done as f32 / progress.total as f32)
}

/// « Aujourd'hui », « Hier », « Il y a 3 jours », or the date.
fn when(seconds: u64) -> String {
    let now = appearance_config::epoch_now();
    let days = (now.saturating_sub(i64::try_from(seconds).unwrap_or(0))) / 86_400;
    match days {
        0 => t::TODAY.get().to_owned(),
        1 => t::YESTERDAY.get().to_owned(),
        2..=30 => sherlock_ui::t!("games-days-ago", days = days),
        _ => match appearance_config::local(i64::try_from(seconds).unwrap_or(0)) {
            Ok(tm) => format!(
                "{:02}/{:02}/{}",
                tm.tm_mday,
                tm.tm_mon + 1,
                tm.tm_year + 1900
            ),
            Err(_) => String::new(),
        },
    }
}

/// The time in the header, « 21:46 ».
fn clock() -> String {
    match appearance_config::local(appearance_config::epoch_now()) {
        Ok(tm) => format!("{:02}:{:02}", tm.tm_hour, tm.tm_min),
        Err(_) => String::new(),
    }
}
