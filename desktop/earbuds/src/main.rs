//! `sherlockos-earbuds`, the session service of wireless earbuds (ADR 0073): started and kept by
//! `sherlockos-session`. A second one finds the first on the bus and stops. See `docs/earbuds.md`.

use std::process::ExitCode;
use std::sync::Arc;

use earbuds::playback::Mpris;
use earbuds::{aap, bus, link, service};
use tracing_subscriber::EnvFilter;

fn main() -> ExitCode {
    // Nothing is drawn here, but sherlock-ui (the notification's texts) links iced with wgpu:
    // the renderer is chosen first, as in every program that links it (ADR 0018).
    let renderer = sherlock_ui::gpu::Choice::detect();
    // SAFETY: first statements of `main`, no other thread exists yet.
    unsafe { renderer.apply() };
    // The session's language, for the case opening's notification (lot EB-07b).
    sherlock_ui::i18n::init();
    let filter = EnvFilter::try_from_default_env().unwrap_or_else(|_| EnvFilter::new("info"));
    tracing_subscriber::fmt()
        .with_env_filter(filter)
        .with_writer(std::io::stderr)
        .init();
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
