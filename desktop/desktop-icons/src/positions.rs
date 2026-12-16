//! The places of the icons, kept between sessions (lot DK-01):
//! `$XDG_STATE_HOME/sherlockos/desktop-icons`, one set of places per shape of the grid (its
//! columns and rows), as Windows keeps one per resolution. A grid never seen takes the places
//! of the last one used, brought inside. The order chosen with « Ranger par » is kept with them,
//! until an icon is moved by hand.
//!
//! Its fields are separated by tabs, ⇥ here:
//!
//! ```text
//! # The places of the desktop's icons.
//! arranged = name
//! 17x8 ⇥ 0 ⇥ 0 ⇥ Notes.txt
//! 17x8 ⇥ 0 ⇥ 1 ⇥ Photo%09de%20vacances.jpg
//! ```
//!
//! A name is written with `%` before the bytes that would break its line (`%`, a tab, a line
//! break, a carriage return), so that any file name reads back, even one that is not UTF-8.

use std::collections::BTreeMap;
use std::ffi::{OsStr, OsString};
use std::os::unix::ffi::OsStrExt;
use std::path::PathBuf;

use crate::grid::{Grid, Slot};
use crate::items::Arrange;

/// Name of the file, in the desktop's state folder.
pub const FILE: &str = "desktop-icons";
/// Largest file read: about 30 000 places.
pub const MAX_SIZE: u64 = 2 << 20;
/// Shapes of grid kept: the oldest goes first.
pub const SHAPES: usize = 8;

/// The key of a grid's shape: `<columns>x<rows>`.
pub fn shape(grid: &Grid) -> String {
    format!("{}x{}", grid.cols, grid.rows)
}

/// The places kept.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Positions {
    /// The order chosen with « Ranger par », kept while no icon is moved by hand.
    pub arranged: Option<Arrange>,
    /// The places of each shape, by name; the shapes in the order they were last used.
    shapes: Vec<(String, BTreeMap<Vec<u8>, Slot>)>,
}

impl Positions {
    /// Reads the file's text; a line that cannot be read is left out.
    pub fn parse(text: &[u8]) -> Self {
        let mut positions = Self::default();
        for line in text.split(|&b| b == b'\n') {
            if line.starts_with(b"#") || line.iter().all(u8::is_ascii_whitespace) {
                continue;
            }
            if let Some(value) = line.strip_prefix(b"arranged = ") {
                positions.arranged = std::str::from_utf8(value).ok().and_then(Arrange::parse);
                continue;
            }
            let mut fields = line.splitn(4, |&b| b == b'\t');
            let (Some(shape), Some(col), Some(row), Some(name)) =
                (fields.next(), fields.next(), fields.next(), fields.next())
            else {
                continue;
            };
            let number = |v: &[u8]| std::str::from_utf8(v).ok()?.parse::<u16>().ok();
            let (Ok(shape), Some(col), Some(row)) =
                (std::str::from_utf8(shape), number(col), number(row))
            else {
                continue;
            };
            let Some(name) = unescape(name) else { continue };
            positions.shape_mut(shape).insert(name, Slot::new(col, row));
        }
        positions
    }

    /// The file's text.
    pub fn write(&self) -> Vec<u8> {
        let mut out = b"# The places of the desktop's icons (docs/desktop.md).\n".to_vec();
        if let Some(arranged) = self.arranged {
            out.extend_from_slice(format!("arranged = {}\n", arranged.word()).as_bytes());
        }
        for (shape, places) in &self.shapes {
            for (name, slot) in places {
                out.extend_from_slice(format!("{shape}\t{}\t{}\t", slot.col, slot.row).as_bytes());
                out.extend_from_slice(&escape(name));
                out.push(b'\n');
            }
        }
        out
    }

    fn shape_mut(&mut self, shape: &str) -> &mut BTreeMap<Vec<u8>, Slot> {
        let at = match self.shapes.iter().position(|(s, _)| s == shape) {
            Some(at) => at,
            None => {
                self.shapes.push((shape.to_owned(), BTreeMap::new()));
                self.shapes.len() - 1
            }
        };
        &mut self.shapes[at].1
    }

    /// The place kept for `name` on a grid of `shape`: on that shape when it was seen, else on
    /// the last one used.
    pub fn kept(&self, shape: &str, name: &OsStr) -> Option<Slot> {
        let places = self
            .shapes
            .iter()
            .find(|(s, _)| s == shape)
            .or_else(|| self.shapes.last())?;
        places.1.get(name.as_bytes()).copied()
    }

    /// Whether anything was kept for `shape` or another one.
    pub fn is_empty(&self) -> bool {
        self.shapes.iter().all(|(_, places)| places.is_empty())
    }

