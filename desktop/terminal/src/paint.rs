//! What draws cells, for the live grid and for the blocks' output: runs of text of one style
//! (a line costs a few texts, not one per cell), merged backgrounds, the selection, and the
//! characters drawn rather than taken from the font: the lines of frames (light, heavy, double,
//! dashed, rounded) and the block elements, on whole pixels so that they meet across cells
//! without seams or doubled edges. Bold and italic are JetBrains Mono's own faces, bundled.

use alacritty_terminal::grid::Row;
use alacritty_terminal::index::Column;
use alacritty_terminal::term::cell::{Cell, Flags};
use alacritty_terminal::term::color::Colors as Changed;
use alacritty_terminal::term::search::Match;
use alacritty_terminal::vte::ansi::CursorShape;
use iced::advanced::renderer::{self, Quad};
use iced::advanced::text::{self as core_text, Renderer as _};
use iced::widget::text::{LineHeight, Shaping, Wrapping};
use iced::{Background, Border, Font, Pixels, Rectangle, Renderer, Size, alignment, font};
use sherlock_ui::color::Color;
use sherlock_ui::terminal::{self as look, Colors};
use sherlock_ui::typography;

use crate::pane::GridSize;

/// Where the cells start, their size and how many fit.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Geometry {
    pub origin: iced::Point,
    pub cell: (f32, f32),
    pub size: GridSize,
}

impl Geometry {
    /// The cell under `position` (line 0 at the top), and whether it is on its left half.
    pub fn cell_at(&self, position: iced::Point) -> (usize, usize, bool) {
        let x = (position.x - self.origin.x).max(0.0);
        let y = (position.y - self.origin.y).max(0.0);
        let column = ((x / self.cell.0) as usize).min(self.size.columns.saturating_sub(1));
        let line = ((y / self.cell.1) as usize).min(self.size.lines.saturating_sub(1));
        let left = x - column as f32 * self.cell.0 < self.cell.0 / 2.0;
        (line, column, left)
    }

    pub fn rect(&self, line: usize, column: usize, width: usize) -> Rectangle {
        Rectangle {
            x: self.origin.x + column as f32 * self.cell.0,
            y: self.origin.y + line as f32 * self.cell.1,
            width: width as f32 * self.cell.0,
            height: self.cell.1,
        }
    }

    /// `rect` on whole pixels: two neighbours share their edge exactly.
    pub fn snapped(&self, line: usize, column: usize, width: usize) -> Rectangle {
        let left = (self.origin.x + column as f32 * self.cell.0).round();
        let right = (self.origin.x + (column + width) as f32 * self.cell.0).round();
        let top = (self.origin.y + line as f32 * self.cell.1).round();
        let bottom = (self.origin.y + (line + 1) as f32 * self.cell.1).round();
        Rectangle::new(
            iced::Point::new(left, top),
            Size::new(right - left, bottom - top),
        )
    }
}

/// A cell ready to draw.
#[derive(Debug, Clone)]
pub struct Styled {
    pub column: usize,
    pub width: usize,
    pub text: String,
    pub fg: Color,
    pub bg: Color,
    pub flags: Flags,
}

impl Styled {
    /// Whether `next` continues this run of text: the same style, both plain narrow ASCII.
    fn joins(&self, next: &Self) -> bool {
        let style = Flags::BOLD | Flags::ITALIC | Flags::ALL_UNDERLINES | Flags::STRIKEOUT;
        self.fg == next.fg
            && (self.flags & style) == (next.flags & style)
            && self.width == 1
            && next.width == 1
            && next.column == self.column + 1
            && self.text.is_ascii()
            && next.text.is_ascii()
    }

    /// The cell `cell` at `column` in `colors`.
    pub fn of(cell: &Cell, column: usize, colors: &Colors, changed: &Changed) -> Option<Self> {
        if cell
            .flags
            .intersects(Flags::WIDE_CHAR_SPACER | Flags::LEADING_WIDE_CHAR_SPACER)
        {
            return None;
        }
        let (fg, bg) = crate::colors::cell(colors, changed, cell.fg, cell.bg, cell.flags);
        // The grid keeps a TAB in the cell where it started, for the copy: it is room, not a
        // glyph (the font has none, and its shaper would move what follows).
        let c = if cell.c == '\t' { ' ' } else { cell.c };
        let mut text = String::from(c);
        if let Some(extra) = cell.zerowidth() {
            text.extend(extra);
        }
        Some(Self {
            column,
            width: if cell.flags.contains(Flags::WIDE_CHAR) {
                2
            } else {
                1
            },
            text,
            fg,
            bg,
            flags: cell.flags,
        })
    }
}

