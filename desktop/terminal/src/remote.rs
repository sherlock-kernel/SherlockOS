//! A tab connected to a saved host (lot T-05): the `ssh` it runs, and the helper ssh asks for a
//! password or a passphrase kept in the keyring (`SSH_ASKPASS`).
//!
//! The host's key is checked by the window before (`remote_hosts::known_hosts`): once known or
//! trusted by the user, ssh runs with `StrictHostKeyChecking=yes` and asks nothing more about
//! keys. When the keyring holds the host's secret, ssh asks it of Inquiry itself
//! (`SSH_ASKPASS_REQUIRE=force`, the program run again with `INQUIRY_ASKPASS_HOST`), which reads
//! it from the keyring and writes it to ssh alone: never on a command line, never in a file,
//! never typed into the terminal. Without one, ssh asks in the terminal, as usual.

use std::path::Path;

use remote_hosts::Host;
use remote_hosts::keyring::Kind;

use crate::pane::{Inside, Launch};

/// The variable that makes the program ssh's helper, naming the host.
pub const ASKPASS_HOST: &str = "INQUIRY_ASKPASS_HOST";

/// A pane connected to a host: its tab is named and colored after it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Remote {
    pub alias: String,
    pub name: String,
    pub color: Option<remote_hosts::Color>,
    /// The variables of ssh's process (its helper).
    pub env: Vec<(String, String)>,
}

/// The secret ssh may ask for `host`: its password, or its key's passphrase.
pub fn secret_kind(host: &Host) -> Option<Kind> {
    match host.auth {
        remote_hosts::Auth::Password => Some(Kind::Password),
        remote_hosts::Auth::Key => Some(Kind::Passphrase),
        remote_hosts::Auth::Default => None,
    }
}

/// The keyring entry ssh's helper reads for `host`: its identity's when the identity gives
/// its key (lot T-18), else its own.
pub fn secret_alias(store: &remote_hosts::Store, host: &Host) -> String {
    match host.identity.as_deref().and_then(|id| store.identity(id)) {
        Some(identity) if host.identity_file.is_none() && identity.key_file.is_some() => {
            identity.keyring_alias()
        }
        _ => host.alias.clone(),
    }
}

/// What a new tab runs for `host`. `checked`: its key is known or the user trusted it, so ssh
/// may refuse any other. `helper`: this program, when the keyring holds the host's secret.
pub fn launch(host: &Host, checked: bool, helper: Option<&Path>) -> Launch {
    launch_in(host, checked, helper, None)
}

/// The words that take the server's shell to `folder`: `cd -- '/srv/mes notes'`, the home
/// folder's `~` kept for the server to read.
pub fn cd_words(folder: &str) -> String {
    match folder.strip_prefix('~') {
        Some("") => "cd".to_owned(),
        Some(rest) if rest.starts_with('/') => format!(
            "cd -- \"$HOME\"/{}",
            crate::dropped::quoted(Path::new(rest.trim_start_matches('/')))
        ),
        _ => crate::dropped::cd_command(Path::new(folder)),
    }
}

/// [`launch`], its shell started in `folder` when one is given (lot T-25, Evidence's
/// « Ouvrir un terminal ici »): `ssh -t -- nas "cd -- '/srv' && exec \"${SHELL:-/bin/sh}\" -l"`,
/// the host's startup command run there after it.
pub fn launch_in(
    host: &Host,
    checked: bool,
    helper: Option<&Path>,
    folder: Option<&str>,
) -> Launch {
    let mut command = vec!["ssh".to_owned()];
    if checked {
        command.extend(["-o".to_owned(), "StrictHostKeyChecking=yes".to_owned()]);
    }
    // Its rules marked « Au démarrage », and its startup command (lot T-19).
    command.extend(crate::forwards::auto_args(host));
    let startup = crate::forwards::startup_words(host);
    let startup = match folder {
        Some(folder) => Some(format!(
            "{} && {}",
            cd_words(folder),
            startup.unwrap_or_else(|| "exec \"${SHELL:-/bin/sh}\" -l".to_owned())
        )),
        None => startup,
    };
    if startup.is_some() {
        command.push("-t".to_owned());
    }
    command.extend(["--".to_owned(), host.alias.clone()]);
    command.extend(startup);
    let mut env = Vec::new();
    if let Some(helper) = helper {
        env.push((
            "SSH_ASKPASS".to_owned(),
            helper.to_string_lossy().into_owned(),
        ));
        env.push(("SSH_ASKPASS_REQUIRE".to_owned(), "force".to_owned()));
        env.push((ASKPASS_HOST.to_owned(), host.alias.clone()));
    }
    Launch {
        command,
        directory: None,
        inside: Some(Inside::Remote(Remote {
            alias: host.alias.clone(),
            name: host.name.clone(),
            color: host.color,
            env,
        })),
        read_back: false,
    }
}

