//! A failure as the window says it (lot UX-08).
//!
//! Until this lot the window showed the line of whatever failed: « exit status: 126 » when
//! the question of the password was closed, the last line of `sfdisk` or of `pacman`, in
//! English, when a step failed. Here each failure has its sentence, in the session's
//! language, that says what happened and what to do; the line is kept, for « Détails ».

use install_engine::run::Cause;
use sherlock_ui::i18n::Tr;

/// What is said.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Said {
    /// The question of the administrator's password was closed.
    Dismissed,
    /// The authorization was not given.
    Refused,
    /// The engine could not be started.
    Unstarted,
    /// The password could not be hashed.
    Password,
    /// A step failed for a reason the window knows.
    Cause(Cause),
    /// A step failed for another reason: the step is on the page, above the sentence.
    Step,
    /// The engine ended without saying why.
    Ended,
    /// Windows could not be read.
    Windows,
}

/// A failure: its sentence, and the line of the program that failed.
#[derive(Debug, Clone, PartialEq)]
pub struct Failure {
    pub said: Said,
    /// Shown under « Détails » only.
    pub raw: Option<String>,
}

impl Failure {
    pub fn new(said: Said, raw: impl Into<String>) -> Self {
        let raw = raw.into();
        Self {
            said,
            raw: (!raw.trim().is_empty()).then_some(raw),
        }
    }

    /// How `pkexec` ended without the program it was to start having said anything: 126 when
    /// the question was closed, 127 when the authorization was not given (a wrong password
    /// to the end, or nothing to ask it), as `pkexec(1)` says. `otherwise` is said of any
    /// other end.
    pub fn of_pkexec(code: Option<i32>, raw: impl Into<String>, otherwise: Said) -> Self {
        let said = match code {
            Some(126) => Said::Dismissed,
            Some(127) => Said::Refused,
            _ => otherwise,
        };
        Self::new(said, raw)
    }

    /// The key of the sentence.
    pub fn key(&self) -> &'static str {
        match self.said {
            Said::Dismissed => "installer-failed-dismissed",
            Said::Refused => "installer-failed-refused",
            Said::Unstarted => "installer-failed-unstarted",
            Said::Password => "installer-failed-password",
            Said::Cause(Cause::Small) => "installer-failed-small",
            Said::Cause(Cause::Full) => "installer-failed-full",
            Said::Cause(Cause::Disk) => "installer-failed-disk",
            Said::Cause(Cause::Busy) => "installer-failed-busy",
            Said::Cause(Cause::Gone) => "installer-failed-gone",
            Said::Cause(Cause::ReadOnly) => "installer-failed-read-only",
            Said::Cause(Cause::Network) => "installer-failed-network",
            Said::Step => "installer-failed-step",
            Said::Ended => "installer-failed-ended",
            Said::Windows => "installer-beside-failed",
        }
    }

    /// The sentence, in the interface's language.
    pub fn sentence(&self) -> &'static str {
        Tr(self.key()).get()
    }

    /// Nothing was written, and nothing started: the installation may be asked for again
    /// from where it is, instead of the only way out being to restart.
    pub fn nothing_started(&self) -> bool {
        matches!(
            self.said,
            Said::Dismissed | Said::Refused | Said::Unstarted | Said::Password
        )
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_question_closed_is_not_an_exit_status() {
        let closed = Failure::of_pkexec(Some(126), "exit status: 126", Said::Ended);
        assert_eq!(closed.said, Said::Dismissed);
        assert!(closed.nothing_started());
        // The line is kept, for « Détails ».
        assert_eq!(closed.raw.as_deref(), Some("exit status: 126"));
        let refused = Failure::of_pkexec(Some(127), "", Said::Ended);
        assert_eq!((refused.said, refused.raw), (Said::Refused, None));
        // Any other end is the engine's: something may have been written.
        let ended = Failure::of_pkexec(Some(1), "exit status: 1", Said::Ended);
        assert_eq!(ended.said, Said::Ended);
        assert!(!ended.nothing_started());
        // Killed by a signal: no code.
        assert_eq!(
            Failure::of_pkexec(None, "signal: 9", Said::Ended).said,
            Said::Ended
        );
    }

    /// Each failure has a sentence of its own in both languages, and none shows a line of a
    /// tool: no backquote, no « exit status », no path of a program.
    #[test]
    fn every_failure_has_its_sentence_in_both_languages() {
        use sherlock_ui::i18n::{self, Language};
        let all = [
            Said::Dismissed,
            Said::Refused,
            Said::Unstarted,
            Said::Password,
            Said::Cause(Cause::Small),
            Said::Cause(Cause::Full),
            Said::Cause(Cause::Disk),
            Said::Cause(Cause::Busy),
            Said::Cause(Cause::Gone),
            Said::Cause(Cause::ReadOnly),
            Said::Cause(Cause::Network),
            Said::Step,
            Said::Ended,
            Said::Windows,
        ];
        for language in [Language::French, Language::English] {
            i18n::set_thread_language(Some(language));
            let mut seen = std::collections::HashSet::new();
            for said in all {
                let failure = Failure::new(said, "`sfdisk /dev/sda` failed: exit status: 1");
                let sentence = failure.sentence();
                assert_ne!(sentence, failure.key(), "{language:?}: no text");
                assert!(seen.insert(sentence), "{language:?}: {sentence} twice");
                for raw in ["`", "exit status", "sfdisk", "/dev/", "pkexec"] {
                    assert!(!sentence.contains(raw), "{language:?}: {sentence}");
                }
            }
        }
        i18n::set_thread_language(None);
    }
}
