//! Glass that asks for the blur behind it (lot D-37, ADR 0027): its content, laid out and drawn
//! as is, and its rounded shape given to the compositor as the blur region of the surface,
//! through iced_exwlshell's surface regions (`ext_background_effect_v1`). Behind the
//! `layer-shell` feature: only the programs on layer-shell have such surfaces. The menus and
//! panels over their shadow (`surface::shadowed`) ask for it by themselves (lot D-37b); `glass`
//! is for the glass without a shadow: the dock, the bar, the notifications, the launcher.
//!
//! A glass declares itself where it is drawn: moved, scaled and cut by the `Reveal`s around it
//! (`glass_motion`), and at their opacity, which goes to the compositor with
//! `sherlock_glass_v1` (lot D-42, ADR 0051): the blur follows the glass at each frame of an
//! animation, and fades with it.

use iced::advanced::layout::{self, Layout};
use iced::advanced::widget::{Operation, Tree};
use iced::advanced::{Clipboard, Shell, Widget, mouse, renderer};
use iced::{Element, Event, Length, Rectangle, Renderer, Size, Theme};
use iced_exwlshell::reexport::BlurRegion;
use iced_exwlshell::{BlurOpacity, BlurRegions};

use crate::blur::rounded_region;

/// `content`, blurred behind over its bounds rounded by `radius`: the style of the content
/// draws the glass itself (tint, border).
pub struct Glass<'a, Message> {
    content: Element<'a, Message>,
    radius: f32,
    /// The opacity of its lift, if it has one.
    lift: Option<f32>,
}

pub fn glass<'a, Message>(
    content: impl Into<Element<'a, Message>>,
    radius: f32,
) -> Glass<'a, Message> {
    Glass {
        content: content.into(),
        radius,
        lift: None,
    }
}

impl<Message> Glass<'_, Message> {
    /// Lifted off what is behind it (lot UI-16): a soft shadow around it, drawn past its bounds
    /// at `opacity` (`surface::lift`); its own border stays its one edge (lot UI-17). For glass that
    /// floats over anything without a shadow of its own, the dock: its edge stays on a white
    /// window. The dock fades it as it hides, so that the band it leaves on the screen shows no
    /// shadow.
    pub fn lifted(mut self, opacity: f32) -> Self {
        self.lift = Some(opacity.clamp(0.0, 1.0));
        self
    }
}

/// A window with a sidebar of glass `width` wide, the desktop blurred behind it as the
/// Finder's (Evidence, Control Room): `above` (the title bar, the toolbars) and `below` (the
/// status bar) across the window, painted by their caller; between them the sidebar, a line, and
/// `page`.
///
/// The window's body is painted in one piece under all of it, right of the glass, from the top
/// of the window to its bottom. The line beside the glass is translucent: drawn on the surface,
/// which starts transparent on Wayland, it let the desktop show through on a pixel's width (lots
/// E-22, Q-289); and two pieces of body meeting at a fractional scale (the title bar's foot at
/// 41 points is at 51.25 pixels at 125 %) would let it show through their seam.
pub fn sidebar_window<'a, Message: 'a>(
    above: impl Into<Element<'a, Message>>,
    sidebar: Option<(f32, Element<'a, Message>)>,
    page: impl Into<Element<'a, Message>>,
    below: Option<Element<'a, Message>>,
) -> Element<'a, Message> {
    use iced::widget::{Column, container, row, space, stack};
    let width = sidebar.as_ref().map_or(0.0, |(width, _)| *width);
    let body = container(space())
        .width(Length::Fill)
        .height(Length::Fill)
        .style(crate::theme::window);
    let under = row![space().width(width), body]
        .width(Length::Fill)
        .height(Length::Fill);
    let middle: Element<'a, Message> = match sidebar {
        Some((width, sidebar)) => {
            let sidebar = container(sidebar).width(width).height(Length::Fill);
            let line = container(space())
                .width(crate::metrics::BORDER_WIDTH)
                .height(Length::Fill)
                .style(crate::theme::divider);
            row![glass(sidebar, 0.0), line, page.into()]
                .height(Length::Fill)
                .into()
        }
        None => container(page).height(Length::Fill).into(),
    };
    let mut window = Column::new().push(above).push(middle);
    if let Some(below) = below {
        window = window.push(below);
    }
    stack![under, window.width(Length::Fill).height(Length::Fill)]
        .width(Length::Fill)
        .height(Length::Fill)
        .into()
}

