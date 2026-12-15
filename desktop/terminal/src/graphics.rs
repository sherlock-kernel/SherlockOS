//! Pictures in the terminal (lot T-11): kitty's graphics protocol, as `kitten icat`, `timg`,
//! `chafa -f kitty`, yazi, ranger and Neovim's image plugins speak it.
//! <https://sw.kovidgoyal.net/kitty/graphics-protocol/>
//!
//! A command is an APC, `ESC _ G <keys> ; <base64> ESC \`, which alacritty's parser reads and
//! drops: the reading thread finds it in the bytes (`Scanner`), as it finds the shell's marks,
//! and applies it to the store under the grid's lock (`Store::apply`).
//!
//! - **What is read.** The data sent directly (`t=d`, in chunks `m=1`), or read from a file
//!   (`t=f`) or a temporary file, removed after (`t=t`, in the temporary folder, its name with
//!   `tty-graphics-protocol` as the protocol asks). PNG (`f=100`), RGBA (`f=32`) and RGB
//!   (`f=24`) with their size (`s`, `v`). Not shared memory, not zlib (`o=z`): an error said.
//! - **What is done.** Transmit (`a=t`), transmit and show (`a=T`), show an image sent before
//!   (`a=p`), query (`a=q`), delete (`a=d`: all, or one image by `i`).
//! - **Where it shows.** At the cursor, over `c` columns and `r` rows, else as many as its
//!   pixels take; the cursor then goes past it, as kitty moves it (none with `C=1`). Each row of
//!   the picture marks its first cell, a link of Inquiry's own (`inquiry-image:<placement>:<row>`,
//!   never opened): the picture scrolls, goes into the history and into a block's output with
//!   the text, and goes away where the text overwrites it or the screen is cleared.
//! - **Answers.** `OK` or the error, to a command that names its image (`i`), unless `q` asks
//!   for silence: how a program learns that the terminal shows pictures.
//!
//! Bounded: 4096 images' worth of 320 MiB at most, the oldest dropped first; 100 MiB a command;
//! 10,000 × 10,000 pixels a picture.

use std::collections::{BTreeMap, HashMap};
use std::path::Path;

use alacritty_terminal::grid::Dimensions;
use alacritty_terminal::index::{Column, Line, Point};
use alacritty_terminal::term::Term;
use alacritty_terminal::term::cell::{Cell, Hyperlink};
use alacritty_terminal::vte::ansi::Handler;

/// The link of a picture's row: `inquiry-image:<placement>:<row>`.
pub const MARK: &str = "inquiry-image:";

const MAX_COMMAND: usize = 100 << 20;
const MAX_STORED: usize = 320 << 20;
const MAX_SIDE: u32 = 10_000;

/// One command: its keys and its payload, still in base64.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Command {
    pub keys: BTreeMap<char, String>,
    pub payload: Vec<u8>,
}

impl Command {
    fn key(&self, key: char) -> Option<&str> {
        self.keys.get(&key).map(String::as_str)
    }

    fn number(&self, key: char) -> Option<u32> {
        self.key(key)?.parse().ok()
    }

