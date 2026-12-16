//! `sherlockos-terminal`: Inquiry. `-e <program> [arguments…]` runs a program instead of the
//! shell, `--working-directory <folder>` starts in a folder: the options of
//! `x-terminal-emulator` and `xdg-terminal-exec`. `--host <alias> [--cwd <folder>]` or
//! `ssh://alias/folder` opens a host's tab instead (lot T-25).

use std::process::ExitCode;

use terminal::args;

fn main() -> ExitCode {
    // Before anything else: the renderer is chosen through the environment (ADR 0018).
    let renderer = sherlock_ui::gpu::Choice::detect();
    // SAFETY: first statement of `main`, no other thread exists yet.
    unsafe { renderer.apply() };
    // Run again by ssh as its helper (`SSH_ASKPASS`, lot T-05): the secret of the host it
    // names, from the keyring, then nothing else. No window, no log on the terminal (the
    // renderer chosen above costs two reads of /sys and /usr/share).
    if let Some(alias) = std::env::var_os(terminal::remote::ASKPASS_HOST) {
        let prompt = std::env::args().nth(1).unwrap_or_default();
        return terminal::remote::askpass(&alias.to_string_lossy(), &prompt);
    }
    tracing_subscriber::fmt()
        .with_env_filter(tracing_subscriber::EnvFilter::from_default_env())
        .with_writer(std::io::stderr)
        .init();
    tracing::info!(?renderer, "renderer");
    sherlock_ui::i18n::init();
    terminal::menubar::enable();
    let (launch, host) = match args::parse_start(std::env::args().skip(1)) {
        Ok(parsed) => parsed,
        Err(error) => {
            tracing::error!(%error, "usage: {}", args::USAGE);
            return ExitCode::FAILURE;
        }
    };
    // The theme of the file before the first frame; the subscription follows it afterwards.
    if let Some(path) = appearance_config::path() {
        sherlock_ui::color::set_active(appearance_config::theme_now(&path));
    }
    match terminal::shell::run(launch, host) {
        Ok(()) => ExitCode::SUCCESS,
        Err(error) => {
            tracing::error!(%error, "the terminal stopped");
            ExitCode::FAILURE
        }
    }
}
