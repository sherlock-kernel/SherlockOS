//! « Téléchargements » (lot J-45), after the board `JeuTelechargements`: the groups « En cours »,
//! « À suivre » and « Terminés », each shown when it has a row. A row is the game's cover, its
//! name, where it stands and its bar; its buttons stand on its right: « Reprendre » for a
//! download Steam paused, « Annuler » (held while the download is under way: its files go),
//! « Jouer » once it is installed. With nothing, a sentence and « Ouvrir la bibliothèque ».

use games::source::{Id, Listed, Status};
use iced::widget::{Space, button, column, container, row, stack};
use iced::{Alignment, Length};
use sherlock_ui::games::{self as look, text as t};
use sherlock_ui::typography;

use super::{Part, fraction, label, muted, overline, pressing};
use crate::app::downloads::Group;
use crate::app::{App, Message, Picture, Tab, Target};

impl App {
    /// « Téléchargements »: its groups, from the one holding the focus when they do not all fit.
    pub(super) fn downloads_page(&self) -> Part<'_> {
        let groups = self.download_groups();
        if groups.is_empty() {
            return self.no_download();
        }
        let row_height = look::DOWNLOAD_HEIGHT + look::SMALL_GAP;
        let titles = groups.len() as f32
            * (look::overline_size() * typography::LINE_HEIGHT + look::SMALL_GAP);
        // No gap after the last row.
        let room = self.page_room() - titles + look::SMALL_GAP;
        let fit = ((room / row_height).floor() as usize).max(1);
        // The rows shown whole, the focused one among them.
        let first = self.focus.row.saturating_sub(fit - 1);
        let shown_rows = first..first + fit;
        let mut parts = column![].spacing(look::SMALL_GAP);
        let mut index = 0;
        for (group, games) in groups {
            let start = index;
            index += games.len();
            let shown: Vec<&Listed> = games
                .into_iter()
                .enumerate()
                .filter(|(i, _)| shown_rows.contains(&(start + i)))
                .map(|(_, g)| g)
                .collect();
            if shown.is_empty() {
                continue;
            }
            let heading = match group {
                Group::Running => t::DOWNLOADS_RUNNING,
                Group::Next => t::DOWNLOADS_NEXT,
                Group::Done => t::DOWNLOADS_DONE,
            };
            parts = parts.push(overline(heading.get()));
            for game in shown {
                parts = parts.push(self.download_line(group, game));
            }
        }
        container(parts).height(Length::Fill).clip(true).into()
    }

    /// Nothing downloads, nothing finished: what will show here, and the way to the library.
    fn no_download(&self) -> Part<'_> {
        let target = Target::Tab(Tab::Library);
        let focused = self.is_focused(&target);
        container(
            column![
                sherlock_ui::component::icon(
                    sherlock_ui::icon::Icon::Download,
                    look::EMPTY_ICON,
                    sherlock_ui::color::palette().text_secondary,
                ),
                label(t::NO_DOWNLOAD.get(), look::body_size()).font(typography::ui_semibold()),
                muted(t::NO_DOWNLOAD_LINE.get(), look::body_size()),
                pressing(
                    self.shows_press(&target),
                    button(
                        label(t::HOME_OPEN_LIBRARY.get(), look::body_size())
                            .font(typography::ui_medium())
                    )
                    .height(look::PLAY_HEIGHT)
                    .padding(look::ACTION_PADDING)
                    .on_press(Message::Activate(target)),
                    look::play(focused)
                ),
            ]
            .spacing(look::SMALL_GAP)
            .align_x(Alignment::Center),
        )
        .center(Length::Fill)
        .into()
    }

    /// One row: the game (A opens its page), then its buttons.
    fn download_line<'a>(&'a self, group: Group, game: &'a Listed) -> Part<'a> {
        let id = &game.id;
        let open = Target::Open(id.clone());
        let (w, h) = look::DOWNLOAD_COVER;
        let picture: Part<'a> = match self.handle(id, Picture::Cover) {
            Some(pic) => self.fill(pic, w, h, look::CHIP_RADIUS).into(),
            None => container(Space::new().width(w).height(h))
                .style(look::skeleton(look::SKELETON_ALPHA.1, look::CHIP_RADIUS))
                .into(),
        };
        let (line, color) = self.download_state(group, id);
        let mut words = column![
            label(game.name.as_str(), look::body_size()).font(typography::ui_semibold()),
            label(line, look::meta_size()).style(move |theme| iced::widget::text::Style {
                color: Some(color.unwrap_or_else(|| {
                    sherlock_ui::theme::palette(theme).text_secondary.into()
                })),
            }),
        ]
        .spacing(4)
        .width(Length::Fill);
        if group == Group::Running
            && let Some(done) = self.progress(id).and_then(fraction)
        {
            words = words.push(sherlock_ui::component::progress_bar(done));
        }
        // An install that failed: where its log is, under why (lot G-08b).
        if let Some(Status::Failed(_)) = self.progress(id).map(|p| p.status)
            && let Some(log) = self.install_log_line(id)
        {
            words = words.push(muted(log, look::meta_size()));
        }
        let main = pressing(
            self.shows_press(&open),
            button(
                row![picture, words]
                    .spacing(look::PANEL_PADDING)
                    .align_y(Alignment::Center),
            )
            .padding(look::SMALL_GAP)
            .width(Length::Fill)
            .height(look::DOWNLOAD_HEIGHT)
            .on_press(Message::Activate(open.clone())),
            look::row(self.is_focused(&open)),
        );
        let mut line = row![main]
            .spacing(look::SMALL_GAP)
            .align_y(Alignment::Center);
        for target in self.download_row(group, id).into_iter().skip(1) {
            line = line.push(self.download_button(target));
        }
        line.into()
    }

    /// Where a row's game stands, and its colour when it is not the secondary text's: amber when
    /// stuck, green once installed.
    fn download_state(&self, group: Group, id: &Id) -> (String, Option<iced::Color>) {
        let p = sherlock_ui::color::palette();
        match group {
            Group::Done => (
                sherlock_ui::t!(
                    "games-downloads-installed-at",
                    time = self.finished_at(id).unwrap_or_default()
                ),
                Some(p.accent_text.into()),
            ),
            Group::Next => {
                let progress = self.progress(id);
                let size = progress
                    .filter(|p| p.total > 0)
                    .map(|p| p.total.saturating_sub(p.done))
                    .or_else(|| self.game(id).and_then(|g| g.size));
                let update = self.game(id).is_some_and(|g| g.installed);
                let line = match (size, update) {
                    (Some(size), true) => {
                        sherlock_ui::t!("games-downloads-update-waiting", size = look::bytes(size))
                    }
                    (Some(size), false) => {
                        sherlock_ui::t!("games-downloads-waiting", size = look::bytes(size))
                    }
                    (None, _) => t::QUEUED.get().to_owned(),
                };
                (line, None)
            }
            // Stuck, or its install failed (lot G-08b): why, in amber.
            Group::Running
                if self.stalled(id).is_some()
                    || matches!(self.progress(id).map(|p| p.status), Some(Status::Failed(_))) =>
            {
                (self.state_line(id), Some(p.amber_text.into()))
            }
            Group::Running => {
                let state = self.state_line(id);
                let bytes = self.progress(id).is_some_and(|p| {
                    p.total > 0 && matches!(p.status, Status::Downloading | Status::Paused)
                });
                if bytes {
                    (format!("{state} · {}", self.progress_line(id)), None)
                } else {
                    (state, None)
                }
            }
        }
    }

    /// A button on a row: « Reprendre », « Jouer », « Annuler ».
    fn download_button<'a>(&self, target: Target) -> Part<'a> {
        let focused = self.is_focused(&target);
        if let Target::CancelDownload(id) = &target
            && self.under_way(id)
        {
            return self.held_cancel(target.clone(), focused);
        }
        let (words, style): (_, super::Style) = match &target {
            Target::ResumeIn(_) => (t::CONTINUE, Box::new(look::play(focused))),
            Target::Reinstall(_) => (t::RETRY, Box::new(look::play(focused))),
            Target::Play(_) => (t::PLAY, Box::new(look::play(focused))),
            _ => (t::CANCEL, Box::new(look::danger(focused))),
        };
        pressing(
            self.shows_press(&target),
            button(
                container(label(words.get(), look::body_size()).font(typography::ui_medium()))
                    .center(Length::Fill),
            )
            .width(look::ROW_BUTTON)
            .height(look::PLAY_HEIGHT)
            .padding(0)
            .on_press(Message::Activate(target)),
            style,
        )
    }

    /// « Annuler » on a download under way: held with the controller, the keyboard or the
    /// pointer, its frame filling as it is held. Focused, it says to hold.
    pub(super) fn held_cancel<'a>(&self, target: Target, focused: bool) -> Part<'a> {
        let holding = self.focused().as_ref() == Some(&target);
        let words = if focused { t::HOLD_CANCEL } else { t::CANCEL };
        let held = if holding { self.held() } else { 0.0 };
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
        let words = container(
            label(words.get(), look::body_size())
                .font(typography::ui_medium())
                .style(|_| iced::widget::text::Style {
                    color: Some(sherlock_ui::color::palette().salmon_text.into()),
                }),
        )
        .center(Length::Fill);
        iced::widget::mouse_area(
            container(stack![fill, words])
                .width(look::ROW_BUTTON)
                .height(look::PLAY_HEIGHT)
                .padding(look::RING)
                .clip(true)
                .style(look::held(focused)),
        )
        .on_press(Message::Activate(target))
        .on_release(Message::HoldEnd)
        .into()
    }
}