/// The cells of a copied row, ready to draw.
pub fn styled_row(row: &Row<Cell>, colors: &Colors) -> Vec<Styled> {
    let changed = Changed::default();
    (0..row.len())
        .filter_map(|column| Styled::of(&row[Column(column)], column, colors, &changed))
        .collect()
}

/// The weight of one arm of a frame's character.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Weight {
    None,
    Light,
    Heavy,
    Double,
}

/// The arms of a frame's character, from its middle: left, right, up, down; dashed in two to
/// four, or a rounded corner.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct BoxLines {
    pub left: Weight,
    pub right: Weight,
    pub up: Weight,
    pub down: Weight,
    pub dashes: u8,
    pub round: bool,
}

/// The box-drawing block U+2500 to U+257F, four arms each (left, right, up, down): `.` none,
/// `l` light, `h` heavy, `d` double. The three diagonals are left to the font (`?`).
const BOXES: [&str; 128] = [
    "ll..", "hh..", "..ll", "..hh", "ll..", "hh..", "..ll", "..hh", // 2500
    "ll..", "hh..", "..ll", "..hh", ".l.l", ".h.l", ".l.h", ".h.h", // 2508
    "l..l", "h..l", "l..h", "h..h", ".ll.", ".hl.", ".lh.", ".hh.", // 2510
    "l.l.", "h.l.", "l.h.", "h.h.", ".lll", ".hll", ".lhl", ".llh", // 2518
    ".lhh", ".hhl", ".hlh", ".hhh", "l.ll", "h.ll", "l.hl", "l.lh", // 2520
    "l.hh", "h.hl", "h.lh", "h.hh", "ll.l", "hl.l", "lh.l", "hh.l", // 2528
    "ll.h", "hl.h", "lh.h", "hh.h", "lll.", "hll.", "lhl.", "hhl.", // 2530
    "llh.", "hlh.", "lhh.", "hhh.", "llll", "hlll", "lhll", "hhll", // 2538
    "llhl", "lllh", "llhh", "hlhl", "lhhl", "hllh", "lhlh", "hhhl", // 2540
    "hhlh", "hlhh", "lhhh", "hhhh", "ll..", "hh..", "..ll", "..hh", // 2548
    "dd..", "..dd", ".d.l", ".l.d", ".d.d", "d..l", "l..d", "d..d", // 2550
    ".dl.", ".ld.", ".dd.", "d.l.", "l.d.", "d.d.", ".dll", ".ldd", // 2558
    ".ddd", "d.ll", "l.dd", "d.dd", "dd.l", "ll.d", "dd.d", "ddl.", // 2560
    "lld.", "ddd.", "ddll", "lldd", "dddd", ".l.l", "l..l", "l.l.", // 2568
    ".ll.", "?", "?", "?", "l...", "..l.", ".l..", "...l", // 2570
    "h...", "..h.", ".h..", "...h", "lh..", "..lh", "hl..", "..hl", // 2578
];

/// The arms of a frame's character; `None` for any other character, left to the font.
pub fn box_lines(c: char) -> Option<BoxLines> {
    let index = (c as u32).checked_sub(0x2500).filter(|i| *i < 128)? as usize;
    let arms = BOXES[index].as_bytes();
    if arms.len() != 4 {
        return None;
    }
    let weight = |b: u8| match b {
        b'l' => Weight::Light,
        b'h' => Weight::Heavy,
        b'd' => Weight::Double,
        _ => Weight::None,
    };
    let dashes = match index {
        0x04..=0x07 => 3,
        0x08..=0x0B => 4,
        0x4C..=0x4F => 2,
        _ => 0,
    };
    Some(BoxLines {
        left: weight(arms[0]),
        right: weight(arms[1]),
        up: weight(arms[2]),
        down: weight(arms[3]),
        dashes,
        round: (0x6D..=0x70).contains(&index),
    })
}

/// A block element: the parts of the cell it fills (left, top, right, bottom in eighths), or a
/// shade (its opacity) over the whole cell.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Block {
    Parts(&'static [(u8, u8, u8, u8)]),
    Shade(f32),
}

