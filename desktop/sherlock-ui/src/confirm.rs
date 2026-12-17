//! What a click did is said (lot UX-33). The owner, 16 December: « on sait pas si c'est bien
//! copié quand on clique sur copier ».
//!
//! - A control that stays on screen says it itself: « Copier » becomes « Copié » with a check
//!   for `SHOWN` (1.5 s), then is itself again. `said(control)` wraps the control, whose
//!   content is a `swap(normal, done)`; `copy_button` is the kit's button made that way.
//!   Nothing for the program to hold nor to time: the control sees that it sent its message
//!   (a click, Enter, Space) and asks for the frame that puts it back.
//! - What has no control left on screen (a menu entry, a shortcut) is said by a small pill,
//!   `notice(&Notice)`, that the program lays over its window: `Notice::say` and it shows for
//!   the same 1.5 s. It holds a count, not a clock.
//!
//! The words fade into each other over `motion::tempo::HOVER`; under « Réduire les
//! animations » they change at once and stay as long.
//!
//! iced 0.14 exposes nothing to a screen reader (`docs/sherlock-ui.md`): the word that says
//! what was done is in the tree as a text for the day it does.

use std::cell::Cell;
use std::time::Duration;

use iced::advanced::layout::{self, Layout};
use iced::advanced::overlay;
use iced::advanced::renderer;
use iced::advanced::widget::{Operation, Tree, tree};
use iced::advanced::{Clipboard, Shell, Widget};
use iced::widget::{Row, Text, container, text};
use iced::{Alignment, Element, Event, Length, Rectangle, Renderer, Size, Theme, Vector, mouse};
use iced::{time::Instant, window};

use crate::animated::{clock, glyph_fade};
use crate::color;
use crate::component::{self as ui, Control};
use crate::i18n::Tr;
use crate::icon::Icon;
use crate::motion::{self, Appear, Ease, Pose};
use crate::{metrics, theme, typography};

/// « Copier », and what it becomes once done: « Copié ».
pub const COPY: Tr = Tr("common-copy");
pub const COPIED: Tr = Tr("common-copied");

/// How long a control says what it did before it is itself again, and how long a notice
/// shows.
pub const SHOWN: Duration = Duration::from_millis(1500);
/// How long the words take to change, each way.
pub const SWAP: Duration = motion::tempo::HOVER;

/// Since when something is said.
#[derive(Debug, Clone, Copy, Default, PartialEq)]
struct Shown {
    since: Option<Duration>,
}

impl Shown {
    fn start(&mut self, now: Duration) {
        self.since = Some(now);
    }

    /// How much of it shows at `now`, from 0 to 1: in over `SWAP`, there, out over `SWAP`,
    /// gone `SHOWN` after it started. All or nothing when nothing may move.
    fn share(&self, now: Duration) -> f32 {
        let Some(since) = self.since else {
            return 0.0;
        };
        let elapsed = now.saturating_sub(since);
        if elapsed >= SHOWN {
            return 0.0;
        }
        if motion::still() {
            return 1.0;
        }
        let part = |spent: Duration| spent.as_secs_f32() / SWAP.as_secs_f32();
        let left = SHOWN - elapsed;
        if elapsed < SWAP {
            Ease::OutCubic.apply(part(elapsed))
        } else if left < SWAP {
            Ease::OutCubic.apply(part(left))
        } else {
            1.0
        }
    }

    /// Forgets what is over. Returns how long until the next frame that changes something:
    /// none at rest, zero while the words change, the rest of the stay in between.
    fn tick(&mut self, now: Duration) -> Option<Duration> {
        let elapsed = now.saturating_sub(self.since?);
        if elapsed >= SHOWN {
            self.since = None;
            return None;
        }
        let out = SHOWN - SWAP;
        match motion::still() {
            true => Some(SHOWN - elapsed),
            false if elapsed < SWAP || elapsed >= out => Some(Duration::ZERO),
            false => Some(out - elapsed),
        }
    }
}

