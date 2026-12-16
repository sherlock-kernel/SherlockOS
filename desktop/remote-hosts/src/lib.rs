//! The saved SSH hosts of SherlockOS (lot T-04): Inquiry connects to them, Evidence's SFTP
//! reads the same list. See `docs/remote-hosts.md` for the file format and the promises.
//!
//! - [`store`]: the list, `$XDG_CONFIG_HOME/sherlockos/remote-hosts.json`, read bounded and
//!   written atomically.
//! - [`ssh_config`]: the saved hosts written for OpenSSH in `~/.ssh/sherlockos-hosts`, included
//!   from `~/.ssh/config` without touching the hand-written entries; the hand-written ones and
//!   `known_hosts` read for the import.
//! - [`known_hosts`]: a host's key checked before connecting: new, known, or changed.
//! - [`keyring`]: passwords and passphrases in the Secret Service keyring, never in a file.
//! - [`vault`]: what the store keeps beside the hosts since its version 2 (lot T-16):
//!   identities, port forwarding rules, snippets, history, bookmarks, protocols, systems.
//! - [`probe`]: whether a host answers, and the system its SSH banner names.
//! - [`sftp`]: a host's files listed, sent and fetched over the connection a terminal holds
//!   (lot T-21).
//! - [`inventory`]: the keys of `~/.ssh` and the lines of `known_hosts`, with their
//!   fingerprints; a line removed (lot T-18).
//! - [`keygen`]: an ed25519 key made with `ssh-keygen`, its passphrase typed on a
//!   pseudo-terminal (never on a command line).
//!
//! No iced, no window: every program of the desktop may use it.

pub mod inventory;
pub mod keygen;
pub mod keyring;
pub mod known_hosts;
pub mod probe;
pub mod sftp;
pub mod ssh_config;
pub mod store;
pub mod vault;

pub use store::{Auth, Color, Host, Origin, Store};
pub use vault::{Bookmark, EnvVar, Forward, ForwardKind, Identity, Os, Protocol, Snippet, Visit};
