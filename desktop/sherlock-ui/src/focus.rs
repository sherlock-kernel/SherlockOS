//! Keyboard focus for the components iced 0.14 cannot focus (buttons, toggles, menu entries).
//!
//! `Focusable` wraps a widget: it registers with iced's focus operations, triggers its action
//! on Enter or Space, and draws the focus ring. The program moves the focus around:
//! `keyboard::listen().filter_map(focus::tab)` then `focus::advance` in its `update`.

use iced::advanced::layout::{self, Layout};
use iced::advanced::renderer::{self, Quad};
use iced::advanced::widget::{Operation, Tree, operation, tree};
use iced::advanced::{Clipboard, Shell, Widget, mouse, overlay};
use iced::keyboard::{self, Key, key::Named};
use iced::{Background, Element, Event, Length, Rectangle, Renderer, Size, Task, Theme, Vector};
use iced::{border, widget};

use crate::metrics;

/// Direction of the focus move.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Direction {
    Next,
    Previous,
}

/// Tab moves forward, Shift + Tab moves back. To pass to `keyboard::listen().filter_map`.
pub fn tab(event: keyboard::Event) -> Option<Direction> {
    match event {
        keyboard::Event::KeyPressed {
            key: Key::Named(Named::Tab),
            modifiers,
            ..
        } if modifiers.shift() => Some(Direction::Previous),
        keyboard::Event::KeyPressed {
            key: Key::Named(Named::Tab),
            ..
        } => Some(Direction::Next),
        _ => None,
    }
}

/// Moves the focus to the next or previous component.
pub fn advance<T>(direction: Direction) -> Task<T> {
    match direction {
        Direction::Next => widget::operation::focus_next(),
        Direction::Previous => widget::operation::focus_previous(),
    }
}

/// Moves the focus `steps` components, one after the other, then scrolls what took it into
/// view.
pub fn advance_by<T: Send + 'static>(direction: Direction, steps: usize) -> Task<T> {
    (0..steps)
        .fold(Task::none(), |all, _| all.chain(advance(direction)))
        .chain(seen())
}

/// `advance`, then what took the focus scrolled into view (lot UX-09): in a page longer than
/// its window, Tab would otherwise put the focus on a component nobody sees.
pub fn advance_seen<T: Send + 'static>(direction: Direction) -> Task<T> {
    advance(direction).chain(seen())
}

/// Scrolls the component that has the focus into view.
pub fn seen<T: Send + 'static>() -> Task<T> {
    iced::advanced::widget::operate(reveal()).discard()
}

/// A scroller around the focused component: its place in the walk of the interface, its
/// viewport, its content and its scroll.
type Scroller = (usize, Rectangle, Rectangle, Vector);

/// Where the focused component is, and the scrollers it is in, the outermost first.
#[derive(Default)]
struct Found {
    /// The scrollers met so far, and the depth of the walk where each was met.
    open: Vec<(Scroller, usize)>,
    met: usize,
    depth: usize,
    around: Vec<Scroller>,
    focused: Option<Rectangle>,
}

impl Operation<(Vec<Scroller>, Option<Rectangle>)> for Found {
    fn traverse(
        &mut self,
        operate: &mut dyn FnMut(&mut dyn Operation<(Vec<Scroller>, Option<Rectangle>)>),
    ) {
        self.depth += 1;
        operate(self);
        self.depth -= 1;
        // A scroller walks its content right after it names itself: that walk ends here.
        while self.open.last().is_some_and(|(_, at)| *at >= self.depth) {
            self.open.pop();
        }
    }

    fn scrollable(
        &mut self,
        _id: Option<&widget::Id>,
        bounds: Rectangle,
        content: Rectangle,
        translation: Vector,
        _state: &mut dyn operation::Scrollable,
    ) {
        self.open
            .push(((self.met, bounds, content, translation), self.depth));
        self.met += 1;
    }

    fn focusable(
        &mut self,
        _id: Option<&widget::Id>,
        bounds: Rectangle,
        state: &mut dyn operation::Focusable,
    ) {
        if state.is_focused() {
            self.focused = Some(bounds);
            self.around = self.open.iter().map(|(scroller, _)| *scroller).collect();
        }
    }