/// Asks the shell for the frame `after` from now: the next one, or the one at that instant.
fn wake<Message>(shell: &mut Shell<'_, Message>, after: Duration) {
    if after.is_zero() {
        shell.request_redraw();
    } else {
        shell.request_redraw_at(window::RedrawRequest::At(Instant::now() + after));
    }
}

thread_local! {
    /// How much of « done » the control being drawn shows: set by `Said` around its content,
    /// read by the `Swap` inside it.
    static SHARE: Cell<f32> = const { Cell::new(0.0) };
}

fn with_share<R>(share: f32, f: impl FnOnce() -> R) -> R {
    let before = SHARE.replace(share);
    let result = f();
    SHARE.set(before);
    result
}

/// A control that says what it did for `SHOWN` after it sent its message. Its content holds
/// a `swap`.
pub struct Said<'a, Message> {
    content: Element<'a, Message>,
    forced: bool,
}

/// `control`, saying what it did once pressed. See the module.
pub fn said<'a, Message>(control: impl Into<Element<'a, Message>>) -> Said<'a, Message> {
    Said {
        content: control.into(),
        forced: false,
    }
}

impl<Message> Said<'_, Message> {
    /// Drawn as just done, whatever happened: for the gallery and a capture.
    pub fn forced(mut self, done: bool) -> Self {
        self.forced = done;
        self
    }

    /// How much of « done » it shows now.
    fn share(&self, tree: &Tree) -> f32 {
        match self.forced {
            true => 1.0,
            false => tree.state.downcast_ref::<Shown>().share(clock()),
        }
    }
}

impl<Message> Widget<Message, Theme, Renderer> for Said<'_, Message> {
    fn tag(&self) -> tree::Tag {
        tree::Tag::of::<Shown>()
    }

    fn state(&self) -> tree::State {
        tree::State::new(Shown::default())
    }

    fn children(&self) -> Vec<Tree> {
        vec![Tree::new(&self.content)]
    }

    fn diff(&self, tree: &mut Tree) {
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
        // What reads the tree (a test, a screen reader one day) reads the words shown.
        let share = self.share(tree);
        with_share(share, || {
            self.content.as_widget_mut().operate(
                &mut tree.children[0],
                layout,
                renderer,
                operation,
            );
        });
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
        // The control's own messages, apart from those of the widgets before it: one of them
        // is the action it stands for.
        let mut sent = Vec::new();
        let mut own = Shell::new(&mut sent);
        self.content.as_widget_mut().update(
            &mut tree.children[0],
            event,
            layout,
            cursor,
            renderer,
            clipboard,
            &mut own,
            viewport,
        );
        let acted = !own.is_empty();
        shell.merge(own, std::convert::identity);
        let state = tree.state.downcast_mut::<Shown>();
        let now = clock();
        if acted {
            state.start(now);
            shell.request_redraw();
        }
        if let Event::Window(window::Event::RedrawRequested(_)) = event
            && let Some(after) = state.tick(now)
        {
            wake(shell, after);
        }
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
        with_share(self.share(tree), || {
            self.content.as_widget().draw(
                &tree.children[0],
                renderer,
                theme,
                style,
                layout,
                cursor,
                viewport,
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
            layout,
            renderer,
            viewport,
            translation,
        )
    }
}

impl<'a, Message: 'a> From<Said<'a, Message>> for Element<'a, Message> {
    fn from(said: Said<'a, Message>) -> Self {
        Element::new(said)
    }
}

/// Two contents in one place, as wide and as high as the larger: `normal`, and `done` while
/// the `Said` around says so. Neither takes input: they are words and icons.
struct Swap<'a, Message> {
    normal: Element<'a, Message>,
    done: Element<'a, Message>,
}

/// The content of a control that says what it did: `normal` at rest, `done` for a moment
/// after the control acted. The control keeps one size: the larger of the two.
pub fn swap<'a, Message: 'a>(
    normal: impl Into<Element<'a, Message>>,
    done: impl Into<Element<'a, Message>>,
) -> Element<'a, Message> {
    Element::new(Swap {
        normal: normal.into(),
        done: done.into(),
    })
}

