//! `sherlockos-store`: Supplies, the store of SherlockOS (ADR 0065).
//! `sherlockos-store --app <id>` opens on the sheet of an application, by its AppStream id or
//! its desktop id (the Applications view's « Désinstaller… »).

use std::process::ExitCode;

/// The application `--app` names, if any.
fn asked(mut args: impl Iterator<Item = String>) -> Result<Option<String>, String> {
    let mut asked = None;
    while let Some(arg) = args.next() {
        match arg.as_str() {
            "--app" => match args.next() {
                Some(id) if !id.is_empty() && id.len() <= 255 => asked = Some(id),
                _ => return Err("--app needs an application id".to_owned()),
            },
            _ => return Err(format!("unknown argument: {arg}")),
        }
    }
    Ok(asked)
}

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
    let sheet = match asked(std::env::args().skip(1)) {
        Ok(sheet) => sheet,
        Err(error) => {
            tracing::error!(%error, "usage: sherlockos-store [--app <id>]");
            return ExitCode::from(2);
        }
    };
    tracing::info!(?renderer, "renderer");
    sherlock_ui::i18n::init();
    // The theme of the file before the first frame; the subscription follows it afterwards.
    if let Some(path) = appearance_config::path() {
        sherlock_ui::color::set_active(appearance_config::theme_now(&path));
    }
    match store::shell::run(sheet) {
        Ok(()) => ExitCode::SUCCESS,
        Err(error) => {
            tracing::error!(%error, "Supplies stopped");
            ExitCode::FAILURE
        }
    }
}

#[cfg(test)]
mod tests {
    use super::asked;

    #[test]
    fn app_names_a_sheet() {
        let args = |list: &[&str]| asked(list.iter().map(|s| (*s).to_owned()));
        assert_eq!(args(&[]), Ok(None));
        assert_eq!(
            args(&["--app", "gimp.desktop"]),
            Ok(Some("gimp.desktop".into()))
        );
        assert!(args(&["--app"]).is_err());
        assert!(args(&["--nope"]).is_err());
    }
}