    fn finish(&self) -> operation::Outcome<(Vec<Scroller>, Option<Rectangle>)> {
        operation::Outcome::Some((self.around.clone(), self.focused))
    }
}

/// The scroll each of `scrollers` (the outermost first) needs for `focused` to be seen whole,
/// with `margin` around it for the focus ring: the place of the scroller and its new scroll,
/// only for those that must move.
fn offsets(scrollers: &[Scroller], focused: Rectangle, margin: f32) -> Vec<(usize, f32)> {
    let mut seen = focused;
    let mut moves = Vec::new();
    for (place, bounds, content, translation) in scrollers.iter().rev() {
        let top = seen.y - margin - bounds.y;
        let bottom = seen.y + seen.height + margin - (bounds.y + bounds.height);
        let max = (content.height - bounds.height).max(0.0);
        let offset = if top < translation.y {
            top
        } else if bottom > translation.y {
            bottom
        } else {
            translation.y
        }
        .clamp(0.0, max);
        if offset != translation.y {
            moves.push((*place, offset));
        }
        // As the scroller around sees it: moved, and cut to the viewport.
        seen = Rectangle {
            y: seen.y - offset,
            ..seen
        }
        .intersection(bounds)
        .unwrap_or(*bounds);
    }
    moves
}

/// Gives each scroller of `moves` its scroll, by its place in the walk.
struct Scrolls {
    moves: Vec<(usize, f32)>,
    met: usize,
}

impl Operation for Scrolls {
    fn traverse(&mut self, operate: &mut dyn FnMut(&mut dyn Operation)) {
        operate(self);
    }

    fn scrollable(
        &mut self,
        _id: Option<&widget::Id>,
        _bounds: Rectangle,
        _content: Rectangle,
        _translation: Vector,
        state: &mut dyn operation::Scrollable,
    ) {
        if let Some((_, y)) = self.moves.iter().find(|(place, _)| *place == self.met) {
            state.scroll_to(widget::scrollable::AbsoluteOffset {
                x: None,
                y: Some(*y),
            });
        }
        self.met += 1;
    }
}

/// Scrolls every scroller around the focused component so that it shows whole, its ring
/// included. Nothing moves when it already does, or when nothing has the focus.
pub fn reveal() -> impl Operation {
    operation::then(Found::default(), |(scrollers, focused)| {
        let margin = 2.0 * (metrics::FOCUS_RING_GAP + metrics::FOCUS_RING_WIDTH);
        let moves = match focused {
            Some(focused) => offsets(&scrollers, focused, margin),
            None => Vec::new(),
        };
        Scrolls { moves, met: 0 }
    })
}

/// An arrow key, for a component among its like: the cards of a grid, the rows of a list
/// (lot UX-09). Tab walks every stop of the window; the arrows go where they point.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Arrow {
    Left,
    Right,
    Up,
    Down,
}

/// Where `arrow` leads from the component at `index`, among `count` components that follow
/// one another in the focus order and are laid in rows of `columns` (1 for a list): so many
/// steps of the focus, forward or back. Nothing at an edge: the focus stays where it is
/// instead of leaving the grid for whatever stands before or after it.
pub fn grid_step(
    arrow: Arrow,
    index: usize,
    count: usize,
    columns: usize,
) -> Option<(Direction, usize)> {
    let columns = columns.max(1);
    match arrow {
        Arrow::Left if !index.is_multiple_of(columns) => Some((Direction::Previous, 1)),
        Arrow::Right if index % columns + 1 < columns && index + 1 < count => {
            Some((Direction::Next, 1))
        }
        Arrow::Up if index >= columns => Some((Direction::Previous, columns)),
        Arrow::Down if index + columns < count => Some((Direction::Next, columns)),
        _ => None,
    }
}

