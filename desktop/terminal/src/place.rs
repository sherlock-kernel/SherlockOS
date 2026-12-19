//! Where each pane is drawn in the window (lot T-03): a drop lands in the pane under the
//! pointer, and a drag over the window is not seen by iced (the pointer leaves the window for
//! the drag). The wrapper draws its content as it is and notes its bounds.
//!
//! It also notes the heights of the blocks of a pane and of their scroll area (lot T-09): the
//! keyboard moves from block to block, and the area scrolls to the one chosen. A height is
//! noted at layout, where every block is measured, drawn or not.

use std::cell::RefCell;
use std::collections::HashMap;

use iced::advanced::widget::{Operation, Tree};
use iced::advanced::{Clipboard, Layout, Shell, Widget, layout, mouse, overlay, renderer};
use iced::{Element, Event, Length, Rectangle, Size, Vector};

use crate::pane::PaneId;

/// The panes' places at the last frame, in logical pixels of the window.
pub type Places = RefCell<HashMap<PaneId, Rectangle>>;

/// What a height is of, in a pane's list of blocks.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Spot {
    /// A finished block, by its id.
    Block(u64),
    /// The running command's block.
    Running,
    /// The scroll area itself: what is seen of the list.
    Area,
}

/// The heights of the last layout, in logical pixels.
pub type Heights = RefCell<HashMap<(PaneId, Spot), f32>>;

/// The tabs' places in the tab bar at the last frame, by their place in the bar: a tab
/// dragged over the bar of a window goes between the tabs under the pointer.
pub type TabPlaces = RefCell<HashMap<usize, Rectangle>>;

/// What the wrapper notes.
enum Record<'a> {
    Bounds(PaneId, &'a Places),
    Height((PaneId, Spot), &'a Heights),
    Tab(usize, &'a TabPlaces),
}

/// Where a tab dropped at `x` goes among `count` tabs: before the first whose middle is past
/// it, else at the end.
pub fn tab_slot(places: &TabPlaces, count: usize, x: f32) -> usize {
    let places = places.borrow();
    (0..count)
        .find(|index| places.get(index).is_some_and(|b| x < b.center_x()))
        .unwrap_or(count)
}

/// The pane of `places` that holds `at`.
pub fn pane_at(places: &Places, at: iced::Point) -> Option<PaneId> {
    places
        .borrow()
        .iter()
        .find(|(_, bounds)| bounds.contains(at))
        .map(|(id, _)| *id)
}

/// `content`, its bounds noted in `places` under `id` at each frame.
pub struct Placed<'a, Message, Theme, Renderer> {
    record: Record<'a>,
    content: Element<'a, Message, Theme, Renderer>,
}

impl<'a, Message, Theme, Renderer> Placed<'a, Message, Theme, Renderer> {
    pub fn new(
        id: PaneId,
        places: &'a Places,
        content: impl Into<Element<'a, Message, Theme, Renderer>>,
    ) -> Self {
        Self {
            record: Record::Bounds(id, places),
            content: content.into(),
        }
    }

    /// Tab `index` of the bar, its bounds noted in `places` at each frame.
    pub fn tab(
        index: usize,
        places: &'a TabPlaces,
        content: impl Into<Element<'a, Message, Theme, Renderer>>,
    ) -> Self {
        Self {
            record: Record::Tab(index, places),
            content: content.into(),
        }
    }

    /// `content`, its height noted in `heights` under `(pane, spot)` at each layout.
    pub fn height(
        pane: PaneId,
        spot: Spot,
        heights: &'a Heights,
        content: impl Into<Element<'a, Message, Theme, Renderer>>,
    ) -> Self {
        Self {
            record: Record::Height((pane, spot), heights),
            content: content.into(),
        }
    }
}

impl<Message, Theme, Renderer> Widget<Message, Theme, Renderer>
    for Placed<'_, Message, Theme, Renderer>
where
    Renderer: iced::advanced::Renderer,
{
    fn size(&self) -> Size<Length> {
        self.content.as_widget().size()
    }

    fn size_hint(&self) -> Size<Length> {
        self.content.as_widget().size_hint()
    }

    fn children(&self) -> Vec<Tree> {
        vec![Tree::new(&self.content)]
    }

    fn diff(&self, tree: &mut Tree) {
        tree.diff_children(std::slice::from_ref(&self.content));
    }

    fn layout(
        &mut self,
        tree: &mut Tree,
        renderer: &Renderer,
        limits: &layout::Limits,
    ) -> layout::Node {
        let node = self
            .content
            .as_widget_mut()
            .layout(&mut tree.children[0], renderer, limits);
        if let Record::Height(key, heights) = &self.record {
            heights.borrow_mut().insert(*key, node.size().height);
        }
        node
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
        match &self.record {
            Record::Bounds(id, places) => {
                places.borrow_mut().insert(*id, layout.bounds());
            }
            Record::Tab(index, places) => {
                places.borrow_mut().insert(*index, layout.bounds());
            }
            Record::Height(..) => {}
        }
        self.content.as_widget().draw(
            &tree.children[0],
            renderer,
            theme,
            style,
            layout,
            cursor,
            viewport,
        );
    }

    fn operate(
        &mut self,
        tree: &mut Tree,
        layout: Layout<'_>,
        renderer: &Renderer,
        operation: &mut dyn Operation,
    ) {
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
        self.content.as_widget().mouse_interaction(
            &tree.children[0],
            layout,
            cursor,
            viewport,
            renderer,
        )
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

impl<'a, Message, Theme, Renderer> From<Placed<'a, Message, Theme, Renderer>>
    for Element<'a, Message, Theme, Renderer>
where
    Message: 'a,
    Theme: 'a,
    Renderer: iced::advanced::Renderer + 'a,
{
    fn from(placed: Placed<'a, Message, Theme, Renderer>) -> Self {
        Element::new(placed)
    }
}

/// Where the list of blocks scrolls to show the block `index` of `heights` at the top of its
/// area, `margin` above it: the distance from the end of the list, as the area keeps it (it
/// is anchored at the bottom). `heights` are the blocks' and the running one's, in order,
/// `gap` between them, `bottom` after the last. 0: the end of the list.
pub fn offset_for(
    heights: &[f32],
    index: usize,
    gap: f32,
    bottom: f32,
    area: f32,
    margin: f32,
) -> f32 {
    let Some(below) = heights.get(index..) else {
        return 0.0;
    };
    let below: f32 = below.iter().sum::<f32>() + gap * (below.len() as f32 - 1.0) + bottom;
    (below - area + margin).max(0.0)
}

#[cfg(test)]
mod tests {
    use super::offset_for;

    #[test]
    fn the_chosen_block_comes_to_the_top_of_the_area() {
        // Three blocks of 100, 300 and 50, 10 between them and after: an area of 200.
        let heights = [100.0, 300.0, 50.0];
        // The first: 100 + 300 + 50, 2 gaps and 10 at the end below its top (480); 200 of it
        // seen, 10 above it.
        assert_eq!(offset_for(&heights, 0, 10.0, 10.0, 200.0, 10.0), 290.0);
        assert_eq!(offset_for(&heights, 1, 10.0, 10.0, 200.0, 10.0), 180.0);
        // The last one is seen at the end already.
        assert_eq!(offset_for(&heights, 2, 10.0, 10.0, 200.0, 10.0), 0.0);
        assert_eq!(offset_for(&heights, 3, 10.0, 10.0, 200.0, 10.0), 0.0);
    }
}
