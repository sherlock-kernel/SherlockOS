//! The files of a tab's host (lot T-22), beside its terminal, as Termius's SFTP panel: the
//! folder listed, entered and left, a file fetched to the downloads folder, files dropped on it
//! sent, a folder made, `cd` there in the tab. It goes through the connection the tab holds
//! (`remote_hosts::sftp`, lot T-21): no password asked a second time. Ctrl + Shift + O or the
//! title bar's button shows it; it follows the tab with the keyboard, and the arrows, Enter
//! and Backspace move in it once it has the keyboard (Escape gives it back to the terminal).
//! « Ouvrir dans Evidence » (or E) shows the same folder in Evidence, two panes and a queue of
//! transfers, its server the same saved host (lot T-24).

use std::path::{Path, PathBuf};

use iced::widget::{Column, column, container, row, space};
use iced::{Alignment, Element, Length, Task};
use remote_hosts::sftp::{self, Entry, Error, Listing, Target};
use sherlock_ui::component as ui;
use sherlock_ui::icon::Icon;
use sherlock_ui::terminal as look;
use sherlock_ui::{color, metrics, typography};

use crate::app::{App, Message};
use crate::pane::Inside;

pub mod text {
    use sherlock_ui::i18n::Tr;

    pub const ACTION: Tr = Tr("terminal-files");
    pub const UP: Tr = Tr("terminal-files-up");
    pub const REFRESH: Tr = Tr("terminal-files-refresh");
    pub const NEW_FOLDER: Tr = Tr("terminal-files-new-folder");
    pub const NAME_HINT: Tr = Tr("terminal-files-name-hint");
    pub const CREATE: Tr = Tr("terminal-files-create");
    pub const CANCEL: Tr = Tr("terminal-files-cancel");
    pub const CD: Tr = Tr("terminal-files-cd");
    pub const CLOSE: Tr = Tr("terminal-files-close");
    pub const EMPTY: Tr = Tr("terminal-files-empty");
    pub const DROP: Tr = Tr("terminal-files-drop");
    pub const LOCAL: Tr = Tr("terminal-files-local");
    pub const LOCAL_LINE: Tr = Tr("terminal-files-local-line");
    pub const RETRY: Tr = Tr("terminal-files-retry");
    pub const UNREACHABLE: Tr = Tr("terminal-files-unreachable");
    pub const LOGIN: Tr = Tr("terminal-files-login");
    pub const NOT_FOUND: Tr = Tr("terminal-files-not-found");
    pub const DENIED: Tr = Tr("terminal-files-denied");
    pub const NAME: Tr = Tr("terminal-files-name");
    pub const SENDING: Tr = Tr("terminal-files-sending");
    pub const KEYS: Tr = Tr("terminal-files-keys");
    pub const EVIDENCE: Tr = Tr("terminal-files-evidence");
    pub const EVIDENCE_FAILED: Tr = Tr("terminal-files-evidence-failed");
}

/// The id of the new folder's field, for the focus.
pub const NAME_FIELD: &str = "files-name";

/// What the panel asks.
#[derive(Debug, Clone)]
pub enum FilesMsg {
    /// Ctrl + Shift + O or the title bar's button: shown with the keyboard, or hidden when
    /// it has it.
    Toggle,
    Close,
    /// A folder read, for a host.
    Listed(String, Result<Listing, Error>),
    /// An entry clicked or Enter: a folder entered, a file fetched.
    Open(usize),
    Up,
    Refresh,
    /// The arrows, once the panel has the keyboard, and Enter on the entry chosen.
    Move(i32),
    OpenChosen,
    /// Escape: the keyboard back to the terminal.
    Release,
    NewFolder,
    Name(String),
    MakeFolder,
    CancelName,
    /// Local files dropped on the panel: sent to the folder shown.
    Upload(Vec<PathBuf>),
    /// A transfer or a folder made, for a host: what to say.
    Done(String, Result<String, Error>),
    /// `cd` to the folder shown, in the tab.
    Cd,
    /// « Ouvrir dans Evidence » or E: the folder shown, in Evidence (lot T-24).
    Evidence,
}

