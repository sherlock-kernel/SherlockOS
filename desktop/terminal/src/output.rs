//! The output of a finished block: its copied rows drawn as the grid draws its cells, as tall
//! as them. A drag selects text in it; the selection goes to the primary selection and stays
//! for « Copier » (Ctrl + Shift + C) until another one. With Ctrl held, the link under the
//! pointer is underlined, and a click opens it (lot T-07b, `row_links`).

use alacritty_terminal::grid::Row;
use alacritty_terminal::term::cell::{Cell, Flags};
use iced::advanced::layout::{self, Layout};
use iced::advanced::renderer;
use iced::advanced::widget::{Tree, tree};
use iced::advanced::{Clipboard, Shell, Widget};
use iced::{Element, Event, Length, Rectangle, Renderer, Size, Theme, keyboard, mouse};
use sherlock_ui::terminal as look;

use crate::app::Message;
use crate::grid::cell_size;
use crate::paint::{Geometry, Painter, fill, styled_row};
use crate::pane::GridSize;

pub struct Output<'a> {
    rows: &'a [Row<Cell>],
    font_size: f32,
    /// What a selection reports: the pane and block.
    owner: (u64, u64),
    /// The block's folder, for the paths its output names.
    folder: Option<&'a std::path::Path>,
    /// The pane's pictures, that the rows may show (lot T-11).
    images: Option<&'a crate::graphics::Shared>,
}

pub fn output<'a>(
    rows: &'a [Row<Cell>],
    font_size: f32,
    owner: (u64, u64),
    folder: Option<&'a std::path::Path>,
) -> Output<'a> {
    Output {
        rows,
        font_size,
        owner,
        folder,
        images: None,
    }
}

impl<'a> Output<'a> {
    /// The pane's pictures, drawn where the rows mark them.
    pub fn images(mut self, images: &'a crate::graphics::Shared) -> Self {
        self.images = Some(images);
        self
    }
}

#[derive(Default)]
struct State {
    /// The cell pressed and the one under the pointer, while and after a drag.
    anchor: Option<(usize, usize)>,
    head: Option<(usize, usize)>,
    dragging: bool,
    /// Ctrl is held: the links show.
    ctrl: bool,
    /// The link under the pointer, while Ctrl is held.
    hovered: Option<crate::row_links::Found>,
}

impl Output<'_> {
    /// The link under `cursor`, if it is over the rows.
    fn link(
        &self,
        geometry: &Geometry,
        bounds: Rectangle,
        cursor: mouse::Cursor,
    ) -> Option<crate::row_links::Found> {
        let at = cursor.position_over(bounds)?;
        let (line, column, _) = geometry.cell_at(at);
        crate::row_links::at(self.rows, (line, column), self.folder)
    }

    fn columns(&self) -> usize {
        self.rows.iter().map(Row::len).max().unwrap_or(1)
    }

    fn geometry(&self, bounds: Rectangle) -> Geometry {
        Geometry {
            origin: bounds.position(),
            cell: cell_size(self.font_size),
            size: GridSize {
                columns: self.columns().max(1),
                lines: self.rows.len().max(1),
            },
        }
    }

    /// The text from `start` to `end` (line, column), both included, in reading order.
    fn text(&self, start: (usize, usize), end: (usize, usize)) -> String {
        let (start, end) = if start <= end {
            (start, end)
        } else {
            (end, start)
        };
        let mut out = String::new();
        let last = end.0.min(self.rows.len().saturating_sub(1));
        for (line, row) in self.rows.iter().enumerate().take(last + 1).skip(start.0) {
            let from = if line == start.0 { start.1 } else { 0 };
            let to = if line == end.0 {
                end.1.min(row.len().saturating_sub(1))
            } else {
                row.len().saturating_sub(1)
            };
            let text = crate::blocks::row_text(row, from, to);
            out.push_str(text.trim_end());
            let wrapped = row
                .last()
                .is_some_and(|c| c.flags.contains(Flags::WRAPLINE));
            if line != end.0 && !wrapped {
                out.push('\n');
            }
        }
        out
    }
}

