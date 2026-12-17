//! « Accueil » (lot J-38), after the board `JeuAccueil`: the hero across the page, then the
//! shelves of wide tiles. The hero takes 43 % of the height, between 260 and 388: at 1280 by 720
//! one shelf shows whole under it, at 1920 by 1080 the second one peeks. It shows the game
//! running (« En cours », « Quitter le jeu » held), else the last game played (« Reprendre »),
//! else a game installed never played (« Prêt à jouer »); with nothing installed it says how to
//! get a game. The side panel « Pendant que tu joues » is gone: its true rows live in « Menu »
//! and « Accès rapide ».

use games::source::{LastPlayed, Listed, Played};
use iced::widget::{Space, button, column, container, row, stack, text};
use iced::{Alignment, Length};
use sherlock_ui::games::{self as look, text as t};
use sherlock_ui::typography;

use super::{Part, label, muted, overline, pressing, title, when};
use crate::app::{App, Message, Picture, Tab, Target};

impl App {
    /// The height of the hero on this screen.
    pub fn hero_height(&self) -> f32 {
        look::hero_height(self.logical().height)
    }

    /// How many tiles of a shelf show whole across the page; the next one peeks.
    pub fn tiles_shown(&self) -> usize {
        let across = self.logical().width - 2.0 * self.margin() + look::GRID_GAP;
        ((across / (look::TILE.0 + look::GRID_GAP)).floor() as usize).max(1)
    }

