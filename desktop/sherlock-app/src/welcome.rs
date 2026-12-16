//! The welcome's suggestions (lot SH-03): four requests to start from, tied to the machine
//! where they can be: the free space of the home folder on « Libère de la place », the Wi-Fi's
//! question only when there is a wireless card. Read once when the window opens, never again.

use std::path::Path;

use sherlock_ui::icon::Icon;
use sherlock_ui::sherlock_app::text as t;

/// What the welcome knows of the machine.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct Machine {
    /// Bytes free for the user on the home folder's file system.
    pub free: Option<u64>,
    /// A wireless network card is there.
    pub wifi: bool,
}

impl Machine {
    /// The machine as it is now: `home`'s file system, the cards of `/sys/class/net`.
    pub fn read(home: Option<&Path>) -> Self {
        Self {
            free: home.and_then(free_space),
            wifi: std::fs::read_dir("/sys/class/net")
                .into_iter()
                .flatten()
                .flatten()
                .any(|card| card.path().join("wireless").exists()),
        }
    }
}

/// The bytes free for the user on `path`'s file system.
fn free_space(path: &Path) -> Option<u64> {
    use std::os::unix::ffi::OsStrExt as _;
    let path = std::ffi::CString::new(path.as_os_str().as_bytes()).ok()?;
    let mut stat = std::mem::MaybeUninit::<libc::statvfs>::uninit();
    // SAFETY: `path` ends in a zero, `stat` is written whole by a call that succeeds.
    let stat = unsafe {
        if libc::statvfs(path.as_ptr(), stat.as_mut_ptr()) != 0 {
            return None;
        }
        stat.assume_init()
    };
    Some(stat.f_bavail.saturating_mul(stat.f_frsize))
}

/// A request to start from: its icon, its words, the line under them, and what it writes in
/// the field.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Suggestion {
    pub icon: Icon,
    pub title: String,
    pub line: String,
    pub request: String,
}

/// The four suggestions for `machine`, in order.
pub fn suggestions(machine: Machine) -> [Suggestion; 4] {
    let space_line = match machine.free {
        Some(free) => t::suggestion_free(&sherlock_ui::texts::size(free)),
        None => t::SUGGESTION_SPACE_LINE.get().to_owned(),
    };
    let (network, network_line, network_icon) = match machine.wifi {
        true => (t::SUGGESTION_WIFI, t::SUGGESTION_WIFI_LINE, Icon::Network),
        false => (t::SUGGESTION_SLOW, t::SUGGESTION_SLOW_LINE, Icon::Gauge),
    };
    let one = |icon, title: sherlock_ui::i18n::Tr, line: String, request: &str| Suggestion {
        icon,
        title: title.get().to_owned(),
        line,
        request: request.to_owned(),
    };
    [
        one(
            Icon::Drive,
            t::SUGGESTION_SPACE,
            space_line,
            t::SUGGESTION_SPACE_REQUEST.get(),
        ),
        one(
            network_icon,
            network,
            network_line.get().to_owned(),
            network.get(),
        ),
        one(
            Icon::Package,
            t::SUGGESTION_INSTALL,
            t::SUGGESTION_INSTALL_LINE.get().to_owned(),
            t::SUGGESTION_INSTALL_REQUEST.get(),
        ),
        one(
            Icon::Warning,
            t::SUGGESTION_ERROR,
            t::SUGGESTION_ERROR_LINE.get().to_owned(),
            t::SUGGESTION_ERROR_REQUEST.get(),
        ),
    ]
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_suggestions_follow_the_machine() {
        sherlock_ui::i18n::init();
        let with = suggestions(Machine {
            free: Some(12_400_000_000),
            wifi: true,
        });
        assert_eq!(with[0].line, "12,4 Go libres dans ton dossier personnel");
        assert_eq!(with[1].title, "Pourquoi mon Wi-Fi est lent\u{a0}?");
        let without = suggestions(Machine::default());
        assert_eq!(
            without[1].title,
            "Pourquoi mon ordinateur est-il lent\u{a0}?"
        );
        assert_eq!(without[0].line, "Trouve ce qui prend de la place");
        assert_eq!(without[2].request, "Installe ");
    }
}