impl<Message> Widget<Message, Theme, Renderer> for Swap<'_, Message> {
    fn children(&self) -> Vec<Tree> {
        vec![Tree::new(&self.normal), Tree::new(&self.done)]
    }

    fn diff(&self, tree: &mut Tree) {
        tree.diff_children(&[&self.normal, &self.done]);
    }

    fn size(&self) -> Size<Length> {
        Size::new(Length::Shrink, Length::Shrink)
    }

    fn layout(
        &mut self,
        tree: &mut Tree,
        renderer: &Renderer,
        limits: &layout::Limits,
    ) -> layout::Node {
        let loose = limits.loose();
        let mut normal =
            self.normal
                .as_widget_mut()
                .layout(&mut tree.children[0], renderer, &loose);
        let mut done = self
            .done
            .as_widget_mut()
            .layout(&mut tree.children[1], renderer, &loose);
        let size = Size::new(
            normal.size().width.max(done.size().width),
            normal.size().height.max(done.size().height),
        );
        // Each in the middle of the place they share.
        let centred = |node: &mut layout::Node| {
            let inner = node.size();
            node.move_to_mut(iced::Point::new(
                ((size.width - inner.width) / 2.0).round(),
                ((size.height - inner.height) / 2.0).round(),
            ));
        };
        centred(&mut normal);
        centred(&mut done);
        layout::Node::with_children(size, vec![normal, done])
    }

    fn operate(
        &mut self,
        tree: &mut Tree,
        layout: Layout<'_>,
        renderer: &Renderer,
        operation: &mut dyn Operation,
    ) {
        // The words that show, or that are on their way in.
        let (content, at) = match SHARE.get() > 0.0 {
            true => (&mut self.done, 1),
            false => (&mut self.normal, 0),
        };
        if let Some(layout) = layout.children().nth(at) {
            content
                .as_widget_mut()
                .operate(&mut tree.children[at], layout, renderer, operation);
        }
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
        let share = SHARE.get().clamp(0.0, 1.0);
        let parts = [(&self.normal, 1.0 - share), (&self.done, share)];
        for (((content, opacity), tree), layout) in
            parts.into_iter().zip(&tree.children).zip(layout.children())
        {
            if opacity <= 0.0 {
                continue;
            }
            // A text without a color of its own takes the control's, already read: faded
            // here. A color read when it is drawn (`words`, `done_label`) fades with
            // `with_opacity`.
            let faded = renderer::Style {
                text_color: style.text_color.scale_alpha(opacity),
            };
            color::with_opacity(opacity, || {
                content
                    .as_widget()
                    .draw(tree, renderer, theme, &faded, layout, cursor, viewport);
            });
        }
    }
}

/// A text in `tint` that fades inside a `swap`: its color is read when it is drawn, where
/// `Text::color` reads it when the view is built.
pub fn words<'a>(content: impl text::IntoFragment<'a>, size: f32, tint: color::Color) -> Text<'a> {
    ui::body(content).size(size).style(move |_| text::Style {
        color: Some(tint.into()),
    })
}

/// What a control shows once done: a check and the word, in the accent's text color.
pub fn done_label<'a, Message: 'a>(said: &'a str, size: f32) -> Element<'a, Message> {
    let tint = color::palette().accent_text;
    Row::new()
        .push(glyph_fade(vec![Icon::Check.svg_at(size)], size, tint))
        .push(words(said, size, tint))
        .spacing(metrics::GAP_TIGHT * 2.0)
        .align_y(Alignment::Center)
        .into()
}

/// The kit's button that copies: a secondary button « `label` » that becomes « Copié » with
/// a check for `SHOWN` once pressed, then is itself again. The program copies on
/// `on_press`; it has nothing else to do.
pub fn copy_button<'a, Message: Clone + 'a>(
    label: &'a str,
    on_press: Option<Message>,
) -> Said<'a, Message> {
    done_button(label, COPIED.get(), on_press)
}

