//! What « Bibliothèque » draws (lot J-39), after the boards `JeuBibliotheque` and
//! `JeuRecherche`: the bar with its filters, « Trier par » and the count; the grid of covers,
//! each with its name and a second line only when there is something to say; the search's
//! results as one shelf of wide tiles above the on-screen keyboard, so that the keyboard never
//! hides them; the states with nothing to show; two lines of covers breathing while the library
//! is read.

use games::source::{Listed, Status};
use iced::widget::{Space, button, column, container, row, scrollable, stack};
use iced::{Alignment, Length};
use sherlock_ui::games::{self as look, text as t};
use sherlock_ui::typography;

use super::{Part, fraction, label, muted, pressing};
use crate::app::library::{BAR_HEIGHT, Filter};
use crate::app::{App, Message, Picture, Target};

/// The color of a cover's second line.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Tone {
    Plain,
    /// Green, after a dot: the game runs.
    Running,
    Warning,
}

/// What a cover says of its game, after the table of the design's 6.3: the second line, its
/// tone, the bar of a download (done, paused) and whether the cover is dimmed (not on the disk).
#[derive(Debug, Clone, PartialEq)]
pub struct CoverState {
    pub line: Option<String>,
    pub tone: Tone,
    pub bar: Option<(f32, bool)>,
    pub dimmed: bool,
}

impl App {
    /// The state under the cover of `game`. Nothing for a game installed and ready: the runtime
    /// is said on its page, once.
    pub fn cover_state(&self, game: &Listed) -> CoverState {
        let id = &game.id;
        let mut state = CoverState {
            line: None,
            tone: Tone::Plain,
            bar: None,
            dimmed: false,
        };
        let say = |words: &str| Some(words.to_owned());
        if self.quick.running.as_ref() == Some(id) {
            state.line = say(t::COVER_RUNNING.get());
            state.tone = Tone::Running;
            return state;
        }
        let progress = self.progress(id);
        let status = progress.map(|p| p.status);
        let done = progress.and_then(fraction);
        let paused = status == Some(Status::Paused);
        match (status, done) {
            _ if paused => {
                state.line = say(t::PAUSED.get());
                state.bar = Some((done.unwrap_or(0.0), true));
            }
            (Some(Status::Downloading), Some(done)) => {
                let percent = (done * 100.0).floor() as u32;
                state.line = Some(sherlock_ui::t!("games-percent", value = percent));
                state.bar = Some((done, false));
            }
            (Some(Status::Validating), _) => {
                state.line = say(t::VALIDATING.get());
                state.bar = done.map(|d| (d, false));
            }
            (Some(Status::Uninstalling), _) => state.line = say(t::UNINSTALLING.get()),
            (Some(Status::Damaged), _) => {
                state.line = say(t::COVER_MISSING.get());
                state.tone = Tone::Warning;
            }
            (Some(Status::Failed(_)), _) => {
                state.line = say(t::INSTALL_FAILED.get());
                state.tone = Tone::Warning;
                state.dimmed = !game.installed;
            }
            // Waiting for its launcher: an update of a game installed, or its first download.
            _ if progress.is_some() || self.queued(id) => {
                state.line = say(if game.installed {
                    t::COVER_UPDATE.get()
                } else {
                    t::QUEUED.get()
                });
                state.dimmed = !game.installed;
            }
            _ if game.installed => {}
            _ => {
                state.line = say(t::COVER_NOT_INSTALLED.get());
                state.dimmed = true;
            }
        }
        state
    }