    /// The command of `text`, the part between `G` and the end.
    pub fn parse(text: &[u8]) -> Self {
        let (control, payload) = match text.iter().position(|&b| b == b';') {
            Some(at) => (&text[..at], &text[at + 1..]),
            None => (text, &[][..]),
        };
        let mut keys = BTreeMap::new();
        for pair in control.split(|&b| b == b',') {
            if let [key, b'=', value @ ..] = pair
                && key.is_ascii_alphabetic()
            {
                keys.insert(
                    char::from(*key),
                    String::from_utf8_lossy(value).into_owned(),
                );
            }
        }
        Self {
            keys,
            payload: payload.to_vec(),
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
enum State {
    #[default]
    Ground,
    Escape,
    /// After `ESC _`: is it ours?
    Apc,
    Ours,
    OursEscape,
    /// Someone else's APC, or one too long: skipped up to its end.
    Other,
    OtherEscape,
}

/// Finds the commands in the bytes, across reads.
#[derive(Debug, Default)]
pub struct Scanner {
    state: State,
    body: Vec<u8>,
}

impl Scanner {
    /// The commands that end in `bytes`, each with the offset just past its end.
    pub fn scan(&mut self, bytes: &[u8]) -> Vec<(usize, Command)> {
        let mut found = Vec::new();
        for (at, &byte) in bytes.iter().enumerate() {
            self.state = match (self.state, byte) {
                (State::Ground, 0x1b) => State::Escape,
                (State::Ground, _) => State::Ground,
                (State::Escape, b'_') => State::Apc,
                (State::Escape, 0x1b) => State::Escape,
                (State::Escape, _) => State::Ground,
                (State::Apc, b'G') => {
                    self.body.clear();
                    State::Ours
                }
                (State::Apc, 0x1b) => State::OtherEscape,
                (State::Apc, _) => State::Other,
                (State::Ours, 0x1b) => State::OursEscape,
                (State::Ours, _) if self.body.len() >= MAX_COMMAND => {
                    self.body = Vec::new();
                    State::Other
                }
                (State::Ours, _) => {
                    self.body.push(byte);
                    State::Ours
                }
                (State::OursEscape, b'\\') => {
                    found.push((at + 1, Command::parse(&std::mem::take(&mut self.body))));
                    State::Ground
                }
                // Another sequence started inside: this one is cut short, as the engine cuts it.
                (State::OursEscape, _) => {
                    self.body = Vec::new();
                    if byte == b'_' {
                        State::Apc
                    } else {
                        State::Ground
                    }
                }
                (State::Other, 0x1b) => State::OtherEscape,
                (State::Other, _) => State::Other,
                (State::OtherEscape, b'\\') => State::Ground,
                (State::OtherEscape, b'_') => State::Apc,
                (State::OtherEscape, _) => State::Ground,
            };
        }
        found
    }
}

/// A picture, its pixels ready to draw.
#[derive(Debug, Clone)]
pub struct Image {
    pub handle: iced::widget::image::Handle,
    pub width: u32,
    pub height: u32,
}

/// Where a picture shows: its image, and the cells it takes.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Placement {
    pub image: u32,
    pub columns: usize,
    pub rows: usize,
    /// Its columns and rows were asked for: it fills them; else it shows at its own size.
    pub sized: bool,
}

/// The pictures of a pane.
#[derive(Debug, Default)]
pub struct Store {
    images: HashMap<u32, Image>,
    pub placements: HashMap<u32, Placement>,
    /// A transmission in chunks: its first command, and the base64 so far.
    loading: Option<(Command, Vec<u8>)>,
    next_image: u32,
    next_placement: u32,
    /// The images in the order they came, for dropping the oldest.
    order: Vec<u32>,
}

/// The shared store: the reading thread writes it, the window draws from it.
pub type Shared = std::sync::Arc<std::sync::Mutex<Store>>;

/// What went wrong, as the protocol words it.
#[derive(Debug, Clone, PartialEq, Eq)]
struct Refused(&'static str, String);

impl Store {
    pub fn image(&self, id: u32) -> Option<&Image> {
        self.images.get(&id)
    }

    /// Applies `command` to the store and the grid, `cell` the size of a cell in pixels.
    /// Returns the answer for the program, if one is due.
    pub fn apply<T: alacritty_terminal::event::EventListener>(
        &mut self,
        command: Command,
        term: &mut Term<T>,
        cell: (f32, f32),
    ) -> Option<Vec<u8>> {
        // A chunk after the first: the base64 joins the first's.
        if let Some((first, mut data)) = self.loading.take() {
            data.extend_from_slice(&command.payload);
            if command.key('m') == Some("1") {
                if data.len() <= MAX_COMMAND {
                    self.loading = Some((first, data));
                }
                return None;
            }
            let whole = Command {
                keys: first.keys,
                payload: data,
            };
            return self.run(whole, term, cell);
        }
        let action = command.key('a').unwrap_or("t");
        if command.key('m') == Some("1") && matches!(action, "t" | "T" | "q") {
            let payload = command.payload.clone();
            self.loading = Some((command, payload));
            return None;
        }
        self.run(command, term, cell)
    }

    fn run<T: alacritty_terminal::event::EventListener>(
        &mut self,
        command: Command,
        term: &mut Term<T>,
        cell: (f32, f32),
    ) -> Option<Vec<u8>> {
        let action = command.key('a').unwrap_or("t").to_owned();
        let result = match action.as_str() {
            "t" | "T" | "q" => self.transmit(&command, action == "q").and_then(|id| {
                if action == "T" {
                    self.place(&command, id, term, cell)
                } else {
                    Ok(())
                }
            }),
            "p" => match command.number('i').filter(|i| self.images.contains_key(i)) {
                Some(id) => self.place(&command, id, term, cell),
                None => Err(Refused("ENOENT", "no such image".into())),
            },
            "d" => {
                self.delete(&command);
                Ok(())
            }
            _ => Err(Refused("EINVAL", "unknown action".into())),
        };
        answer(&command, result)
    }

    /// Reads the picture of `command` into the store (unless it is a query); returns its id.
    fn transmit(&mut self, command: &Command, query: bool) -> Result<u32, Refused> {
        if command.key('o').is_some() {
            return Err(Refused("EINVAL", "compression is not supported".into()));
        }
        let payload = base64(&command.payload)
            .ok_or_else(|| Refused("EINVAL", "the data is not base64".into()))?;
        let data = match command.key('t').unwrap_or("d") {
            "d" => payload,
            "f" => read_file(&payload, false)?,
            "t" => read_file(&payload, true)?,
            _ => return Err(Refused("EINVAL", "this medium is not supported".into())),
        };
        let format = command.number('f').unwrap_or(32);
        let (width, height, pixels) = match format {
            100 => {
                let image = image::load_from_memory_with_format(&data, image::ImageFormat::Png)
                    .map_err(|e| Refused("EBADPNG", e.to_string()))?
                    .into_rgba8();
                (image.width(), image.height(), image.into_raw())
            }
            24 | 32 => {
                let width = command.number('s').unwrap_or(0);
                let height = command.number('v').unwrap_or(0);
                let depth = (format / 8) as usize;
                if data.len() != width as usize * height as usize * depth {
                    return Err(Refused("EINVAL", "the size does not match the data".into()));
                }
                let pixels = if depth == 4 {
                    data
                } else {
                    data.as_chunks::<3>()
                        .0
                        .iter()
                        .flat_map(|p| [p[0], p[1], p[2], 255])
                        .collect()
                };
                (width, height, pixels)
            }
            _ => return Err(Refused("EINVAL", "this format is not supported".into())),
        };
        if width == 0 || height == 0 || width > MAX_SIDE || height > MAX_SIDE {
            return Err(Refused(
                "EINVAL",
                "the picture has no size, or too much".into(),
            ));
        }
        if query {
            return Ok(0);
        }
        let id = match command.number('i').filter(|&i| i > 0) {
            Some(id) => id,
            None => {
                // Ids of our own, past those programs use.
                self.next_image = self.next_image.max(1 << 24) + 1;
                self.next_image
            }
        };
        self.order.retain(|&i| i != id);
        self.order.push(id);
        self.images.insert(
            id,
            Image {
                handle: iced::widget::image::Handle::from_rgba(width, height, pixels),
                width,
                height,
            },
        );
        self.trim();
        Ok(id)
    }

    /// Drops the oldest pictures past the store's bound.
    fn trim(&mut self) {
        let size = |store: &Self| -> usize {
            store
                .images
                .values()
                .map(|i| i.width as usize * i.height as usize * 4)
                .sum()
        };
        while (size(self) > MAX_STORED || self.images.len() > 4096) && self.order.len() > 1 {
            let oldest = self.order.remove(0);
            self.images.remove(&oldest);
            self.placements.retain(|_, p| p.image != oldest);
        }
    }

    /// Shows picture `id` at the cursor, its rows marked, the cursor moved past it.
    fn place<T: alacritty_terminal::event::EventListener>(
        &mut self,
        command: &Command,
        id: u32,
        term: &mut Term<T>,
        cell: (f32, f32),
    ) -> Result<(), Refused> {
        let image = self
            .images
            .get(&id)
            .ok_or_else(|| Refused("ENOENT", "no such image".into()))?;
        let asked = (command.number('c'), command.number('r'));
        let fit = |pixels: u32, cell: f32| ((pixels as f32 / cell.max(1.0)).ceil() as usize).max(1);
        let start = term.grid().cursor.point;
        let room = term.columns().saturating_sub(start.column.0).max(1);
        let columns = asked
            .0
            .map_or_else(|| fit(image.width, cell.0), |c| c.max(1) as usize)
            .min(room);
        let rows = asked
            .1
            .map_or_else(|| fit(image.height, cell.1), |r| r.max(1) as usize)
            .min(1000);
        self.next_placement += 1;
        let placement = self.next_placement;
        self.placements.insert(
            placement,
            Placement {
                image: id,
                columns,
                rows,
                sized: asked.0.is_some() || asked.1.is_some(),
            },
        );
        let moves = command.key('C') != Some("1");
        let saved = term.grid().cursor.point;
        for row in 0..rows {
            if row > 0 {
                term.linefeed();
            }
            let at = term.grid().cursor.point;
            let point = Point::new(at.line, start.column);
            mark(&mut term.grid_mut()[point], placement, row);
        }
        if moves {
            term.move_forward(columns);
        } else {
            term.goto(saved.line.0, saved.column.0);
        }
        Ok(())
    }

    /// `d=a` (or none) and `d=A`: every placement, `A` the images too; `d=i` and `d=I`: the
    /// placements of image `i`, `I` its data too. The other kinds (by cell, by column…) are
    /// left alone rather than guessed.
    fn delete(&mut self, command: &Command) {
        match (command.key('d').unwrap_or("a"), command.number('i')) {
            (kind @ ("i" | "I"), Some(id)) => {
                self.placements.retain(|_, p| p.image != id);
                if kind == "I" {
                    self.images.remove(&id);
                    self.order.retain(|&i| i != id);
                }
            }
            ("a", _) => self.placements.clear(),
            ("A", _) => {
                self.placements.clear();
                self.images.clear();
                self.order.clear();
            }
            _ => {}
        }
    }
}

/// The link that marks row `row` of placement `placement` on `cell`.
fn mark(cell: &mut Cell, placement: u32, row: usize) {
    cell.set_hyperlink(Some(Hyperlink::new(
        None::<String>,
        format!("{MARK}{placement}:{row}"),
    )));
}

/// The placement and row a cell marks, if it marks one.
pub fn marked(cell: &Cell) -> Option<(u32, usize)> {
    let link = cell.hyperlink()?;
    let rest = link.uri().strip_prefix(MARK)?;
    let (placement, row) = rest.split_once(':')?;
    Some((placement.parse().ok()?, row.parse().ok()?))
}

/// Whether `uri` is one of the pictures' marks, never a link to open.
pub fn is_mark(uri: &str) -> bool {
    uri.starts_with(MARK)
}

/// A picture to draw: its top left cell (row on screen, may be above it), and its placement.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Shown {
    pub line: i32,
    pub column: usize,
    pub placement: u32,
}

/// The pictures in `rows` (the screen's rows in order): one per placement, from its first row
/// seen.
pub fn shown<'a>(
    rows: impl Iterator<Item = &'a alacritty_terminal::grid::Row<Cell>>,
) -> Vec<Shown> {
    let mut found: Vec<Shown> = Vec::new();
    for (line, row) in rows.enumerate() {
        for column in 0..row.len() {
            let cell = &row[Column(column)];
            if cell.extra.is_none() {
                continue;
            }
            if let Some((placement, image_row)) = marked(cell)
                && !found.iter().any(|s| s.placement == placement)
            {
                found.push(Shown {
                    line: line as i32 - image_row as i32,
                    column,
                    placement,
                });
            }
        }
    }
    found
}

fn answer(command: &Command, result: Result<impl Sized, Refused>) -> Option<Vec<u8>> {
    let id = command.number('i').filter(|&i| i > 0)?;
    let quiet = command.number('q').unwrap_or(0);
    let words = match &result {
        Ok(_) if quiet >= 1 => return None,
        Err(_) if quiet >= 2 => return None,
        Ok(_) => "OK".to_owned(),
        Err(Refused(code, why)) => format!("{code}:{why}"),
    };
    let placement = command
        .number('p')
        .map(|p| format!(",p={p}"))
        .unwrap_or_default();
    Some(format!("\x1b_Gi={id}{placement};{words}\x1b\\").into_bytes())
}

/// A file named by a command: a regular file, 100 MiB at most; a temporary one is removed.
fn read_file(name: &[u8], temporary: bool) -> Result<Vec<u8>, Refused> {
    use std::os::unix::ffi::OsStrExt as _;
    let path = Path::new(std::ffi::OsStr::from_bytes(name));
    let refused = |why: &str| Refused("EBADF", why.to_owned());
    let meta = std::fs::metadata(path).map_err(|e| refused(&e.to_string()))?;
    if !meta.is_file() || meta.len() > MAX_COMMAND as u64 {
        return Err(refused("not a file, or too big"));
    }
    let data = std::fs::read(path).map_err(|e| refused(&e.to_string()))?;
    if temporary {
        let in_temp = path.starts_with(std::env::temp_dir()) || path.starts_with("/tmp");
        let named = path
            .file_name()
            .is_some_and(|n| n.to_string_lossy().contains("tty-graphics-protocol"));
        if in_temp && named {
            let _ = std::fs::remove_file(path);
        }
    }
    Ok(data)
}

/// Standard base64, padded or not, whitespace skipped.
fn base64(text: &[u8]) -> Option<Vec<u8>> {
    let value = |c: u8| -> Option<u32> {
        Some(match c {
            b'A'..=b'Z' => c - b'A',
            b'a'..=b'z' => c - b'a' + 26,
            b'0'..=b'9' => c - b'0' + 52,
            b'+' => 62,
            b'/' => 63,
            _ => return None,
        } as u32)
    };
    let mut out = Vec::with_capacity(text.len() / 4 * 3);
    let mut buffer = 0u32;
    let mut bits = 0;
    for &c in text {
        if c == b'=' || c.is_ascii_whitespace() {
            continue;
        }
        buffer = (buffer << 6) | value(c)?;
        bits += 6;
        if bits >= 8 {
            bits -= 8;
            out.push((buffer >> bits) as u8);
            buffer &= (1 << bits) - 1;
        }
    }
    Some(out)
}

/// The screen's row `line` of `term` with the display offset, for drawing.
pub fn screen_row<T>(term: &Term<T>, line: usize) -> &alacritty_terminal::grid::Row<Cell> {
    let offset = term.grid().display_offset() as i32;
    &term.grid()[Line(line as i32 - offset)]
}

#[cfg(test)]
mod tests {
    use super::*;

