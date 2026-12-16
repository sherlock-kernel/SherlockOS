//! Rows that arrive and leave (lot UX-12): a list whose rows are told apart by a key. A row
//! that was not there opens its place while it fades in; a row that is gone stays drawn, inert,
//! while it fades out and its place closes, so that the rows below never jump.
//!
//! The place opens and closes on `motion::LIST_SPRING`, the row fades as `motion::Appear::ROW`
//! says, and rows that arrive together do so one after the other (`motion::stagger`). The
//! list that is shown first is there whole: only what changes afterwards moves. When nothing
//! may move (`motion::still`), nothing is kept and a row is there or not at once.
//!
//! The program calls `Rows::sync` with its rows after each message, draws `Rows::drawn` (each
//! in `slot`), asks for frames while `Rows::moving`, and calls `Rows::tick` at each frame.

use std::time::Duration;

use iced::advanced::layout::{self, Layout};
use iced::advanced::overlay;
use iced::advanced::renderer;
use iced::advanced::widget::{Operation, Tree};
use iced::advanced::{Clipboard, Renderer as _, Shell, Widget};
use iced::{Element, Event, Length, Rectangle, Renderer, Size, Theme, Vector, mouse};

use crate::animated::reveal;
use crate::motion::{self, Animation, Appear, LIST_SPRING, Pose};

/// How close to its end a place is taken as open or closed.
const PRECISION: f64 = 0.005;

/// The rows of a list, by their key `K`, each with what the program needs to draw it (`V`):
/// kept so that a row that is gone can still be drawn while it leaves.
#[derive(Debug, Clone)]
pub struct Rows<K, V = ()> {
    /// The rows of the last `sync`, in their order. `None` before the first.
    rows: Option<Vec<(K, V)>>,
    /// The keys in the order they are drawn: those of the list, and those that leave where
    /// they were.
    order: Vec<K>,
    /// The rows that are arriving, and when each starts.
    arriving: Vec<(K, Duration)>,
    leaving: Vec<Left<K, V>>,
}

/// A row that is gone and still drawn.
#[derive(Debug, Clone)]
struct Left<K, V> {
    key: K,
    value: V,
    since: Duration,
}

/// A row to draw: one of the list, or one that is leaving, where it was.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Row<'a, K, V> {
    pub key: &'a K,
    pub value: &'a V,
    /// How it is drawn in its place.
    pub pose: Pose,
    /// The share of its height that its place takes, from 0 to 1.
    pub share: f32,
    /// Gone from the list: drawn only, it takes no input.
    pub leaving: bool,
}

impl<K, V> Row<'_, K, V> {
    /// In its place, whole: drawn as it is.
    pub fn at_rest(&self) -> bool {
        !self.leaving && self.share >= 1.0 && self.pose.is_rest()
    }
}

impl<K, V> Default for Rows<K, V> {
    fn default() -> Self {
        Self {
            rows: None,
            order: Vec::new(),
            arriving: Vec::new(),
            leaving: Vec::new(),
        }
    }
}

impl<K: Clone + PartialEq, V: Clone> Rows<K, V> {
    pub fn new() -> Self {
        Self::default()
    }

    /// The list is `rows` at `now`: those that were not there arrive, those that are gone
    /// leave. The first list is there whole.
    pub fn sync(&mut self, rows: Vec<(K, V)>, now: Duration) {
        let old = self.rows.replace(rows);
        let new = self.rows.as_deref().unwrap_or_default();
        let has = |list: &[(K, V)], key: &K| list.iter().any(|(k, _)| k == key);
        let keys = || new.iter().map(|(key, _)| key.clone()).collect::<Vec<K>>();
        let Some(old) = old.filter(|_| !motion::still()) else {
            self.order = keys();
            self.leaving.clear();
            self.arriving.clear();
            return;
        };
        // What is gone is no longer arriving. What is back while it left is there again, in
        // place: it does not start from nothing.
        self.arriving.retain(|(key, _)| has(new, key));
        let back: Vec<K> = self
            .leaving
            .iter()
            .filter(|left| has(new, &left.key))
            .map(|left| left.key.clone())
            .collect();
        self.leaving.retain(|left| !has(new, &left.key));
        for (key, value) in &old {
            if !has(new, key) {
                self.leaving.push(Left {
                    key: key.clone(),
                    value: value.clone(),
                    since: now,
                });
            }
        }
        let mut together = 0;
        for (key, _) in new {
            let known =
                has(&old, key) || back.contains(key) || self.arriving.iter().any(|(k, _)| k == key);
            if !known {
                self.arriving
                    .push((key.clone(), now + motion::stagger(together)));
                together += 1;
            }
        }
        // The list's order, each row that leaves under the one it was under.
        let mut order = keys();
        let mut above: Option<&K> = None;
        for key in &self.order {
            if !has(new, key) {
                let at = above
                    .and_then(|above| order.iter().position(|k| k == above))
                    .map_or(0, |i| i + 1);
                order.insert(at, key.clone());
            }
            above = Some(key);
        }
        self.order = order;
    }

