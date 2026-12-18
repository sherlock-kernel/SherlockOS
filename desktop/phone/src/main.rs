//! `sherlockos-phone`, the session service of Phone Link (ADR 0078): started and kept by
//! `sherlockos-session`. A second one finds the first on the bus and stops. See `docs/phone.md`.

use std::process::ExitCode;

use tracing_subscriber::EnvFilter;

fn main() -> ExitCode {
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
    let system = zbus::Connection::system().await?;
    let session = zbus::Connection::session().await?;
    let settings = desktop_config::phone::config_file(|key| std::env::var_os(key));
    phone::service::serve(system, session, settings).await?;
    Ok(())
}