/// The panel's state: the host shown, where, and what it holds.
#[derive(Debug, Clone, Default)]
pub struct Files {
    pub shown: bool,
    /// The panel has the keyboard: the terminal does not.
    pub keys: bool,
    pub alias: Option<String>,
    /// The folder shown, as the server names it.
    pub path: Option<String>,
    pub listing: Option<Result<Listing, Error>>,
    pub loading: bool,
    pub chosen: Option<usize>,
    /// The new folder's name, while it is typed.
    pub naming: Option<String>,
    /// Transfers running.
    pub busy: usize,
    /// What the last transfer did, or why it failed.
    pub said: Option<Result<String, String>>,
}

/// The folder `path` of the host `alias` as Evidence takes it as its argument
/// (`evidence sftp://nas/srv`, lot E-41): the alias OpenSSH resolves, the path in
/// percent-encoding, so that a space, a `%`, a `?` or a `#` stays in the name.
pub fn evidence_address(alias: &str, path: &str) -> String {
    let mut address = format!("sftp://{alias}");
    if !path.starts_with('/') {
        address.push('/');
    }
    for byte in path.bytes() {
        match byte {
            b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'/' | b'-' | b'_' | b'.' | b'~' => {
                address.push(byte as char)
            }
            other => address.push_str(&format!("%{other:02X}")),
        }
    }
    address
}

/// Evidence started on `address`, its own process; false when it does not start.
fn open_in_evidence(address: &str) -> bool {
    let mut command = std::process::Command::new("evidence");
    sherlock_ui::gpu::for_child(&mut command);
    let started = command
        .arg(address)
        .stdin(std::process::Stdio::null())
        .spawn();
    match started {
        Ok(mut child) => {
            drop(std::thread::spawn(move || child.wait()));
            true
        }
        Err(error) => {
            tracing::warn!(%error, "Evidence does not start");
            false
        }
    }
}

/// The words for an error of `sftp`.
pub fn error_line(error: &Error) -> String {
    match error {
        Error::Unreachable => text::UNREACHABLE.get().to_owned(),
        Error::Login => text::LOGIN.get().to_owned(),
        Error::NotFound => text::NOT_FOUND.get().to_owned(),
        Error::Denied => text::DENIED.get().to_owned(),
        Error::Name => text::NAME.get().to_owned(),
        Error::Other(line) => line.clone(),
    }
}

/// The user's downloads folder: `XDG_DOWNLOAD_DIR` of `user-dirs.dirs` (xdg-user-dirs writes
/// it in the session's language), else `Downloads` in the home folder when there, else the
/// home folder.
pub fn downloads(home: &Path, config: &Path) -> PathBuf {
    let named = std::fs::read_to_string(config.join("user-dirs.dirs"))
        .ok()
        .and_then(|dirs| {
            dirs.lines().find_map(|line| {
                let value = line.trim().strip_prefix("XDG_DOWNLOAD_DIR=")?;
                let value = value.trim_matches('"');
                let path = match value.strip_prefix("$HOME") {
                    Some(rest) => home.join(rest.trim_start_matches('/')),
                    None => PathBuf::from(value),
                };
                (path.is_absolute() && path != home).then_some(path)
            })
        });
    named
        .or_else(|| Some(home.join("Downloads")).filter(|path| path.is_dir()))
        .unwrap_or_else(|| home.to_path_buf())
}

fn user_downloads() -> PathBuf {
    let home = std::env::home_dir().unwrap_or_else(|| PathBuf::from("/"));
    let config = std::env::var_os("XDG_CONFIG_HOME")
        .map(PathBuf::from)
        .filter(|p| p.is_absolute())
        .unwrap_or_else(|| home.join(".config"));
    downloads(&home, &config)
}

/// `work` on a thread of its own: `sftp` waits on the network, not the window.
fn off_thread<T: Send + 'static>(
    work: impl FnOnce() -> T + Send + 'static,
) -> impl Future<Output = Option<T>> {
    let (sent, received) = iced::futures::channel::oneshot::channel();
    std::thread::spawn(move || drop(sent.send(work())));
    async move { received.await.ok() }
}

