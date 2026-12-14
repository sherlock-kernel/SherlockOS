//! What « Découvrir » shows above the categories (lot ST-06b): the applications SherlockOS puts
//! forward (`distro/store/featured.conf`, in the package at
//! `/usr/share/sherlockos/store/featured.conf`), the modules of ADR 0060 as
//! `sherlockos-update module list` says them, and the catalog's latest releases (`Shelf::recent`).
//! No statistics: AppStream has no popularity, and ADR 0065 keeps the store from counting.

use std::io::Read;
use std::path::Path;
use std::time::Duration;

use sherlock_ui::modules::Module;

use crate::system::{self, Paths};

/// Most ids read from the list, and its most bytes.
pub const MOST_FEATURED: usize = 24;
const MOST_BYTES: u64 = 16 * 1024;
const TIMEOUT: Duration = Duration::from_secs(10);

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Discover {
    /// The ids of `featured.conf`, in its order.
    pub featured: Vec<String>,
    /// Each module and whether it is installed; none when `sherlockos-update` did not answer.
    pub modules: Option<Vec<(Module, bool)>>,
}

/// One id per line, `#` comments and blank lines left out; ids of AppStream only.
pub fn parse_featured(text: &str) -> Vec<String> {
    let mut ids: Vec<String> = Vec::new();
    for line in text.lines() {
        let id = line.split('#').next().unwrap_or("").trim();
        let valid = !id.is_empty()
            && id.len() <= 255
            && !id.contains("..")
            && id
                .chars()
                .all(|c| c.is_ascii_alphanumeric() || matches!(c, '.' | '_' | '-'));
        if valid && !ids.iter().any(|known| known == id) {
            ids.push(id.to_owned());
        }
        if ids.len() == MOST_FEATURED {
            break;
        }
    }
    ids
}

/// `<id> installed|absent [option-of=<id>]` per line, as Control Room reads it; the modules this
/// store does not know are left out, and the options (WPS Office: Control Room offers it with
/// its module).
pub fn parse_modules(text: &str) -> Vec<(Module, bool)> {
    let mut found: Vec<(Module, bool)> = text
        .lines()
        .take(64)
        .filter_map(|line| {
            let mut words = line.split_whitespace();
            let module = Module::from_id(words.next()?)?;
            let installed = match words.next()? {
                "installed" => true,
                "absent" => false,
                _ => return None,
            };
            module.parent().is_none().then_some((module, installed))
        })
        .collect();
    found.sort();
    found.dedup_by_key(|(m, _)| *m);
    found
}

fn read_featured(path: &Path) -> Vec<String> {
    let mut text = String::new();
    let read = std::fs::File::open(path).and_then(|f| f.take(MOST_BYTES).read_to_string(&mut text));
    match read {
        Ok(_) => parse_featured(&text),
        Err(error) => {
            tracing::info!(%error, path = %path.display(), "no applications put forward");
            Vec::new()
        }
    }
}

/// Reads the list and asks `sherlockos-update`. Blocking: a task runs it.
pub fn read(paths: &Paths) -> Discover {
    let modules = system::run(&paths.update, &["module", "list"], TIMEOUT, MOST_BYTES)
        .filter(|said| said.success)
        .map(|said| parse_modules(&said.stdout));
    Discover {
        featured: read_featured(&paths.featured),
        modules,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_list_and_the_modules_as_written() {
        assert_eq!(
            parse_featured(
                "# Put forward\norg.gimp.GIMP\n\n../etc\nnot an id!\norg.gimp.GIMP\ncom.spotify.Client # proprietary\n"
            ),
            ["org.gimp.GIMP", "com.spotify.Client"]
        );
        let many: String = (0..40).map(|i| format!("org.example.App{i}\n")).collect();
        assert_eq!(parse_featured(&many).len(), MOST_FEATURED);
        assert_eq!(
            parse_modules(
                "office installed\noffice-wps absent option-of=office\ngaming absent\nunknown installed\ncreation broken\n"
            ),
            [(Module::Office, true), (Module::Gaming, false)]
        );
    }
}
