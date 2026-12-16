//! Port forwards and the startup command of a host (lot T-19), as Termius's: set in the host's
//! form, the rules marked « Au démarrage » start with each connection of Inquiry (`ssh -L`,
//! `-R`, `-D`), the others from « Redirections », the page of « Serveurs » that lists them all,
//! each opened alone in a tunnel's tab (`ssh -N`). The startup command runs in the server's
//! shell when the connection opens, then the shell stays.

use remote_hosts::{Forward, ForwardKind, Host};

use crate::pane::Launch;

pub mod text {
    use sherlock_ui::i18n::Tr;

    pub const TITLE: Tr = Tr("terminal-forwards");
    pub const LINE: Tr = Tr("terminal-forwards-line");
    pub const NONE: Tr = Tr("terminal-forwards-none");
    pub const OPEN: Tr = Tr("terminal-forwards-open");
    pub const AUTO: Tr = Tr("terminal-forwards-auto");
    pub const LOCAL: Tr = Tr("terminal-forwards-local");
    pub const REMOTE: Tr = Tr("terminal-forwards-remote");
    pub const DYNAMIC: Tr = Tr("terminal-forwards-dynamic");
    pub const ADD: Tr = Tr("terminal-forwards-add");
    pub const REMOVE: Tr = Tr("terminal-forwards-remove");
    pub const PORT_HINT: Tr = Tr("terminal-forwards-port-hint");
    pub const TO_HINT: Tr = Tr("terminal-forwards-to-hint");
    pub const NAME_HINT: Tr = Tr("terminal-forwards-name-hint");
    pub const IN_FORM: Tr = Tr("terminal-forwards-in-form");
    pub const GROUP: Tr = Tr("terminal-host-group");
    pub const GROUP_HINT: Tr = Tr("terminal-host-group-hint");
    pub const STARTUP: Tr = Tr("terminal-host-startup");
    pub const STARTUP_HINT: Tr = Tr("terminal-host-startup-hint");
    pub const STARTUP_LINE: Tr = Tr("terminal-host-startup-line");
}

/// A rule as the form shows it: words typed, read when the host is saved.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ForwardRow {
    pub kind: ForwardKind,
    pub name: String,
    /// Kept from the rule as it was read: the form does not show it.
    pub bind: Option<String>,
    pub port: String,
    pub to: String,
    pub auto: bool,
}

impl Default for ForwardRow {
    fn default() -> Self {
        Self {
            kind: ForwardKind::Local,
            name: String::new(),
            bind: None,
            port: String::new(),
            to: String::new(),
            auto: true,
        }
    }
}

/// A change to a rule of the form.
#[derive(Debug, Clone)]
pub enum RowEdit {
    Kind(ForwardKind),
    Name(String),
    Port(String),
    To(String),
    Auto(bool),
    Remove,
}

impl ForwardRow {
    pub fn of(forward: &Forward) -> Self {
        Self {
            kind: forward.kind,
            name: forward.name.clone(),
            bind: forward.bind.clone(),
            port: forward.port.to_string(),
            to: forward.to.clone().unwrap_or_default(),
            auto: forward.auto,
        }
    }

    /// The rule typed, or `None` when ssh could not read it.
    pub fn forward(&self) -> Option<Forward> {
        let port = self.port.trim().parse::<u16>().ok().filter(|p| *p > 0)?;
        let to = match self.kind {
            ForwardKind::Dynamic => None,
            _ => Some(self.to.trim().to_owned()),
        };
        let forward = Forward {
            kind: self.kind,
            name: self.name.trim().to_owned(),
            bind: self.bind.clone(),
            port,
            to,
            auto: self.auto,
        };
        forward.check().then_some(forward)
    }

    pub fn apply(&mut self, edit: RowEdit) {
        match edit {
            RowEdit::Kind(kind) => self.kind = kind,
            RowEdit::Name(name) => self.name = name,
            RowEdit::Port(port) => self.port = port,
            RowEdit::To(to) => self.to = to,
            RowEdit::Auto(auto) => self.auto = auto,
            RowEdit::Remove => {}
        }
    }
}

/// A rule said in a line: `5432 → db.interne:5432`, `SOCKS 1080`, the server's port for a
/// remote one.
pub fn spec(forward: &Forward) -> String {
    let here = match &forward.bind {
        Some(bind) => format!("{bind}:{}", forward.port),
        None => forward.port.to_string(),
    };
    let to = forward.to.clone().unwrap_or_default();
    match forward.kind {
        ForwardKind::Local => format!("{here} → {to}"),
        ForwardKind::Remote => {
            sherlock_ui::t!("terminal-forwards-remote-spec", port = here, to = to)
        }
        ForwardKind::Dynamic => format!("SOCKS {here}"),
    }
}