fn target(alias: &str) -> Target {
    Target::of(alias, sftp::control_dir().as_deref())
}

/// A size as the panel shows it: bytes, then kilo-, mega- and gigabytes, one decimal.
pub fn size_label(size: u64) -> String {
    const UNITS: [&str; 4] = ["o", "ko", "Mo", "Go"];
    let mut value = size as f64;
    let mut unit = 0;
    while value >= 1000.0 && unit < UNITS.len() - 1 {
        value /= 1000.0;
        unit += 1;
    }
    match unit {
        0 => format!("{size}\u{a0}{}", UNITS[0]),
        _ => format!("{value:.1}\u{a0}{}", UNITS[unit]).replace('.', ","),
    }
}

impl App {
    /// The host of the tab with the keyboard, when it is one.
    pub fn files_host(&self) -> Option<(String, String)> {
        match &self.focused()?.inside {
            Some(Inside::Remote(remote)) => Some((remote.alias.clone(), remote.name.clone())),
            _ => None,
        }
    }

    /// The panel follows the tab: another host's tab shows that host's files.
    pub fn files_follow(&mut self) -> Task<Message> {
        if !self.files.shown || self.home.shown {
            return Task::none();
        }
        let alias = self.files_host().map(|(alias, _)| alias);
        if alias == self.files.alias {
            return Task::none();
        }
        self.files = Files {
            shown: true,
            keys: self.files.keys,
            alias,
            ..Files::default()
        };
        self.files_list(None)
    }

    fn files_list(&mut self, path: Option<String>) -> Task<Message> {
        let Some(alias) = self.files.alias.clone() else {
            return Task::none();
        };
        self.files.loading = true;
        let to = target(&alias);
        Task::perform(
            off_thread(move || sftp::list(&to, path.as_deref())),
            move |listed| {
                let listed = listed.unwrap_or_else(|| Err(Error::Other(String::new())));
                Message::Files(FilesMsg::Listed(alias.clone(), listed))
            },
        )
    }

    /// `work` with the host shown, off the window's thread; `Done` says what it did.
    fn files_transfer(
        &mut self,
        work: impl FnOnce(&Target) -> Result<String, Error> + Send + 'static,
    ) -> Task<Message> {
        let Some(alias) = self.files.alias.clone() else {
            return Task::none();
        };
        self.files.busy += 1;
        let to = target(&alias);
        Task::perform(off_thread(move || work(&to)), move |done| {
            let done = done.unwrap_or_else(|| Err(Error::Other(String::new())));
            Message::Files(FilesMsg::Done(alias.clone(), done))
        })
    }

    fn files_entries(&self) -> &[Entry] {
        match &self.files.listing {
            Some(Ok(listing)) => &listing.entries,
            _ => &[],
        }
    }

