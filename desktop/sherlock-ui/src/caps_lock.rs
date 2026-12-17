//! « Verr. Maj activé » under a password field (lot D-80d): the login screen, the lock screen,
//! the access sheet and the Wi-Fi password of the bar show it while Caps Lock is on, as macOS
//! does.
//!
//! iced does not say whether Caps Lock is on: its modifiers are Shift, Ctrl, Alt and the logo
//! key only. The compositor, which keeps the locks of the seat for every keyboard, writes them
//! into `$XDG_RUNTIME_DIR/sherlockos-lock-keys` each time they change, before the key reaches
//! the window (lot D-80a): one line per lock that is on, `caps` or `num`, nothing when none is.
//! A program reads it when its field shows and at each key; the file is a few bytes on a
//! `tmpfs`. Without it (another compositor, the tests) Caps Lock reads as off.

use std::ffi::OsString;
use std::path::{Path, PathBuf};

use crate::i18n::Tr;

/// What the line under the field says.
pub const ON: Tr = Tr("common-caps-lock-on");

/// The file the compositor keeps, in the runtime folder.
pub const FILE: &str = "sherlockos-lock-keys";

/// Its largest size read.
const MAX_BYTES: u64 = 64;

/// The locks that are on.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct Locks {
    pub caps: bool,
    pub num: bool,
}

impl Locks {
    /// The file's text: a line per lock that is on.
    pub fn to_text(self) -> String {
        let mut text = String::new();
        if self.caps {
            text.push_str("caps\n");
        }
        if self.num {
            text.push_str("num\n");
        }
        text
    }

    /// Reads the file's text; an unknown line is left aside.
    pub fn parse(text: &str) -> Self {
        let mut locks = Self::default();
        for line in text.lines() {
            match line.trim() {
                "caps" => locks.caps = true,
                "num" => locks.num = true,
                _ => {}
            }
        }
        locks
    }
}

/// `$XDG_RUNTIME_DIR/sherlockos-lock-keys`; `None` without an absolute runtime folder.
pub fn file(var: impl Fn(&str) -> Option<OsString>) -> Option<PathBuf> {
    var("XDG_RUNTIME_DIR")
        .map(PathBuf::from)
        .filter(|dir| dir.is_absolute())
        .map(|dir| dir.join(FILE))
}

/// The locks the file at `path` says; none when it cannot be read.
pub fn read(path: &Path) -> Locks {
    use std::io::Read as _;
    let mut text = String::new();
    let read =
        std::fs::File::open(path).and_then(|file| file.take(MAX_BYTES).read_to_string(&mut text));
    match read {
        Ok(_) => Locks::parse(&text),
        Err(_) => Locks::default(),
    }
}

/// Whether Caps Lock is on, as a program follows it: read from the compositor's file again when
/// asked (`refresh`), at each key and when its field shows.
#[derive(Debug, Clone, Default)]
pub struct CapsLock {
    file: Option<PathBuf>,
    on: bool,
}

impl CapsLock {
    /// Followed in the session's runtime folder.
    pub fn session() -> Self {
        Self::at(file(|key| std::env::var_os(key)))
    }

    /// Followed in `file`; never on without one.
    pub fn at(file: Option<PathBuf>) -> Self {
        let mut caps = Self { file, on: false };
        caps.refresh();
        caps
    }

    /// Reads the file again; `true` when Caps Lock changed.
    pub fn refresh(&mut self) -> bool {
        let on = self.file.as_deref().is_some_and(|path| read(path).caps);
        std::mem::replace(&mut self.on, on) != on
    }

    pub fn on(&self) -> bool {
        self.on
    }
}

/// The line under a password field: the glyph of Caps Lock and « Verr. Maj activé », at `size`
/// (the size of the line of each program's hints), in `tint`.
#[cfg(feature = "iced")]
pub fn hint<'a, Message: 'a>(
    size: f32,
    tint: impl Into<crate::color::Color>,
) -> iced::Element<'a, Message> {
    use crate::{component, icon::Icon, typography};
    use iced::{Alignment, widget::row, widget::text};
    let tint = tint.into();
    row![
        component::icon(Icon::CapsLock, size, tint),
        text(ON.get())
            .font(typography::ui())
            .size(size)
            .color(iced::Color::from(tint)),
    ]
    .spacing((size * 0.4).round())
    .align_y(Alignment::Center)
    .into()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_file_lists_the_locks_that_are_on() {
        let both = Locks {
            caps: true,
            num: true,
        };
        assert_eq!(both.to_text(), "caps\nnum\n");
        assert_eq!(Locks::parse(&both.to_text()), both);
        assert_eq!(Locks::default().to_text(), "");
        assert_eq!(
            Locks::parse("num\nscroll\n"),
            Locks {
                caps: false,
                num: true
            }
        );
        let env = |key: &str| (key == "XDG_RUNTIME_DIR").then(|| OsString::from("/run/user/1000"));
        assert_eq!(
            file(env),
            Some(PathBuf::from("/run/user/1000/sherlockos-lock-keys"))
        );
        assert_eq!(file(|_| Some(OsString::from("rel"))), None);
    }

    #[test]
    fn caps_lock_follows_the_file_and_is_off_without_it() {
        let dir = std::env::temp_dir().join(format!("caps-lock-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let path = dir.join(FILE);
        std::fs::write(&path, "num\n").unwrap();
        let mut caps = CapsLock::at(Some(path.clone()));
        assert!(!caps.on());
        std::fs::write(&path, "caps\nnum\n").unwrap();
        assert!(caps.refresh() && caps.on());
        assert!(!caps.refresh(), "no change, nothing to redraw");
        std::fs::remove_file(&path).unwrap();
        assert!(caps.refresh() && !caps.on(), "the file gone: off");
        assert!(!CapsLock::at(None).on());
        let _ = std::fs::remove_dir_all(&dir);
    }
}
