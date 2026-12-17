//! The places of the icons, kept between sessions (lot DK-01):
//! `$XDG_STATE_HOME/sherlockos/desktop-icons`, one set of places per shape of the grid (its
//! columns and rows), as Windows keeps one per resolution. A grid never seen takes the places
//! of the last one used, brought inside. The order chosen with « Ranger par » is a setting,
//! in `desktop.conf` (lot DK-04).
//!
//! Its fields are separated by tabs, ⇥ here:
//!
//! ```text
//! # The places of the desktop's icons.
//! version ⇥ 2
//! 17x8 ⇥ 0 ⇥ 0 ⇥ Notes.txt
//! 17x8 ⇥ 0 ⇥ 1 ⇥ Photo%09de%20vacances.jpg
//! 17x8 ⇥ 2.35 ⇥ 0.8 ⇥ Plan.pdf
//! 17x8 ⇥ 0 ⇥ 2 ⇥ /home
//! ```
//!
//! A place is a column and a row, counted in cells from the top left corner; off the grid
//! (« Aligner sur la grille » off, lot DK-04) it falls between cells, in fractions of a cell.
//!
//! Version 2 (lot Q-318) counts the columns from the left. A file without the `version` line
//! was written by the grid of DK-01, counted from the right, which wrote the place of every
//! item and not only of those moved by hand: read as it is, it would keep the trash and the
//! files never moved against the right edge. Its places are left, and the items fill the grid
//! from the top left once; from then on every place is kept again.
//! A name is written with `%` before the bytes that would break its line (`%`, a tab, a line
//! break, a carriage return), so that any file name reads back, even one that is not UTF-8. The
//! places shown beside the files (the home folder, the trash, the disks, the servers) have a
//! key that starts with `/`, which no file name can.

use std::collections::BTreeMap;
use std::ffi::{OsStr, OsString};
use std::os::unix::ffi::OsStrExt;
use std::path::PathBuf;

use crate::grid::{Grid, Slot};

/// Name of the file, in the desktop's state folder.
pub const FILE: &str = "desktop-icons";
/// Largest file read: about 30 000 places.
pub const MAX_SIZE: u64 = 2 << 20;
/// Shapes of grid kept: the oldest goes first.
pub const SHAPES: usize = 8;
/// The version of the file: its line `version ⇥ 2`. Without it, the columns of the places
/// were counted from the right (DK-01).
pub const VERSION: &str = "2";

/// The key of a grid's shape: `<columns>x<rows>`.
pub fn shape(grid: &Grid) -> String {
    format!("{}x{}", grid.cols, grid.rows)
}

/// Where an icon lies: its column, counted from the left edge, and its row, in cells. On a
/// cell when the icons snap to the grid; anywhere between otherwise.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Spot {
    pub col: f32,
    pub row: f32,
}

impl Spot {
    pub fn new(col: f32, row: f32) -> Self {
        Self { col, row }
    }

    /// The cell nearest to it.
    pub fn slot(self) -> Slot {
        let cell = |v: f32| v.round().clamp(0.0, f32::from(u16::MAX)) as u16;
        Slot::new(cell(self.col), cell(self.row))
    }

    /// How far it lies from `slot`, in cells.
    pub fn from_slot(self, slot: Slot) -> (f32, f32) {
        (
            self.col - f32::from(slot.col),
            self.row - f32::from(slot.row),
        )
    }

    /// `slot` moved by `shift` cells.
    pub fn at(slot: Slot, (dc, dr): (f32, f32)) -> Self {
        Self::new(f32::from(slot.col) + dc, f32::from(slot.row) + dr)
    }

    /// A place that can be kept: two numbers, not too far.
    fn valid(self) -> bool {
        let ok = |v: f32| v.is_finite() && (0.0..=f32::from(u16::MAX)).contains(&v);
        ok(self.col) && ok(self.row)
    }
}

impl From<Slot> for Spot {
    fn from(slot: Slot) -> Self {
        Self::at(slot, (0.0, 0.0))
    }
}

/// A number of a place: whole on a cell, two decimals between them.
fn number(v: f32) -> String {
    if v.fract() == 0.0 {
        format!("{v}")
    } else {
        let text = format!("{v:.2}");
        text.trim_end_matches('0').trim_end_matches('.').to_owned()
    }
}

/// The places kept.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Positions {
    /// The places of each shape, by name; the shapes in the order they were last used.
    shapes: Vec<(String, BTreeMap<Vec<u8>, Spot>)>,
}

impl Positions {
    /// Reads the file's text; a line that cannot be read is left out, and so is a file of the
    /// version before (`VERSION`).
    pub fn parse(text: &[u8]) -> Self {
        let mut positions = Self::default();
        let version = format!("version\t{VERSION}");
        let current = text
            .split(|&b| b == b'\n')
            .any(|line| line.trim_ascii() == version.as_bytes());
        if !current {
            return positions;
        }
        for line in text.split(|&b| b == b'\n') {
            if line.starts_with(b"#") || line.iter().all(u8::is_ascii_whitespace) {
                continue;
            }
            let mut fields = line.splitn(4, |&b| b == b'\t');
            let (Some(shape), Some(col), Some(row), Some(name)) =
                (fields.next(), fields.next(), fields.next(), fields.next())
            else {
                continue;
            };
            let number = |v: &[u8]| std::str::from_utf8(v).ok()?.parse::<f32>().ok();
            let (Ok(shape), Some(col), Some(row)) =
                (std::str::from_utf8(shape), number(col), number(row))
            else {
                continue;
            };
            let Some(name) = unescape(name) else { continue };
            let spot = Spot::new(col, row);
            if spot.valid() {
                positions.shape_mut(shape).insert(name, spot);
            }
        }
        positions
    }