    pub fn files_update(&mut self, message: FilesMsg) -> Task<Message> {
        match message {
            FilesMsg::Toggle => {
                if self.files.shown && self.files.keys {
                    self.files.shown = false;
                    self.files.keys = false;
                    return Task::none();
                }
                let again = self.files.shown || self.files.alias.is_none();
                self.files.shown = true;
                self.files.keys = true;
                // Shown again on the same host: read again, it may have changed.
                if !again && self.files_host().map(|h| h.0) == self.files.alias {
                    let path = self.files.path.clone();
                    return self.files_list(path);
                }
                return self.files_follow();
            }
            FilesMsg::Close => {
                self.files.shown = false;
                self.files.keys = false;
            }
            FilesMsg::Listed(alias, listed) => {
                if Some(&alias) != self.files.alias.as_ref() {
                    return Task::none();
                }
                self.files.loading = false;
                if let Ok(listing) = &listed {
                    self.files.path = Some(listing.path.clone());
                }
                let some = listed.as_ref().is_ok_and(|l| !l.entries.is_empty());
                self.files.chosen = some.then_some(0);
                self.files.listing = Some(listed);
            }
            FilesMsg::Open(index) => {
                let Some(entry) = self.files_entries().get(index).cloned() else {
                    return Task::none();
                };
                let Some(path) = self.files.path.clone() else {
                    return Task::none();
                };
                let remote = sftp::join(&path, &entry.name);
                if entry.folder || entry.link {
                    return self.files_list(Some(remote));
                }
                let name = entry.name.clone();
                return self.files_transfer(move |to| {
                    let folder = user_downloads();
                    sftp::download(to, &remote, &folder)?;
                    let folder = folder
                        .file_name()
                        .map(|f| f.to_string_lossy().into_owned())
                        .unwrap_or_default();
                    Ok(sherlock_ui::t!(
                        "terminal-files-downloaded",
                        name = name,
                        folder = folder
                    ))
                });
            }
            FilesMsg::Up => {
                let parent = self.files.path.as_deref().map(sftp::parent);
                if parent.is_some() && parent != self.files.path {
                    return self.files_list(parent);
                }
            }
            FilesMsg::Refresh => {
                let path = self.files.path.clone();
                return self.files_list(path);
            }
            FilesMsg::Move(by) => {
                let count = self.files_entries().len();
                if count > 0 {
                    let at = self.files.chosen.map_or(0, |c| c as i64 + i64::from(by));
                    self.files.chosen = Some(at.clamp(0, count as i64 - 1) as usize);
                }
            }
            FilesMsg::OpenChosen => {
                if let Some(chosen) = self.files.chosen {
                    return self.files_update(FilesMsg::Open(chosen));
                }
            }
            FilesMsg::Release => self.files.keys = false,
            FilesMsg::NewFolder => {
                self.files.naming = Some(String::new());
                return iced::widget::operation::focus(NAME_FIELD);
            }
            FilesMsg::Name(name) => self.files.naming = Some(name),
            FilesMsg::CancelName => self.files.naming = None,
            FilesMsg::MakeFolder => {
                let name = self.files.naming.take().unwrap_or_default();
                let name = name.trim().to_owned();
                let Some(path) = self.files.path.clone() else {
                    return Task::none();
                };
                if name.is_empty() || name.contains('/') {
                    self.files.said = Some(Err(text::NAME.get().to_owned()));
                    return Task::none();
                }
                return self.files_transfer(move |to| {
                    sftp::mkdir(to, &sftp::join(&path, &name))?;
                    Ok(sherlock_ui::t!("terminal-files-made", name = name))
                });
            }
            FilesMsg::Upload(paths) => {
                let Some(path) = self.files.path.clone() else {
                    return Task::none();
                };
                let count = paths.len();
                return self.files_transfer(move |to| {
                    for local in &paths {
                        sftp::upload(to, local, &path)?;
                    }
                    Ok(sherlock_ui::t!("terminal-files-sent", count = count))
                });
            }
            FilesMsg::Done(alias, done) => {
                self.files.busy = self.files.busy.saturating_sub(1);
                if Some(&alias) != self.files.alias.as_ref() {
                    return Task::none();
                }
                self.files.said = Some(done.map_err(|e| error_line(&e)));
                let path = self.files.path.clone();
                return self.files_list(path);
            }
            FilesMsg::Cd => {
                let Some(path) = self.files.path.clone() else {
                    return Task::none();
                };
                if let Some(pane) = self.focused() {
                    pane.write(b"\x05\x15".to_vec());
                    pane.paste(&crate::dropped::cd_command(Path::new(&path)));
                }
                self.files.keys = false;
            }
            FilesMsg::Evidence => {
                let (Some(alias), Some(path)) = (self.files.alias.clone(), self.files.path.clone())
                else {
                    return Task::none();
                };
                if !open_in_evidence(&evidence_address(&alias, &path)) {
                    self.files.said = Some(Err(text::EVIDENCE_FAILED.get().to_owned()));
                }
            }
        }
        Task::none()
    }

    /// Whether a drop at `x` falls on the panel.
    pub fn files_drop_at(&self, x: f32) -> bool {
        self.files.shown && self.files.alias.is_some() && x >= self.size.width - look::FILES_WIDTH
    }