    /// « Bibliothèque »: its bar over its grid, or the search's results over the keyboard.
    pub(super) fn library_section(&self) -> Part<'_> {
        if !self.loaded {
            return self.library_skeleton();
        }
        if let Some(keyboard) = self.keyboard.as_ref().filter(|k| k.onscreen) {
            return self.search_results(keyboard);
        }
        let room = (self.page_room() - BAR_HEIGHT - look::SMALL_GAP).max(0.0);
        container(column![self.library_bar(), self.library_grid(room)].spacing(look::SMALL_GAP))
            .height(Length::Fill)
            .clip(true)
            .into()
    }

    /// The part the focus ring is on: none while the search is typed, the caret in the header.
    fn ringed(&self, target: &Target) -> bool {
        self.keyboard.is_none() && self.is_focused(target)
    }

    /// « 14 jeux, 8 installés », or « 2 jeux pour « ne » » while searching.
    fn library_count(&self) -> String {
        if self.search.is_empty() {
            let games = &self.full.games;
            sherlock_ui::t!(
                "games-library-count",
                count = games.len(),
                installed = games.iter().filter(|g| g.installed).count()
            )
        } else {
            sherlock_ui::t!(
                "games-search-count",
                count = self.grid().len(),
                query = self.search.as_str()
            )
        }
    }

    /// The filters in their group, « Trier par » and the order, the count on the right.
    fn library_bar(&self) -> Part<'_> {
        let mut filters = row![].spacing(look::TABS_PADDING);
        for filter in Filter::ALL {
            let target = Target::Filter(filter);
            let chosen = self.filter == filter;
            let words = label(filter.label().get(), look::body_size()).font(if chosen {
                typography::ui_semibold()
            } else {
                typography::ui()
            });
            let style = look::tab(chosen, self.ringed(&target));
            filters = filters.push(self.focusable(target, words, style));
        }
        let sort = row![
            muted(t::SORT_BY.get(), look::body_size()),
            label(self.sort.label().get(), look::body_size()).font(typography::ui_semibold()),
            self.mark(look::Button::View),
        ]
        .spacing(look::TIGHT)
        .align_y(Alignment::Center);
        let sort = self.focusable(
            Target::Sort,
            sort,
            look::tab(false, self.ringed(&Target::Sort)),
        );
        row![
            container(filters)
                .padding(look::TABS_PADDING)
                .style(look::tabs),
            container(sort)
                .padding(look::TABS_PADDING)
                .style(look::tabs),
            Space::new().width(Length::Fill),
            muted(self.library_count(), look::meta_size()),
        ]
        .spacing(look::SMALL_GAP)
        .height(BAR_HEIGHT)
        .align_y(Alignment::Center)
        .into()
    }

    /// The lines of covers, sliding up to keep the focus in view; `room` is their height.
    fn library_grid(&self, room: f32) -> Part<'_> {
        let games = self.grid();
        if games.is_empty() {
            return self.library_empty();
        }
        let start = self.grid_start();
        let size = self.library_cover();
        let columns = self.columns();
        let lines: Vec<Part<'_>> = games
            .chunks(columns)
            .enumerate()
            .map(|(i, line)| {
                let mut cells: Vec<Part<'_>> = line
                    .iter()
                    .enumerate()
                    .map(|(column, game)| {
                        let at = self.focus.row == start + i && self.focus.column == column;
                        self.cover_tile(game, size, at && self.keyboard.is_none())
                    })
                    .collect();
                while cells.len() < columns {
                    cells.push(Space::new().width(size.0).into());
                }
                row(cells).spacing(look::GRID_GAP).into()
            })
            .collect();
        // Without bars: the interface moves it with the focus (`App::focus_changed`). Room
        // above the first line for the focused cover to grow without its ring cut.
        let grown = (look::FOCUS_SCALE - 1.0) / 2.0 * size.1 + look::RING;
        scrollable(
            column(lines)
                .spacing(look::GRID_GAP)
                .padding(iced::Padding::ZERO.top(grown)),
        )
        .id(crate::app::GRID)
        .on_scroll(|viewport| Message::GridScrolled(viewport.absolute_offset().y))
        .direction(scrollable::Direction::Vertical(
            scrollable::Scrollbar::hidden(),
        ))
        .width(Length::Fill)
        .height(room)
        .into()
    }

    /// Nothing to show: the search found nothing, or the filter holds no game.
    fn library_empty(&self) -> Part<'_> {
        let words = if !self.search.is_empty() {
            sherlock_ui::t!("games-search-empty", query = self.search.as_str())
        } else {
            match self.filter {
                Filter::All => t::EMPTY,
                Filter::Installed => t::NONE_INSTALLED,
                Filter::Favorites => t::NO_FAVORITE,
            }
            .get()
            .to_owned()
        };
        let mut part = column![muted(words, look::body_size())].spacing(look::SMALL_GAP);
        if !self.search.is_empty() {
            let clear = Target::ClearSearch;
            let focused = self.ringed(&clear);
            part = part.push(self.focusable(
                clear,
                label(t::CLEAR_SEARCH.get(), look::body_size()).font(typography::ui_semibold()),
                look::action(focused),
            ));
        }
        part.into()
    }

    /// A cover of the grid, `size` wide and tall, its name and its state under it; focused, it
    /// grows over its neighbours with a glow.
    fn cover_tile<'a>(&'a self, game: &'a Listed, size: (f32, f32), focused: bool) -> Part<'a> {
        let (width, height) = size;
        let state = self.cover_state(game);
        let picture: Part<'a> = match self.handle(&game.id, Picture::Cover) {
            Some(pic) => self
                .fill(pic, width, height, look::COVER_RADIUS)
                .opacity(if state.dimmed {
                    look::NOT_INSTALLED_OPACITY
                } else {
                    1.0
                })
                .into(),
            None => {
                super::generated_cover(&game.id, game.name.as_str(), look::section_title_size())
            }
        };
        let mut layers = stack![picture];
        if let Some((done, paused)) = state.bar {
            layers = layers.push(
                container(cover_bar(done, paused))
                    .padding(look::TIGHT + 2.0)
                    .height(Length::Fill)
                    .align_y(Alignment::End),
            );
        }
        if focused {
            layers = layers.push(
                container(Space::new().width(Length::Fill).height(Length::Fill))
                    .style(look::cover_ring),
            );
        }
        let tile = pressing(
            self.shows_press(&Target::Open(game.id.clone())),
            button(layers)
                .padding(0)
                .width(Length::Fill)
                .height(height)
                .on_press(Message::Activate(Target::Open(game.id.clone()))),
            look::cover(focused),
        );
        let scale = self.motion.focus_scale();
        let tile: Part<'a> = if focused && scale > 1.0 && self.motion.entered() >= 1.0 {
            super::grown(tile, scale)
        } else {
            tile
        };
        column![tile, self.under_cover(game, &state, focused)]
            .spacing(look::TIGHT + 2.0)
            .width(width)
            .into()
    }

    /// A game's name, cut with « … », and its second line when it has one.
    fn under_cover<'a>(&self, game: &'a Listed, state: &CoverState, focused: bool) -> Part<'a> {
        let name = sherlock_ui::component::ellipsis(game.name.as_str())
            .size(look::name_size())
            .font(if focused {
                typography::ui_semibold()
            } else {
                typography::ui_medium()
            })
            .width(Length::Fill);
        let mut under = column![name].spacing(2);
        if let Some(line) = state.line.clone() {
            let p = sherlock_ui::color::palette();
            let words = sherlock_ui::component::ellipsis(line)
                .size(look::badge_size())
                .width(Length::Fill);
            under = under.push(match state.tone {
                Tone::Plain => Part::from(words.color(p.text_secondary)),
                Tone::Warning => words.color(p.amber_text).into(),
                Tone::Running => row![
                    container(Space::new().width(look::DOT).height(look::DOT)).style(look::dot),
                    words.color(p.accent_text),
                ]
                .spacing(look::TIGHT - 2.0)
                .align_y(Alignment::Center)
                .into(),
            });
        }
        container(under)
            .height(look::UNDER_LIBRARY_COVER - look::TIGHT - 2.0)
            .into()
    }

    /// The search typed with a controller: the count, the results as one shelf of wide tiles,
    /// then the keyboard at the bottom, below them.
    fn search_results<'a>(&'a self, keyboard: &'a crate::osk::Keyboard) -> Part<'a> {
        let games = self.grid();
        let head = if games.is_empty() {
            sherlock_ui::t!("games-search-empty", query = self.search.as_str())
        } else {
            self.library_count()
        };
        let room = self.logical().width - 2.0 * self.margin() + look::GRID_GAP;
        let fit = ((room / (look::RESULT_TILE.0 + look::GRID_GAP)).floor() as usize).max(1);
        let tiles = games.into_iter().take(fit).map(|g| self.result_tile(g));
        column![
            muted(head, look::body_size()),
            row(tiles).spacing(look::GRID_GAP),
            Space::new().height(Length::Fill),
            container(self.keys(keyboard, None)).center_x(Length::Fill),
        ]
        .spacing(look::GAP)
        .into()
    }

    /// A result above the keyboard: the game's wide picture (its cover's middle until it has
    /// one), its name, its state.
    fn result_tile<'a>(&'a self, game: &'a Listed) -> Part<'a> {
        let (width, height) = look::RESULT_TILE;
        let state = self.cover_state(game);
        let pic = self
            .handle(&game.id, Picture::Hero)
            .or_else(|| self.handle(&game.id, Picture::Cover));
        let picture: Part<'a> = match pic {
            Some(pic) => self
                .fill(pic, width, height, look::COVER_RADIUS)
                .opacity(if state.dimmed {
                    look::NOT_INSTALLED_OPACITY
                } else {
                    1.0
                })
                .into(),
            None => Space::new().width(width).height(height).into(),
        };
        let tile = pressing(
            self.shows_press(&Target::Open(game.id.clone())),
            button(picture)
                .padding(0)
                .on_press(Message::Activate(Target::Open(game.id.clone()))),
            look::cover(false),
        );
        column![tile, self.under_cover(game, &state, false)]
            .spacing(look::TIGHT + 2.0)
            .width(width)
            .into()
    }

    /// While the library is read: the bar's place and two lines of covers, breathing.
    fn library_skeleton(&self) -> Part<'_> {
        let alpha = self.motion.breath();
        let block = |w: f32, h: f32, r: f32| -> Part<'_> {
            container(Space::new().width(w).height(h))
                .style(look::skeleton(alpha, r))
                .into()
        };
        let (width, height) = self.library_cover();
        let line = || -> Part<'_> {
            row((0..self.columns()).map(|_| block(width, height, look::COVER_RADIUS)))
                .spacing(look::GRID_GAP)
                .into()
        };
        container(
            column![
                block(width * 2.0, BAR_HEIGHT, look::TABS_RADIUS),
                line(),
                line()
            ]
            .spacing(look::GAP),
        )
        .height(Length::Fill)
        .clip(true)
        .into()
    }
}

/// The bar of a download at the bottom of a cover: green, grey while paused.
fn cover_bar<'a>(done: f32, paused: bool) -> Part<'a> {
    if !paused {
        return sherlock_ui::component::progress_bar(done);
    }
    let share = (done.clamp(0.0, 1.0) * 1000.0) as u16;
    row![
        container(
            Space::new()
                .width(Length::Fill)
                .height(look::PROGRESS_HEIGHT)
        )
        .width(Length::FillPortion(share.max(1)))
        .style(look::cover_bar(true)),
        Space::new().width(Length::FillPortion(1000 - share.min(999))),
    ]
    .into()
}