    /// The file's text.
    pub fn write(&self) -> Vec<u8> {
        let mut out = b"# The places of the desktop's icons (docs/desktop.md).\n".to_vec();
        out.extend_from_slice(format!("version\t{VERSION}\n").as_bytes());
        for (shape, places) in &self.shapes {
            for (name, spot) in places {
                let (col, row) = (number(spot.col), number(spot.row));
                out.extend_from_slice(format!("{shape}\t{col}\t{row}\t").as_bytes());
                out.extend_from_slice(&escape(name));
                out.push(b'\n');
            }
        }
        out
    }

    fn shape_mut(&mut self, shape: &str) -> &mut BTreeMap<Vec<u8>, Spot> {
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
    pub fn kept(&self, shape: &str, name: &OsStr) -> Option<Spot> {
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
    pub fn set<'a>(&mut self, shape: &str, places: impl IntoIterator<Item = (&'a OsStr, Spot)>) {
        self.shapes.retain(|(s, _)| s != shape);
        let places = places
            .into_iter()
            .map(|(name, spot)| (name.as_bytes().to_vec(), spot))
            .collect();
        self.shapes.push((shape.to_owned(), places));
        if self.shapes.len() > SHAPES {
            self.shapes.remove(0);
        }
    }

    /// The place of `name` on a grid of `shape`, the others kept: a new item where the menu
    /// that made it was opened (lot DK-02).
    pub fn put(&mut self, shape: &str, name: &OsStr, slot: Slot) {
        self.shape_mut(shape)
            .insert(name.as_bytes().to_vec(), Spot::from(slot));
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
        let mut positions = Positions::default();
        let odd = OsString::from_vec(b"a\tb\nc%d\xff".to_vec());
        positions.set(
            "4x3",
            [
                (odd.as_os_str(), Spot::new(1.0, 2.0)),
                (OsStr::new("x"), Spot::new(0.0, 0.0)),
                (OsStr::new("/home"), Spot::new(2.25, 0.5)),
            ],
        );
        let text = positions.write();
        assert!(
            String::from_utf8_lossy(&text).contains("4x3\t2.25\t0.5\t/home\n"),
            "places between cells in fractions"
        );
        let read = Positions::parse(&text);
        assert_eq!(read, positions);
        assert_eq!(read.kept("4x3", &odd), Some(Spot::new(1.0, 2.0)));
        assert_eq!(Spot::new(2.25, 0.5).slot(), Slot::new(2, 1));
        assert_eq!(Spot::new(2.25, 0.4).from_slot(Slot::new(2, 0)), (0.25, 0.4));
    }

    #[test]
    fn a_new_shape_takes_the_last_one_used() {
        let mut positions = Positions::default();
        positions.set("4x3", [(OsStr::new("a"), Spot::new(3.0, 0.0))]);
        positions.set("8x6", [(OsStr::new("a"), Spot::new(7.0, 5.0))]);
        assert_eq!(
            positions.kept("4x3", OsStr::new("a")),
            Some(Spot::new(3.0, 0.0))
        );
        assert_eq!(
            positions.kept("2x2", OsStr::new("a")),
            Some(Spot::new(7.0, 5.0))
        );
        positions.rename(OsStr::new("a"), OsStr::new("b"));
        assert_eq!(
            positions.kept("4x3", OsStr::new("b")),
            Some(Spot::new(3.0, 0.0))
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
            b"# c\nversion\t2\narranged = nope\n1x1\t0\n1x1\tz\t0\ta\n1x1\t0\t0\t%G1\n1x1\t-1\t0\tneg\n1x1\tNaN\t0\tnan\n1x1\t0\t0\tok\n",
        );
        assert_eq!(
            read.kept("1x1", OsStr::new("ok")),
            Some(Spot::new(0.0, 0.0))
        );
        assert_eq!(read.shapes[0].1.len(), 1);
    }

    /// The file of DK-01 counted the columns from the right and kept every item's place, the
    /// trash's and the files' never moved included: its places are left once (lot Q-318).
    #[test]
    fn places_counted_from_the_right_are_left_once() {
        let old = b"# The places of the desktop's icons (docs/desktop.md).\n\
                    17x7\t16\t0\t/home\n17x7\t0\t1\t/trash\n17x7\t0\t2\tsteam.desktop\n";
        let read = Positions::parse(old);
        assert!(read.is_empty());
        assert_eq!(read.kept("17x7", OsStr::new("/trash")), None);
        // Written again, with its version: read back as it is.
        let mut positions = Positions::default();
        positions.set("17x7", [(OsStr::new("/trash"), Spot::new(0.0, 1.0))]);
        let text = positions.write();
        assert!(String::from_utf8_lossy(&text).contains("\nversion\t2\n"));
        assert_eq!(
            Positions::parse(&text).kept("17x7", OsStr::new("/trash")),
            Some(Spot::new(0.0, 1.0))
        );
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