/// The block elements U+2580 to U+259F; `None` for any other character.
pub fn block_element(c: char) -> Option<Block> {
    const FULL: (u8, u8, u8, u8) = (0, 0, 8, 8);
    const UL: (u8, u8, u8, u8) = (0, 0, 4, 4);
    const UR: (u8, u8, u8, u8) = (4, 0, 8, 4);
    const LL: (u8, u8, u8, u8) = (0, 4, 4, 8);
    const LR: (u8, u8, u8, u8) = (4, 4, 8, 8);
    Some(match c {
        '▀' => Block::Parts(&[(0, 0, 8, 4)]),
        '▁' => Block::Parts(&[(0, 7, 8, 8)]),
        '▂' => Block::Parts(&[(0, 6, 8, 8)]),
        '▃' => Block::Parts(&[(0, 5, 8, 8)]),
        '▄' => Block::Parts(&[(0, 4, 8, 8)]),
        '▅' => Block::Parts(&[(0, 3, 8, 8)]),
        '▆' => Block::Parts(&[(0, 2, 8, 8)]),
        '▇' => Block::Parts(&[(0, 1, 8, 8)]),
        '█' => Block::Parts(&[FULL]),
        '▉' => Block::Parts(&[(0, 0, 7, 8)]),
        '▊' => Block::Parts(&[(0, 0, 6, 8)]),
        '▋' => Block::Parts(&[(0, 0, 5, 8)]),
        '▌' => Block::Parts(&[(0, 0, 4, 8)]),
        '▍' => Block::Parts(&[(0, 0, 3, 8)]),
        '▎' => Block::Parts(&[(0, 0, 2, 8)]),
        '▏' => Block::Parts(&[(0, 0, 1, 8)]),
        '▐' => Block::Parts(&[(4, 0, 8, 8)]),
        '░' => Block::Shade(0.25),
        '▒' => Block::Shade(0.5),
        '▓' => Block::Shade(0.75),
        '▔' => Block::Parts(&[(0, 0, 8, 1)]),
        '▕' => Block::Parts(&[(7, 0, 8, 8)]),
        '▖' => Block::Parts(&[LL]),
        '▗' => Block::Parts(&[LR]),
        '▘' => Block::Parts(&[UL]),
        '▙' => Block::Parts(&[UL, LL, LR]),
        '▚' => Block::Parts(&[UL, LR]),
        '▛' => Block::Parts(&[UL, UR, LL]),
        '▜' => Block::Parts(&[UL, UR, LR]),
        '▝' => Block::Parts(&[UR]),
        '▞' => Block::Parts(&[UR, LL]),
        '▟' => Block::Parts(&[UR, LL, LR]),
        _ => return None,
    })
}

/// Whether the runs of ASCII are shaped, for the font's ligatures (`->`, `=>`, `!=`) (lot
/// T-12): on by default (lot T-15), the choice of the View menu and of the palette.
static LIGATURES: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(true);

pub fn set_ligatures(on: bool) {
    LIGATURES.store(on, std::sync::atomic::Ordering::Relaxed);
}

pub fn ligatures() -> bool {
    LIGATURES.load(std::sync::atomic::Ordering::Relaxed)
}

/// The side a Powerline glyph leans on.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Lean {
    Left,
    Right,
}

/// A Powerline separator, drawn on the cell's pixels rather than taken from the font (lot
/// T-12): it meets its neighbours exactly at any size. `width(t)` is its width at the height
/// `t` (0 at the top, 1 at the bottom), as a share of the cell; `solid`: filled, else its edge.
#[derive(Debug, Clone, Copy)]
pub struct Powerline {
    pub from: Lean,
    pub width: fn(f32) -> f32,
    pub solid: bool,
}

fn arrow(t: f32) -> f32 {
    1.0 - (2.0 * t - 1.0).abs()
}

fn round(t: f32) -> f32 {
    (1.0 - (2.0 * t - 1.0).powi(2)).max(0.0).sqrt()
}

fn rising(t: f32) -> f32 {
    t
}

fn falling(t: f32) -> f32 {
    1.0 - t
}

/// The Powerline separators (U+E0B0 to U+E0BF, the arrows, the halves of circles and the
/// slopes).
pub fn powerline(c: char) -> Option<Powerline> {
    let (from, width, solid): (Lean, fn(f32) -> f32, bool) = match c {
        '\u{e0b0}' => (Lean::Left, arrow, true),
        '\u{e0b1}' => (Lean::Left, arrow, false),
        '\u{e0b2}' => (Lean::Right, arrow, true),
        '\u{e0b3}' => (Lean::Right, arrow, false),
        '\u{e0b4}' => (Lean::Left, round, true),
        '\u{e0b5}' => (Lean::Left, round, false),
        '\u{e0b6}' => (Lean::Right, round, true),
        '\u{e0b7}' => (Lean::Right, round, false),
        '\u{e0b8}' => (Lean::Left, rising, true),
        '\u{e0b9}' => (Lean::Left, rising, false),
        '\u{e0ba}' => (Lean::Right, rising, true),
        '\u{e0bb}' => (Lean::Right, rising, false),
        '\u{e0bc}' => (Lean::Left, falling, true),
        '\u{e0bd}' => (Lean::Left, falling, false),
        '\u{e0be}' => (Lean::Right, falling, true),
        '\u{e0bf}' => (Lean::Right, falling, false),
        _ => return None,
    };
    Some(Powerline { from, width, solid })
}

