//! What the engine says, in the session's language (`sandbox.ftl`): its failures, its
//! isolation, its presets. The Lab and Sherlock say the same.

use sherlock_ui::t;

use crate::build::BuildError;
use crate::engine::{Fallback, Isolation, Readiness, State, Step};
use crate::places::Refusal;
use crate::podman::Failure;
use crate::probe::ProbeFailure;
use crate::spec::{Invalid, Network};

/// A failure, as a sentence that says what to do.
pub fn failure(failure: &Failure, user: &str) -> String {
    match failure {
        Failure::PodmanMissing => t!("sandbox-no-podman"),
        Failure::GuestMissing => t!("sandbox-no-guest"),
        Failure::NoSubuid => t!("sandbox-no-subuid", user = user),
        Failure::NotFound(name) => t!("sandbox-not-found", name = name.as_str()),
        Failure::Exists(name) => t!("sandbox-exists", name = name.as_str()),
        Failure::Invalid(invalid) => self::invalid(*invalid),
        Failure::Folder(refusal) => folder(refusal),
        Failure::State => t!("sandbox-not-running"),
        Failure::NotFrozen => t!("sandbox-not-frozen"),
        Failure::Refused(message) => t!("sandbox-podman-refused", message = message.as_str()),
        Failure::TimedOut => t!("sandbox-podman-timeout"),
        Failure::Guest(words) => match cause(words) {
            Some(cause) => t!("sandbox-guest-silent-cause", cause = cause),
            None => t!("sandbox-guest-silent"),
        },
        Failure::Exited(words) if words.is_empty() => t!("sandbox-exited-silent"),
        Failure::Exited(words) => match cause(words) {
            Some(cause) => t!(
                "sandbox-exited-cause",
                cause = cause,
                message = words.as_str()
            ),
            None => t!("sandbox-exited", message = words.as_str()),
        },
        Failure::Io(message) => t!("sandbox-io", message = message.as_str()),
        Failure::NotExport => t!("sandbox-not-export"),
        Failure::Build(error) => build(error),
    }
}

/// What a line of a VM's journal means, in the user's words, when it is one the engine knows
/// (lot L-42): the kernel of the microVMs, a start command missing, the memory, KVM, the disk, a
/// port taken, the `.git` that could not be kept read only. The line itself, often English, is
/// said after it.
pub fn cause(line: &str) -> Option<String> {
    let line = line.to_ascii_lowercase();
    let has = |words: &[&str]| words.iter().any(|w| line.contains(w));
    Some(if has(&["libkrunfw"]) {
        t!("sandbox-cause-kernel")
    } else if has(&["the image's command", "executable file not found"]) {
        t!("sandbox-cause-command")
    } else if has(&["cannot allocate memory", "out of memory", "enomem"]) {
        t!("sandbox-cause-memory")
    } else if has(&["/dev/kvm"]) {
        t!("sandbox-cause-kvm")
    } else if has(&["no space left on device"]) {
        t!("sandbox-cause-disk")
    } else if has(&["address already in use"]) {
        t!("sandbox-cause-port")
    } else if has(&["mounts not fixed"]) {
        t!("sandbox-cause-mounts")
    } else {
        return None;
    })
}

/// Why a model's build failed (lot L-36), as the user can act on it.
pub fn build(error: &BuildError) -> String {
    match error {
        BuildError::NoDockerfile => t!("sandbox-build-no-file"),
        BuildError::Parse { line, what } => {
            t!("sandbox-build-parse", line = *line, what = what.as_str())
        }
        BuildError::BaseImage(image) if image.is_empty() => t!("sandbox-build-base-unnamed"),
        BuildError::BaseImage(image) => t!("sandbox-build-base", image = image.as_str()),
        BuildError::Network => t!("sandbox-build-network"),
        BuildError::CopyMissing(file) => t!("sandbox-build-copy", file = file.as_str()),
        BuildError::Step {
            step,
            instruction,
            code,
            last,
        } => {
            let said = match code {
                Some(code) => t!(
                    "sandbox-build-step",
                    step = *step,
                    instruction = instruction.as_str(),
                    code = *code
                ),
                None => t!(
                    "sandbox-build-step-stopped",
                    step = *step,
                    instruction = instruction.as_str()
                ),
            };
            match last.is_empty() {
                true => said,
                false => format!("{said}\n{}", last.join("\n")),
            }
        }
        BuildError::Disk => t!("sandbox-build-disk"),
        BuildError::Other(message) => t!("sandbox-build-other", message = message.as_str()),
    }
}