    /// The panel, on the right of the panes.
    pub fn files_panel(&self) -> Element<'_, Message> {
        let p = color::palette();
        let send = |m: FilesMsg| Message::Files(m);
        let host = self.files_host();
        let Some((_, name)) = host else {
            let content = column![
                ui::icon(Icon::Folder, 32.0, p.text_tertiary),
                ui::body(text::LOCAL.get()).font(typography::ui_semibold()),
                ui::description(text::LOCAL_LINE.get()).align_x(Alignment::Center),
                ui::secondary_button(
                    crate::servers::text::TITLE.get(),
                    Some(Message::Action(crate::input::Action::Hosts)),
                ),
            ]
            .spacing(metrics::GAP_ROW)
            .align_x(Alignment::Center);
            return self.files_frame(
                ui::body(text::ACTION.get())
                    .font(typography::ui_semibold())
                    .into(),
                container(content).center(Length::Fill).padding(16.0).into(),
            );
        };
        let path = self.files.path.clone().unwrap_or_default();
        let at_root = path == "/" || path.is_empty();
        let tools = row![
            ui::icon_button(
                Icon::ArrowUp,
                text::UP.get(),
                (!at_root && !self.files.loading).then(|| send(FilesMsg::Up)),
            ),
            ui::icon_button(
                Icon::Restart,
                text::REFRESH.get(),
                (!self.files.loading).then(|| send(FilesMsg::Refresh)),
            ),
            ui::icon_button(
                Icon::Plus,
                text::NEW_FOLDER.get(),
                self.files.path.is_some().then(|| send(FilesMsg::NewFolder)),
            ),
            ui::icon_button(
                Icon::ArrowRight,
                text::CD.get(),
                self.files.path.is_some().then(|| send(FilesMsg::Cd)),
            ),
            space::horizontal(),
            ui::icon_button(Icon::Close, text::CLOSE.get(), Some(send(FilesMsg::Close))),
        ]
        .spacing(2.0)
        .align_y(Alignment::Center);
        let heading = column![
            row![
                ui::icon(Icon::Folder, metrics::ICON_SIZE, p.accent_text),
                ui::ellipsis(name)
                    .font(typography::ui_semibold())
                    .width(Length::Fill),
            ]
            .spacing(metrics::GAP_ICON)
            .align_y(Alignment::Center),
            ui::ellipsis(path)
                .font(typography::code())
                .size(typography::small_size())
                .color(p.text_secondary),
            tools,
        ]
        .spacing(metrics::GAP_TIGHT);
        let mut body = Column::new().spacing(metrics::GAP_TIGHT);
        if let Some(name) = &self.files.naming {
            body = body.push(
                column![
                    ui::text_field(text::NAME_HINT.get(), name, None)
                        .id(NAME_FIELD)
                        .on_input(|n| Message::Files(FilesMsg::Name(n)))
                        .on_submit(send(FilesMsg::MakeFolder)),
                    row![
                        space::horizontal(),
                        ui::secondary_button(text::CANCEL.get(), Some(send(FilesMsg::CancelName))),
                        ui::primary_button(text::CREATE.get(), Some(send(FilesMsg::MakeFolder))),
                    ]
                    .spacing(metrics::GAP_ICON),
                ]
                .spacing(metrics::GAP_ICON),
            );
        }
        let list: Element<'_, Message> = match &self.files.listing {
            None => container(ui::spinner(24.0)).center(Length::Fill).into(),
            Some(Err(error)) => container(
                column![
                    ui::warning(error_line(error)),
                    ui::secondary_button(text::RETRY.get(), Some(send(FilesMsg::Refresh))),
                ]
                .spacing(metrics::GAP_ROW)
                .align_x(Alignment::Center),
            )
            .center(Length::Fill)
            .padding(16.0)
            .into(),
            Some(Ok(listing)) if listing.entries.is_empty() => {
                container(ui::description(text::EMPTY.get()))
                    .center(Length::Fill)
                    .into()
            }
            Some(Ok(listing)) => {
                let mut rows = Column::new();
                for (n, entry) in listing.entries.iter().enumerate() {
                    let glyph = if entry.folder || entry.link {
                        Icon::Folder
                    } else {
                        Icon::Document
                    };
                    let size: Option<Element<'_, Message>> = (!entry.folder).then(|| {
                        ui::description(size_label(entry.size))
                            .size(typography::small_size())
                            .into()
                    });
                    let mut item = ui::list_item(
                        glyph,
                        &entry.name,
                        None,
                        size,
                        Some(send(FilesMsg::Open(n))),
                    );
                    if self.files.keys && self.files.chosen == Some(n) {
                        item = item
                            .status(iced::widget::button::Status::Hovered)
                            .focus_ring();
                    }
                    rows = rows.push(item);
                }
                sherlock_ui::scroll::scroll(rows)
                    .height(Length::Fill)
                    .into()
            }
        };
        body = body.push(list);
        let foot: Element<'_, Message> = if self.files.busy > 0 {
            row![ui::spinner(16.0), ui::description(text::SENDING.get())]
                .spacing(metrics::GAP_ICON)
                .align_y(Alignment::Center)
                .into()
        } else {
            match &self.files.said {
                Some(Ok(line)) => ui::description(line.clone()).into(),
                Some(Err(line)) => ui::warning(line.clone()),
                None => ui::description(match self.files.keys {
                    true => text::KEYS.get(),
                    false => text::DROP.get(),
                })
                .into(),
            }
        };
        // The same folder in Evidence, where files go both ways in two panes (lot T-24).
        let evidence = ui::secondary_button(
            text::EVIDENCE.get(),
            self.files.path.is_some().then(|| send(FilesMsg::Evidence)),
        );
        let content = column![
            body.height(Length::Fill),
            evidence,
            container(foot).padding([metrics::GAP_ICON, 0.0])
        ]
        .spacing(metrics::GAP_ICON);
        self.files_frame(heading.into(), content.into())
    }

    fn files_frame<'a>(
        &'a self,
        heading: Element<'a, Message>,
        content: Element<'a, Message>,
    ) -> Element<'a, Message> {
        let (vertical, horizontal) = look::SIDEBAR_PADDING;
        container(column![heading, content].spacing(metrics::GAP_ROW))
            .width(look::FILES_WIDTH)
            .height(Length::Fill)
            .padding([vertical, horizontal])
            .style(look::sidebar)
            .into()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_folder_is_given_to_evidence_as_its_server_s_address() {
        assert_eq!(evidence_address("nas", "/srv/www"), "sftp://nas/srv/www");
        assert_eq!(evidence_address("nas", "/"), "sftp://nas/");
        assert_eq!(
            evidence_address("vps", "/home/léa/mes notes #2?.txt%"),
            "sftp://vps/home/l%C3%A9a/mes%20notes%20%232%3F.txt%25"
        );
        // A path the server gave without its first slash still starts at the root.
        assert_eq!(evidence_address("pi", "srv"), "sftp://pi/srv");
    }

    #[test]
    fn sizes_are_said_in_french_units() {
        assert_eq!(size_label(812), "812\u{a0}o");
        assert_eq!(size_label(1_048_576), "1,0\u{a0}Mo");
        assert_eq!(size_label(23_400), "23,4\u{a0}ko");
        assert_eq!(size_label(5_000_000_000), "5,0\u{a0}Go");
    }

    #[test]
    fn the_downloads_are_where_user_dirs_says_else_in_the_home_folder() {
        let home = std::env::temp_dir().join(format!("inquiry-downloads-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&home);
        let config = home.join(".config");
        std::fs::create_dir_all(&config).unwrap();
        assert_eq!(downloads(&home, &config), home);
        std::fs::create_dir_all(home.join("Downloads")).unwrap();
        assert_eq!(downloads(&home, &config), home.join("Downloads"));
        std::fs::write(
            config.join("user-dirs.dirs"),
            "XDG_DOWNLOAD_DIR=\"$HOME/Fichiers recus\"\n",
        )
        .unwrap();
        assert_eq!(downloads(&home, &config), home.join("Fichiers recus"));
        // The home folder itself is no downloads folder.
        std::fs::write(
            config.join("user-dirs.dirs"),
            "XDG_DOWNLOAD_DIR=\"$HOME\"\n",
        )
        .unwrap();
        assert_eq!(downloads(&home, &config), home.join("Downloads"));
        let _ = std::fs::remove_dir_all(&home);
    }
}