    /// The rows to draw at `now`: those of `list`, the program's own, in its order, and those
    /// that leave where they were. A list that was not given to `sync` is drawn all the same,
    /// at rest.
    pub fn drawn<'a>(
        &'a self,
        list: impl IntoIterator<Item = (&'a K, &'a V)>,
        now: Duration,
    ) -> Vec<Row<'a, K, V>> {
        let mut drawn: Vec<Row<'a, K, V>> = list
            .into_iter()
            .map(|(key, value)| {
                let (pose, share) = self
                    .arriving
                    .iter()
                    .find(|(k, _)| k == key)
                    .map_or((Pose::REST, 1.0), |(_, start)| arriving(*start, now));
                Row {
                    key,
                    value,
                    pose,
                    share,
                    leaving: false,
                }
            })
            .collect();
        if motion::still() {
            return drawn;
        }
        // Each row that leaves, under the one it was under.
        let mut above: Option<&K> = None;
        for key in &self.order {
            let left = self.leaving.iter().find(|left| left.key == *key);
            if let Some(left) = left.filter(|_| !drawn.iter().any(|row| row.key == key)) {
                let (pose, share) = leaving(left.since, now);
                let at = above
                    .and_then(|above| drawn.iter().position(|row| row.key == above))
                    .map_or(0, |i| i + 1);
                drawn.insert(
                    at,
                    Row {
                        key: &left.key,
                        value: &left.value,
                        pose,
                        share,
                        leaving: true,
                    },
                );
            }
            above = Some(key);
        }
        drawn
    }

    /// A row is on its way in or out at `now`: frames are needed.
    pub fn moving(&self, now: Duration) -> bool {
        !motion::still()
            && (!self.leaving.is_empty()
                || self.arriving.iter().any(|(_, start)| !arrived(*start, now)))
    }

    /// A frame: the rows that are in place, or gone, are forgotten.
    pub fn tick(&mut self, now: Duration) {
        let still = motion::still();
        self.arriving
            .retain(|(_, start)| !still && !arrived(*start, now));
        self.leaving
            .retain(|left| !still && !left_at(left.since, now));
        self.forget_the_gone();
    }

    /// The order keeps only what is still drawn.
    fn forget_the_gone(&mut self) {
        let rows = self.rows.as_deref().unwrap_or_default();
        let leaving = &self.leaving;
        self.order.retain(|key| {
            rows.iter().any(|(k, _)| k == key) || leaving.iter().any(|left| left.key == *key)
        });
    }

    /// Everything in place at once: a list read again from nothing, a capture.
    pub fn settle(&mut self) {
        self.arriving.clear();
        self.leaving.clear();
        self.forget_the_gone();
    }
}

/// The place of a row that started to arrive at `start`, opening.
fn place(start: Duration, from: f64, to: f64) -> Animation {
    Animation::new(LIST_SPRING, from, to, start)
}

fn arriving(start: Duration, now: Duration) -> (Pose, f32) {
    if now < start {
        // Its turn has not come (`motion::stagger`): no place yet.
        return (Appear::ROW.entering(Duration::ZERO), 0.0);
    }
    let share = place(start, 0.0, 1.0).value(now).clamp(0.0, 1.0) as f32;
    (Appear::ROW.entering(now - start), share)
}

fn arrived(start: Duration, now: Duration) -> bool {
    now >= start
        && Appear::ROW.entered(now - start)
        && place(start, 0.0, 1.0).is_done(now, PRECISION)
}

fn leaving(since: Duration, now: Duration) -> (Pose, f32) {
    let elapsed = now.saturating_sub(since);
    let share = place(since, 1.0, 0.0).value(now.max(since)).clamp(0.0, 1.0) as f32;
    // It fades where it is: a row that leaves does not slide under the next one.
    let pose = Pose {
        offset: 0.0,
        ..Appear::ROW.leaving(elapsed)
    };
    (pose, share)
}

fn left_at(since: Duration, now: Duration) -> bool {
    let elapsed = now.saturating_sub(since);
    Appear::ROW.left(elapsed) && place(since, 1.0, 0.0).is_done(now.max(since), PRECISION)
}

