//! `sherlockos-earbuds`, the session service of wireless earbuds (ADR 0073): started and kept by
//! `sherlockos-session`. A second one finds the first on the bus and stops. See `docs/earbuds.md`.
//!
//! SIGTERM, SIGINT and SIGHUP are waited for on a thread of their own: the service gives
//! WirePlumber back its switch to the call profile before it ends (lot EB-06).

use std::process::ExitCode;
use std::sync::{Arc, Mutex, PoisonError};

use earbuds::microphone::{self, Audio, Policy, Wireplumber};

use earbuds::playback::Mpris;
use earbuds::{aap, bus, link, service};
use tracing_subscriber::EnvFilter;

fn main() -> ExitCode {
    // Nothing is drawn here, but sherlock-ui (the notification's texts) links iced with wgpu:
    // the renderer is chosen first, as in every program that links it (ADR 0018).
    let renderer = sherlock_ui::gpu::Choice::detect();
    // SAFETY: first statements of `main`, no other thread exists yet.
    unsafe { renderer.apply() };
    // Before any thread: the signals blocked here are blocked in every thread spawned after.
    let signals = block_signals();
    // The session's language, for the case opening's notification (lot EB-07b).
    sherlock_ui::i18n::init();
    let filter = EnvFilter::try_from_default_env().unwrap_or_else(|_| EnvFilter::new("info"));
    tracing_subscriber::fmt()
        .with_env_filter(filter)
        .with_writer(std::io::stderr)
        .init();
    let audio: Arc<dyn Audio + Send + Sync> = Arc::new(Wireplumber {
        pactl: system_services::audio::Pactl::default(),
    });
    let policy = microphone::kept_file(|key| std::env::var_os(key))
        .map_or_else(Policy::default, Policy::kept_in);
    let policy = Arc::new(Mutex::new(policy));
    match signals {
        Ok(signals) => on_signals(signals, audio.clone(), policy.clone()),
        Err(error) => {
            tracing::warn!(%error, "signals not blocked: the switch is given back by the next service")
        }
    }
    let settings = desktop_config::earbuds::config_file(|key| std::env::var_os(key));
    microphone::spawn(audio, settings, policy);
    match async_io::block_on(run()) {
        Ok(()) => ExitCode::SUCCESS,
        Err(error) => {
            tracing::error!(%error, "the earbuds' service stopped");
            ExitCode::FAILURE
        }
    }
}

async fn run() -> Result<(), Box<dyn std::error::Error>> {
    let session = zbus::Connection::session().await?;
    let system = system_services::bus::system().await?;
    let open: service::Opener = Arc::new(|c| link::l2cap(&c.address, aap::PSM));
    let wearing = service::Wearing {
        playback: Arc::new(Mpris {
            session: zbus::blocking::Connection::from(session.clone()),
            pactl: system_services::audio::Pactl::default(),
        }),
        settings: desktop_config::earbuds::config_file(|key| std::env::var_os(key)),
        keys: earbuds::keys::dir(|key| std::env::var_os(key)),
    };
    let keys = wearing.keys.clone();
    // The headphones' buttons (lot EB-11), on a thread of their own: they never wait for the
    // channels.
    let buttons = (system.clone(), session.clone());
    let thread = std::thread::Builder::new()
        .name(String::from("earbuds-buttons"))
        .spawn(move || async_io::block_on(earbuds::remote::run(buttons.0, buttons.1)));
    if let Err(error) = thread {
        tracing::warn!(%error, "no thread for the headphones' buttons");
    }
    // Fast Pair's message streams (lot EB-08), opened by BlueZ.
    let (reports, others) = futures::channel::mpsc::unbounded();
    if let Err(error) = earbuds::stream::register(&system, reports).await {
        tracing::warn!(%error, "Fast Pair's profile not registered");
    }
    let serving = service::serve(
        &session,
        bus::Shared::default(),
        service::candidates_of(system.clone()),
        open,
        wearing,
        futures::StreamExt::boxed(others),
    );
    // The case opening beside the service; the service ending ends it.
    let opening = earbuds::opening::run(system, session.clone(), keys);
    futures::pin_mut!(serving, opening);
    match futures::future::select(serving, opening).await {
        futures::future::Either::Left((served, _)) => served?,
        futures::future::Either::Right(((), _)) => {}
    }
    Ok(())
}

/// The signals that end the service, blocked in this thread and every one spawned after it, so
/// that only `sigwait` receives them.
fn block_signals() -> std::io::Result<libc::sigset_t> {
    // SAFETY: `set` is a plain C structure, initialised by `sigemptyset` before any other use;
    // `pthread_sigmask` reads it and writes no old mask (null).
    unsafe {
        let mut set: libc::sigset_t = std::mem::zeroed();
        libc::sigemptyset(&mut set);
        for signal in [libc::SIGTERM, libc::SIGINT, libc::SIGHUP] {
            libc::sigaddset(&mut set, signal);
        }
        match libc::pthread_sigmask(libc::SIG_BLOCK, &set, std::ptr::null_mut()) {
            0 => Ok(set),
            error => Err(std::io::Error::from_raw_os_error(error)),
        }
    }
}

/// Waits for one of `signals`, then gives WirePlumber back its switch and ends the process.
fn on_signals(
    signals: libc::sigset_t,
    audio: Arc<dyn Audio + Send + Sync>,
    policy: Arc<Mutex<Policy>>,
) {
    let thread = std::thread::Builder::new()
        .name(String::from("earbuds-signals"))
        .spawn(move || {
            let mut signal = 0;
            // SAFETY: `signals` was filled by `block_signals`; `signal` is written by `sigwait`.
            let waited = unsafe { libc::sigwait(&signals, &mut signal) };
            tracing::info!(waited, signal, "the earbuds' service stops");
            policy
                .lock()
                .unwrap_or_else(PoisonError::into_inner)
                .give_back(&*audio);
            std::process::exit(0);
        });
    if let Err(error) = thread {
        tracing::warn!(%error, "no thread for the signals");
    }
}