pub fn fill(renderer: &mut Renderer, bounds: Rectangle, tint: Color) {
    if tint.a <= 0.0 || bounds.width <= 0.0 || bounds.height <= 0.0 {
        return;
    }
    <Renderer as renderer::Renderer>::fill_quad(
        renderer,
        Quad {
            bounds,
            ..Quad::default()
        },
        Background::Color(tint.into()),
    );
}

/// The face of JetBrains Mono for `flags`: its own bold and italic, bundled.
pub fn face(flags: Flags) -> Font {
    let base = if flags.contains(Flags::BOLD) {
        typography::code_bold()
    } else {
        typography::code()
    };
    Font {
        style: if flags.contains(Flags::ITALIC) {
            font::Style::Italic
        } else {
            font::Style::Normal
        },
        ..base
    }
}

pub struct Painter<'a, 'b> {
    pub renderer: &'a mut Renderer,
    pub geometry: &'b Geometry,
    pub colors: &'b Colors,
    pub font_size: f32,
    pub clip: Rectangle,
}

impl Painter<'_, '_> {
    /// The backgrounds of a line, merged where they agree; the default one left unpainted.
    pub fn backgrounds(&mut self, line: usize, cells: &[Styled]) {
        let mut start = 0;
        while start < cells.len() {
            let bg = cells[start].bg;
            let mut end = start;
            while end + 1 < cells.len()
                && cells[end + 1].bg == bg
                && cells[end + 1].column == cells[end].column + cells[end].width
            {
                end += 1;
            }
            if bg != self.colors.background {
                let first = cells[start].column;
                let last = cells[end].column + cells[end].width;
                fill(
                    self.renderer,
                    self.geometry.snapped(line, first, last - first),
                    bg,
                );
            }
            start = end + 1;
        }
    }

    /// The runs of text of a line, the drawn characters apart.
    pub fn texts(&mut self, line: usize, cells: &[Styled]) {
        let mut start = 0;
        while start < cells.len() {
            let mut end = start;
            while end + 1 < cells.len() && cells[end].joins(&cells[end + 1]) {
                end += 1;
            }
            let run = &cells[start..=end];
            start = end + 1;
            if let [cell] = run
                && let Some(c) = cell.text.chars().next()
                && self.drawn(line, cell, c)
            {
                continue;
            }
            let text: String = run.iter().map(|c| c.text.as_str()).collect();
            let width = run.iter().map(|c| c.width).sum();
            self.text(line, run[0].column, width, text, run[0].fg, run[0].flags);
        }
    }

    /// Draws `c` itself when it is a frame's line or a block element.
    fn drawn(&mut self, line: usize, cell: &Styled, c: char) -> bool {
        let rect = self.geometry.snapped(line, cell.column, 1);
        if let Some(lines) = box_lines(c) {
            self.box_lines(rect, lines, cell.fg);
            return true;
        }
        if let Some(shape) = powerline(c) {
            self.powerline(rect, shape, cell.fg);
            return true;
        }
        if let Some(block) = block_element(c) {
            match block {
                Block::Parts(parts) => {
                    for &(left, top, right, bottom) in parts {
                        let x =
                            |eighths: u8| (rect.x + rect.width * f32::from(eighths) / 8.0).round();
                        let y =
                            |eighths: u8| (rect.y + rect.height * f32::from(eighths) / 8.0).round();
                        let bounds = Rectangle::new(
                            iced::Point::new(x(left), y(top)),
                            Size::new(x(right) - x(left), y(bottom) - y(top)),
                        );
                        fill(self.renderer, bounds, cell.fg);
                    }
                }
                Block::Shade(alpha) => fill(
                    self.renderer,
                    rect,
                    Color {
                        a: cell.fg.a * alpha,
                        ..cell.fg
                    },
                ),
            }
            return true;
        }
        false
    }

