//! The Default applications page: a menu of the installed applications for each kind of file
//! or link, grouped as the web, work and media; then whether the games show on the desktop.

use iced::Element;
use iced::widget::container;
use sherlock_ui::component as ui;
use sherlock_ui::control_room::{self as cr, texts as t};
use sherlock_ui::metrics;

use crate::app::{App, Change, Message};
use crate::apps::{self, Kind};
use crate::search::Setting;
use crate::settings::File;

impl App {
    pub(crate) fn default_apps(&self, width: f32) -> Vec<Element<'_, Message>> {
        let Some(catalog) = &self.catalog else {
            let wait =
                container(ui::description(t::APPS_LOADING)).padding([metrics::GAP_ICON, 0.0]);
            return vec![self.card(None, vec![wait.into()])];
        };
        let row = |kind: Kind| -> Element<'_, Message> {
            let (choices, chosen) = apps::choices(catalog, kind);
            let help = kind.texts().1;
            let control: Element<'_, Message> = if choices.is_empty() {
                ui::description(t::NO_APP).into()
            } else {
                self.dropdown(
                    choices,
                    chosen,
                    move |choice| Message::SetApp(kind, choice),
                    cr::APP_MENU_WIDTH,
                )
            };
            self.row(Setting::App(kind), width, help, control, true)
        };
        let group =
            |title, kinds: &[Kind]| self.card(Some(title), kinds.iter().map(|k| row(*k)).collect());
        vec![
            group(t::APPS_FOR_LINKS.get(), &[Kind::Browser, Kind::Mail]),
            group(
                t::APPS_FOR_WORK.get(),
                &[Kind::Editor, Kind::Terminal, Kind::Files],
            ),
            group(
                t::APPS_FOR_MEDIA.get(),
                &[Kind::Images, Kind::Video, Kind::Music],
            ),
            self.games_card(width),
        ]
    }

    /// « Jeux » (issue #944): the games and their launchers on the desktop too, off by default
    /// (ADR 0062).
    fn games_card(&self, width: f32) -> Element<'_, Message> {
        let on = self.settings.games.desktop;
        let switch = ui::toggle(
            on,
            self.enabled(File::Games, |on| Message::Set(Change::GamesOnDesktop(on))),
        );
        let row = self.row(
            Setting::GamesOnDesktop,
            width,
            t::GAMES_ON_DESKTOP_HELP.get(),
            switch.into(),
            false,
        );
        self.card(Some(t::APPS_GAMES.get()), vec![row])
    }
}