/// `content` as `row` says: itself at rest; else faded in a place that takes a share of its
/// height, and inert when it leaves.
pub fn slot<'a, K, V, Message: 'a>(
    row: &Row<'_, K, V>,
    content: impl Into<Element<'a, Message>>,
) -> Element<'a, Message> {
    if row.at_rest() {
        return content.into();
    }
    let mut faded = reveal(content).pose(row.pose);
    if row.leaving {
        faded = faded.inert();
    }
    fold(faded, row.share).into()
}

/// Content whose place takes a share of its height, the rest cut off below: a row that opens
/// its place or closes it. The content is laid out whole.
pub struct Fold<'a, Message> {
    content: Element<'a, Message>,
    share: f32,
}

/// `content` in a place `share` (from 0 to 1) of its height.
pub fn fold<'a, Message>(
    content: impl Into<Element<'a, Message>>,
    share: f32,
) -> Fold<'a, Message> {
    Fold {
        content: content.into(),
        share: share.clamp(0.0, 1.0),
    }
}

impl<Message> Fold<'_, Message> {
    /// The pointer for the content: nowhere when it is over what is cut off.
    fn pointer(layout: Layout<'_>, cursor: mouse::Cursor) -> mouse::Cursor {
        match cursor.position() {
            Some(position) if !layout.bounds().contains(position) => mouse::Cursor::Unavailable,
            _ => cursor,
        }
    }
}

fn inner(layout: Layout<'_>) -> Layout<'_> {
    layout.children().next().unwrap_or(layout)
}

impl<Message> Widget<Message, Theme, Renderer> for Fold<'_, Message> {
    fn children(&self) -> Vec<Tree> {
        vec![Tree::new(&self.content)]
    }

    fn diff(&self, tree: &mut Tree) {
        tree.diff_children(std::slice::from_ref(&self.content));
    }

    fn size(&self) -> Size<Length> {
        Size::new(self.content.as_widget().size().width, Length::Shrink)
    }

    fn layout(
        &mut self,
        tree: &mut Tree,
        renderer: &Renderer,
        limits: &layout::Limits,
    ) -> layout::Node {
        let content = self
            .content
            .as_widget_mut()
            .layout(&mut tree.children[0], renderer, limits);
        let size = content.size();
        layout::Node::with_children(
            Size::new(size.width, (size.height * self.share).floor()),
            vec![content],
        )
    }

    fn operate(
        &mut self,
        tree: &mut Tree,
        layout: Layout<'_>,
        renderer: &Renderer,
        operation: &mut dyn Operation,
    ) {
        self.content.as_widget_mut().operate(
            &mut tree.children[0],
            inner(layout),
            renderer,
            operation,
        );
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
            inner(layout),
            Self::pointer(layout, cursor),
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
            inner(layout),
            Self::pointer(layout, cursor),
            viewport,
            renderer,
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
        let Some(shown) = layout.bounds().intersection(viewport) else {
            return;
        };
        if shown.height < 1.0 {
            return;
        }
        let cursor = Self::pointer(layout, cursor);
        renderer.with_layer(shown, |renderer| {
            self.content.as_widget().draw(
                &tree.children[0],
                renderer,
                theme,
                style,
                inner(layout),
                cursor,
                &shown,
            );
        });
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
            inner(layout),
            renderer,
            viewport,
            translation,
        )
    }
}

impl<'a, Message: 'a> From<Fold<'a, Message>> for Element<'a, Message> {
    fn from(fold: Fold<'a, Message>) -> Self {
        Element::new(fold)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const MS: fn(u64) -> Duration = Duration::from_millis;

    fn list(keys: &[&'static str]) -> Vec<(&'static str, u32)> {
        keys.iter().map(|k| (*k, k.len() as u32)).collect()
    }

    fn keys(drawn: &[Row<'_, &'static str, u32>]) -> Vec<&'static str> {
        drawn.iter().map(|row| *row.key).collect()
    }

    /// What is drawn of the list last given to `sync`.
    fn drawn<'a>(
        rows: &'a Rows<&'static str, u32>,
        now: Duration,
    ) -> Vec<Row<'a, &'static str, u32>> {
        let list = rows.rows.as_deref().unwrap_or_default();
        rows.drawn(list.iter().map(|(key, value)| (key, value)), now)
    }