/// The focus stops of an interface, in the order Tab walks them, and the one that has the
/// focus: `ui.operate(&renderer, &mut stops)`. For the tests of the programs (« every control
/// is reached by Tab, in order », « what has the focus is seen »).
#[derive(Debug, Default)]
pub struct Stops {
    /// Where each stop is laid, before any scroll.
    pub bounds: Vec<Rectangle>,
    /// Whether each stop shows whole in the scrollers around it, as they are scrolled.
    pub shown: Vec<bool>,
    pub focused: Option<usize>,
    /// The viewport and the scroll of the scrollers around, and the depth where each was met.
    open: Vec<(Rectangle, Vector, usize)>,
    depth: usize,
}

impl Operation for Stops {
    fn traverse(&mut self, operate: &mut dyn FnMut(&mut dyn Operation)) {
        self.depth += 1;
        operate(self);
        self.depth -= 1;
        while self.open.last().is_some_and(|(_, _, at)| *at >= self.depth) {
            self.open.pop();
        }
    }

    fn scrollable(
        &mut self,
        _id: Option<&widget::Id>,
        bounds: Rectangle,
        _content: Rectangle,
        translation: Vector,
        _state: &mut dyn operation::Scrollable,
    ) {
        self.open.push((bounds, translation, self.depth));
    }

    fn focusable(
        &mut self,
        _id: Option<&widget::Id>,
        bounds: Rectangle,
        state: &mut dyn operation::Focusable,
    ) {
        if state.is_focused() {
            self.focused = Some(self.bounds.len());
        }
        let mut top = bounds.y;
        let mut shown = true;
        for (viewport, scrolled, _) in self.open.iter().rev() {
            top -= scrolled.y;
            let inside = top >= viewport.y - 0.5
                && top + bounds.height <= viewport.y + viewport.height + 0.5;
            shown = shown && inside;
        }
        self.bounds.push(bounds);
        self.shown.push(shown);
    }
}

/// A widget that takes the keyboard focus.
pub struct Focusable<'a, Message> {
    content: Element<'a, Message>,
    on_activate: Option<Message>,
    radius: f32,
    ring: bool,
    id: Option<widget::Id>,
    tab_stop: bool,
    on_arrow: Option<Box<dyn Fn(Arrow) -> Option<Message> + 'a>>,
    /// Sent after what an arrow sent.
    after_arrow: Option<Message>,
    /// A stop without an action of its own (`Focusable::stop`).
    always: bool,
    /// Enter and Space press the content where it stands.
    press_through: bool,
}

impl<'a, Message> Focusable<'a, Message> {
    /// `on_activate` fires on Enter or Space. Without an action, the widget is disabled and
    /// does not take the focus. `radius` is the widget's, which the ring follows.
    pub fn new(
        content: impl Into<Element<'a, Message>>,
        on_activate: Option<Message>,
        radius: f32,
    ) -> Self {
        Self {
            content: content.into(),
            on_activate,
            radius,
            ring: false,
            id: None,
            tab_stop: true,
            on_arrow: None,
            after_arrow: None,
            always: false,
            press_through: false,
        }
    }

    /// A stop of Tab without an action of its own (lot UX-09): a slider or a dropdown, which
    /// the arrows change (`on_arrow`). The pointer is the content's, as without the wrapper.
    pub fn stop(content: impl Into<Element<'a, Message>>, radius: f32) -> Self {
        let mut stop = Self::new(content, None, radius);
        stop.always = true;
        stop
    }

    /// Enter and Space press the content as the pointer would, in its middle: for a content
    /// that needs to know where it is when pressed (`list_button`).
    pub fn press_through(mut self) -> Self {
        self.press_through = true;
        self
    }

    /// A message sent after each one an arrow sent: the release of a slider that tells its
    /// owner when it is let go.
    pub fn after_arrow(mut self, message: Option<Message>) -> Self {
        self.after_arrow = message;
        self
    }

    /// What an arrow key sends while this component has the focus (lot UX-09); nothing sent,
    /// the key is left to whoever wants it. See `grid_step`.
    pub fn on_arrow(mut self, to: impl Fn(Arrow) -> Option<Message> + 'a) -> Self {
        self.on_arrow = Some(Box::new(to));
        self
    }