/// The secret ssh's question (`prompt`) asks for: a passphrase (« Enter passphrase for key
/// '…': »), a password (« lea@nas's password: »), or nothing it may have (a host key's
/// question, a code of a second factor).
pub fn asked(prompt: &str) -> Option<Kind> {
    let prompt = prompt.to_lowercase();
    if prompt.contains("passphrase") {
        Some(Kind::Passphrase)
    } else if prompt.trim_end().ends_with("password:") {
        Some(Kind::Password)
    } else {
        None
    }
}

/// The helper: the secret for ssh's `prompt` on stdout, or a failure (ssh then gives up that
/// way). Run by `main` when `INQUIRY_ASKPASS_HOST` names the host.
pub fn askpass(alias: &str, prompt: &str) -> std::process::ExitCode {
    use std::io::Write as _;
    let Some(kind) = asked(prompt) else {
        return std::process::ExitCode::FAILURE;
    };
    let Some(secret) = remote_hosts::keyring::find(alias, kind) else {
        return std::process::ExitCode::FAILURE;
    };
    let mut out = std::io::stdout().lock();
    if out.write_all(secret.as_bytes()).is_err() || out.write_all(b"\n").is_err() {
        return std::process::ExitCode::FAILURE;
    }
    std::process::ExitCode::SUCCESS
}

#[cfg(test)]
mod tests {
    use super::*;

    fn host() -> Host {
        let mut host = Host::new("nas.local");
        host.alias = "nas".into();
        host.name = "Serveur de la maison".into();
        host.auth = remote_hosts::Auth::Password;
        host.color = Some(remote_hosts::Color::Amber);
        host
    }

    #[test]
    fn a_checked_host_runs_ssh_strictly_with_its_helper() {
        let launch = launch(
            &host(),
            true,
            Some(Path::new("/usr/bin/sherlockos-terminal")),
        );
        assert_eq!(
            launch.command,
            ["ssh", "-o", "StrictHostKeyChecking=yes", "--", "nas"]
        );
        let Some(Inside::Remote(remote)) = launch.inside else {
            panic!("not remote");
        };
        assert_eq!(remote.name, "Serveur de la maison");
        assert_eq!(remote.color, Some(remote_hosts::Color::Amber));
        assert!(
            remote
                .env
                .contains(&("SSH_ASKPASS_REQUIRE".into(), "force".into()))
        );
        assert!(remote.env.contains(&(ASKPASS_HOST.into(), "nas".into())));
    }

    #[test]
    fn without_a_secret_or_a_check_ssh_asks_as_usual() {
        let launch = launch(&host(), false, None);
        assert_eq!(launch.command, ["ssh", "--", "nas"]);
        let Some(Inside::Remote(remote)) = launch.inside else {
            panic!("not remote");
        };
        assert!(remote.env.is_empty());
    }

    /// Lot T-25: the shell started in a folder, the host's startup command run there.
    #[test]
    fn a_folder_asked_is_where_the_server_s_shell_starts() {
        let launch = launch_in(&host(), false, None, Some("/srv/mes notes"));
        assert_eq!(
            launch.command,
            [
                "ssh",
                "-t",
                "--",
                "nas",
                "cd -- '/srv/mes notes' && exec \"${SHELL:-/bin/sh}\" -l"
            ]
        );
        let mut tmux = host();
        tmux.startup = Some("tmux new -A -s main".into());
        let launch = launch_in(&tmux, false, None, Some("/srv"));
        assert_eq!(
            launch.command.last().map(String::as_str),
            Some("cd -- /srv && tmux new -A -s main; exec \"${SHELL:-/bin/sh}\" -l")
        );
        assert_eq!(cd_words("~"), "cd");
        assert_eq!(cd_words("~/projets/api"), "cd -- \"$HOME\"/projets/api");
        assert_eq!(cd_words("/it's"), "cd -- '/it'\\''s'");
        // No folder: as before.
        assert_eq!(
            launch_in(&host(), false, None, None).command,
            ["ssh", "--", "nas"]
        );
    }

    #[test]
    fn the_helper_answers_only_the_secrets_it_may_have() {
        assert_eq!(
            asked("Enter passphrase for key '/home/lea/.ssh/id_ed25519_nas': "),
            Some(Kind::Passphrase)
        );
        assert_eq!(asked("lea@nas.local's password: "), Some(Kind::Password));
        assert_eq!(
            asked("Are you sure you want to continue connecting (yes/no/[fingerprint])? "),
            None
        );
        assert_eq!(asked("Verification code: "), None);
    }
}