/// `copy_button` for another action than a copy: `done` says what was done (« Enregistré »,
/// « Envoyé »).
pub fn done_button<'a, Message: Clone + 'a>(
    label: &'a str,
    done: &'a str,
    on_press: Option<Message>,
) -> Said<'a, Message> {
    let content = container(swap(
        ui::body(label),
        done_label(done, typography::ui_size()),
    ))
    .center_y(Length::Fill);
    let mut control = Control::new(content, theme::secondary, on_press, metrics::BUTTON_RADIUS);
    control.button = control
        .button
        .height(metrics::BUTTON_HEIGHT)
        .padding([0.0, metrics::BUTTON_PADDING]);
    said(control)
}

/// The kit's icon button that copies: `Icon::Copy`, a check in the accent for `SHOWN` once
/// pressed. `label` is its name and its tooltip, as for `component::icon_button`.
pub fn copy_icon_button<'a, Message: Clone + 'a>(
    label: &'a str,
    on_press: Option<Message>,
) -> Said<'a, Message> {
    let p = color::palette();
    let tint = match on_press.is_some() {
        true => p.text_secondary,
        false => p.text_tertiary,
    };
    let side = metrics::ICON_SIZE;
    let glyph = |icon: Icon, tint| glyph_fade(vec![icon.svg_at(side)], side, tint);
    let content = container(swap(
        glyph(Icon::Copy, tint),
        glyph(Icon::Check, p.accent_text),
    ))
    .center(Length::Fill);
    let mut control = Control::new(
        content,
        theme::icon_button,
        on_press,
        metrics::ICON_BUTTON_RADIUS,
    );
    control.button = control
        .button
        .width(metrics::ICON_BUTTON)
        .height(metrics::ICON_BUTTON)
        .padding(0);
    control.label = Some(label);
    said(control)
}

/// What was done without a control left to say it: the words, and how many times something
/// was said. The program keeps one and calls `say`; `notice` draws it.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Notice {
    words: String,
    count: u64,
}

impl Notice {
    pub fn new() -> Self {
        Self::default()
    }

    /// `words` are said now: « Copié », « Lien copié ».
    pub fn say(&mut self, words: impl Into<String>) {
        self.words = words.into();
        self.count += 1;
    }

    /// What was said last.
    pub fn words(&self) -> &str {
        &self.words
    }

    /// How many times something was said.
    pub fn count(&self) -> u64 {
        self.count
    }
}

/// What the notice's pill knows from one view to the next: the count it last saw, and since
/// when it shows.
#[derive(Debug, Default)]
struct Passing {
    seen: u64,
    shown: Shown,
}

/// The pill of a `Notice`: drawn for `SHOWN` after each `Notice::say`, rising into place as a
/// toast does (`motion::Appear::TOAST`), and nothing otherwise. It takes no input. The
/// program lays it over its window, where its toasts go.
pub struct Pill<'a, Message> {
    content: Element<'a, Message>,
    count: u64,
    forced: bool,
}

/// The pill that says `notice` for a moment after each `Notice::say`.
pub fn notice<'a, Message: 'a>(notice: &'a Notice) -> Pill<'a, Message> {
    let p = color::palette();
    let side = metrics::ICON_SIZE_SMALL;
    let line = Row::new()
        .push(glyph_fade(
            vec![Icon::Check.svg_at(side)],
            side,
            p.accent_text,
        ))
        .push(words(notice.words(), typography::ui_size(), p.text_primary))
        .spacing(metrics::GAP_TIGHT * 2.0)
        .align_y(Alignment::Center);
    let content = container(line)
        .padding([metrics::GAP_TIGHT * 2.0, metrics::GAP_ICON])
        .style(theme::tooltip);
    Pill {
        content: content.into(),
        count: notice.count(),
        forced: false,
    }
}

impl<Message> Pill<'_, Message> {
    /// Drawn whatever was said, in place: for the gallery and a capture.
    pub fn forced(mut self, shown: bool) -> Self {
        self.forced = shown;
        self
    }

    fn pose(&self, state: &Passing, now: Duration) -> Pose {
        if self.forced {
            return Pose::REST;
        }
        let share = state.shown.share(now);
        Pose {
            opacity: share,
            offset: Appear::TOAST.rise * (1.0 - share),
            scale: 1.0,
        }
    }
}