/// The list of a sidebar of glass beside `sidebar_window`'s page (Control Room, Evidence):
/// `content` in `padding`, scrolling over the whole glass, from one edge to the other and down
/// to its foot, the window's bottom edge when nothing is below it.
///
/// Its foot fades into the glass while more of the list lies below (lot Q-193), where the glass
/// is opaque, and the fade covers the glass to its edges: the compositor cuts it with the window
/// at its rounded corner, the border over it. On translucent glass, no fade
/// (`Scroll::fade_into_glass`). The fade was drawn inside the sidebar's padding before, in the
/// color of the opaque sidebar: a dark band with square ends over the glass, short of the
/// window's foot and of its rounded corner (lot Q-290).
pub fn sidebar_list<'a, Message: 'a>(
    content: impl Into<Element<'a, Message>>,
    padding: impl Into<iced::Padding>,
) -> crate::scroll::Scroll<'a, Message> {
    let content = iced::widget::container(content)
        .width(Length::Fill)
        .padding(padding);
    crate::scroll::scroll(content)
        .width(Length::Fill)
        .height(Length::Fill)
        .fade_into_glass()
}

/// The blur region of glass at `bounds`, in the coordinates of the surface.
pub fn region(bounds: Rectangle, radius: f32) -> Vec<BlurRegion> {
    let (x, y) = (bounds.x.round() as i32, bounds.y.round() as i32);
    let (width, height) = (bounds.width.round() as i32, bounds.height.round() as i32);
    rounded_region(x, y, width, height, radius)
        .into_iter()
        .map(|[x, y, width, height]| BlurRegion {
            x,
            y,
            width,
            height,
        })
        .collect()
}

/// The blur region of glass laid out at `bounds`, rounded by `radius`, drawn with `motion`: where
/// it shows, cut where it is cut; and the opacity of its blur.
pub fn moving_region(
    bounds: Rectangle,
    radius: f32,
    motion: &crate::glass_motion::Motion,
) -> (Vec<BlurRegion>, f32) {
    let rects = region(motion.apply(bounds), radius * motion.scale);
    let rects = match motion.clip {
        None => rects,
        Some(clip) => {
            let (x0, y0) = (clip.x.round() as i32, clip.y.round() as i32);
            let (x1, y1) = (
                (clip.x + clip.width).round() as i32,
                (clip.y + clip.height).round() as i32,
            );
            rects
                .into_iter()
                .filter_map(|r| {
                    let (left, top) = (r.x.max(x0), r.y.max(y0));
                    let (right, bottom) = ((r.x + r.width).min(x1), (r.y + r.height).min(y1));
                    (right > left && bottom > top).then_some(BlurRegion {
                        x: left,
                        y: top,
                        width: right - left,
                        height: bottom - top,
                    })
                })
                .collect()
        }
    };
    (rects, motion.opacity)
}

/// Gives the blur region of glass at `bounds`, rounded by `radius`, to the operation, where the
/// glass is drawn and with its opacity: iced_exwlshell gathers the regions of every glass of the
/// surface at each redraw, and gives the opacity to `client::send`.
pub fn declare(operation: &mut dyn Operation, bounds: Rectangle, radius: f32) {
    iced_exwlshell::set_blur_opacity_sink(client::send);
    let (mut rects, opacity) = moving_region(bounds, radius, &crate::glass_motion::current());
    // Until the compositor's glass protocol is bound (the first frames of a program, or a
    // compositor without it), the blur could only show whole: a glass not whole yet gets none.
    if opacity < 1.0 && !client::bound() {
        rects.clear();
    }
    operation.custom(None, bounds, &mut BlurRegions(rects));
    operation.custom(None, bounds, &mut BlurOpacity(opacity));
}

impl<Message> Widget<Message, Theme, Renderer> for Glass<'_, Message> {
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
        declare(operation, layout.bounds(), self.radius);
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
        if let Some(opacity) = self.lift.filter(|o| *o > 0.0) {
            crate::surface::lift(renderer, theme, layout.bounds(), self.radius, opacity);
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
}

impl<'a, Message: 'a> From<Glass<'a, Message>> for Element<'a, Message> {
    fn from(widget: Glass<'a, Message>) -> Self {
        Element::new(widget)
    }
}

/// The client side of `sherlock_glass_v1`, on the connection of the surfaces themselves: the
/// requests must reach the compositor before the commit of the frame they belong to.
mod client {
    use std::cell::RefCell;

    use shell_protocol::glass::client::{
        sherlock_glass_manager_v1::SherlockGlassManagerV1, sherlock_glass_v1::SherlockGlassV1,
    };
    use wayland_client::protocol::{wl_registry, wl_surface::WlSurface};
    use wayland_client::{Connection, Dispatch, EventQueue, Proxy, QueueHandle};

    /// What the protocol needs, on a queue of its own: the runtime's queue reads the socket,
    /// and this one is only dispatched from what it already read, never blocking a frame.
    struct Glasses {
        manager: Option<SherlockGlassManagerV1>,
        /// Each surface's glass, and the opacity last sent.
        sent: Vec<(WlSurface, SherlockGlassV1, f32)>,
    }

    struct Client {
        display: wayland_client::backend::ObjectId,
        queue: EventQueue<Glasses>,
        glasses: Glasses,
    }

    thread_local! {
        static CLIENT: RefCell<Option<Client>> = const { RefCell::new(None) };
    }