    /// The places of every item on a grid of `shape`, which becomes the last one used.
    pub fn set<'a>(&mut self, shape: &str, places: impl IntoIterator<Item = (&'a OsStr, Slot)>) {
        self.shapes.retain(|(s, _)| s != shape);
        let places = places
            .into_iter()
            .map(|(name, slot)| (name.as_bytes().to_vec(), slot))
            .collect();
        self.shapes.push((shape.to_owned(), places));
        if self.shapes.len() > SHAPES {
            self.shapes.remove(0);
        }
    }

    /// The place of `name` on a grid of `shape`, the others kept: a new item where the menu
    /// that made it was opened (lot DK-02).
    pub fn put(&mut self, shape: &str, name: &OsStr, slot: Slot) {
        self.shape_mut(shape).insert(name.as_bytes().to_vec(), slot);
    }

    /// `from` renamed `to`: it keeps its places.
    pub fn rename(&mut self, from: &OsStr, to: &OsStr) {
        for (_, places) in &mut self.shapes {
            if let Some(slot) = places.remove(from.as_bytes()) {
                places.insert(to.as_bytes().to_vec(), slot);
            }
        }
    }
}

fn escape(name: &[u8]) -> Vec<u8> {
    let mut out = Vec::with_capacity(name.len());
    for &b in name {
        match b {
            b'%' | b'\t' | b'\n' | b'\r' => out.extend_from_slice(format!("%{b:02X}").as_bytes()),
            b => out.push(b),
        }
    }
    out
}

fn unescape(text: &[u8]) -> Option<Vec<u8>> {
    let mut out = Vec::with_capacity(text.len());
    let mut bytes = text.iter();
    while let Some(&b) = bytes.next() {
        if b == b'%' {
            let high = (*bytes.next()? as char).to_digit(16)?;
            let low = (*bytes.next()? as char).to_digit(16)?;
            out.push((high * 16 + low) as u8);
        } else {
            out.push(b);
        }
    }
    (!out.is_empty()).then_some(out)
}

/// `$XDG_STATE_HOME/sherlockos/desktop-icons`.
pub fn file(var: impl Fn(&str) -> Option<OsString>) -> Option<PathBuf> {
    desktop_config::session::state_dir(var).map(|dir| dir.join(FILE))
}

/// Reads the file; nothing kept when it is missing or cannot be read.
pub fn read(path: &std::path::Path) -> Positions {
    match evidence::ops::read_small(path, MAX_SIZE) {
        Ok(bytes) => Positions::parse(&bytes),
        Err(_) => Positions::default(),
    }
}

/// Writes the file at once, atomically, its folder made if needed.
pub fn save(path: &std::path::Path, positions: &Positions) -> std::io::Result<()> {
    if let Some(dir) = path.parent() {
        std::fs::create_dir_all(dir)?;
    }
    mime_apps::file::write_bytes_atomically(path, &positions.write(), Some(0o600))
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::os::unix::ffi::OsStringExt;

    #[test]
    fn places_read_back_whatever_the_name() {
        let mut positions = Positions {
            arranged: Some(Arrange::Kind),
            ..Positions::default()
        };
        let odd = OsString::from_vec(b"a\tb\nc%d\xff".to_vec());
        positions.set(
            "4x3",
            [
                (odd.as_os_str(), Slot::new(1, 2)),
                (OsStr::new("x"), Slot::new(0, 0)),
            ],
        );
        let text = positions.write();
        let read = Positions::parse(&text);
        assert_eq!(read, positions);
        assert_eq!(read.kept("4x3", &odd), Some(Slot::new(1, 2)));
        assert_eq!(read.arranged, Some(Arrange::Kind));
    }

    #[test]
    fn a_new_shape_takes_the_last_one_used() {
        let mut positions = Positions::default();
        positions.set("4x3", [(OsStr::new("a"), Slot::new(3, 0))]);
        positions.set("8x6", [(OsStr::new("a"), Slot::new(7, 5))]);
        assert_eq!(
            positions.kept("4x3", OsStr::new("a")),
            Some(Slot::new(3, 0))
        );
        assert_eq!(
            positions.kept("2x2", OsStr::new("a")),
            Some(Slot::new(7, 5))
        );
        positions.rename(OsStr::new("a"), OsStr::new("b"));
        assert_eq!(
            positions.kept("4x3", OsStr::new("b")),
            Some(Slot::new(3, 0))
        );
        assert_eq!(positions.kept("4x3", OsStr::new("a")), None);
        for i in 0..20 {
            positions.set(&format!("{i}x1"), []);
        }
        assert_eq!(positions.shapes.len(), SHAPES);
    }

    #[test]
    fn broken_lines_are_left_out() {
        let read = Positions::parse(
            b"# c\narranged = nope\n1x1\t0\n1x1\tz\t0\ta\n1x1\t0\t0\t%G1\n1x1\t0\t0\tok\n",
        );
        assert_eq!(read.arranged, None);
        assert_eq!(read.kept("1x1", OsStr::new("ok")), Some(Slot::new(0, 0)));
        assert_eq!(read.shapes[0].1.len(), 1);
    }

    #[test]
    fn the_file_follows_xdg() {
        let var = |key: &str| (key == "XDG_STATE_HOME").then(|| "/st".into());
        assert_eq!(
            file(var),
            Some(PathBuf::from("/st/sherlockos/desktop-icons"))
        );
    }
}