/// « Étape 2 sur 5 : RUN apt-get install… »: a build's step as it starts.
pub fn build_step(step: &crate::build::BuildStep) -> String {
    t!(
        "sandbox-build-at",
        step = step.step,
        total = step.total,
        instruction = step.instruction.as_str()
    )
}

pub fn invalid(invalid: Invalid) -> String {
    match invalid {
        Invalid::Name => t!("sandbox-invalid-name"),
        Invalid::Image => t!("sandbox-invalid-image"),
        Invalid::Cpus => t!("sandbox-invalid-cpus"),
        Invalid::Memory => t!("sandbox-invalid-memory"),
        Invalid::Disk => t!("sandbox-invalid-disk"),
        Invalid::Ports => t!("sandbox-invalid-ports"),
        Invalid::Domains => t!("sandbox-invalid-domains"),
        Invalid::Variables => t!("sandbox-invalid-variables"),
        Invalid::Command => t!("sandbox-invalid-command"),
    }
}

pub fn folder(refusal: &Refusal) -> String {
    match refusal {
        Refusal::Missing => t!("sandbox-folder-missing"),
        Refusal::Home => t!("sandbox-folder-home"),
        Refusal::Secrets(place) => {
            t!(
                "sandbox-folder-secrets",
                place = place.display().to_string()
            )
        }
        Refusal::System => t!("sandbox-folder-system"),
        Refusal::Link(path) => t!("sandbox-folder-link", path = path.display().to_string()),
    }
}

/// A step of a creation, as the Lab and the command say it while it runs: « Téléchargement de
/// l'image… 43 % ».
pub fn step(step: Step) -> String {
    match (step, step.percent()) {
        (Step::Pulling { .. }, Some(percent)) => {
            t!("sandbox-step-pulling-percent", percent = u32::from(percent))
        }
        (Step::Pulling { .. }, None) => t!("sandbox-step-pulling"),
        (Step::Network, _) => t!("sandbox-step-network"),
        (Step::Creating, _) => t!("sandbox-step-creating"),
        (Step::Starting, _) => t!("sandbox-step-starting"),
    }
}

/// « microVM » or « conteneur ».
pub fn isolation(isolation: Isolation) -> String {
    match isolation {
        Isolation::MicroVm => t!("sandbox-isolation-microvm"),
        Isolation::Container(_) => t!("sandbox-isolation-container"),
    }
}

/// What the machine offers, in a sentence: the microVMs, or the reduced isolation and why.
pub fn readiness(readiness: Readiness, user: &str) -> String {
    match readiness {
        Readiness::Ready(Isolation::MicroVm) => t!("sandbox-ready-microvm"),
        Readiness::Ready(Isolation::Container(fallback)) => self::fallback(fallback),
        Readiness::NoPodman => failure(&Failure::PodmanMissing, user),
        Readiness::NoGuest => failure(&Failure::GuestMissing, user),
        Readiness::NoSubuid => failure(&Failure::NoSubuid, user),
    }
}

pub fn fallback(fallback: Fallback) -> String {
    match fallback {
        Fallback::NoKvm => t!("sandbox-fallback-nokvm"),
        Fallback::NoKrun => t!("sandbox-fallback-nokrun"),
        Fallback::KrunFailed => t!("sandbox-fallback-krunfailed"),
    }
}

/// Why the probe VM failed (lot L-41), and what to do.
pub fn probe_failure(failure: &ProbeFailure) -> String {
    match failure {
        ProbeFailure::Kernel(_) => t!("sandbox-probe-kernel"),
        ProbeFailure::Silent => t!("sandbox-probe-silent"),
        ProbeFailure::Exited(words) if words.is_empty() => t!("sandbox-probe-exited-silent"),
        ProbeFailure::Exited(words) => t!("sandbox-probe-exited", message = words.as_str()),
        ProbeFailure::Refused(message) => {
            t!("sandbox-probe-refused", message = message.as_str())
        }
    }
}

/// What to do for a real microVM, after `fallback`: nothing to add without `krun` (its text
/// says it), the firmware's switch or the group without KVM.
pub fn fallback_advice(fallback: Fallback) -> Option<String> {
    match fallback {
        Fallback::NoKrun => None,
        Fallback::NoKvm => Some(kvm_advice(crate::engine::kvm_cause_here())),
        Fallback::KrunFailed => crate::probe::last_failure().map(|f| probe_failure(&f)),
    }
}