pub fn kind_label(kind: ForwardKind) -> &'static str {
    match kind {
        ForwardKind::Local => text::LOCAL.get(),
        ForwardKind::Remote => text::REMOTE.get(),
        ForwardKind::Dynamic => text::DYNAMIC.get(),
    }
}

/// The words of `ssh` for a connection to `host`, before `--`: its rules started with it.
pub fn auto_args(host: &Host) -> Vec<String> {
    host.forwards
        .iter()
        .filter(|f| f.auto && f.check())
        .flat_map(Forward::args)
        .collect()
}

/// The command the server's shell runs when the connection opens, the shell kept after it:
/// `tmux new -A -s main; exec "${SHELL:-/bin/sh}" -l`.
pub fn startup_words(host: &Host) -> Option<String> {
    let startup = host.startup.as_deref()?.trim();
    (!startup.is_empty()).then(|| format!("{startup}; exec \"${{SHELL:-/bin/sh}}\" -l"))
}

/// A tab holding the rule `index` of `host` open alone: `ssh -N`, which runs nothing on the
/// server; closing the tab closes the tunnel.
pub fn tunnel(
    host: &Host,
    index: usize,
    checked: bool,
    helper: Option<&std::path::Path>,
) -> Option<Launch> {
    let forward = host.forwards.get(index).filter(|f| f.check())?;
    let mut launch = crate::remote::launch(host, checked, helper);
    // Its own connection, never a shell tab's master: closing the tab closes the rule.
    let mut command = vec!["ssh".to_owned(), "-N".to_owned()];
    command.extend(["-o".to_owned(), "ControlPath=none".to_owned()]);
    command.extend(["-o".to_owned(), "ExitOnForwardFailure=yes".to_owned()]);
    if checked {
        command.extend(["-o".to_owned(), "StrictHostKeyChecking=yes".to_owned()]);
    }
    command.extend(forward.args());
    command.extend(["--".to_owned(), host.alias.clone()]);
    launch.command = command;
    if let Some(crate::pane::Inside::Remote(remote)) = &mut launch.inside {
        let name = if forward.name.is_empty() {
            spec(forward)
        } else {
            forward.name.clone()
        };
        remote.name = sherlock_ui::t!(
            "terminal-forwards-tab",
            name = name,
            host = host.name.clone()
        );
    }
    Some(launch)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn host() -> Host {
        let mut host = Host::new("db.example.org");
        host.alias = "db".into();
        host.name = "Base".into();
        host.forwards = vec![
            Forward {
                kind: ForwardKind::Local,
                name: "Postgres".into(),
                bind: None,
                port: 5432,
                to: Some("localhost:5432".into()),
                auto: true,
            },
            Forward {
                kind: ForwardKind::Dynamic,
                name: String::new(),
                bind: Some("127.0.0.1".into()),
                port: 1080,
                to: None,
                auto: false,
            },
        ];
        host
    }

    #[test]
    fn the_rules_typed_are_read_or_refused() {
        let mut row = ForwardRow {
            port: "8080".into(),
            to: "intranet:80".into(),
            ..ForwardRow::default()
        };
        assert_eq!(row.forward().unwrap().args(), ["-L", "8080:intranet:80"]);
        assert_eq!(ForwardRow::of(&row.forward().unwrap()), row);
        row.to = "intranet".into();
        assert_eq!(row.forward(), None);
        row.apply(RowEdit::Kind(ForwardKind::Dynamic));
        assert_eq!(row.forward().unwrap().args(), ["-D", "8080"]);
        row.port = "-1".into();
        assert_eq!(row.forward(), None);
    }

    #[test]
    fn the_automatic_rules_and_the_startup_go_with_the_connection_and_a_tunnel_alone() {
        let mut host = host();
        assert_eq!(auto_args(&host), ["-L", "5432:localhost:5432"]);
        assert_eq!(startup_words(&host), None);
        host.startup = Some("tmux new -A -s main".into());
        assert_eq!(
            startup_words(&host).unwrap(),
            "tmux new -A -s main; exec \"${SHELL:-/bin/sh}\" -l"
        );
        let tunnel = tunnel(&host, 1, true, None).unwrap();
        assert_eq!(
            tunnel.command,
            [
                "ssh",
                "-N",
                "-o",
                "ControlPath=none",
                "-o",
                "ExitOnForwardFailure=yes",
                "-o",
                "StrictHostKeyChecking=yes",
                "-D",
                "127.0.0.1:1080",
                "--",
                "db"
            ]
        );
        assert_eq!(spec(&host.forwards[0]), "5432 → localhost:5432");
        assert_eq!(spec(&host.forwards[1]), "SOCKS 127.0.0.1:1080");
    }
}
