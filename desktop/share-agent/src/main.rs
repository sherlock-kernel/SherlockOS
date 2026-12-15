//! The sharing agent of the session (ADR 0072): started by the session bus on the first call to
//! `org.sherlockos.Share1`, in our compositor (it needs the shell socket). With `--preview`, the
//! decoder of a request's preview, in a process of its own (`preview`); with `--send -- FILES`,
//! a call to the agent to send them (Evidence and the launcher run it). See
//! `docs/apple-devices.md`.

use std::process::ExitCode;

use tracing_subscriber::EnvFilter;

fn main() -> ExitCode {
    let renderer = sherlock_ui::gpu::Choice::detect();
    // SAFETY: first statements of `main`, no other thread exists yet.
    unsafe { renderer.apply() };
    if std::env::args().nth(1).as_deref() == Some(share_agent::preview::ARGUMENT) {
        return match share_agent::preview::serve() {
            true => ExitCode::SUCCESS,
            false => ExitCode::FAILURE,
        };
    }
    // `--send -- FILES`: asks the session's agent to send them, then ends.
    let args: Vec<std::ffi::OsString> = std::env::args_os().skip(1).collect();
    if args.first().is_some_and(|a| a == "--send") {
        let rest = &args[1..];
        let rest = match rest.first() {
            Some(first) if first == "--" => &rest[1..],
            _ => rest,
        };
        let files: Vec<std::path::PathBuf> = rest.iter().map(std::path::PathBuf::from).collect();
        return match share_agent::ask_to_send(&files) {
            Ok(()) => ExitCode::SUCCESS,
            Err(error) => {
                use std::io::Write as _;
                let _ = writeln!(std::io::stderr(), "sherlockos-share: {error}");
                ExitCode::FAILURE
            }
        };
    }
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