    fn encode(data: &[u8]) -> String {
        const ABC: &[u8] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
        let mut out = String::new();
        for chunk in data.chunks(3) {
            let n =
                chunk.iter().fold(0u32, |n, &b| (n << 8) | u32::from(b)) << (8 * (3 - chunk.len()));
            for i in 0..4 {
                if i <= chunk.len() {
                    out.push(char::from(ABC[((n >> (18 - 6 * i)) & 63) as usize]));
                } else {
                    out.push('=');
                }
            }
        }
        out
    }

    #[test]
    fn base64_reads_back_what_was_written() {
        for data in [&b""[..], b"a", b"ab", b"abc", b"\x00\xff\x10 picture"] {
            assert_eq!(base64(encode(data).as_bytes()).unwrap(), data);
        }
        assert_eq!(base64(b"YWJj\nZA").unwrap(), b"abcd");
        assert_eq!(base64(b"Y*"), None);
    }

    #[test]
    fn the_scanner_finds_commands_across_reads_and_skips_other_apcs() {
        let mut scanner = Scanner::default();
        let first = scanner.scan(b"text\x1b_Ga=T,f=32,s=1,v=1;AAAA");
        assert!(first.is_empty());
        let second = scanner.scan(b"/w==\x1b\\after\x1b_Xother\x1b\\\x1b_Gi=3,a=q\x1b\\");
        assert_eq!(second.len(), 2);
        assert_eq!(second[0].1.key('a'), Some("T"));
        assert_eq!(second[0].1.payload, b"AAAA/w==");
        assert_eq!(second[0].0, 6);
        assert_eq!(second[1].1.number('i'), Some(3));
        assert!(second[1].1.payload.is_empty());
    }

