//! The user's MCP servers as Sherlock's settings list them (lot SH-08a): their names and
//! whether sherlockd starts them, from `$XDG_CONFIG_HOME/sherlock/mcp.json`. Read only:
//! Control Room keeps them.

use sherlock_ui::sherlock_app::text as t;

/// Whether a server runs.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum State {
    On,
    Off,
    /// Reached at an address: kept, not started (sherlockd speaks stdio only).
    Address,
}

impl State {
    pub fn said(self) -> &'static str {
        match self {
            Self::On => t::SERVER_ON.get(),
            Self::Off => t::SERVER_OFF.get(),
            Self::Address => t::SERVER_ADDRESS.get(),
        }
    }
}

/// A server of the file.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Server {
    pub name: String,
    pub state: State,
}

/// The servers of `config`, by name.
pub fn listed(config: &sherlock_mcp::Config) -> Vec<Server> {
    let mut servers = config
        .entries()
        .into_iter()
        .filter_map(|entry| entry.server.ok())
        .map(|server| Server {
            state: match (&server.transport, server.disabled) {
                (_, true) => State::Off,
                (sherlock_mcp::Transport::Url(_), false) => State::Address,
                (sherlock_mcp::Transport::Command { .. }, false) => State::On,
            },
            name: server.name,
        })
        .collect::<Vec<_>>();
    servers.sort_by_key(|s| s.name.to_lowercase());
    servers
}

/// The user's servers; none when the file is missing or unreadable.
pub async fn read() -> Vec<Server> {
    let Some(path) = sherlock_mcp::Config::path() else {
        return Vec::new();
    };
    match sherlock_mcp::Config::read(&path) {
        Ok(config) => listed(&config),
        Err(error) => {
            tracing::warn!(%error, "the MCP servers cannot be read");
            Vec::new()
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn each_server_is_listed_with_its_state() {
        let config = sherlock_mcp::Config::parse(
            r#"{"mcpServers": {
                "notes": {"command": "notes-mcp"},
                "vieux": {"command": "x", "disabled": true},
                "distant": {"url": "https://exemple.org/mcp"}
            }}"#,
        )
        .unwrap();
        let listed = listed(&config);
        let states: Vec<_> = listed.iter().map(|s| (s.name.as_str(), s.state)).collect();
        assert_eq!(
            states,
            [
                ("distant", State::Address),
                ("notes", State::On),
                ("vieux", State::Off)
            ]
        );
    }
}