impl<Message> Widget<Message, Theme, Renderer> for Pill<'_, Message> {
    fn tag(&self) -> tree::Tag {
        tree::Tag::of::<Passing>()
    }

    fn state(&self) -> tree::State {
        // What was said before the pill was first drawn is old: it does not show.
        tree::State::new(Passing {
            seen: self.count,
            shown: Shown::default(),
        })
    }

    fn children(&self) -> Vec<Tree> {
        vec![Tree::new(&self.content)]
    }

    fn diff(&self, tree: &mut Tree) {
        let state = tree.state.downcast_mut::<Passing>();
        if state.seen != self.count {
            state.seen = self.count;
            state.shown.start(clock());
        }
        tree.diff_children(std::slice::from_ref(&self.content));
    }

    fn size(&self) -> Size<Length> {
        Size::new(Length::Shrink, Length::Shrink)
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
        // Its words are in the tree while it shows, for what reads the tree.
        if self
            .pose(tree.state.downcast_ref::<Passing>(), clock())
            .opacity
            > 0.0
        {
            self.content.as_widget_mut().operate(
                &mut tree.children[0],
                layout,
                renderer,
                operation,
            );
        }
    }

    fn update(
        &mut self,
        tree: &mut Tree,
        event: &Event,
        _layout: Layout<'_>,
        _cursor: mouse::Cursor,
        _renderer: &Renderer,
        _clipboard: &mut dyn Clipboard,
        shell: &mut Shell<'_, Message>,
        _viewport: &Rectangle,
    ) {
        if let Event::Window(window::Event::RedrawRequested(_)) = event {
            let state = tree.state.downcast_mut::<Passing>();
            if let Some(after) = state.shown.tick(clock()) {
                wake(shell, after);
            }
        }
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
        let pose = self.pose(tree.state.downcast_ref::<Passing>(), clock());
        if pose.opacity <= 0.0 {
            return;
        }
        let draw = |renderer: &mut Renderer| {
            color::with_opacity(pose.opacity, || {
                self.content.as_widget().draw(
                    &tree.children[0],
                    renderer,
                    theme,
                    style,
                    layout,
                    cursor,
                    viewport,
                );
            });
        };
        if pose.offset.abs() < 0.01 {
            draw(renderer);
        } else {
            let lower = iced::Transformation::translate(0.0, pose.offset.round());
            iced::advanced::Renderer::with_transformation(renderer, lower, draw);
        }
    }
}

impl<'a, Message: 'a> From<Pill<'a, Message>> for Element<'a, Message> {
    fn from(pill: Pill<'a, Message>) -> Self {
        Element::new(pill)
    }
}

/// The pill of `said` at the bottom of a window, in its middle: a layer for the window's
/// `Stack`, over its content. It takes no click from what is under it.
pub fn layer<'a, Message: 'a>(said: &'a Notice) -> Element<'a, Message> {
    container(notice(said))
        .width(Length::Fill)
        .height(Length::Fill)
        .align_x(Alignment::Center)
        .align_y(Alignment::End)
        .padding(metrics::GAP_SECTION * 2.0)
        .into()
}

/// `content` under the pill of `said` (`layer`).
pub fn under_notice<'a, Message: 'a>(
    content: impl Into<Element<'a, Message>>,
    said: &'a Notice,
) -> Element<'a, Message> {
    iced::widget::stack![content.into(), layer(said)].into()
}

#[cfg(test)]
mod tests {
    use super::*;

    const MS: fn(u64) -> Duration = Duration::from_millis;

