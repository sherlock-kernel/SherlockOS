//! The edges of each screen, `<config dir>/screen-edges.conf` (lot Q-323): how much of its
//! width and height a screen leaves black on each side, for a television or a projector that
//! crops the borders of the picture (overscan). Chosen with « Ajuster les bords » in Control
//! Room › Écrans, as Windows and AMD Software offer it; the compositor reads it every half second
//! and applies it at once. A screen not listed is left to the compositor, which adjusts a
//! television or a projector by itself.
//!
//! ```text
//! [screen]
//! make = NEC
//! model = NP-V302X
//! serial = 0
//! edges = 3
//! ```
//!
//! `edges` is a percentage of the width and of the height, on each side, from 0 to
//! [`MAX_EDGES`], by halves.

use std::{
    ffi::OsString,
    fmt::Write as _,
    fs, io,
    path::{Path, PathBuf},
};

pub use crate::displays::Identity;

/// Name of the file, in the desktop's configuration folder.
pub const FILE: &str = "screen-edges.conf";
/// The largest edge, in percent of the width and of the height on each side.
pub const MAX_EDGES: f64 = 10.0;
/// The most screens kept: the oldest go first.
pub const MAX_SCREENS: usize = 32;
/// The largest file read: anything longer is not ours.
pub const MAX_BYTES: u64 = 16 * 1024;

/// What can go wrong when reading the file.
#[derive(Debug, thiserror::Error)]
pub enum Error {
    #[error("cannot read {path}: {source}")]
    Read { path: PathBuf, source: io::Error },
    #[error("{path} is larger than {MAX_BYTES} bytes")]
    TooLarge { path: PathBuf },
    #[error("line {line}: {reason}")]
    Line { line: usize, reason: String },
}

/// The edges chosen for one screen.
#[derive(Debug, Clone, PartialEq)]
pub struct Screen {
    pub identity: Identity,
    /// Percent of the width and of the height, on each side.
    pub edges: f64,
}

/// Every screen whose edges were chosen, the most recently changed last.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct Config {
    pub screens: Vec<Screen>,
}

/// `value` as an edge: a number from 0 to `MAX_EDGES`, by halves.
pub fn edge(value: f64) -> Option<f64> {
    (value.is_finite() && (0.0..=MAX_EDGES).contains(&value)).then(|| (value * 2.0).round() / 2.0)
}

impl Config {
    /// The edges chosen for the screen `identity`, if they were.
    pub fn get(&self, identity: &Identity) -> Option<f64> {
        self.screens
            .iter()
            .find(|s| &s.identity == identity)
            .map(|s| s.edges)
    }

    /// Chooses `edges` for the screen `identity`, or leaves it to the compositor (`None`).
    pub fn set(&mut self, identity: &Identity, edges: Option<f64>) {
        self.screens.retain(|s| &s.identity != identity);
        if let Some(edges) = edges.and_then(edge) {
            self.screens.push(Screen {
                identity: identity.clone(),
                edges,
            });
        }
        let extra = self.screens.len().saturating_sub(MAX_SCREENS);
        self.screens.drain(..extra);
    }

    /// Reads `[screen]` groups of `key = value` lines; `#` starts a comment line. A line that
    /// cannot be read is listed and left aside; a group without a name or without edges too.
    pub fn parse_lenient(text: &str) -> (Self, Vec<Error>) {
        let mut config = Self::default();
        let mut problems = Vec::new();
        let mut current: Option<(Identity, Option<f64>)> = None;
        let finish = |config: &mut Self, group: Option<(Identity, Option<f64>)>| {
            if let Some((identity, Some(edges))) = group
                && !(identity.make.is_empty() && identity.model.is_empty())
            {
                config.set(&identity, Some(edges));
            }
        };
        for (number, line) in text.lines().enumerate() {
            let line = line.trim();
            if line == "[screen]" {
                finish(&mut config, current.take());
                current = Some((Identity::default(), None));
                continue;
            }
            if line.is_empty() || line.starts_with('#') {
                continue;
            }
            let taken = match (&mut current, line.split_once('=')) {
                (None, _) => Err("expected [screen] first".to_owned()),
                (_, None) => Err("expected key = value".to_owned()),
                (Some((identity, edges)), Some((key, value))) => {
                    let value = value.trim();
                    let named = Identity::new(value, value, value);
                    match key.trim() {
                        "make" => {
                            identity.make = named.make;
                            Ok(())
                        }
                        "model" => {
                            identity.model = named.model;
                            Ok(())
                        }
                        "serial" => {
                            identity.serial = named.serial;
                            Ok(())
                        }
                        "edges" => value
                            .parse()
                            .ok()
                            .and_then(edge)
                            .map(|e| *edges = Some(e))
                            .ok_or_else(|| {
                                format!("edges: expected 0 to {MAX_EDGES}, not {value:?}")
                            }),
                        other => Err(format!("unknown key {other:?}")),
                    }
                }
            };
            if let Err(reason) = taken {
                problems.push(Error::Line {
                    line: number + 1,
                    reason,
                });
            }
        }
        finish(&mut config, current);
        (config, problems)
    }

