//! A raster picture that fades with what is around it, when it is built and when it is drawn
//! (lot D-79h). iced's `image` takes the opacity it is given when it is built: inside
//! `color::with_opacity` (a view built faded) it fades, but under `animated::Reveal`, which fades
//! what it draws, it stays whole. A panel of the bar unfolds and folds through a `Reveal`: the
//! cover of « En cours de lecture » stayed whole while the rest faded, and was the last thing seen
//! as the panel closed. This picture reads the opacity again when it is drawn.

use iced::advanced::image::{self as advanced_image, FilterMethod};
use iced::advanced::layout::{self, Layout};
use iced::advanced::renderer;
use iced::advanced::widget::Tree;
use iced::advanced::{Widget, mouse};
use iced::widget::image::Handle;
use iced::{ContentFit, Element, Length, Radians, Rectangle, Renderer, Size, Theme, Vector};

use crate::color;

/// A picture `width` × `height`, fitted as `fit` says, at the opacity in force where it is.
pub struct Picture {
    handle: Handle,
    width: f32,
    height: f32,
    fit: ContentFit,
    /// The opacity in force when it was built.
    built: f32,
}

/// `handle` in a square of `side`, filling it (a cover, an icon).
pub fn picture(handle: Handle, side: f32) -> Picture {
    Picture {
        handle,
        width: side,
        height: side,
        fit: ContentFit::Fill,
        built: color::opacity(),
    }
}

impl Picture {
    /// Another size than the square it was given.
    pub fn size(mut self, width: f32, height: f32) -> Self {
        self.width = width;
        self.height = height;
        self
    }

    /// How the picture fits its room: `Contain` keeps its proportions (a preview).
    pub fn fit(mut self, fit: ContentFit) -> Self {
        self.fit = fit;
        self
    }

    /// The opacity to draw it at: the smaller of the one it was built under and the one it is
    /// drawn under. A faded view is built and drawn under the same opacity (`with_opacity`
    /// around the view, a `Reveal` of the same opacity around the widget), so multiplying them
    /// would fade it twice; a `Reveal` alone fades it as it is drawn.
    pub fn opacity_drawn(&self) -> f32 {
        self.built.min(color::opacity()).clamp(0.0, 1.0)
    }
}

impl<Message> Widget<Message, Theme, Renderer> for Picture {
    fn size(&self) -> Size<Length> {
        Size::new(Length::Fixed(self.width), Length::Fixed(self.height))
    }

    fn layout(
        &mut self,
        _tree: &mut Tree,
        _renderer: &Renderer,
        limits: &layout::Limits,
    ) -> layout::Node {
        let size = Size::new(self.width, self.height);
        layout::Node::new(limits.resolve(
            Length::Fixed(self.width),
            Length::Fixed(self.height),
            size,
        ))
    }

    fn draw(
        &self,
        _tree: &Tree,
        renderer: &mut Renderer,
        _theme: &Theme,
        _style: &renderer::Style,
        layout: Layout<'_>,
        _cursor: mouse::Cursor,
        viewport: &Rectangle,
    ) {
        use iced::advanced::image::Renderer as _;
        let opacity = self.opacity_drawn();
        if opacity <= 0.0 {
            return;
        }
        let bounds = layout.bounds();
        let Some(pixels) = renderer.measure_image(&self.handle) else {
            return;
        };
        let natural = Size::new(pixels.width as f32, pixels.height as f32);
        let fitted = self.fit.fit(natural, bounds.size());
        let at = bounds.center() - Vector::new(fitted.width / 2.0, fitted.height / 2.0);
        let drawn = Rectangle::new(at, fitted);
        let Some(clip) = bounds.intersection(viewport) else {
            return;
        };
        renderer.draw_image(
            advanced_image::Image {
                handle: self.handle.clone(),
                filter_method: FilterMethod::Linear,
                rotation: Radians(0.0),
                border_radius: Default::default(),
                opacity,
                snap: true,
            },
            drawn,
            clip,
        );
    }
}

impl<'a, Message: 'a> From<Picture> for Element<'a, Message> {
    fn from(picture: Picture) -> Self {
        Element::new(picture)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn handle() -> Handle {
        Handle::from_rgba(1, 1, vec![255, 0, 0, 255])
    }

    #[test]
    fn it_fades_with_the_view_it_is_built_in_and_the_reveal_it_is_drawn_in() {
        // Built and drawn whole.
        assert_eq!(picture(handle(), 10.0).opacity_drawn(), 1.0);
        // A panel that folds: built whole, drawn under its `Reveal` at 0.25.
        let whole = picture(handle(), 10.0);
        assert_eq!(color::with_opacity(0.25, || whole.opacity_drawn()), 0.25);
        // A card that leaves: built and drawn at 0.5, not 0.25.
        let leaving = color::with_opacity(0.5, || picture(handle(), 10.0));
        assert_eq!(color::with_opacity(0.5, || leaving.opacity_drawn()), 0.5);
        // The card leaving in a panel that folds: the panel's fade on top of the card's.
        assert_eq!(
            color::with_opacity(0.5, || color::with_opacity(0.4, || leaving.opacity_drawn())),
            0.2
        );
        // Built faded, drawn without a `Reveal`: as built.
        assert_eq!(leaving.opacity_drawn(), 0.5);
    }
}
