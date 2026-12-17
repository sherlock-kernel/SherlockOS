//! A game's page (lot J-41), after the boards `JeuFiche` and `JeuFicheTelechargement`: its
//! picture across the top; on the left its name, its state in one line, its buttons and the
//! figures that are known; on the right « Sur cet ordinateur », four facts read when the page
//! opens, and « Demander à Sherlock » under them after a start that failed.

use games::source::{Id, LastPlayed, Listed, Played, Runtime, Status};
use iced::widget::{Space, button, column, container, row, stack, text};
use iced::{Alignment, Length};
use sherlock_ui::color::palette as palette_now;
use sherlock_ui::games::{self as look, text as t};
use sherlock_ui::i18n::Tr;
use sherlock_ui::typography;

use super::{Part, Style, fraction, label, muted, overline, pressing_if, title, when};
use crate::app::page::EARLY_END;
use crate::app::{App, Message, Picture, Tab, Target};
use crate::offload::Card;

/// How a state or a fact reads.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Tone {
    Plain,
    /// Ready or running: green, after a dot.
    Fine,
    /// Something to look at: amber.
    Warning,
}

impl App {
    /// The game's sharp picture at the top, melting into the page.
    pub(super) fn page_picture(&self, id: &Id) -> Part<'_> {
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

    pub(super) fn page(&self, id: &Id) -> Part<'_> {
        let Some(game) = self.game(id) else {
            return Space::new().into();
        };
        let targets = self.game_targets(id);
        let mut words = column![self.name_mark(game), self.state_block(game)]
            .spacing(look::SMALL_GAP)
            .max_width(look::PAGE_WIDTH);
        if let Some(main) = targets.first().filter(|r| !r.is_empty()) {
            words = words.push(
                row(main.iter().map(|target| self.action(target.clone())))
                    .spacing(look::TIGHT + 2.0)
                    .wrap()
                    .vertical_spacing(look::TIGHT + 2.0),
            );
        }
        if let Some(busy) = &self.busy {
            words = words.push(self.busy_line(busy));
        }
        if let Some(figures) = self.figures(game) {
            words = words.push(figures);
        }
        let mut side = column![self.facts_card(game)]
            .spacing(look::SMALL_GAP)
            .width(look::FACTS_WIDTH)
            .align_x(Alignment::End);
        for target in targets.iter().skip(1).flatten() {
            side = side.push(self.action(target.clone()));
        }
        column![
            self.back_button(),
            Space::new().height(Length::Fill),
            row![container(words).width(Length::Fill), side]
                .spacing(look::GAP)
                .align_y(Alignment::End),
        ]
        .spacing(look::SMALL_GAP)
        .into()
    }

    /// Where the game stands, in one line: « Installé », « Téléchargement · 24 % »… A download
    /// adds its bar and its bytes.
    fn state_block<'a>(&self, game: &Listed) -> Part<'a> {
        let id = &game.id;
        let (line, tone) = self.page_state(game);
        let ink = match tone {
            Tone::Plain => None,
            Tone::Fine => Some(palette_now().accent_text),
            Tone::Warning => Some(palette_now().amber_text),
        };
        let mut words = label(line, look::body_size()).font(typography::ui_semibold());
        if let Some(ink) = ink {
            words = words.color(ink);
        }
        let mut line = row![].spacing(look::TIGHT).align_y(Alignment::Center);
        if tone == Tone::Fine {
            line = line
                .push(container(Space::new().width(look::DOT).height(look::DOT)).style(look::dot));
        }
        let mut block = column![line.push(words)]
            .spacing(look::TIGHT)
            .max_width(look::SHEET_WIDTH);
        if let Some(progress) = self.progress(id)
            && matches!(progress.status, Status::Downloading | Status::Paused)
            && let Some(done) = fraction(progress)
        {
            block = block.push(sherlock_ui::component::progress_bar(done));
            block = block.push(muted(self.progress_line(id), look::meta_size()));
        }
        // An install that failed: why, and where its log is (lot G-08b).
        if let Some(Status::Failed(fault)) = self.progress(id).map(|p| p.status) {
            block = block.push(muted(super::fault_words(fault).get(), look::body_size()));
            if let Some(log) = self.install_log_line(id) {
                block = block.push(muted(log, look::meta_size()));
            }
        }
        block.into()
    }

    /// The state line of the page and how it reads (design 6.4).
    fn page_state(&self, game: &Listed) -> (String, Tone) {
        let id = &game.id;
        let with = |state: Tr, detail: Option<String>| match detail {
            Some(detail) => {
                sherlock_ui::t!("games-page-state", state = state.get(), detail = detail)
            }
            None => state.get().to_owned(),
        };
        let progress = self.progress(id);
        let percent = progress
            .and_then(fraction)
            .map(|f| sherlock_ui::t!("games-percent", value = (f * 100.0).floor() as u32));
        let size = game.size.map(look::bytes);
        if self.queued(id) {
            return (with(t::QUEUED, size), Tone::Plain);
        }
        if self.stalled(id).is_some() {
            return (self.state_line(id), Tone::Warning);
        }
        match progress.map(|p| p.status) {
            Some(Status::Paused) => (with(t::PAUSED, percent), Tone::Plain),
            Some(Status::Downloading) => (with(t::PAGE_DOWNLOADING, percent), Tone::Plain),
            Some(Status::Queued | Status::Installed) => (with(t::QUEUED, size), Tone::Plain),
            Some(Status::Validating) => (t::PAGE_VERIFYING.get().to_owned(), Tone::Plain),
            Some(Status::Uninstalling) => (t::UNINSTALLING.get().to_owned(), Tone::Plain),
            Some(Status::Damaged) => (t::PAGE_FILES_MISSING.get().to_owned(), Tone::Warning),
            Some(Status::Failed(_)) => (t::INSTALL_FAILED.get().to_owned(), Tone::Warning),
            None if self.quick.running.as_ref() == Some(id) => {
                (t::PAGE_RUNNING.get().to_owned(), Tone::Fine)
            }
            None if game.installed => (t::INSTALLED.get().to_owned(), Tone::Fine),
            None => {
                let about = size.map(|size| sherlock_ui::t!("games-page-about", size = size));
                (with(t::PAGE_NOT_INSTALLED, about), Tone::Plain)
            }
        }
    }

    /// The figures that are known: time played, last session, size.
    fn figures<'a>(&self, game: &'a Listed) -> Option<Part<'a>> {
        let figure = |name: Tr, value: String| -> Part<'a> {
            column![overline(name.get()), title(value, look::figure_size())]
                .spacing(4)
                .into()
        };
        let mut figures = Vec::new();
        let played = match &game.playtime {
            Some(Played::Minutes(m)) if *m >= 60 => {
                Some(sherlock_ui::t!("games-hours-played", hours = m / 60))
            }
            Some(Played::Minutes(m)) => Some(sherlock_ui::t!("games-minutes", value = *m)),
            Some(Played::Text(text)) => Some(text.clone()),
            None => None,
        };
        figures.extend(played.map(|p| figure(t::PLAYTIME, p)));
        let last = match &game.last_played {
            Some(LastPlayed::Seconds(s)) => Some(when(*s)),
            Some(LastPlayed::Text(text)) => Some(text.clone()),
            None => None,
        };
        figures.extend(last.map(|l| figure(t::LAST_SESSION, l)));
        // Not installed, the state line says about how big it is.
        let size = match self.progress(&game.id) {
            Some(p) if p.total > 0 => Some(p.total),
            Some(_) => game.size,
            None => game.size.filter(|_| game.installed),
        };
        figures.extend(size.map(|s| figure(t::SIZE, look::bytes(s))));
        (!figures.is_empty()).then(|| row(figures).spacing(look::FIGURE_GAP).into())
    }

    /// « Sur cet ordinateur »: how the game runs, on which card, where it is, how its last start
    /// went. A fact that is not known is not shown.
    fn facts_card<'a>(&self, game: &Listed) -> Part<'a> {
        let mut card = column![title(t::PAGE_FACTS.get(), look::section_title_size())]
            .spacing(look::TIGHT)
            .width(Length::Fill);
        let facts = [
            (t::PAGE_SYSTEM, self.system_fact(&game.id)),
            (t::MENU_CARD, self.card_fact(&game.id)),
            (t::PAGE_PLACE, self.place_fact(game)),
            (t::PAGE_LAST_LAUNCH, self.launch_fact(game)),
        ];
        for (name, fact) in facts {
            let Some((value, tone)) = fact else {
                continue;
            };
            let mut value = label(value, look::meta_size() + 1.0).font(typography::ui_semibold());
            if tone == Tone::Warning {
                value = value.color(palette_now().amber_text);
            }
            card = card
                .push(container(Space::new().width(Length::Fill).height(1.0)).style(look::divider));
            card = card.push(
                row![
                    muted(name.get(), look::meta_size() + 1.0),
                    Space::new().width(Length::Fill),
                    value.align_x(text::Alignment::Right)
                ]
                .spacing(look::TIGHT)
                .height(look::FACT_ROW)
                .align_y(Alignment::Center),
            );
        }
        container(card)
            .padding(look::PANEL_PADDING)
            .width(Length::Fill)
            .style(look::panel)
            .into()
    }

    /// « Linux », or « Windows, avec Proton 9.0 » (the version chosen, Steam's default one).
    fn system_fact(&self, id: &Id) -> Option<(String, Tone)> {
        let words = match self.full.details.get(id)?.runtime {
            Runtime::Native => t::NATIVE.get().to_owned(),
            Runtime::Compat => {
                let tool = match self.source(id).and_then(|s| s.chosen_tool(id)) {
                    Some(_) => self.tool_short(id),
                    None => t::PROTON.get().to_owned(),
                };
                sherlock_ui::t!("games-page-windows", tool = tool)
            }
            Runtime::Unknown => return None,
        };
        Some((words, Tone::Plain))
    }

    /// The card of the game, with two cards only: the one it was seen rendering on after its
    /// launch, otherwise the one it starts on (its choice, or « Menu »'s); the integrated chip
    /// when the dedicated card has no driver (lot J-43).
    fn card_fact(&self, id: &Id) -> Option<(String, Tone)> {
        let dedicated = self.cards.1?;
        let card = match self.gpu.seen.get(id) {
            Some(seen) => *seen,
            None if self.dedicated => self.gpu.planned(id, self.saved.card),
            None => Card::Integrated,
        };
        let words = match (card, self.cards.0) {
            (Card::Integrated, Some(vendor)) => {
                sherlock_ui::t!("games-page-integrated", vendor = vendor)
            }
            (Card::Integrated, None) => t::MENU_CARD_INTEGRATED.get().to_owned(),
            _ => sherlock_ui::t!("games-page-dedicated", vendor = dedicated),
        };
        Some((words, Tone::Plain))
    }

    /// « Disque interne · 212 Go libres »: the library's name (the one given in Steam, or the
    /// internal disk for one in the home folder, or its folder) and its free space.
    fn place_fact(&self, game: &Listed) -> Option<(String, Tone)> {
        if !game.installed && self.progress(&game.id).is_none() {
            return Some((t::PAGE_NOT_INSTALLED.get().to_owned(), Tone::Plain));
        }
        let path = self.facts(&game.id)?.library.as_ref()?;
        let library = self.full.libraries.iter().find(|l| &l.path == path);
        let home = self.places.as_ref().map(|p| p.home.as_path());
        let place = match library.and_then(|l| l.label.clone()) {
            Some(name) => name,
            None if home.is_some_and(|h| path.starts_with(h)) => t::PAGE_INTERNAL.get().to_owned(),
            None => path.display().to_string(),
        };
        let words = match library.and_then(|l| l.space) {
            Some(space) => sherlock_ui::t!(
                "games-page-free",
                place = place,
                free = look::bytes(space.free)
            ),
            None => place,
        };
        Some((words, Tone::Plain))
    }

    /// « Jamais lancé », « Hier, sans erreur », « Hier, arrêté après 8 s » (amber): from the
    /// launcher's log, or the day Steam keeps when its log no longer holds that start.
    fn launch_fact(&self, game: &Listed) -> Option<(String, Tone)> {
        let facts = self.facts(&game.id)?;
        let Some(launched) = facts.launched else {
            return Some(match &game.last_played {
                Some(LastPlayed::Seconds(s)) => (when(*s), Tone::Plain),
                Some(LastPlayed::Text(text)) => (text.clone(), Tone::Plain),
                None => (t::PAGE_NEVER_LAUNCHED.get().to_owned(), Tone::Plain),
            });
        };
        // The log's time is the machine's clock: back to seconds since 1970.
        let now = appearance_config::epoch_now();
        let offset = appearance_config::local(now).map_or(0, |tm| tm.tm_gmtoff);
        let day = when(u64::try_from(launched.at as i64 - offset).unwrap_or(0));
        Some(match launched.ended {
            Some((ran, _)) if ran < EARLY_END => (
                sherlock_ui::t!("games-page-launch-stopped", when = day, seconds = ran),
                Tone::Warning,
            ),
            Some((_, 0)) => (
                sherlock_ui::t!("games-page-launch-fine", when = day),
                Tone::Plain,
            ),
            _ => (day, Tone::Plain),
        })
    }

    /// What a button of the page says, when it is always the same words: also the main hint.
    pub(crate) fn page_word(&self, target: &Target) -> Option<Tr> {
        Some(match target {
            Target::Play(id) => self.play_label(id),
            Target::Install(_) => t::INSTALL,
            Target::ResumeIn(_) => t::CONTINUE,
            Target::Reinstall(_) => t::RETRY,
            Target::CancelDownload(_) => t::CANCEL,
            Target::Verify(_) => t::VERIFY,
            Target::Sherlock(_) => t::ASK_SHERLOCK,
            Target::Options(_) => t::OPTIONS,
            Target::Tab(Tab::Downloads) => t::PAGE_SEE_DOWNLOADS,
            Target::Favorite(id) if self.favorites.contains(id) => t::FAVORITE_REMOVE,
            Target::Favorite(_) => t::FAVORITE_ADD,
            _ => return None,
        })
    }

    /// What a button of the page or of « Options » says.
    pub(super) fn words(&self, target: &Target) -> Option<String> {
        if let Some(words) = self.page_word(target) {
            return Some(words.get().to_owned());
        }
        match target {
            Target::OpenIn(id) => Some(sherlock_ui::t!(
                "games-open-in",
                launcher = self.source(id).map_or("", |s| s.name())
            )),
            _ => None,
        }
    }

    /// A button of the page: the main one big and green, « Annuler » in red, « Options » with
    /// the mark of X.
    fn action<'a>(&self, target: Target) -> Part<'a> {
        let focused = self.is_focused(&target);
        if let Target::CancelDownload(id) = &target
            && self.under_way(id)
        {
            return self.held_cancel(target.clone(), focused);
        }
        let words = self.words(&target).unwrap_or_default();
        let (style, big): (Style, bool) = match &target {
            Target::Play(_) | Target::Install(_) | Target::ResumeIn(_) | Target::Reinstall(_) => {
                (Box::new(look::play(focused)), true)
            }
            Target::CancelDownload(_) => (Box::new(look::danger(focused)), false),
            _ => (Box::new(look::action(focused)), false),
        };
        let busy = self.busy.is_some() && !matches!(target, Target::Play(_));
        let (size, padding) = if big {
            (look::play_size(), look::PLAY_PADDING)
        } else {
            (look::body_size(), look::ACTION_PADDING)
        };
        let words = label(words, size).font(if big {
            typography::ui_semibold()
        } else {
            typography::ui_medium()
        });
        let content: Part<'a> = if matches!(target, Target::Options(_)) {
            row![self.mark(look::Button::West), words]
                .spacing(look::TIGHT + 2.0)
                .align_y(Alignment::Center)
                .into()
        } else {
            words.into()
        };
        let held = self.shows_press(&target);
        let button = button(
            container(content)
                .height(Length::Fill)
                .align_y(Alignment::Center),
        )
        .height(look::PLAY_HEIGHT)
        .padding([0.0, padding[1]])
        .on_press_maybe((!busy).then_some(Message::Activate(target)));
        pressing_if(!busy, held, button, style)
    }
}
