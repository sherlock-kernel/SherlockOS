//! `toolkit-theme`: the colors of the desktop for GTK, Qt and KDE applications.
//!
//! - `generate [--force] <folder>` writes every generated file under `<folder>`, laid out as
//!   in a home folder (`.config/…`, `.local/share/…`), to look at them; it overwrites nothing
//!   without `--force`;
//! - `install` puts them in the user's folders, itself included, backing up what was there;
//! - `uninstall` takes them away and puts the backups back;
//! - `apply [dark|light]` switches the session to a theme, that of the appearance file by
//!   default;
//! - `follow` does it at start, then at every change of the appearance file, and writes the
//!   files again with the accent colour when it changes (lot PZ-02), and sets the cursor again
//!   when `pointer.conf` changes (lot PZ-09), and GTK's icon theme when the one chosen in
//!   Control Room changes (lot PZ-11): the SherlockOS session runs it.
//!
//! See `docs/third-party-theming.md`.

use std::io::Write as _;
use std::path::PathBuf;
use std::process::ExitCode;
use std::sync::mpsc;

use appearance_config::{AppearanceConfig, Event};
use sherlock_ui::color::{Color, Theme};
use toolkit_theme::{apply, install};
use tracing_subscriber::EnvFilter;

const USAGE: &str = "usage: toolkit-theme generate [--force] <folder> | install | uninstall | apply [dark|light] | follow";

fn main() -> ExitCode {
    let filter = EnvFilter::try_from_default_env().unwrap_or_else(|_| EnvFilter::new("info"));
    tracing_subscriber::fmt()
        .with_env_filter(filter)
        .with_writer(std::io::stderr)
        .init();
    match run() {
        Ok(()) => ExitCode::SUCCESS,
        Err(error) => {
            tracing::error!("{error}");
            ExitCode::FAILURE
        }
    }
}

fn run() -> Result<(), Box<dyn std::error::Error>> {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let args: Vec<&str> = args.iter().map(String::as_str).collect();
    let layout = install::Layout::from_env()?;
    match args.as_slice() {
        ["generate", folder] => {
            install::generate(&PathBuf::from(folder), false)?;
            Ok(())
        }
        ["generate", "--force", folder] => {
            install::generate(&PathBuf::from(folder), true)?;
            Ok(())
        }
        ["install"] => {
            let mut files = install::files(&layout, accent()?);
            let program = std::fs::read(sherlock_ui::program::own()?)?;
            files.push(install::File {
                path: layout.program(),
                content: program,
                executable: true,
            });
            report(&install::install(&layout, &files, &install::stamp())?)
        }
        ["uninstall"] => report(&install::uninstall(&layout, &install::stamp())?),
        ["apply"] => {
            let theme = appearance_theme()?;
            apply::recolor(&layout, theme, accent()?);
            apply::apply(&layout, theme);
            Ok(())
        }
        ["apply", "dark"] => {
            apply::recolor(&layout, Theme::Dark, accent()?);
            apply::apply(&layout, Theme::Dark);
            Ok(())
        }
        ["apply", "light"] => {
            apply::recolor(&layout, Theme::Light, accent()?);
            apply::apply(&layout, Theme::Light);
            Ok(())
        }
        ["follow"] => {
            let path = appearance_config::path().ok_or("no path for the appearance file")?;
            // The accent comes before the theme at start and at each change of it: the theme
            // of the moment is the file's until the first one comes.
            let mut theme = appearance_config::theme_now(&path);
            let (send, changes) = mpsc::channel();
            let to_follow = send.clone();
            appearance_config::follow(path, move |event| match event {
                Event::Theme(theme) => to_follow.send(Change::Theme(theme)).is_ok(),
                Event::Accent(fill) => to_follow.send(Change::Accent(fill)).is_ok(),
                Event::IconTheme(name) => to_follow.send(Change::IconTheme(name)).is_ok(),
                Event::Text(text) => to_follow.send(Change::Text(text)).is_ok(),
                Event::Accessibility(_) | Event::Look(_) => true,
                Event::Problem(problem) => {
                    tracing::warn!(%problem, "appearance file");
                    true
                }
                Event::Error(error) => {
                    tracing::warn!(%error, "appearance file");
                    true
                }
            })?;
            // The pointer chosen in Control Room (lot PZ-09): `pointer.conf`, looked at every
            // `POINTER_PACE`, as the compositor does.
            let file = desktop_config::pointer::config_file(|key| std::env::var_os(key));
            if let Some(file) = file {
                let send = send.clone();
                std::thread::Builder::new()
                    .name(String::from("pointer-conf"))
                    .spawn(move || watch_pointer(&file, &send))?;
            }
            drop(send);
            for change in changes {
                match change {
                    Change::Theme(new) => {
                        theme = new;
                        apply::apply(&layout, theme);
                    }
                    Change::Pointer => match apply::pointer(&layout, theme) {
                        Ok(()) => tracing::info!("cursor theme and size set"),
                        Err(error) => tracing::warn!(%error, "cannot set the cursor"),
                    },
                    Change::IconTheme(name) => match apply::icon_theme(&layout, name.as_deref()) {
                        Ok(()) => tracing::info!(?name, "icon theme set"),
                        Err(error) => tracing::warn!(%error, "cannot set the icon theme"),
                    },
                    Change::Text(text) => {
                        apply::text(&layout, &text);
                        tracing::info!(?text, "text given to GTK and Qt");
                    }
                    Change::Accent(fill) => {
                        for path in apply::recolor(&layout, theme, fill) {
                            tracing::info!(path = %path.display(), "written with the accent");
                        }
                    }
                }
            }
            Err("the appearance file is no longer followed".into())
        }
        _ => Err(USAGE.into()),
    }
}