    /// Reads the file, what can be read of it. A missing file is no screen chosen.
    pub fn read(path: &Path) -> Result<(Self, Vec<Error>), Error> {
        let fail = |source| Error::Read {
            path: path.into(),
            source,
        };
        match fs::metadata(path) {
            Ok(meta) if meta.len() > MAX_BYTES => {
                return Err(Error::TooLarge { path: path.into() });
            }
            Err(err) if err.kind() == io::ErrorKind::NotFound => {
                return Ok((Self::default(), Vec::new()));
            }
            Err(err) => return Err(fail(err)),
            Ok(_) => {}
        }
        let text = mime_apps::read_bounded(path, MAX_BYTES).map_err(fail)?;
        Ok(Self::parse_lenient(&text))
    }

    /// The whole file.
    pub fn to_text(&self) -> String {
        let mut text = String::from(
            "# The edges of each screen, from Control Room › Écrans › « Ajuster les bords ».\n",
        );
        for s in &self.screens {
            let _ = write!(
                text,
                "\n[screen]\nmake = {}\nmodel = {}\nserial = {}\nedges = {}\n",
                s.identity.make, s.identity.model, s.identity.serial, s.edges
            );
        }
        text
    }

    /// Writes the whole file, atomically.
    pub fn save(&self, path: &Path) -> io::Result<()> {
        if let Some(dir) = path.parent() {
            fs::create_dir_all(dir)?;
        }
        mime_apps::write_atomically(path, &self.to_text())
    }
}

/// `<config dir>/screen-edges.conf`.
pub fn config_file(var: impl Fn(&str) -> Option<OsString>) -> Option<PathBuf> {
    crate::config_dir(var).map(|dir| dir.join(FILE))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn projector() -> Identity {
        Identity::new("NEC", "NP-V302X", "0")
    }

    #[test]
    fn what_is_written_reads_back() {
        let mut config = Config::default();
        config.set(&projector(), Some(3.0));
        config.set(&Identity::new("SAM", "TV", ""), Some(0.0));
        let (read, problems) = Config::parse_lenient(&config.to_text());
        assert!(problems.is_empty(), "{problems:?}");
        assert_eq!(read, config);
        assert_eq!(read.get(&projector()), Some(3.0));
        // Back to automatic: not listed any more.
        config.set(&projector(), None);
        assert_eq!(config.get(&projector()), None);
    }

    #[test]
    fn edges_are_bounded_and_by_halves() {
        assert_eq!(edge(2.3), Some(2.5));
        assert_eq!(edge(-1.0), None);
        assert_eq!(edge(11.0), None);
        assert_eq!(edge(f64::NAN), None);
        let text = "[screen]\nmake = A\nmodel = B\nedges = 40\n[screen]\nmake = C\nedges = 1\n\
                    colour = red\n[screen]\nedges = 2\n";
        let (config, problems) = Config::parse_lenient(text);
        assert_eq!(problems.len(), 2, "{problems:?}");
        // The first has no valid edges, the last no name: only the second.
        assert_eq!(config.screens.len(), 1);
        assert_eq!(config.screens[0].identity.make, "C");
    }

    #[test]
    fn a_missing_file_is_nothing_chosen_and_a_huge_one_is_refused() {
        let dir = std::env::temp_dir().join(format!("screen-edges-{}", std::process::id()));
        fs::create_dir_all(&dir).unwrap();
        let (config, _) = Config::read(&dir.join("none.conf")).unwrap();
        assert!(config.screens.is_empty());
        let huge = dir.join("huge.conf");
        fs::write(&huge, "#".repeat(MAX_BYTES as usize + 1)).unwrap();
        assert!(matches!(Config::read(&huge), Err(Error::TooLarge { .. })));
        let mut config = Config::default();
        config.set(&projector(), Some(4.5));
        let path = dir.join("sub").join(FILE);
        config.save(&path).unwrap();
        assert_eq!(Config::read(&path).unwrap().0, config);
        fs::remove_dir_all(&dir).unwrap();
    }
}