    /// « Accueil »: the hero, then the shelves. Once the focus is on a shelf below the first one
    /// (or on it, when it does not fit whole under the hero), the hero leaves room and the
    /// shelves come up.
    pub(super) fn home(&self) -> Part<'_> {
        if !self.loaded {
            return self.skeleton();
        }
        let start = self.grid_start();
        let mut parts = column![].spacing(look::GAP);
        let mut room = self.page_room();
        if self.hero_shown() {
            let hero = match self.hero() {
                Some(game) => self.hero_part(game),
                None => self.no_hero(),
            };
            parts = parts.push(container(hero).height(self.hero_height()));
            room -= self.hero_height() + look::GAP;
        }
        if room > 0.0 {
            parts = parts.push(self.shelves_part(start, room));
        }
        container(parts).height(Length::Fill).clip(true).into()
    }

    /// The hero: the game's picture across the page, its words on the left over a veil.
    fn hero_part<'a>(&'a self, game: &'a Listed) -> Part<'a> {
        let running = self.quick.running.as_ref() == Some(&game.id);
        let heading = if running {
            t::HOME_PLAYING
        } else if game.last_played.is_some() {
            t::RESUME
        } else {
            t::HOME_READY
        };
        let buttons: Part<'a> = if running {
            // « Revenir au jeu » (issue #916), then « Quitter le jeu » held.
            let back = Target::Play(game.id.clone());
            row![
                pressing(
                    self.shows_press(&back),
                    button(
                        label(t::BACK_TO_GAME.get(), look::play_size())
                            .font(typography::ui_semibold())
                    )
                    .height(look::PLAY_HEIGHT)
                    .padding(look::PLAY_PADDING)
                    .on_press(Message::Activate(back.clone())),
                    look::play(self.is_focused(&back))
                ),
                self.quit_button(self.is_focused(&Target::Quit)),
            ]
            .spacing(look::TIGHT + 2.0)
            .align_y(Alignment::Center)
            .into()
        } else {
            let play = Target::Play(game.id.clone());
            let options = Target::Options(game.id.clone());
            row![
                pressing(
                    self.shows_press(&play),
                    button(label(t::PLAY.get(), look::play_size()).font(typography::ui_semibold()))
                        .height(look::PLAY_HEIGHT)
                        .padding(look::PLAY_PADDING)
                        .on_press(Message::Activate(play.clone())),
                    look::play(self.is_focused(&play))
                ),
                pressing(
                    self.shows_press(&options),
                    button(
                        row![
                            self.mark(look::Button::West),
                            label(t::OPTIONS.get(), look::body_size())
                                .font(typography::ui_medium()),
                        ]
                        .spacing(look::TIGHT)
                        .align_y(Alignment::Center),
                    )
                    .height(look::PLAY_HEIGHT)
                    .padding(look::ACTION_PADDING)
                    .on_press(Message::Activate(options.clone())),
                    look::action(self.is_focused(&options))
                ),
            ]
            .spacing(look::TIGHT + 2.0)
            .into()
        };
        let mut words = column![overline(heading.get()), self.name_mark(game)]
            .spacing(look::SMALL_GAP)
            .max_width(look::HERO_WORDS.max(look::LOGO_SIZE.0));
        if let Some(line) = played_line(game) {
            words = words.push(muted(line, look::body_size()));
        }
        words = words.push(buttons);
        let width = self.logical().width - 2.0 * self.margin();
        let picture: Part<'a> = match self.handle(&game.id, Picture::Hero) {
            Some(pic) => self
                .fill(pic, width, self.hero_height(), look::PANEL_RADIUS)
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

    /// « Quitter le jeu », held: salmon fills it as it is held.
    fn quit_button<'a>(&self, focused: bool) -> Part<'a> {
        let words =
            container(label(t::QUIT_GAME.get(), look::play_size()).font(typography::ui_semibold()))
                .padding(look::PLAY_PADDING)
                .height(look::PLAY_HEIGHT)
                .align_y(Alignment::Center);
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
        iced::widget::mouse_area(
            container(stack![words, fill])
                .padding(look::RING)
                .clip(true)
                .style(look::held(focused)),
        )
        .on_press(Message::HoldStart)
        .on_release(Message::HoldEnd)
        .into()
    }

    /// The hero with nothing installed: how to get a first game.
    fn no_hero(&self) -> Part<'_> {
        let (heading, line, target, words) = if self.full.games.is_empty() {
            (
                t::HOME_NO_GAME.get().to_owned(),
                t::HOME_NO_GAME_LINE.get().to_owned(),
                Target::Launcher(games::source::steam::KEY),
                t::MENU_OPEN_STEAM,
            )
        } else {
            (
                t::HOME_FIRST_GAME.get().to_owned(),
                sherlock_ui::t!("games-home-first-game-line", count = self.full.games.len()),
                Target::Tab(Tab::Library),
                t::HOME_OPEN_LIBRARY,
            )
        };
        let focused = self.is_focused(&target);
        container(
            column![
                title(heading, look::hero_title_size()),
                muted(line, look::body_size()),
                pressing(
                    self.shows_press(&target),
                    button(label(words.get(), look::play_size()).font(typography::ui_semibold()))
                        .height(look::PLAY_HEIGHT)
                        .padding(look::PLAY_PADDING)
                        .on_press(Message::Activate(target)),
                    look::play(focused)
                ),
            ]
            .spacing(look::SMALL_GAP)
            .max_width(look::HERO_WORDS * 1.5),
        )
        .padding(look::HERO_PADDING)
        .width(Length::Fill)
        .height(Length::Fill)
        .align_y(Alignment::End)
        .style(look::hero)
        .into()
    }

    /// The home's shelves, each one line of wide tiles under its title, then the other
    /// launchers (ADR 0062, amended by lot J-32); `start` is the row of the first one, `room`
    /// the height they have. The focused shelf slides to keep its tile in view.
    fn shelves_part(&self, start: usize, room: f32) -> Part<'_> {
        // The room above a line for its focused tile to grow (lot G-13), taken from the gap
        // under the title: the line keeps its height.
        fn titled<'a>(name: &str, line: Part<'a>) -> Part<'a> {
            let lift = look::tile_lift();
            column![
                container(title(name.to_owned(), look::section_title_size()))
                    .height(look::GRID_TITLE - look::SMALL_GAP)
                    .align_y(Alignment::Center),
                across(
                    container(line)
                        .padding(iced::Padding::ZERO.top(lift))
                        .into()
                ),
            ]
            .spacing(look::SMALL_GAP - lift)
            .into()
        }
        let shown = self.tiles_shown();
        // The first tile drawn on the line `row`: the focused one stays whole on screen.
        let first = |row: usize| -> usize {
            if self.focus.row == row {
                (self.focus.column + 1).saturating_sub(shown)
            } else {
                0
            }
        };
        let mut lines: Vec<Part<'_>> = Vec::new();
        for (i, (name, games)) in self.shelves().into_iter().enumerate() {
            let line = start + i;
            let from = first(line);
            let tiles = games
                .into_iter()
                .enumerate()
                .skip(from)
                .map(|(column, game)| {
                    let focused = self.focus.row == line && self.focus.column == column;
                    self.tile(game, focused)
                });
            lines.push(titled(
                name.get(),
                row(tiles).spacing(look::GRID_GAP).into(),
            ));
        }
        let launchers = self.launchers();
        if !launchers.is_empty() {
            let line = start + lines.len();
            let tiles =
                launchers
                    .into_iter()
                    .enumerate()
                    .skip(first(line))
                    .map(|(column, (key, name))| {
                        let target = Target::Launcher(key);
                        let focused = self.focus.row == line && self.focus.column == column;
                        let (name, note) = self.launcher_words(key, name);
                        pressing(
                            self.shows_press(&target),
                            button(
                                row![
                                    sherlock_ui::component::icon(
                                        sherlock_ui::icon::Icon::Grid,
                                        look::QUICK_ICON,
                                        sherlock_ui::color::palette().text_primary,
                                    ),
                                    column![
                                        label(name, look::body_size())
                                            .font(typography::ui_semibold()),
                                        muted(note, look::meta_size()),
                                    ]
                                    .spacing(2),
                                ]
                                .spacing(look::TIGHT + 4.0)
                                .align_y(Alignment::Center),
                            )
                            .padding(look::QUICK_CELL_PADDING)
                            .width(look::TILE.0)
                            .height(look::TILE.1)
                            .on_press(Message::Activate(target)),
                            look::row(focused),
                        )
                    });
            lines.push(titled(
                t::LAUNCHERS.get(),
                row(tiles).spacing(look::GRID_GAP).into(),
            ));
        }
        // Moved with the focus (`App::focus_changed`), as the library's grid.
        iced::widget::scrollable(column(lines).spacing(look::GRID_GAP))
            .id(crate::app::GRID)
            .on_scroll(|viewport| Message::GridScrolled(viewport.absolute_offset().y))
            .direction(iced::widget::scrollable::Direction::Vertical(
                iced::widget::scrollable::Scrollbar::hidden(),
            ))
            .width(Length::Fill)
            .height(room)
            .into()
    }

    /// Whether the install of `key`'s game through its launcher failed (lot G-08b).
    pub(crate) fn launcher_failed(&self, key: &str) -> bool {
        self.quick.downloads.iter().any(|(id, p)| {
            id.source() == key && matches!(p.status, games::source::Status::Failed(_))
        })
    }

    /// A wide tile: the game's header picture, its name, when it was played.
    fn tile<'a>(&'a self, game: &'a Listed, focused: bool) -> Part<'a> {
        let (width, height) = look::TILE;
        let picture: Part<'a> = match self.handle(&game.id, Picture::Header) {
            Some(pic) => self.fill(pic, width, height, look::COVER_RADIUS).into(),
            None => {
                super::generated_cover(&game.id, game.name.as_str(), look::section_title_size())
            }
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
        let picture = pressing(
            self.shows_press(&Target::Open(game.id.clone())),
            button(picture)
                .padding(0)
                .width(width)
                .height(height)
                .on_press(Message::Activate(Target::Open(game.id.clone()))),
            look::cover(focused),
        );
        // Focused, it grows over its neighbours with a glow, as the library's covers.
        let scale = self.motion.focus_scale();
        let picture: Part<'a> = if focused && scale > 1.0 && self.motion.entered() >= 1.0 {
            super::grown(picture, scale)
        } else {
            picture
        };
        let mut words = column![
            sherlock_ui::component::ellipsis(game.name.as_str())
                .size(look::name_size())
                .font(typography::ui_semibold())
                .width(Length::Fill)
        ]
        .spacing(2);
        let note = match &game.last_played {
            Some(LastPlayed::Seconds(s)) => Some(when(*s)),
            Some(LastPlayed::Text(text)) => Some(text.clone()),
            None => None,
        };
        if let Some(note) = note {
            words = words.push(
                text(note)
                    .size(look::badge_size())
                    .style(|theme| text::Style {
                        color: Some(sherlock_ui::theme::palette(theme).text_tertiary.into()),
                    }),
            );
        }
        column![picture, words]
            .spacing(look::TIGHT)
            .width(width)
            .into()
    }

    /// The placeholders of the home while the library loads: the hero and one shelf.
    pub(super) fn skeleton(&self) -> Part<'_> {
        let alpha = self.motion.breath();
        let block = |w: Length, h: f32, r: f32| -> Part<'_> {
            container(Space::new().width(w).height(h))
                .style(look::skeleton(alpha, r))
                .into()
        };
        let tiles = (0..=self.tiles_shown()).map(|_| {
            column![
                block(look::TILE.0.into(), look::TILE.1, look::COVER_RADIUS),
                block((look::TILE.0 * 0.6).into(), look::name_size(), 6.0),
            ]
            .spacing(look::TIGHT)
            .into()
        });
        column![
            block(Length::Fill, self.hero_height(), look::PANEL_RADIUS),
            block((look::TILE.0 * 0.5).into(), look::section_title_size(), 6.0),
            across(row(tiles).spacing(look::GRID_GAP).into()),
        ]
        .spacing(look::GAP)
        .into()
    }
}

