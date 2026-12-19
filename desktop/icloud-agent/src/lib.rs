//! `sherlockos-icloud`, the session service of iCloud (ADR 0077): the Apple account, its
//! session kept in the keyring and renewed, `org.sherlockos.ICloud1` on the session bus, iCloud
//! Drive's file system, iCloud Photos' read only, the calendars and contacts over CalDAV and
//! CardDAV (`dav`, lots IC-11 and IC-12). See `docs/icloud.md` and `docs/icloud-threat-model.md`.

pub mod agent;
pub mod bus;
pub mod dav;
pub mod dav_bus;
pub mod drive;
pub mod drives;
pub mod fuse;
pub mod photos;
pub mod status;
pub mod vault;
pub mod zones;

use std::sync::mpsc::{Receiver, RecvTimeoutError};
use std::time::{Duration, Instant, SystemTime};

use agent::{Agent, Command, Effect};
use vault::Vault;

/// How often the kept session is renewed (ADR 0077).
pub const RENEW_EVERY: Duration = Duration::from_secs(6 * 60 * 60);
/// How often a session kept while offline is tried again.
pub const RETRY_EVERY: Duration = Duration::from_secs(5 * 60);
/// How often Apple is asked whether ADP's approval came, while it is awaited (lot IC-10;
/// pyicloud waits 5 s too).
pub const POLL_EVERY: Duration = Duration::from_secs(5);

/// Serves the commands until every sender is gone: renews the kept session at start, every
/// `renew` and, while out of reach, every `retry`; while ADP's approval is awaited, asks Apple
/// every `POLL_EVERY`. `publish` hears each status, `effect` each effect.
pub fn run<V: Vault>(
    agent: &mut Agent<V>,
    commands: &Receiver<Command>,
    renew: Duration,
    retry: Duration,
    publish: &mut dyn FnMut(&status::Status),
    effect: &mut dyn FnMut(Effect),
) {
    run_with(agent, commands, [renew, retry, POLL_EVERY], publish, effect);
}

/// `run`, with the times of the renewal, of the retry offline and of the approval's polls.
pub fn run_with<V: Vault>(
    agent: &mut Agent<V>,
    commands: &Receiver<Command>,
    [renew, retry, poll]: [Duration; 3],
    publish: &mut dyn FnMut(&status::Status),
    effect: &mut dyn FnMut(Effect),
) {
    let mut renewed = Instant::now();
    let mut next = Some(Command::Renew);
    loop {
        let command = match next.take() {
            Some(command) => command,
            // The approval awaited: Apple asked again soon.
            None if agent.status().state == status::State::Approving => {
                match commands.recv_timeout(poll) {
                    Ok(command) => command,
                    Err(RecvTimeoutError::Timeout) => Command::Poll,
                    Err(RecvTimeoutError::Disconnected) => return,
                }
            }
            None => {
                // Offline: tried again soon. ADP, the web access or Apple refusing wait for
                // « Réessayer » or the renewal.
                let offline = agent.status().state == status::State::Offline;
                let wait = if offline { retry } else { renew };
                let left = wait.saturating_sub(renewed.elapsed());
                match commands.recv_timeout(left) {
                    Ok(command) => command,
                    Err(RecvTimeoutError::Timeout) => Command::Renew,
                    Err(RecvTimeoutError::Disconnected) => return,
                }
            }
        };
        if matches!(command, Command::Renew | Command::Retry) {
            renewed = Instant::now();
        }
        for done in agent.handle(command, SystemTime::now(), publish) {
            effect(done);
        }
        publish(agent.status());
    }
}
