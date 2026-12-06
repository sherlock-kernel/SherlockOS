//! The account menu behind the header's person icon (issue #868): who is signed in to Steam,
//! with its change of account and its sign-out in Steam's own window; Discord, installed or
//! not, running or not, opened or installed from here; and « Revoir la présentation », the
//! onboarding again from « Tes comptes ». SherlockOS never changes a launcher's account itself:
//! Steam has no address that switches or signs out an account, so its own window is shown.

use iced::Task;

use super::{App, Message, Target};
use crate::focus::Focus;
use crate::onboarding::{Onboarding, Presence, Service};
use crate::pad::Press;

/// What a line of the menu does when chosen.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Action {
    /// Steam signed in: its window, where its account is changed or signed out; signed out:
    /// its sign-in; absent: its module.
    Steam,
    /// Discord opened, shown, or installed.
    Discord,
    /// The onboarding again, from « Tes comptes ».
    Presentation,
}

/// The menu while it shows.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Menu {
    /// The name the Steam account shows to its friends, as read last.
    pub persona: Option<String>,
    /// Where the focus was when ≡ opened it: given back when it closes (lot J-35).
    pub back_to: Option<Focus>,
}

/// The longest persona name kept: Steam allows 32 characters.
const PERSONA_MAX: usize = 64;

/// The persona name of the account Steam signed in with last, from its `loginusers.vdf`.
pub fn persona(home: &std::path::Path) -> Option<String> {
    let account = games::steam::Steam::find(home)?.account()?;
    let name: String = account
        .persona
        .chars()
        .filter(|c| !c.is_control())
        .take(PERSONA_MAX)
        .collect();
    let name = name.trim();
    (!name.is_empty()).then(|| name.to_owned())
}

impl App {
    /// The person icon chosen: the menu, its first line focused, the services read again.
    pub(super) fn open_accounts(&mut self) -> Task<Message> {
        self.account_menu = Some(Menu::default());
        self.focus = Focus::at(0, 0).clamp(&self.rows());
        self.motion.focus_moved();
        self.probe()
    }

    /// The menu closed, the focus back where ≡ was pressed, or on the person icon.
    pub(super) fn close_accounts(&mut self) -> Task<Message> {
        if let Some(focus) = self.account_menu.take().and_then(|m| m.back_to) {
            self.focus = focus.clamp(&self.rows());
            self.motion.focus_moved();
            return Task::none();
        }
        let icon = self.targets().iter().enumerate().find_map(|(r, row)| {
            row.iter()
                .position(|t| *t == Target::Accounts)
                .map(|c| (r, c))
        });
        if let Some((row, column)) = icon {
            self.focus = Focus::at(row, column);
        }
        self.motion.focus_moved();
        Task::none()
    }

    /// The lines of the menu, one a row, then « Fermer ». Discord being installed has none.
    pub(super) fn account_targets(&self) -> Vec<Vec<Target>> {
        let mut rows = vec![vec![Target::Account(Action::Steam)]];
        if self.presence(Service::Discord) != Some(Presence::Installing) {
            rows.push(vec![Target::Account(Action::Discord)]);
        }
        rows.push(vec![Target::Account(Action::Presentation)]);
        rows.push(vec![Target::Back]);
        rows
    }

    /// The controller in the menu: B and ≡ close it, the cross and A as everywhere.
    pub(super) fn account_press(&mut self, press: Press) -> Task<Message> {
        match press {
            Press::Back | Press::Erase | Press::Menu => self.close_accounts(),
            Press::Move(direction) => {
                let moved = self.focus.moved(&self.rows(), direction);
                if moved != self.focus {
                    self.focus = moved;
                    self.motion.focus_moved();
                }
                Task::none()
            }
            Press::Select => match self.focused() {
                Some(target) => self.activate(target),
                None => Task::none(),
            },
            _ => Task::none(),
        }
    }

    /// A line of the menu chosen.
    pub(super) fn account_action(&mut self, action: Action) -> Task<Message> {
        match action {
            Action::Steam if self.presence(Service::Steam) == Some(Presence::SignedIn) => {
                let _ = self.close_accounts();
                let key = games::source::steam::KEY;
                let launch = self
                    .sources
                    .iter()
                    .find(|s| s.key() == key)
                    .and_then(|s| s.launcher());
                self.open_launcher(key, launch)
            }
            Action::Steam => {
                let _ = self.close_accounts();
                self.connect(Service::Steam)
            }
            Action::Discord => self.discord_from_menu(),
            Action::Presentation => {
                let _ = self.close_accounts();
                self.onboarding = Some(Onboarding::again(self.saved.library.clone()));
                self.focus = Focus::at(0, 0).clamp(&self.rows());
                self.motion.screen_changed();
                self.probe()
            }
        }
    }

    /// Discord installed from Flathub (the menu stays, « Ouvrir » comes once it is there), or
    /// opened as the Quick Access menu opens it; its window over the screen hidden, or shown
    /// again once hidden (lot Q-220).
    fn discord_from_menu(&mut self) -> Task<Message> {
        let panel = self.discord_panel;
        if panel != crate::quick::Panel::Closed {
            let _ = self.close_accounts();
            return self.discord_panel_to(panel == crate::quick::Panel::Hidden);
        }
        let Some(places) = self.quick_places.clone() else {
            return Task::none();
        };
        let how = crate::quick::discord(&places);
        let Some((program, args)) = crate::quick::discord_command(&places, how) else {
            self.notice = Some(sherlock_ui::games::text::NO_FLATPAK.get().to_owned());
            return Task::none();
        };
        if how == crate::quick::Discord::Absent {
            self.accounts.retain(|(s, _)| *s != Service::Discord);
            self.accounts.push((Service::Discord, Presence::Installing));
            self.focus = self.focus.clamp(&self.rows());
            return Task::perform(
                async move { crate::quick::install_discord(&program, &args) },
                |done| Message::Installed(Service::Discord, done),
            );
        }
        let _ = self.close_accounts();
        super::run(program, args)
    }

    /// The persona name read off the interface thread, while the menu shows.
    pub(super) fn read_persona(&self) -> Task<Message> {
        let Some(home) = self.quick_places.as_ref().map(|p| p.home.clone()) else {
            return Task::none();
        };
        Task::perform(async move { persona(&home) }, Message::Persona)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_persona_name_is_the_last_account_s() {
        let home = std::env::temp_dir().join(format!("games-persona-{}", std::process::id()));
        let steam = home.join(".local/share/Steam");
        std::fs::create_dir_all(steam.join("steamapps")).unwrap();
        std::fs::create_dir_all(steam.join("config")).unwrap();
        assert_eq!(persona(&home), None, "no account yet");
        std::fs::write(
            steam.join("config/loginusers.vdf"),
            "\"users\"\n{\n\t\"76561197960265738\"\n\t{\n\t\t\"AccountName\"\t\t\"someone\"\n\
             \t\t\"PersonaName\"\t\t\"  Watson\u{7}  \"\n\t\t\"MostRecent\"\t\t\"1\"\n\t}\n}\n",
        )
        .unwrap();
        assert_eq!(persona(&home).as_deref(), Some("Watson"));
        let _ = std::fs::remove_dir_all(&home);
    }
}