    /// The id `widget::operation::focus` gives the focus to.
    pub fn id(mut self, id: impl Into<widget::Id>) -> Self {
        self.id = Some(id.into());
        self
    }

    /// `false`: Tab passes it by and no operation focuses it, but it stays enabled for the
    /// pointer. A row of choices of which only the chosen one is a stop, the arrows moving the
    /// choice (a radio group).
    pub fn tab_stop(mut self, tab_stop: bool) -> Self {
        self.tab_stop = tab_stop;
        self
    }

    /// Whether the focus can reach it.
    fn reachable(&self) -> bool {
        (self.on_activate.is_some() || self.always) && self.tab_stop
    }

    /// Draws the ring even without focus: used by the gallery.
    pub fn ring(mut self, ring: bool) -> Self {
        self.ring = ring;
        self
    }
}

#[derive(Default)]
struct State {
    focused: bool,
}

impl operation::Focusable for State {
    fn is_focused(&self) -> bool {
        self.focused
    }

    fn focus(&mut self) {
        self.focused = true;
    }

    fn unfocus(&mut self) {
        self.focused = false;
    }
}

impl<Message: Clone> Widget<Message, Theme, Renderer> for Focusable<'_, Message> {
    fn tag(&self) -> tree::Tag {
        tree::Tag::of::<State>()
    }

    fn state(&self) -> tree::State {
        tree::State::new(State::default())
    }

    fn children(&self) -> Vec<Tree> {
        vec![Tree::new(&self.content)]
    }

    fn diff(&self, tree: &mut Tree) {
        // A component that becomes disabled, or no longer a stop, while it has the focus loses
        // it.
        if !self.reachable() {
            tree.state.downcast_mut::<State>().focused = false;
        }
        tree.diff_children(std::slice::from_ref(&self.content));
    }

    fn size(&self) -> Size<Length> {
        self.content.as_widget().size()
    }

    fn layout(
        &mut self,
        tree: &mut Tree,
        renderer: &Renderer,
        limits: &layout::Limits,
    ) -> layout::Node {
        self.content
            .as_widget_mut()
            .layout(&mut tree.children[0], renderer, limits)
    }

    fn operate(
        &mut self,
        tree: &mut Tree,
        layout: Layout<'_>,
        renderer: &Renderer,
        operation: &mut dyn Operation,
    ) {
        let state = tree.state.downcast_mut::<State>();
        if self.reachable() {
            operation.focusable(self.id.as_ref(), layout.bounds(), state);
        } else {
            state.focused = false;
        }
        self.content
            .as_widget_mut()
            .operate(&mut tree.children[0], layout, renderer, operation);
    }

    fn update(
        &mut self,
        tree: &mut Tree,
        event: &Event,
        layout: Layout<'_>,
        cursor: mouse::Cursor,
        renderer: &Renderer,
        clipboard: &mut dyn Clipboard,
        shell: &mut Shell<'_, Message>,
        viewport: &Rectangle,
    ) {
        let state = tree.state.downcast_mut::<State>();
        match event {
            Event::Keyboard(keyboard::Event::KeyPressed {
                key: Key::Named(Named::Enter | Named::Space),
                repeat,
                ..
            }) if state.focused => {
                if let Some(message) = &self.on_activate {
                    // A key held down activates only once.
                    if !repeat {
                        shell.publish(message.clone());
                        // The control shows the press, as under a click (lot UX-32).
                        crate::animated::pulse(layout.bounds());
                        shell.request_redraw();
                    }
                    shell.capture_event();
                    return;
                }
                if self.press_through {
                    if !repeat {
                        let middle = mouse::Cursor::Available(layout.bounds().center());
                        let press = Event::Mouse(mouse::Event::ButtonPressed(mouse::Button::Left));
                        self.content.as_widget_mut().update(
                            &mut tree.children[0],
                            &press,
                            layout,
                            middle,
                            renderer,
                            clipboard,
                            shell,
                            viewport,
                        );
                    }
                    shell.capture_event();
                    return;
                }
            }
            Event::Keyboard(keyboard::Event::KeyPressed {
                key: Key::Named(named),
                modifiers,
                ..
            }) if state.focused && modifiers.is_empty() => {
                let arrow = match named {
                    Named::ArrowLeft => Some(Arrow::Left),
                    Named::ArrowRight => Some(Arrow::Right),
                    Named::ArrowUp => Some(Arrow::Up),
                    Named::ArrowDown => Some(Arrow::Down),
                    _ => None,
                };
                let sent = arrow
                    .zip(self.on_arrow.as_ref())
                    .and_then(|(arrow, to)| to(arrow));
                if let Some(message) = sent {
                    shell.publish(message);
                    if let Some(after) = &self.after_arrow {
                        shell.publish(after.clone());
                    }
                    shell.capture_event();
                    return;
                }
            }
            Event::Keyboard(keyboard::Event::KeyPressed {
                key: Key::Named(named),
                modifiers,
                ..
            }) if state.focused && modifiers.is_empty() => {
                let arrow = match named {
                    Named::ArrowLeft => Some(Arrow::Left),
                    Named::ArrowRight => Some(Arrow::Right),
                    Named::ArrowUp => Some(Arrow::Up),
                    Named::ArrowDown => Some(Arrow::Down),
                    _ => None,
                };
                let sent = arrow
                    .zip(self.on_arrow.as_ref())
                    .and_then(|(arrow, to)| to(arrow));
                if let Some(message) = sent {
                    shell.publish(message);
                    shell.capture_event();
                    return;
                }
            }
            // Like `:focus-visible` in a browser: the mouse clears the ring.
            Event::Mouse(mouse::Event::ButtonPressed(_)) => state.focused = false,
            _ => {}
        }
        self.content.as_widget_mut().update(
            &mut tree.children[0],
            event,
            layout,
            cursor,
            renderer,
            clipboard,
            shell,
            viewport,
        );
    }

    fn mouse_interaction(
        &self,
        tree: &Tree,
        layout: Layout<'_>,
        cursor: mouse::Cursor,
        viewport: &Rectangle,
        renderer: &Renderer,
    ) -> mouse::Interaction {
        let inner = self.content.as_widget().mouse_interaction(
            &tree.children[0],
            layout,
            cursor,
            viewport,
            renderer,
        );
        if self.always {
            return inner;
        }
        crate::pointer::control(
            inner,
            cursor.is_over(layout.bounds()),
            self.on_activate.is_some(),
        )
    }

    fn draw(
        &self,
        tree: &Tree,
        renderer: &mut Renderer,
        theme: &Theme,
        style: &renderer::Style,
        layout: Layout<'_>,
        cursor: mouse::Cursor,
        viewport: &Rectangle,
    ) {
        self.content.as_widget().draw(
            &tree.children[0],
            renderer,
            theme,
            style,
            layout,
            cursor,
            viewport,
        );
        if self.ring || tree.state.downcast_ref::<State>().focused {
            let gap = metrics::FOCUS_RING_GAP + metrics::FOCUS_RING_WIDTH;
            let b = layout.bounds();
            let bounds = Rectangle::new(
                b.position() - Vector::new(gap, gap),
                b.size().expand([2.0 * gap, 2.0 * gap]),
            );
            let edge = border::width(metrics::FOCUS_RING_WIDTH)
                .color(crate::theme::palette(theme).focus_ring)
                .rounded(self.radius + gap);
            let quad = Quad {
                bounds,
                border: edge,
                ..Quad::default()
            };
            iced::advanced::Renderer::fill_quad(
                renderer,
                quad,
                Background::Color(iced::Color::TRANSPARENT),
            );
        }
    }

    fn overlay<'b>(
        &'b mut self,
        tree: &'b mut Tree,
        layout: Layout<'b>,
        renderer: &Renderer,
        viewport: &Rectangle,
        translation: Vector,
    ) -> Option<overlay::Element<'b, Message, Theme, Renderer>> {
        self.content.as_widget_mut().overlay(
            &mut tree.children[0],
            layout,
            renderer,
            viewport,
            translation,
        )
    }
}