impl Widget<Message, Theme, Renderer> for Output<'_> {
    fn tag(&self) -> tree::Tag {
        tree::Tag::of::<State>()
    }

    fn state(&self) -> tree::State {
        tree::State::new(State::default())
    }

    fn size(&self) -> Size<Length> {
        let height = self.rows.len() as f32 * cell_size(self.font_size).1;
        Size::new(Length::Fill, Length::Fixed(height))
    }

    fn layout(
        &mut self,
        _tree: &mut Tree,
        _renderer: &Renderer,
        limits: &layout::Limits,
    ) -> layout::Node {
        let size = self.size();
        layout::Node::new(limits.resolve(size.width, size.height, Size::ZERO))
    }

    fn update(
        &mut self,
        tree: &mut Tree,
        event: &Event,
        layout: Layout<'_>,
        cursor: mouse::Cursor,
        _renderer: &Renderer,
        _clipboard: &mut dyn Clipboard,
        shell: &mut Shell<'_, Message>,
        _viewport: &Rectangle,
    ) {
        let state = tree.state.downcast_mut::<State>();
        let geometry = self.geometry(layout.bounds());
        match event {
            Event::Keyboard(keyboard::Event::ModifiersChanged(modifiers)) => {
                state.ctrl = modifiers.control();
                let hovered = if state.ctrl {
                    self.link(&geometry, layout.bounds(), cursor)
                } else {
                    None
                };
                if hovered != state.hovered {
                    state.hovered = hovered;
                    shell.request_redraw();
                }
            }
            Event::Mouse(mouse::Event::ButtonPressed(mouse::Button::Left))
                if state.ctrl && state.hovered.is_some() =>
            {
                if let Some(found) = state.hovered.clone() {
                    shell.publish(Message::OutputLink(self.owner.0, found.target));
                    shell.capture_event();
                }
            }
            Event::Mouse(mouse::Event::ButtonPressed(mouse::Button::Left)) => {
                if let Some(at) = cursor.position_over(layout.bounds()) {
                    let (line, column, _) = geometry.cell_at(at);
                    state.anchor = Some((line, column));
                    state.head = None;
                    state.dragging = true;
                    shell.request_redraw();
                } else if state.anchor.is_some() {
                    state.anchor = None;
                    state.head = None;
                    shell.request_redraw();
                }
            }
            Event::Mouse(mouse::Event::CursorMoved { .. }) if state.ctrl && !state.dragging => {
                let hovered = self.link(&geometry, layout.bounds(), cursor);
                if hovered != state.hovered {
                    state.hovered = hovered;
                    shell.request_redraw();
                }
            }
            Event::Mouse(mouse::Event::CursorMoved { .. }) if state.dragging => {
                if let Some(at) = cursor.position() {
                    let (line, column, _) = geometry.cell_at(at);
                    state.head = Some((line, column));
                    shell.request_redraw();
                }
            }
            Event::Mouse(mouse::Event::ButtonReleased(mouse::Button::Left)) if state.dragging => {
                state.dragging = false;
                if let (Some(anchor), Some(head)) = (state.anchor, state.head)
                    && anchor != head
                {
                    let text = self.text(anchor, head);
                    shell.publish(Message::OutputSelected(self.owner, text));
                } else {
                    state.anchor = None;
                }
            }
            _ => {}
        }
    }

    fn mouse_interaction(
        &self,
        tree: &Tree,
        layout: Layout<'_>,
        cursor: mouse::Cursor,
        _viewport: &Rectangle,
        _renderer: &Renderer,
    ) -> mouse::Interaction {
        let state = tree.state.downcast_ref::<State>();
        if state.ctrl && state.hovered.is_some() && cursor.is_over(layout.bounds()) {
            mouse::Interaction::Pointer
        } else if cursor.is_over(layout.bounds()) {
            mouse::Interaction::Text
        } else {
            mouse::Interaction::None
        }
    }

    fn draw(
        &self,
        tree: &Tree,
        renderer: &mut Renderer,
        _theme: &Theme,
        _style: &renderer::Style,
        layout: Layout<'_>,
        _cursor: mouse::Cursor,
        viewport: &Rectangle,
    ) {
        let state = tree.state.downcast_ref::<State>();
        let bounds = layout.bounds();
        let Some(visible) = bounds.intersection(viewport) else {
            return;
        };
        let colors = look::colors();
        let geometry = self.geometry(bounds);
        let first = ((visible.y - bounds.y) / geometry.cell.1).floor().max(0.0) as usize;
        let last = (((visible.y + visible.height - bounds.y) / geometry.cell.1).ceil() as usize)
            .min(self.rows.len());
        let lines: Vec<_> = (first..last)
            .map(|line| (line, styled_row(&self.rows[line], colors)))
            .collect();
        let mut painter = Painter {
            renderer,
            geometry: &geometry,
            colors,
            font_size: self.font_size,
            clip: bounds,
        };
        for (line, row) in &lines {
            painter.backgrounds(*line, row);
        }
        if let (Some(anchor), Some(head)) = (state.anchor, state.head) {
            let (start, end) = if anchor <= head {
                (anchor, head)
            } else {
                (head, anchor)
            };
            for line in start.0.max(first)..=end.0.min(last.saturating_sub(1)) {
                let from = if line == start.0 { start.1 } else { 0 };
                let to = if line == end.0 {
                    end.1
                } else {
                    geometry.size.columns - 1
                };
                if to >= from {
                    fill(
                        painter.renderer,
                        geometry.snapped(line, from, to - from + 1),
                        colors.selection,
                    );
                }
            }
        }
        for (line, row) in &lines {
            painter.texts(*line, row);
        }
        if let Some(images) = self.images {
            let store = images
                .lock()
                .unwrap_or_else(std::sync::PoisonError::into_inner);
            if !store.placements.is_empty() {
                painter.pictures(0, self.rows.iter(), &store);
            }
        }
        if let Some(found) = state.hovered.as_ref().filter(|_| state.ctrl) {
            use alacritty_terminal::index::{Column, Line, Point};
            let point =
                |(line, column): (usize, usize)| Point::new(Line(line as i32), Column(column));
            painter.underline(&(point(found.start)..=point(found.end)), 0, colors.link);
        }
    }
}

impl<'a> From<Output<'a>> for Element<'a, Message> {
    fn from(output: Output<'a>) -> Self {
        Element::new(output)
    }
}