    /// « Copié » shows for 1.5 s: in over the time of a hover, there, out as long, then gone;
    /// and frames are asked only while the words change.
    #[test]
    fn what_was_done_is_said_for_a_second_and_a_half() {
        motion::set_thread_still(Some(false));
        assert_eq!(SHOWN, MS(1500));
        let mut shown = Shown::default();
        assert_eq!(shown.share(MS(0)), 0.0);
        assert_eq!(shown.tick(MS(0)), None, "nothing asked at rest");

        shown.start(MS(1_000));
        assert_eq!(shown.share(MS(1_000)), 0.0);
        let coming = shown.share(MS(1_000) + SWAP / 2);
        assert!(coming > 0.0 && coming < 1.0, "{coming}");
        assert_eq!(shown.tick(MS(1_000) + SWAP / 2), Some(Duration::ZERO));
        // There: one frame asked, at the instant the words start to go back.
        assert_eq!(shown.share(MS(1_000) + SWAP), 1.0);
        assert_eq!(shown.share(MS(2_000)), 1.0);
        assert_eq!(shown.tick(MS(2_000)), Some(SHOWN - SWAP - MS(1_000)));
        let going = shown.share(MS(1_000) + SHOWN - SWAP / 2);
        assert!(going > 0.0 && going < 1.0, "{going}");
        assert_eq!(
            shown.tick(MS(1_000) + SHOWN - SWAP / 2),
            Some(Duration::ZERO)
        );
        // Gone, and forgotten.
        assert_eq!(shown.share(MS(1_000) + SHOWN), 0.0);
        assert_eq!(shown.tick(MS(1_000) + SHOWN), None);
        assert_eq!(shown, Shown::default());

        // Done again while it says so: it says so for 1.5 s more, from there.
        shown.start(MS(5_000));
        shown.start(MS(6_000));
        assert_eq!(shown.share(MS(5_000) + SHOWN), 1.0);
        assert_eq!(shown.share(MS(6_000) + SHOWN), 0.0);
        motion::set_thread_still(None);
    }

    /// « Réduire les animations »: the words change at once, stay as long, and one frame is
    /// asked, at the end.
    #[test]
    fn when_nothing_may_move_the_words_change_at_once() {
        motion::set_thread_still(Some(true));
        let mut shown = Shown::default();
        shown.start(MS(1_000));
        assert_eq!(shown.share(MS(1_000)), 1.0);
        assert_eq!(shown.share(MS(1_010)), 1.0);
        assert_eq!(shown.tick(MS(1_010)), Some(SHOWN - MS(10)));
        assert_eq!(shown.share(MS(1_000) + SHOWN - MS(1)), 1.0);
        assert_eq!(shown.share(MS(1_000) + SHOWN), 0.0);
        assert_eq!(shown.tick(MS(1_000) + SHOWN), None);
        motion::set_thread_still(None);
    }

    /// A notice counts what is said: the pill shows what is said after it was first drawn,
    /// not what was said before.
    #[test]
    fn a_notice_counts_what_is_said() {
        let mut said = Notice::new();
        assert_eq!((said.count(), said.words()), (0, ""));
        said.say("Copié");
        said.say("Lien copié");
        assert_eq!((said.count(), said.words()), (2, "Lien copié"));
        let pill: Pill<'_, ()> = notice(&said);
        let state = pill.state();
        let state = state.downcast_ref::<Passing>();
        assert_eq!(state.seen, 2, "said before the pill: old");
        assert_eq!(pill.pose(state, clock()).opacity, 0.0);
        assert_eq!(pill.forced(true).pose(state, clock()), Pose::REST);
    }

    /// Said while the window shows, the pill shows from the next view on, and for `SHOWN`.
    #[test]
    fn the_pill_shows_what_is_said_while_the_window_is_there() {
        motion::set_thread_still(Some(true));
        let mut said = Notice::new();
        let before: Element<'_, ()> = notice(&said).into();
        let mut tree = Tree::new(&before);
        drop(before);
        said.say("Copié");
        let pill: Pill<'_, ()> = notice(&said);
        Widget::diff(&pill, &mut tree);
        let state = tree.state.downcast_ref::<Passing>();
        let now = clock();
        assert_eq!(pill.pose(state, now), Pose::REST);
        assert_eq!(pill.pose(state, now + SHOWN).opacity, 0.0);
        // The same notice drawn again starts nothing.
        let since = state.shown;
        Widget::diff(&pill, &mut tree);
        assert_eq!(tree.state.downcast_ref::<Passing>().shown, since);
        motion::set_thread_still(None);
    }
}
