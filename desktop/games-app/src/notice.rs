//! What failed, one case each, and the sentence that says it (lot J-40, issue #872): the user
//! reads what to do next, the journal keeps the raw error (`failed`). Shown in a banner
//! (`view::notice`), or on the line of a result for what needs no answer.

use sherlock_ui::games_notice::text as t;

/// One thing that did not happen. A game, a launcher or a network is named by its own name:
/// no word of a sentence agrees with it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Failure {
    /// The launcher was not reached, or did not take what it was handed (an install, a
    /// verification, a pause, a launch).
    Launcher(String),
    /// A program that opens a window of its own did not start (a launcher's interface).
    Open(String),
    Uninstall(String),
    /// The game's files cannot be verified while its launcher downloads it.
    VerifyBusy {
        game: String,
        launcher: String,
    },
    Proton,
    /// A fix chosen in Sherlock's sheet, for that game.
    Fix(String),
    Quit(String),
    Desktop,
    WrongPassword(String),
    NetworkManager,
    Sound,
    Brightness,
    Bluetooth,
    Power,
    FrameLimit,
    Discord,
    /// Logind refused the sleep or the power off (lot J-53).
    Sleep,
    PowerOff,
    /// Logind refused the restart of « Paramètres » (lot J-59).
    Restart,
    /// The browser did not open the login page of a captive portal (lot J-59).
    Portal,
    /// « Ajouter un jeu » (lot G-10): a file that is not a program, or the list not written.
    AddGame,
    /// The desktop's file chooser did not open.
    Chooser,
    /// A game added by hand not taken out of the list.
    Remove(String),
}

impl Failure {
    /// What the user reads.
    pub fn sentence(&self) -> String {
        use sherlock_ui::t as tr;
        match self {
            Self::Launcher(launcher) => tr!("games-notice-launcher", launcher = launcher.as_str()),
            Self::Open(launcher) => tr!("games-notice-open", launcher = launcher.as_str()),
            Self::Uninstall(game) => tr!("games-notice-uninstall", game = game.as_str()),
            Self::VerifyBusy { game, launcher } => tr!(
                "games-notice-verify-busy",
                game = game.as_str(),
                launcher = launcher.as_str()
            ),
            Self::Fix(game) => tr!("games-notice-fix", game = game.as_str()),
            Self::Quit(game) => tr!("games-notice-quit", game = game.as_str()),
            Self::Remove(game) => tr!("games-notice-remove", game = game.as_str()),
            Self::WrongPassword(network) => {
                tr!("games-notice-wrong-password", network = network.as_str())
            }
            Self::Proton => t::PROTON.get().to_owned(),
            Self::Desktop => t::DESKTOP.get().to_owned(),
            Self::NetworkManager => t::NETWORK_MANAGER.get().to_owned(),
            Self::Sound => t::SOUND.get().to_owned(),
            Self::Brightness => t::BRIGHTNESS.get().to_owned(),
            Self::Bluetooth => t::BLUETOOTH.get().to_owned(),
            Self::Power => t::POWER.get().to_owned(),
            Self::FrameLimit => t::FRAME_LIMIT.get().to_owned(),
            Self::Discord => t::DISCORD.get().to_owned(),
            Self::Sleep => t::SLEEP.get().to_owned(),
            Self::PowerOff => t::POWER_OFF.get().to_owned(),
            Self::Restart => t::RESTART.get().to_owned(),
            Self::Portal => t::PORTAL.get().to_owned(),
            Self::AddGame => t::ADD.get().to_owned(),
            Self::Chooser => t::CHOOSER.get().to_owned(),
        }
    }

    /// Whether it needs no answer: said as a result, not in a banner. The settings of « Accès
    /// rapide » are tried again from where they failed.
    pub fn passing(&self) -> bool {
        matches!(
            self,
            Self::WrongPassword(_)
                | Self::NetworkManager
                | Self::Sound
                | Self::Brightness
                | Self::Bluetooth
                | Self::Power
                | Self::FrameLimit
                | Self::Sleep
                | Self::PowerOff
                | Self::Restart
                | Self::Portal
                | Self::AddGame
                | Self::Chooser
        )
    }
}

/// Writes the raw `error` in the journal, and gives the failure that says it.
pub fn failed(failure: Failure, error: &dyn std::fmt::Display) -> Failure {
    tracing::warn!(%error, ?failure, "failed");
    failure
}

/// The tone of a banner: amber for a warning, salmon for an error.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Tone {
    Warning,
    Error,
}

/// A banner under the header: one or two sentences and one action. It stays until its cause
/// goes or the user closes it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Banner {
    pub tone: Tone,
    pub words: String,
    pub action: crate::app::Target,
    pub label: String,
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Every case has its own sentence, with what to do next or why, and never an error's
    /// words (issue #872).
    #[test]
    fn each_failure_says_its_own_sentence() {
        sherlock_ui::i18n::set_thread_language(Some(sherlock_ui::i18n::Language::French));
        let all = [
            Failure::Launcher("Steam".into()),
            Failure::Open("Steam".into()),
            Failure::Uninstall("Nébuleuse".into()),
            Failure::VerifyBusy {
                game: "Nébuleuse".into(),
                launcher: "Steam".into(),
            },
            Failure::Proton,
            Failure::Fix("Nébuleuse".into()),
            Failure::Quit("Nébuleuse".into()),
            Failure::Desktop,
            Failure::WrongPassword("Maison".into()),
            Failure::NetworkManager,
            Failure::Sound,
            Failure::Brightness,
            Failure::Bluetooth,
            Failure::Power,
            Failure::FrameLimit,
            Failure::Discord,
            Failure::Sleep,
            Failure::PowerOff,
            Failure::Restart,
            Failure::Portal,
            Failure::AddGame,
            Failure::Chooser,
            Failure::Remove("Nébuleuse".into()),
        ];
        let sentences: Vec<String> = all.iter().map(Failure::sentence).collect();
        for (failure, sentence) in all.iter().zip(&sentences) {
            assert!(
                !sentence.is_empty() && sentence.ends_with('.'),
                "{failure:?}"
            );
            assert!(
                !sentence.contains("games-notice"),
                "{failure:?}: {sentence}"
            );
        }
        let mut unique = sentences.clone();
        unique.sort();
        unique.dedup();
        assert_eq!(unique.len(), sentences.len(), "one sentence per case");
        assert_eq!(
            Failure::Uninstall("Nébuleuse".into()).sentence(),
            "Impossible de désinstaller Nébuleuse. Ferme le jeu s'il est en cours, puis réessaie."
        );
        assert_eq!(
            Failure::Launcher("Steam".into()).sentence(),
            "Steam n'a pas répondu. Réessaie dans un instant."
        );
        sherlock_ui::i18n::set_thread_language(None);
    }
}