    /// The first list is there whole; a row that comes afterwards opens its place while it
    /// fades in, and is forgotten once in place.
    #[test]
    fn a_row_that_was_not_there_arrives() {
        motion::set_thread_still(Some(false));
        let mut rows = Rows::new();
        rows.sync(list(&["a", "b"]), MS(0));
        assert!(!rows.moving(MS(0)), "the first list does not move");
        assert!(drawn(&rows, MS(0)).iter().all(Row::at_rest));

        rows.sync(list(&["a", "new", "b"]), MS(100));
        let shown = drawn(&rows, MS(100));
        assert_eq!(keys(&shown), ["a", "new", "b"]);
        assert!(shown[0].at_rest() && shown[2].at_rest());
        assert_eq!((shown[1].share, shown[1].pose.opacity), (0.0, 0.0));
        assert!(!shown[1].leaving);
        assert!(rows.moving(MS(100)));

        let half = drawn(&rows, MS(180))[1].share;
        assert!(half > 0.0 && half < 1.0, "{half}");
        assert!(drawn(&rows, MS(180))[1].pose.opacity > 0.0);
        // The same list again starts nothing again.
        rows.sync(list(&["a", "new", "b"]), MS(180));
        assert_eq!(drawn(&rows, MS(180))[1].share, half);

        rows.tick(MS(1_000));
        assert!(!rows.moving(MS(1_000)));
        assert!(drawn(&rows, MS(1_000)).iter().all(Row::at_rest));
        motion::set_thread_still(None);
    }

    /// A row that is gone stays where it was, drawn only, while it fades and its place closes;
    /// then it is forgotten.
    #[test]
    fn a_row_that_is_gone_leaves_where_it_was() {
        motion::set_thread_still(Some(false));
        let mut rows = Rows::new();
        rows.sync(list(&["a", "b", "c"]), MS(0));
        rows.sync(list(&["a", "c"]), MS(100));
        let shown = drawn(&rows, MS(100));
        assert_eq!(keys(&shown), ["a", "b", "c"], "still drawn, in its place");
        assert!(shown[1].leaving && !shown[1].at_rest());
        assert_eq!((shown[1].share, shown[1].pose.opacity), (1.0, 1.0));
        assert_eq!(*shown[1].value, 1, "what it was drawn from is kept");
        assert!(rows.moving(MS(100)));

        let half = drawn(&rows, MS(160));
        assert!(half[1].share > 0.0 && half[1].share < 1.0, "{:?}", half[1]);
        assert!(half[1].pose.opacity < 1.0);
        assert_eq!(half[1].pose.offset, 0.0, "it fades where it is");

        rows.tick(MS(1_000));
        assert_eq!(keys(&drawn(&rows, MS(1_000))), ["a", "c"]);
        assert!(!rows.moving(MS(1_000)));
        motion::set_thread_still(None);
    }

    /// The first and the last leave in their place too; the row a leaving one was under may
    /// leave with it; a row that comes back while it leaves is there again.
    #[test]
    fn rows_leave_together_and_come_back() {
        motion::set_thread_still(Some(false));
        let mut rows = Rows::new();
        rows.sync(list(&["a", "b", "c", "d"]), MS(0));
        rows.sync(list(&["c"]), MS(10));
        assert_eq!(keys(&drawn(&rows, MS(20))), ["a", "b", "c", "d"]);
        // « b » comes back: no longer leaving, in place, not arriving from nothing.
        rows.sync(list(&["b", "c"]), MS(30));
        let shown = drawn(&rows, MS(30));
        assert_eq!(keys(&shown), ["a", "b", "c", "d"]);
        assert!(shown[0].leaving && shown[1].at_rest() && shown[3].leaving);
        // Everything gone: each where it was.
        rows.sync(Vec::new(), MS(40));
        assert_eq!(keys(&drawn(&rows, MS(40))), ["a", "b", "c", "d"]);
        rows.tick(MS(2_000));
        assert!(drawn(&rows, MS(2_000)).is_empty());
        motion::set_thread_still(None);
    }

    /// Rows that arrive together arrive one after the other.
    #[test]
    fn rows_that_arrive_together_are_staggered() {
        motion::set_thread_still(Some(false));
        let mut rows = Rows::new();
        rows.sync(Vec::new(), MS(0));
        rows.sync(list(&["a", "b", "c"]), MS(100));
        let at = MS(100) + motion::STAGGER + MS(5);
        let shown = drawn(&rows, at);
        assert!(shown[0].share > shown[1].share && shown[1].share > 0.0);
        assert_eq!(shown[2].share, 0.0, "its turn has not come");
        assert!(rows.moving(at));
        motion::set_thread_still(None);
    }

    /// « Réduire les animations »: a row is there or not at once, nothing is kept, no frame.
    #[test]
    fn nothing_moves_when_nothing_may() {
        motion::set_thread_still(Some(true));
        let mut rows = Rows::new();
        rows.sync(list(&["a", "b"]), MS(0));
        rows.sync(list(&["b", "c"]), MS(100));
        let shown = drawn(&rows, MS(100));
        assert_eq!(keys(&shown), ["b", "c"]);
        assert!(shown.iter().all(Row::at_rest));
        assert!(!rows.moving(MS(100)));
        motion::set_thread_still(None);
    }
}
