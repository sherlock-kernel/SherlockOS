//! `sherlockos-phone-app`: « Téléphone », Phone Link's application (lot PL-07).
//!
//! `--conversation <key>` opens a conversation, `--messages` the conversations, `--call` the
//! call under way. A « Téléphone » already open is handed the request and shows it instead.

use std::process::ExitCode;

use phone_app::instance::{self, Open, Start};

fn main() -> ExitCode {
    // Before anything else: the renderer is chosen through the environment (ADR 0018).
    let renderer = sherlock_ui::gpu::Choice::detect();
    // SAFETY: first statement of `main`, no other thread exists yet.
    unsafe { renderer.apply() };
    tracing_subscriber::fmt()
        .with_env_filter(
            tracing_subscriber::EnvFilter::try_from_default_env()
                .unwrap_or_else(|_| tracing_subscriber::EnvFilter::new("info")),
        )
        .with_writer(std::io::stderr)
        .init();
    tracing::info!(?renderer, "renderer");
    sherlock_ui::i18n::init();
    let open = Open::parse(std::env::args().skip(1));
    match zbus::blocking::Connection::session() {
        Ok(bus) => {
            if instance::start(bus, &open) == Start::Handed {
                tracing::info!(?open, "already open: the running window shows it");
                return ExitCode::SUCCESS;
            }
        }
        Err(error) => tracing::warn!(%error, "no session bus"),
    }
    // The theme of the file before the first frame; the subscription follows it afterwards.
    if let Some(path) = appearance_config::path() {
        sherlock_ui::color::set_active(appearance_config::theme_now(&path));
    }
    match phone_app::shell::run(open) {
        Ok(()) => ExitCode::SUCCESS,
        Err(error) => {
            tracing::error!(%error, "the phone application stopped");
            ExitCode::FAILURE
        }
    }
}