    fn pane() -> crate::pane::Pane {
        crate::pane::Pane::detached(
            1,
            crate::pane::GridSize {
                columns: 20,
                lines: 8,
            },
            (10.0, 20.0),
        )
    }

    #[test]
    fn a_picture_takes_its_cells_and_the_cursor_goes_past_it() {
        let pane = pane();
        let mut store = Store::default();
        let mut term = pane.term.lock();
        // 25 × 30 pixels of red: 3 columns and 2 rows of 10 × 20.
        let pixels: Vec<u8> = [255, 0, 0, 255].repeat(25 * 30);
        let command =
            Command::parse(format!("a=T,f=32,s=25,v=30,i=7;{}", encode(&pixels)).as_bytes());
        let answer = store.apply(command, &mut term, (10.0, 20.0));
        assert_eq!(answer.as_deref(), Some(&b"\x1b_Gi=7;OK\x1b\\"[..]));
        let placement = store.placements.values().next().copied().unwrap();
        assert_eq!(
            (placement.columns, placement.rows, placement.sized),
            (3, 2, false)
        );
        assert_eq!(term.grid().cursor.point, Point::new(Line(1), Column(3)));
        let rows: Vec<_> = (0..8).map(|l| term.grid()[Line(l)].clone()).collect();
        let shown = shown(rows.iter());
        assert_eq!(
            shown,
            [Shown {
                line: 0,
                column: 0,
                placement: 1
            }]
        );
        assert_eq!(store.image(7).map(|i| (i.width, i.height)), Some((25, 30)));
        // Shown again, over 4 × 1 cells asked for, quietly.
        let again = Command::parse(b"a=p,i=7,c=4,r=1,q=1");
        assert_eq!(store.apply(again, &mut term, (10.0, 20.0)), None);
        assert!(
            store
                .placements
                .values()
                .any(|p| p.sized && p.columns == 4 && p.rows == 1)
        );
        // A wrong size is said; one without an id is answered with nothing.
        let wrong = Command::parse(format!("a=T,f=32,s=2,v=2,i=9;{}", encode(b"abc")).as_bytes());
        let said = String::from_utf8(store.apply(wrong, &mut term, (10.0, 20.0)).unwrap()).unwrap();
        assert!(said.starts_with("\x1b_Gi=9;EINVAL:"), "{said}");
        let unnamed = Command::parse(format!("a=T,f=24,s=1,v=1;{}", encode(b"abc")).as_bytes());
        assert_eq!(store.apply(unnamed, &mut term, (10.0, 20.0)), None);
        // Deleting the placements of 7 keeps its data; then all of them.
        store.apply(Command::parse(b"a=d,d=i,i=7"), &mut term, (10.0, 20.0));
        assert!(store.placements.values().all(|p| p.image != 7));
        assert!(!store.placements.is_empty(), "the unnamed picture stays");
        assert!(store.image(7).is_some());
        store.apply(Command::parse(b"a=d,d=p,x=1,y=1"), &mut term, (10.0, 20.0));
        assert!(store.image(7).is_some());
        store.apply(Command::parse(b"a=d,d=A"), &mut term, (10.0, 20.0));
        assert!(store.image(7).is_none());
        assert!(store.placements.is_empty());
    }

    #[test]
    fn a_picture_in_chunks_is_put_together() {
        let pane = pane();
        let mut store = Store::default();
        let mut term = pane.term.lock();
        let pixels: Vec<u8> = [0, 255, 0].repeat(4);
        let text = encode(&pixels);
        let (a, b) = text.split_at(8);
        let first = Command::parse(format!("a=T,f=24,s=2,v=2,i=1,m=1;{a}").as_bytes());
        assert_eq!(store.apply(first, &mut term, (10.0, 20.0)), None);
        let last = Command::parse(format!("m=0;{b}").as_bytes());
        assert_eq!(
            store.apply(last, &mut term, (10.0, 20.0)).as_deref(),
            Some(&b"\x1b_Gi=1;OK\x1b\\"[..])
        );
        assert_eq!(store.image(1).map(|i| (i.width, i.height)), Some((2, 2)));
    }
}
