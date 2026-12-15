//! The password sheet of the desktop session (lot UX-01): started with the session, in our
//! compositor (it needs the shell socket). See `docs/auth-agent.md`.

use std::process::ExitCode;

use tracing_subscriber::EnvFilter;

fn main() -> ExitCode {
    let renderer = sherlock_ui::gpu::Choice::detect();
    // SAFETY: first statements of `main`, no other thread exists yet.
    unsafe { renderer.apply() };
    let filter = EnvFilter::try_from_default_env().unwrap_or_else(|_| EnvFilter::new("info"));
    tracing_subscriber::fmt()
        .with_env_filter(filter)
        .with_writer(std::io::stderr)
        .init();
    // The session's language and regional formats (ADR 0047), before anything is drawn.
    sherlock_ui::i18n::init();
    match auth_agent::run() {
        // The agent could not be the session's (another one holds it, no session): the session
        // script reads the status and gives up after a few tries.
        Ok(false) => ExitCode::from(auth_agent::NO_AGENT),
        Ok(true) => ExitCode::SUCCESS,
        Err(error) => {
            tracing::error!(%error, "the password sheet stopped");
            ExitCode::FAILURE
        }
    }
}