    /// Whether the compositor's glass manager is bound: the opacity of a glass reaches it.
    pub(super) fn bound() -> bool {
        CLIENT.with(|client| {
            client
                .borrow()
                .as_ref()
                .is_some_and(|c| c.glasses.manager.is_some())
        })
    }

    /// Sends the opacity of the blur behind `surface`, when it changed. The manager is bound
    /// at the first glass: its global arrives with the next events the runtime reads; until
    /// then, a glass that is not whole declares no blur (`declare`).
    pub(super) fn send(surface: &WlSurface, opacity: f32) {
        let Some(backend) = surface.backend().upgrade() else {
            return;
        };
        let connection = Connection::from_backend(backend);
        CLIENT.with(|client| {
            let mut client = client.borrow_mut();
            let display = connection.display().id();
            if client.as_ref().is_none_or(|c| c.display != display) {
                let queue = connection.new_event_queue();
                let _registry = connection.display().get_registry(&queue.handle(), ());
                let glasses = Glasses {
                    manager: None,
                    sent: Vec::new(),
                };
                *client = Some(Client {
                    display,
                    queue,
                    glasses,
                });
            }
            let Some(Client { queue, glasses, .. }) = client.as_mut() else {
                return;
            };
            // An error here is the connection's: the runtime reports it on its own queue.
            if queue.dispatch_pending(glasses).is_err() {
                return;
            }
            let Some(manager) = &glasses.manager else {
                return;
            };
            // The glasses of surfaces gone go too.
            glasses.sent.retain(|(surface, glass, _)| {
                let alive = surface.is_alive();
                if !alive {
                    glass.destroy();
                }
                alive
            });
            let index = match glasses.sent.iter().position(|(s, _, _)| s == surface) {
                Some(index) => index,
                None => {
                    let glass = manager.get_glass(surface, &queue.handle(), ());
                    glasses.sent.push((surface.clone(), glass, 1.0));
                    glasses.sent.len() - 1
                }
            };
            let (_, glass, last) = &mut glasses.sent[index];
            if *last != opacity {
                glass.set_opacity(f64::from(opacity));
                *last = opacity;
            }
        });
    }

    impl Dispatch<wl_registry::WlRegistry, ()> for Glasses {
        fn event(
            glasses: &mut Self,
            registry: &wl_registry::WlRegistry,
            event: wl_registry::Event,
            _: &(),
            _: &Connection,
            queue: &QueueHandle<Self>,
        ) {
            if let wl_registry::Event::Global {
                name, interface, ..
            } = event
                && interface == SherlockGlassManagerV1::interface().name
                && glasses.manager.is_none()
            {
                glasses.manager = Some(registry.bind(name, 1, queue, ()));
            }
        }
    }

    wayland_client::delegate_noop!(Glasses: ignore SherlockGlassManagerV1);
    wayland_client::delegate_noop!(Glasses: ignore SherlockGlassV1);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_region_is_the_rounded_bounds_on_the_surface() {
        let bounds = Rectangle::new((100.4, 20.0).into(), (300.0, 76.0).into());
        let rects = region(bounds, 22.0);
        let top = rects.iter().map(|r| r.y).min();
        let bottom = rects.iter().map(|r| r.y + r.height).max();
        assert_eq!((top, bottom), (Some(20), Some(96)));
        // The middle band spans the whole width; the first row is set in by the curve.
        assert!(rects.iter().any(|r| r.x == 100 && r.width == 300));
        assert!(rects.iter().filter(|r| r.y == 20).all(|r| r.x > 100));
    }

    #[test]
    fn a_moving_glass_declares_itself_where_it_is_drawn() {
        use crate::glass_motion::Motion;
        let bounds = Rectangle::new((100.0, 40.0).into(), (300.0, 200.0).into());
        // Half way through an opening: smaller, higher, half faded, cut below.
        let motion = Motion {
            scale: 0.5,
            offset: iced::Vector::new(100.0, 10.0),
            opacity: 0.5,
            clip: Some(Rectangle::new((0.0, 0.0).into(), (1000.0, 100.0).into())),
        };
        let (rects, opacity) = moving_region(bounds, 20.0, &motion);
        assert_eq!(opacity, 0.5);
        let left = rects.iter().map(|r| r.x).min();
        let right = rects.iter().map(|r| r.x + r.width).max();
        let top = rects.iter().map(|r| r.y).min();
        let bottom = rects.iter().map(|r| r.y + r.height).max();
        // 300 × 200 at (100, 40), halved then moved: 150 × 100 at (150, 30), cut at 100.
        assert_eq!(
            (left, right, top, bottom),
            (Some(150), Some(300), Some(30), Some(100))
        );
        // The corners shrink with it: the first row is set in by the curve of a radius of 10.
        let first = rects.iter().find(|r| r.y == 30).map(|r| r.x);
        assert!(first.is_some_and(|x| x > 150 && x < 160), "{first:?}");
        // At rest: the region of the layout, whole.
        let (rest, whole) = moving_region(bounds, 20.0, &Motion::REST);
        assert_eq!((rest, whole), (region(bounds, 20.0), 1.0));
    }
}
