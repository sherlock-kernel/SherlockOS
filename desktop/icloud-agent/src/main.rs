//! `sherlockos-icloud`, the session service of iCloud (ADR 0077): started and kept by
//! `sherlockos-session`. A second one finds the first on the bus and stops. See
//! `docs/icloud.md`.

use std::path::PathBuf;
use std::process::ExitCode;
use std::sync::mpsc::{self, Sender};
use std::sync::{Arc, Mutex, PoisonError};

use icloud::Endpoints;
use icloud_agent::agent::{Agent, Command, Effect};
use icloud_agent::bus;
use icloud_agent::drives::Drives;
use icloud_agent::vault::{Memory, SecretService, Vault};
use tracing_subscriber::EnvFilter;

fn main() -> ExitCode {
    let filter = EnvFilter::try_from_default_env().unwrap_or_else(|_| EnvFilter::new("info"));
    tracing_subscriber::fmt()
        .with_env_filter(filter)
        .with_writer(std::io::stderr)
        .init();
    sherlock_ui::i18n::init();
    match run() {
        Ok(()) => ExitCode::SUCCESS,
        Err(error) => {
            tracing::error!(%error, "icloud: stopped");
            ExitCode::FAILURE
        }
    }
}

/// `~/.cache/sherlockos/icloud`, wiped at sign-out.
fn cache() -> Option<PathBuf> {
    let base = std::env::var_os("XDG_CACHE_HOME")
        .map(PathBuf::from)
        .filter(|p| p.is_absolute())
        .or_else(|| std::env::var_os("HOME").map(|h| PathBuf::from(h).join(".cache")))?;
    Some(base.join("sherlockos/icloud"))
}

fn run() -> Result<(), Box<dyn std::error::Error>> {
    let vault: Box<dyn Vault> = match SecretService::new() {
        Ok(keyring) => Box::new(keyring),
        Err(error) => {
            tracing::info!(%error, "icloud: no keyring, the session lives in memory");
            Box::new(Memory::default())
        }
    };
    let mut agent = Agent::new(
        Endpoints::apple(),
        vault,
        sherlock_ui::icloud::KEYRING_LABEL.get().to_owned(),
        cache(),
    );
    let (sender, commands) = mpsc::channel::<Command>();
    // iCloud Drive's and Photos' file systems ask the agent to renew a session Apple ended.
    let renew = Mutex::new(sender.clone());
    let drives = Arc::new(Drives::new(
        Endpoints::apple(),
        cache(),
        icloud_agent::fuse::mount_point(),
        icloud_agent::fuse::photos_mount_point(),
        Arc::new(move || {
            let _ = renew
                .lock()
                .unwrap_or_else(PoisonError::into_inner)
                .send(Command::Renew);
        }),
    ));
    {
        let drives = drives.clone();
        agent.watch_session(Box::new(move |session| drives.session(session)));
    }
    let served = match bus::serve_with(
        zbus::blocking::connection::Builder::session()?,
        sender.clone(),
        agent.status().clone(),
        Some(drives.clone()),
    )? {
        Some(served) => served,
        None => {
            tracing::info!("icloud: already running");
            return Ok(());
        }
    };
    wake_ups(sender);
    let session = served.bus.clone();
    icloud_agent::run(
        &mut agent,
        &commands,
        icloud_agent::RENEW_EVERY,
        icloud_agent::RETRY_EVERY,
        &mut |status| {
            served.publish(status);
            drives.update(status);
        },
        &mut |effect| match effect {
            Effect::NeedsPassword => needs_password(session.clone()),
        },
    );
    drives.stop();
    Ok(())
}

/// The session renewed after the computer wakes up (logind's `PrepareForSleep(false)`).
fn wake_ups(sender: Sender<Command>) {
    std::thread::spawn(move || {
        let listen = || -> zbus::Result<()> {
            let system = zbus::blocking::Connection::system()?;
            let rule = zbus::MatchRule::builder()
                .msg_type(zbus::message::Type::Signal)
                .sender("org.freedesktop.login1")?
                .member("PrepareForSleep")?
                .build();
            for message in zbus::blocking::MessageIterator::for_match_rule(rule, &system, None)? {
                let going: bool = message?.body().deserialize()?;
                if !going && sender.send(Command::Renew).is_err() {
                    break;
                }
            }
            Ok(())
        };
        if let Err(error) = listen() {
            tracing::warn!(%error, "icloud: logind's sleep");
        }
    });
}

/// « Reconnecte-toi à ton compte Apple »; a click opens Control Room's « Appareils Apple ».
fn needs_password(session: zbus::blocking::Connection) {
    std::thread::spawn(move || {
        use sherlock_ui::icloud::{APP, NEEDS_PASSWORD, NEEDS_PASSWORD_BODY, OPEN};
        let clicked = zbus::block_on(system_services::notify::send_clickable(
            session.inner(),
            APP.get(),
            NEEDS_PASSWORD.get(),
            NEEDS_PASSWORD_BODY.get(),
            OPEN.get(),
            Some("control-room"),
        ));
        match clicked {
            Ok(true) => {
                if let Err(error) = std::process::Command::new("control-room")
                    .args(["--page", "apple"])
                    .spawn()
                {
                    tracing::warn!(%error, "icloud: Control Room");
                }
            }
            Ok(false) => {}
            Err(error) => tracing::warn!(%error, "icloud: the notification"),
        }
    });
}