pub fn kvm_advice(cause: crate::engine::KvmCause) -> String {
    use crate::engine::KvmCause;
    match cause {
        KvmCause::Closed => t!("sandbox-kvm-closed"),
        KvmCause::Firmware => t!("sandbox-kvm-firmware"),
        KvmCause::NoCpu => t!("sandbox-kvm-nocpu"),
    }
}

pub fn state(state: State) -> String {
    match state {
        State::Running => t!("sandbox-state-running"),
        State::Frozen => t!("sandbox-state-frozen"),
        State::Stopped => t!("sandbox-state-stopped"),
        State::Created => t!("sandbox-state-created"),
        State::Other => t!("sandbox-state-other"),
    }
}

pub fn network(network: &Network) -> String {
    match network {
        Network::Cut => t!("sandbox-network-cut"),
        Network::Open => t!("sandbox-network-open"),
        Network::Allow { domains } => t!("sandbox-network-allow", count = domains.len()),
    }
}

/// A preset's name and line.
pub fn preset(id: &str) -> (String, String) {
    match id {
        "linux" => (t!("sandbox-preset-linux"), t!("sandbox-preset-linux-line")),
        "python" => (
            t!("sandbox-preset-python"),
            t!("sandbox-preset-python-line"),
        ),
        "node" => (t!("sandbox-preset-node"), t!("sandbox-preset-node-line")),
        "rust" => (t!("sandbox-preset-rust"), t!("sandbox-preset-rust-line")),
        "go" => (t!("sandbox-preset-go"), t!("sandbox-preset-go-line")),
        "agent" => (t!("sandbox-preset-agent"), t!("sandbox-preset-agent-line")),
        "browser" => (
            t!("sandbox-preset-browser"),
            t!("sandbox-preset-browser-line"),
        ),
        "suspect" => (
            t!("sandbox-preset-suspect"),
            t!("sandbox-preset-suspect-line"),
        ),
        other => (other.to_owned(), String::new()),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use sherlock_ui::i18n::{Language, set_thread_language};

    #[test]
    fn every_failure_and_preset_is_said_in_both_languages() {
        let failures = [
            Failure::PodmanMissing,
            Failure::GuestMissing,
            Failure::NoSubuid,
            Failure::NotFound("a".into()),
            Failure::Exists("a".into()),
            Failure::Invalid(Invalid::Name),
            Failure::Folder(Refusal::Secrets("/home/ana/.ssh".into())),
            Failure::State,
            Failure::Refused("x".into()),
            Failure::TimedOut,
            Failure::Guest("x".into()),
            Failure::Exited("x".into()),
            Failure::Exited(String::new()),
            Failure::Io("x".into()),
            Failure::NotExport,
        ];
        for language in [Language::French, Language::English] {
            set_thread_language(Some(language));
            for f in &failures {
                let said = failure(f, "ana");
                assert!(!said.starts_with("sandbox-"), "{said}");
                // Podman's own message and a file's error end as they end.
                if !matches!(f, Failure::Refused(_) | Failure::Io(_) | Failure::Exited(_)) {
                    assert!(said.ends_with(['.', '»', '"']), "{said}");
                }
            }
            for step in [
                Step::Pulling { done: 0, total: 0 },
                Step::Pulling {
                    done: 43,
                    total: 100,
                },
                Step::Network,
                Step::Creating,
                Step::Starting,
            ] {
                assert!(!self::step(step).starts_with("sandbox-"));
            }
            for p in &crate::PRESETS {
                let (name, line) = preset(p.id);
                assert!(
                    !name.starts_with("sandbox-") && line.ends_with('.'),
                    "{name}"
                );
            }
            assert!(
                !network(&Network::Allow {
                    domains: vec!["a".into()]
                })
                .starts_with("sandbox-")
            );
        }
        set_thread_language(Some(Language::French));
        assert_eq!(
            failure(
                &Failure::Folder(Refusal::Secrets("/home/ana/.ssh".into())),
                "ana"
            ),
            "Ce dossier contient des secrets (/home/ana/.ssh). Choisis le dossier d'un projet."
        );
        assert_eq!(
            network(&Network::Allow {
                domains: vec!["a".into(), "b".into()]
            }),
            "liste autorisée (2 domaines)"
        );
        assert!(failure(&Failure::NoSubuid, "ana").contains("--add-subgids 100000-165535 ana"));
        assert_eq!(
            step(Step::Pulling {
                done: 43,
                total: 100
            }),
            "Téléchargement de l'image… 43\u{202F}%"
        );
        set_thread_language(None);
    }
}
