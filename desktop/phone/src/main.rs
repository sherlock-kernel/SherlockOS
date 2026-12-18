//! `sherlockos-phone`, the session service of Phone Link (ADR 0078): started and kept by
//! `sherlockos-session`. A second one finds the first on the bus and stops. See `docs/phone.md`.

use std::process::ExitCode;

use tracing_subscriber::EnvFilter;

fn main() -> ExitCode {
    // The session's language, for the notifications' texts.
    sherlock_ui::i18n::init();
    let filter = EnvFilter::try_from_default_env().unwrap_or_else(|_| EnvFilter::new("info"));
    tracing_subscriber::fmt()
        .with_env_filter(filter)
        .with_writer(std::io::stderr)
        .init();
    match async_io::block_on(run()) {
        Ok(()) => ExitCode::SUCCESS,
        Err(error) => {
            tracing::error!(%error, "Phone Link's service stopped");
            ExitCode::FAILURE
        }
    }
}

async fn run() -> Result<(), Box<dyn std::error::Error>> {
    // No call waits forever on a peer: a stuck obexd, BlueZ or PipeWire costs one reply, not
    // the service. Long enough for a pairing the user confirms on the phone.
    let system = zbus::connection::Builder::system()?
        .method_timeout(phone::service::CALL_TIMEOUT)
        .build()
        .await?;
    let session = zbus::connection::Builder::session()?
        .method_timeout(phone::service::CALL_TIMEOUT)
        .build()
        .await?;
    let var = |key: &str| std::env::var_os(key);
    let paths = phone::service::Paths {
        settings: desktop_config::phone::config_file(var),
        folder: phone::obex::Folder::session(var),
        wpctl: None,
    };
    phone::service::serve(system, session, paths).await?;
    Ok(())
}
