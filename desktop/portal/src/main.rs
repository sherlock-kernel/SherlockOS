//! `sherlock-portal`: the portal backend on the session bus, started by the bus when
//! `xdg-desktop-portal` needs it; `sherlock-portal --pick` is its screen picker (`picker.rs`),
//! `evidence --choose` its file picker (`files.rs`), `sherlock-portal --ask` its access sheet
//! (`asker.rs`).

use std::{
    collections::HashMap,
    sync::{Arc, Mutex},
};

use portal::{
    BUS_NAME, OBJECT_PATH, access, files, picker,
    screencast::{SHARES_PATH, ScreenCast, Shares, reap},
};
use tracing_subscriber::EnvFilter;

fn main() -> std::process::ExitCode {
    // Before anything else: the picker's renderer is chosen through the environment (ADR 0018).
    // The service draws nothing, but the picker it starts inherits the choice.
    let renderer = sherlock_ui::gpu::Choice::detect();
    // SAFETY: first statements of `main`, no other thread exists yet.
    unsafe { renderer.apply() };
    let mode = std::env::args().nth(1);
    let pick = mode.as_deref() == Some("--pick");
    let ask = mode.as_deref() == Some("--ask");
    tracing_subscriber::fmt()
        .with_env_filter(EnvFilter::try_from_default_env().unwrap_or_else(|_| "info".into()))
        .with_writer(std::io::stderr)
        .init();
    // The session's language and regional formats (ADR 0047), before anything is drawn.
    sherlock_ui::i18n::init();
    if pick {
        let request = picker::read_request();
        return match portal::chooser::run(request) {
            Ok(()) => std::process::ExitCode::SUCCESS,
            Err(err) => {
                tracing::error!("picker: {err}");
                std::process::ExitCode::FAILURE
            }
        };
    }
    if ask {
        let request = access::read_request();
        return match portal::asker::run(request) {
            Ok(()) => std::process::ExitCode::SUCCESS,
            Err(err) => {
                tracing::error!("access sheet: {err}");
                std::process::ExitCode::FAILURE
            }
        };
    }
    match serve() {
        Ok(()) => std::process::ExitCode::SUCCESS,
        Err(err) => {
            tracing::error!("portal: {err}");
            std::process::ExitCode::FAILURE
        }
    }
}

/// How often the shares are looked at, to end those whose source went away.
const REAP: std::time::Duration = std::time::Duration::from_secs(1);

fn serve() -> zbus::Result<()> {
    let sessions = Arc::new(Mutex::new(HashMap::new()));
    let tools = portal::remote::Tools::session()?;
    let screencast = ScreenCast {
        sessions: Arc::clone(&sessions),
        tools: tools.clone(),
    };
    let bus = zbus::blocking::connection::Builder::session()?
        .name(BUS_NAME)?
        .serve_at(OBJECT_PATH, screencast)?
        // A remote desktop (AnyDesk, lot RD-01): its sessions are the screen shares'.
        .serve_at(
            OBJECT_PATH,
            portal::remote::RemoteDesktop {
                sessions: Arc::clone(&sessions),
                tools,
            },
        )?
        // The open and save dialogs, Evidence's picker (lot D-75).
        .serve_at(OBJECT_PATH, files::FileChooser::new(files::evidence()))?
        // What an application is allowed, in the access sheet (lot UX-07a); GTK's backend
        // takes the question when the sheet cannot show.
        .serve_at(
            OBJECT_PATH,
            access::Access::new(sherlock_ui::program::own()?, Some(access::GTK)),
        )?
        // Who the user is, asked in the same sheet (lot UX-07b), with the same fallback.
        .serve_at(
            OBJECT_PATH,
            portal::account::Account::new(sherlock_ui::program::own()?, Some(access::GTK)),
        )?
        // « Ouvrir avec », the same sheet with a list (lot UX-07c), with the same fallback.
        .serve_at(
            OBJECT_PATH,
            portal::opener::AppChooser::new(sherlock_ui::program::own()?, Some(access::GTK)),
        )?
        .serve_at(
            SHARES_PATH,
            Shares {
                sessions: Arc::clone(&sessions),
            },
        )?
        .build()?;
    tracing::info!("portal backend on the bus");
    // The shares whose source went away end their session, once a second.
    loop {
        std::thread::sleep(REAP);
        async_io::block_on(reap(bus.inner(), &sessions));
    }
}