/// A line of tiles wider than the page: laid out whole, the tile past the edge cut, never
/// squeezed. The interface moves it with the focus, never the user's wheel alone: the wheel
/// and the touchpad go to the page around it (lot J-58), as a sideways swipe would otherwise
/// slide the line under its focused tile.
fn across(line: Part<'_>) -> Part<'_> {
    super::unwheeled(
        iced::widget::scrollable(line)
            .direction(iced::widget::scrollable::Direction::Horizontal(
                iced::widget::scrollable::Scrollbar::hidden(),
            ))
            .width(Length::Fill),
    )
}

/// The hero's line read from the launcher: « Dernière partie hier · 35 h de jeu ».
fn played_line(game: &Listed) -> Option<String> {
    let last = match &game.last_played {
        Some(LastPlayed::Seconds(seconds)) => {
            let now = appearance_config::epoch_now();
            let at = i64::try_from(*seconds).unwrap_or(0);
            let days = now.saturating_sub(at) / 86_400;
            Some(if days <= 30 {
                sherlock_ui::t!("games-home-last", days = days)
            } else {
                sherlock_ui::t!("games-home-last-date", date = when(*seconds))
            })
        }
        Some(LastPlayed::Text(text)) => Some(text.clone()),
        None => None,
    };
    let played = match &game.playtime {
        Some(Played::Minutes(m)) if *m >= 60 => {
            Some(sherlock_ui::t!("games-home-hours", hours = m / 60))
        }
        Some(Played::Minutes(m)) if *m > 0 => {
            Some(sherlock_ui::t!("games-home-minutes", minutes = *m))
        }
        Some(Played::Text(text)) => Some(text.clone()),
        _ => None,
    };
    let parts: Vec<String> = [last, played].into_iter().flatten().collect();
    (!parts.is_empty()).then(|| parts.join(" · "))
}