    /// The pictures of kitty's protocol (lot T-11) that `rows` mark, `rows` drawn from line
    /// `first` of the geometry: each from its first row seen, at its own size or over the cells
    /// asked for, clipped to the pane.
    pub fn pictures<'r>(
        &mut self,
        first: usize,
        rows: impl Iterator<Item = &'r Row<Cell>>,
        store: &crate::graphics::Store,
    ) {
        use iced::advanced::image::Renderer as _;
        for shown in crate::graphics::shown(rows) {
            let Some(placement) = store.placements.get(&shown.placement) else {
                continue;
            };
            let Some(image) = store.image(placement.image) else {
                continue;
            };
            let (cell_width, cell_height) = self.geometry.cell;
            let x = self.geometry.origin.x + shown.column as f32 * cell_width;
            let y = self.geometry.origin.y + (first as i32 + shown.line) as f32 * cell_height;
            let size = if placement.sized {
                Size::new(
                    placement.columns as f32 * cell_width,
                    placement.rows as f32 * cell_height,
                )
            } else {
                Size::new(image.width as f32, image.height as f32)
            };
            self.renderer.draw_image(
                iced::advanced::image::Image::new(image.handle.clone()),
                Rectangle::new(iced::Point::new(x, y), size),
                self.clip,
            );
        }
    }

    /// A Powerline separator in `rect`, one row of pixels at a time; an edge joins its rows so
    /// that a steep one has no gap.
    fn powerline(&mut self, rect: Rectangle, shape: Powerline, tint: Color) {
        let stroke = look::STROKE;
        let top = rect.y.round() as i32;
        let bottom = (rect.y + rect.height).round() as i32;
        let mut before: Option<f32> = None;
        for y in top..bottom {
            let t = (y as f32 + 0.5 - rect.y) / rect.height;
            let width = (shape.width)(t.clamp(0.0, 1.0)) * rect.width;
            let (x, w) = if shape.solid {
                match shape.from {
                    Lean::Left => (rect.x, width),
                    Lean::Right => (rect.x + rect.width - width, width),
                }
            } else {
                let edge = match shape.from {
                    Lean::Left => rect.x + width,
                    Lean::Right => rect.x + rect.width - width,
                };
                let prev = before.unwrap_or(edge);
                before = Some(edge);
                let (low, high) = (prev.min(edge), prev.max(edge));
                let low = low - stroke / 2.0;
                (low, (high - low + stroke / 2.0).max(stroke))
            };
            let bounds = Rectangle::new(
                iced::Point::new(x.max(rect.x), y as f32),
                Size::new(w.min(rect.width), 1.0),
            );
            fill(self.renderer, bounds, tint);
        }
    }

    /// The arms of a frame's character, from the middle of its cell to its edges.
    fn box_lines(&mut self, rect: Rectangle, lines: BoxLines, tint: Color) {
        let light = look::STROKE;
        let heavy = 2.0 * look::STROKE;
        let gap = look::STROKE;
        let thickness = |w: Weight| if w == Weight::Heavy { heavy } else { light };
        // The middle lines, on whole pixels.
        let mx = (rect.x + rect.width / 2.0 - light / 2.0).floor();
        let my = (rect.y + rect.height / 2.0 - light / 2.0).floor();
        let (left, right, top, bottom) =
            (rect.x, rect.x + rect.width, rect.y, rect.y + rect.height);
        let mut bar = |x0: f32, y0: f32, x1: f32, y1: f32| {
            if lines.dashes > 0 {
                let horizontal = x1 - x0 > y1 - y0;
                let count = f32::from(lines.dashes);
                let length = if horizontal { x1 - x0 } else { y1 - y0 };
                let step = length / count;
                for n in 0..lines.dashes {
                    let from = (f32::from(n) * step).round();
                    let to = (f32::from(n) * step + step * 0.6).round();
                    let bounds = if horizontal {
                        Rectangle::new(
                            iced::Point::new(x0 + from, y0),
                            Size::new(to - from, y1 - y0),
                        )
                    } else {
                        Rectangle::new(
                            iced::Point::new(x0, y0 + from),
                            Size::new(x1 - x0, to - from),
                        )
                    };
                    fill(self.renderer, bounds, tint);
                }
                return;
            }
            fill(
                self.renderer,
                Rectangle::new(iced::Point::new(x0, y0), Size::new(x1 - x0, y1 - y0)),
                tint,
            );
        };
        if lines.round {
            return self.corner(rect, lines, mx, my, tint);
        }
        let vertical_double = lines.up == Weight::Double || lines.down == Weight::Double;
        let horizontal_double = lines.left == Weight::Double || lines.right == Weight::Double;
        let any_vertical = lines.up != Weight::None || lines.down != Weight::None;
        let any_horizontal = lines.left != Weight::None || lines.right != Weight::None;
        // Horizontal arms.
        for (weight, toward_right) in [(lines.left, false), (lines.right, true)] {
            match weight {
                Weight::None => {}
                Weight::Double => {
                    for (y, near, far) in [
                        (my - gap, lines.up, lines.down),
                        (my + gap, lines.down, lines.up),
                    ] {
                        let inner = if near == Weight::Double {
                            gap
                        } else if far == Weight::Double {
                            -gap
                        } else {
                            0.0
                        };
                        if toward_right {
                            bar(mx + inner, y, right, y + light);
                        } else {
                            bar(left, y, mx - inner + light, y + light);
                        }
                    }
                }
                Weight::Light | Weight::Heavy => {
                    let t = thickness(weight);
                    let y = my - ((t - light) / 2.0).floor();
                    let reach = if vertical_double { gap } else { 0.0 };
                    if toward_right {
                        let from = if any_vertical { mx + reach } else { mx };
                        bar(from, y, right, y + t);
                    } else {
                        let to = if any_vertical {
                            mx - reach + light
                        } else {
                            mx + light
                        };
                        bar(left, y, to.max(mx + light), y + t);
                    }
                }
            }
        }
        // Vertical arms.
        for (weight, downward) in [(lines.up, false), (lines.down, true)] {
            match weight {
                Weight::None => {}
                Weight::Double => {
                    for (x, near, far) in [
                        (mx - gap, lines.left, lines.right),
                        (mx + gap, lines.right, lines.left),
                    ] {
                        let inner = if near == Weight::Double {
                            gap
                        } else if far == Weight::Double {
                            -gap
                        } else {
                            0.0
                        };
                        if downward {
                            bar(x, my + inner, x + light, bottom);
                        } else {
                            bar(x, top, x + light, my - inner + light);
                        }
                    }
                }
                Weight::Light | Weight::Heavy => {
                    let t = thickness(weight);
                    let x = mx - ((t - light) / 2.0).floor();
                    let reach = if horizontal_double { gap } else { 0.0 };
                    if downward {
                        let from = if any_horizontal { my + reach } else { my };
                        bar(x, from, x + t, bottom);
                    } else {
                        let to = if any_horizontal {
                            my - reach + light
                        } else {
                            my + light
                        };
                        bar(x, top, x + t, to.max(my + light));
                    }
                }
            }
        }
    }

    /// A rounded corner: a ring of the line's width, its arc in the cell, clipped to it.
    fn corner(&mut self, rect: Rectangle, lines: BoxLines, mx: f32, my: f32, tint: Color) {
        let stroke = look::STROKE;
        let radius = (rect.width.min(rect.height) / 2.0).floor();
        let side = Size::new(rect.width * 3.0, rect.height * 3.0);
        let x = if lines.right != Weight::None {
            mx
        } else {
            mx + stroke - side.width
        };
        let y = if lines.down != Weight::None {
            my
        } else {
            my + stroke - side.height
        };
        let ring = Quad {
            bounds: Rectangle::new(iced::Point::new(x, y), side),
            border: Border {
                color: tint.into(),
                width: stroke,
                radius: radius.into(),
            },
            ..Quad::default()
        };
        <Renderer as renderer::Renderer>::with_layer(self.renderer, rect, |renderer| {
            <Renderer as renderer::Renderer>::fill_quad(
                renderer,
                ring,
                Background::Color(iced::Color::TRANSPARENT),
            );
        });
    }

    pub fn text(
        &mut self,
        line: usize,
        column: usize,
        width: usize,
        text: String,
        fg: Color,
        flags: Flags,
    ) {
        let rect = self.geometry.rect(line, column, width);
        if flags.intersects(Flags::ALL_UNDERLINES) {
            self.stroke(rect, 0.86, fg);
        }
        if flags.contains(Flags::STRIKEOUT) {
            self.stroke(rect, 0.5, fg);
        }
        if text.trim().is_empty() {
            return;
        }
        let ascii = text.is_ascii();
        let size = typography::at_least_a_pixel(self.font_size);
        self.renderer.fill_text(
            core_text::Text {
                content: text,
                // Room for a wider fallback glyph: what passes the cells is clipped by the pane.
                bounds: Size::new(rect.width + self.geometry.cell.0, rect.height),
                size: Pixels(size),
                line_height: LineHeight::Absolute(Pixels(self.geometry.cell.1)),
                font: face(flags),
                align_x: core_text::Alignment::Left,
                align_y: alignment::Vertical::Top,
                // ASCII without shaping: no ligature ever joins two cells, unless they are
                // asked for (lot T-12; JetBrains Mono's keep the cells' advance).
                shaping: if ascii && !ligatures() {
                    Shaping::Basic
                } else {
                    Shaping::Advanced
                },
                wrapping: Wrapping::None,
            },
            rect.position(),
            fg.into(),
            self.clip,
        );
    }

    /// A line across `rect` at `at` of its height, on a whole pixel.
    pub fn stroke(&mut self, rect: Rectangle, at: f32, tint: Color) {
        let bounds = Rectangle {
            y: (rect.y + rect.height * at).round(),
            height: look::STROKE,
            ..rect
        };
        fill(self.renderer, bounds, tint);
    }

    /// Paints the cells of `range` (grid points, the view scrolled by `offset`), line by line.
    pub fn range(&mut self, range: &Match, offset: usize, tint: Color) {
        self.each_line(range, offset, |painter, rect| {
            fill(painter.renderer, rect, tint)
        });
    }

    pub fn underline(&mut self, range: &Match, offset: usize, tint: Color) {
        self.each_line(range, offset, |painter, rect| {
            painter.stroke(rect, 0.9, tint)
        });
    }

    fn each_line(
        &mut self,
        range: &Match,
        offset: usize,
        mut paint: impl FnMut(&mut Self, Rectangle),
    ) {
        let columns = self.geometry.size.columns;
        let (start, end) = (*range.start(), *range.end());
        for line in start.line.0..=end.line.0 {
            let screen = line + offset as i32;
            if !(0..self.geometry.size.lines as i32).contains(&screen) {
                continue;
            }
            let first = if line == start.line.0 {
                start.column.0
            } else {
                0
            };
            let last = if line == end.line.0 {
                end.column.0
            } else {
                columns - 1
            };
            if last < first {
                continue;
            }
            let rect = self
                .geometry
                .snapped(screen as usize, first, last - first + 1);
            paint(self, rect);
        }
    }

    /// The cursor over `rect`; the text under a block cursor drawn again in its color.
    pub fn cursor(&mut self, rect: Rectangle, shape: CursorShape, under: Option<Styled>) {
        let tint = self.colors.cursor;
        match shape {
            CursorShape::Block => {
                fill(self.renderer, rect, tint);
                if let Some(cell) = under {
                    let line =
                        ((rect.y - self.geometry.origin.y) / self.geometry.cell.1).round() as usize;
                    let text_color = self.colors.cursor_text;
                    self.text(
                        line,
                        cell.column,
                        cell.width,
                        cell.text,
                        text_color,
                        cell.flags,
                    );
                }
            }
            CursorShape::Beam => fill(
                self.renderer,
                Rectangle {
                    width: look::CURSOR_BEAM,
                    ..rect
                },
                tint,
            ),
            CursorShape::Underline => fill(
                self.renderer,
                Rectangle {
                    y: rect.y + rect.height - look::CURSOR_BEAM,
                    height: look::CURSOR_BEAM,
                    ..rect
                },
                tint,
            ),
            CursorShape::HollowBlock => {
                let side = look::STROKE;
                let edges = [
                    Rectangle {
                        height: side,
                        ..rect
                    },
                    Rectangle {
                        y: rect.y + rect.height - side,
                        height: side,
                        ..rect
                    },
                    Rectangle {
                        width: side,
                        ..rect
                    },
                    Rectangle {
                        x: rect.x + rect.width - side,
                        width: side,
                        ..rect
                    },
                ];
                for edge in edges {
                    fill(self.renderer, edge, tint);
                }
            }
            CursorShape::Hidden => {}
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn frames_are_drawn_and_other_characters_left_to_the_font() {
        let corner = box_lines('┌').unwrap();
        assert_eq!(
            (corner.left, corner.right, corner.up, corner.down),
            (Weight::None, Weight::Light, Weight::None, Weight::Light)
        );
        assert_eq!(box_lines('╋').unwrap().up, Weight::Heavy);
        let double = box_lines('╬').unwrap();
        assert!([double.left, double.right, double.up, double.down] == [Weight::Double; 4]);
        assert_eq!(box_lines('╤').unwrap().down, Weight::Light);
        assert_eq!(box_lines('╤').unwrap().left, Weight::Double);
        assert!(box_lines('╭').unwrap().round);
        assert_eq!(box_lines('┄').unwrap().dashes, 3);
        assert_eq!(box_lines('╳'), None);
        assert_eq!(box_lines('a'), None);
        assert_eq!(block_element('▄'), Some(Block::Parts(&[(0, 4, 8, 8)])));
        assert_eq!(block_element('▒'), Some(Block::Shade(0.5)));
        assert_eq!(block_element('x'), None);
    }

    #[test]
    fn neighbouring_cells_share_their_edges_on_whole_pixels() {
        let geometry = Geometry {
            origin: iced::Point::new(16.4, 10.0),
            cell: (7.5, 20.0),
            size: GridSize {
                columns: 80,
                lines: 24,
            },
        };
        for column in 0..20 {
            let a = geometry.snapped(0, column, 1);
            let b = geometry.snapped(0, column + 1, 1);
            assert_eq!(a.x + a.width, b.x);
            assert_eq!(a.x.fract(), 0.0);
            assert!((a.width - 7.5).abs() <= 0.5);
        }
    }

    #[test]
    fn bold_and_italic_take_their_own_faces() {
        assert_eq!(face(Flags::BOLD).weight, typography::code_bold().weight);
        assert_eq!(face(Flags::empty()).weight, typography::code().weight);
        assert_eq!(face(Flags::ITALIC | Flags::BOLD).style, font::Style::Italic);
    }
}

/// Lot Q-281: a TAB moves to the next stop, and its cell is room, not a glyph.
#[cfg(test)]
mod tabs {
    use alacritty_terminal::grid::Dimensions;
    use alacritty_terminal::index::Line;

    use super::*;
    use crate::pane::Pane;

    fn fed(columns: usize, text: &str) -> Pane {
        let pane = Pane::detached(1, GridSize { columns, lines: 6 }, (8.0, 18.0));
        pane.feed(text.as_bytes());
        pane
    }

    /// The drawn text of `line`, a cell a character, and the cursor's column.
    fn drawn(pane: &Pane, line: i32) -> (String, usize) {
        let term = pane.term.lock();
        let row = styled_row(&term.grid()[Line(line)], look::colors());
        let mut text = String::new();
        for cell in &row {
            while text.chars().count() < cell.column {
                text.push('·');
            }
            text.push_str(&cell.text);
        }
        (text, term.grid().cursor.point.column.0)
    }

    #[test]
    fn a_tab_reaches_the_next_multiple_of_eight_and_draws_no_glyph() {
        let pane = fed(40, "a\tb");
        let (text, _) = drawn(&pane, 0);
        assert_eq!(&text[..9], "a       b", "{text:?}");
        assert!(!text.contains('\t'), "{text:?}");
        // From a stop, to the next one; past the last, the last column.
        let pane = fed(20, "\t\t\tx");
        assert_eq!(drawn(&pane, 0).0.find('x'), Some(19));
        let pane = fed(40, "12345678\t");
        assert_eq!(drawn(&pane, 0).1, 16);
    }

    #[test]
    fn printf_a_tab_b_puts_b_at_column_eight() {
        // What `printf 'a\tb'` writes.
        let pane = fed(80, "a\x09b");
        let term = pane.term.lock();
        assert_eq!(term.grid()[Line(0)][Column(8)].c, 'b');
        assert_eq!(term.grid().cursor.point.column.0, 9);
    }

    #[test]
    fn the_stops_set_cleared_and_crossed_by_sequences() {
        // HTS at 3 (ESC H), then HT from 0 stops there.
        let pane = fed(40, "abc\x1bH\rx\ty");
        assert_eq!(drawn(&pane, 0).0.find('y'), Some(3));
        // TBC 3 clears them all: a tab goes to the last column.
        let pane = fed(40, "\x1b[3g\tz");
        assert_eq!(drawn(&pane, 0).0.find('z'), Some(39));
        // CHT 2 (CSI I) crosses two stops; CBT 2 (CSI Z) goes back two, from 17 to 8.
        let pane = fed(40, "\x1b[2Ic\x1b[2Zd");
        let (text, _) = drawn(&pane, 0);
        assert_eq!(text.find('c'), Some(16), "{text:?}");
        assert_eq!(text.find('d'), Some(8), "{text:?}");
    }

    #[test]
    fn ls_columns_are_aligned_on_the_stops() {
        // GNU ls on a terminal: names padded with tabs to columns of 16 here.
        let pane = fed(
            48,
            "cargo-target\tclaude.tar.gz\twt-G-08\r\npkg\t\tscripts\t\twt-lot\r\n",
        );
        for (line, starts) in [(0, [0, 16, 32]), (1, [0, 16, 32])] {
            let (text, _) = drawn(&pane, line);
            let words: Vec<usize> = text
                .char_indices()
                .filter(|&(i, c)| c != ' ' && (i == 0 || text.as_bytes()[i - 1] == b' '))
                .map(|(i, _)| i)
                .collect();
            assert_eq!(words, starts, "{text:?}");
        }
    }

    #[test]
    fn a_line_longer_than_the_width_wraps() {
        let pane = fed(10, "0123456789abcde\r\n");
        let term = pane.term.lock();
        assert_eq!(term.columns(), 10);
        assert!(
            term.grid()[Line(0)][Column(9)]
                .flags
                .contains(Flags::WRAPLINE)
        );
        assert_eq!(term.grid()[Line(1)][Column(0)].c, 'a');
        assert_eq!(term.grid()[Line(1)][Column(4)].c, 'e');
        drop(term);
        // Without autowrap (DECAWM off), the last column is overwritten instead.
        let pane = fed(10, "\x1b[?7l0123456789abcde");
        let term = pane.term.lock();
        assert_eq!(term.grid()[Line(0)][Column(9)].c, 'e');
        assert!(term.grid()[Line(1)].is_clear());
    }
}