/// What `follow` acts on.
enum Change {
    Theme(Theme),
    /// The fill of the accent colour, `None` for the green (lot PZ-02).
    Accent(Option<Color>),
    /// `pointer.conf` changed (lot PZ-09).
    Pointer,
    /// The icon theme chosen in Control Room (lot PZ-11), `None` for SherlockOS's.
    IconTheme(Option<String>),
    /// The text's size and fonts (lot PZ-06).
    Text(appearance_config::Text),
}

/// How often `pointer.conf` is looked at.
const POINTER_PACE: std::time::Duration = std::time::Duration::from_secs(2);

/// Sends `Change::Pointer` each time `file` changes, appears or goes away, until `follow`
/// stops listening.
fn watch_pointer(file: &std::path::Path, send: &mpsc::Sender<Change>) {
    let stamp = || {
        let meta = std::fs::metadata(file).ok()?;
        Some((meta.modified().ok()?, meta.len()))
    };
    let mut last = stamp();
    loop {
        std::thread::sleep(POINTER_PACE);
        let now = stamp();
        if now != last {
            last = now;
            if send.send(Change::Pointer).is_err() {
                return;
            }
        }
    }
}

/// The accent colour of the appearance file now, `None` for the green.
fn accent() -> Result<Option<Color>, Box<dyn std::error::Error>> {
    let path = appearance_config::path().ok_or("no path for the appearance file")?;
    match AppearanceConfig::load(&path) {
        Ok((config, _)) => Ok(config.accent_fill()),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(None),
        Err(e) => Err(e.into()),
    }
}

fn appearance_theme() -> Result<Theme, &'static str> {
    let path = appearance_config::path().ok_or("no path for the appearance file")?;
    Ok(appearance_config::theme_now(&path))
}

/// One line per action, on the standard output: the person who ran the command reads it.
fn report(actions: &[install::Action]) -> Result<(), Box<dyn std::error::Error>> {
    let mut out = std::io::stdout().lock();
    for action in actions {
        match action {
            install::Action::Wrote(p) => writeln!(out, "wrote     {}", p.display())?,
            install::Action::Unchanged(p) => writeln!(out, "unchanged {}", p.display())?,
            install::Action::BackedUp { path, backup } => {
                writeln!(out, "kept      {} as {}", path.display(), backup.display())?;
            }
            install::Action::Removed(p) => writeln!(out, "removed   {}", p.display())?,
            install::Action::Restored { path, backup } => {
                writeln!(
                    out,
                    "restored  {} from {}",
                    path.display(),
                    backup.display()
                )?;
            }
            install::Action::BackupMissing(b) => {
                writeln!(out, "missing   {}: nothing to put back", b.display())?;
            }
        }
    }
    Ok(())
}
