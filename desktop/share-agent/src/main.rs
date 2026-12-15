//! The sharing agent of the session (ADR 0072): started by the session bus on the first call to
//! `org.sherlockos.Share1`, in our compositor (it needs the shell socket). With `--preview`, the
//! decoder of a request's preview, in a process of its own (`preview`). See
//! `docs/apple-devices.md`.

use std::process::ExitCode;

use tracing_subscriber::EnvFilter;

fn main() -> ExitCode {
    if std::env::args().nth(1).as_deref() == Some(share_agent::preview::ARGUMENT) {
        return match share_agent::preview::serve() {
            true => ExitCode::SUCCESS,
            false => ExitCode::FAILURE,
        };
    }
    let renderer = sherlock_ui::gpu::Choice::detect();
    // SAFETY: first statements of `main` past the decoder's, no other thread exists yet.
    unsafe { renderer.apply() };
    let filter = EnvFilter::try_from_default_env().unwrap_or_else(|_| EnvFilter::new("info"));
    tracing_subscriber::fmt()
        .with_env_filter(filter)
        .with_writer(std::io::stderr)
        .init();
    sherlock_ui::i18n::init();
    match share_agent::run() {
        Ok(false) => ExitCode::from(share_agent::NO_AGENT),
        Ok(true) => ExitCode::SUCCESS,
        Err(error) => {
            tracing::error!(%error, "the sharing agent stopped");
            ExitCode::FAILURE
        }
    }
}