impl<'a, Message: Clone + 'a> From<Focusable<'a, Message>> for Element<'a, Message> {
    fn from(focusable: Focusable<'a, Message>) -> Self {
        Element::new(focusable)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn rect(y: f32, height: f32) -> Rectangle {
        Rectangle {
            x: 0.0,
            y,
            width: 100.0,
            height,
        }
    }

    /// Lot UX-09: what takes the focus below or above the window is scrolled to, no further
    /// than needed, and what shows already moves nothing.
    #[test]
    fn what_takes_the_focus_is_scrolled_into_view() {
        // A page 400 high that shows 100 of it, from y = 50.
        let page = |scrolled: f32| {
            (
                0,
                rect(50.0, 100.0),
                rect(50.0, 400.0),
                Vector::new(0.0, scrolled),
            )
        };
        // Below: scrolled until its bottom, and the margin, are in.
        assert_eq!(offsets(&[page(0.0)], rect(200.0, 20.0), 4.0), [(0, 74.0)]);
        // Above: scrolled back until its top, and the margin, are in.
        assert_eq!(offsets(&[page(200.0)], rect(100.0, 20.0), 4.0), [(0, 46.0)]);
        // Seen whole: nothing moves.
        assert_eq!(offsets(&[page(60.0)], rect(150.0, 20.0), 4.0), []);
        // Never past the ends of the content.
        assert_eq!(offsets(&[page(100.0)], rect(52.0, 20.0), 4.0), [(0, 0.0)]);
        assert_eq!(offsets(&[page(0.0)], rect(440.0, 10.0), 4.0), [(0, 300.0)]);
        // A list in a page: the list first, then the page for where the list shows it.
        let outer = (0, rect(0.0, 100.0), rect(0.0, 500.0), Vector::new(0.0, 0.0));
        let inner = (
            1,
            rect(150.0, 50.0),
            rect(150.0, 300.0),
            Vector::new(0.0, 0.0),
        );
        let moves = offsets(&[outer, inner], rect(300.0, 20.0), 0.0);
        assert_eq!(moves, [(1, 120.0), (0, 100.0)]);
    }

    /// Lot UX-09: an arrow goes to the cell it points at, and stays at an edge instead of
    /// leaving the grid.
    #[test]
    fn an_arrow_goes_to_the_cell_it_points_at_and_stops_at_the_edges() {
        // Seven cells in rows of three:  0 1 2 / 3 4 5 / 6.
        let step = |arrow, index| grid_step(arrow, index, 7, 3);
        assert_eq!(step(Arrow::Right, 0), Some((Direction::Next, 1)));
        assert_eq!(step(Arrow::Left, 1), Some((Direction::Previous, 1)));
        assert_eq!(step(Arrow::Down, 1), Some((Direction::Next, 3)));
        assert_eq!(step(Arrow::Up, 4), Some((Direction::Previous, 3)));
        // The edges: the start and the end of a row, the first and the last rows.
        assert_eq!(step(Arrow::Left, 0), None);
        assert_eq!(step(Arrow::Left, 3), None, "not to the row above");
        assert_eq!(step(Arrow::Right, 2), None, "not to the row below");
        assert_eq!(step(Arrow::Right, 6), None, "the last cell");
        assert_eq!(step(Arrow::Up, 2), None);
        assert_eq!(step(Arrow::Down, 6), None);
        assert_eq!(
            step(Arrow::Down, 4),
            None,
            "no cell under it in the short row"
        );
        assert_eq!(step(Arrow::Down, 3), Some((Direction::Next, 3)));
        // A list is a grid of one column: up and down only.
        assert_eq!(grid_step(Arrow::Down, 0, 3, 1), Some((Direction::Next, 1)));
        assert_eq!(
            grid_step(Arrow::Up, 2, 3, 1),
            Some((Direction::Previous, 1))
        );
        assert_eq!(grid_step(Arrow::Right, 0, 3, 1), None);
        // No column at all is read as one, never a division by zero.
        assert_eq!(grid_step(Arrow::Down, 0, 2, 0), Some((Direction::Next, 1)));
    }
}
