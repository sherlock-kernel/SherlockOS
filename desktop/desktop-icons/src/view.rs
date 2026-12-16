//! The desktop's view (lot DK-01): each item pinned at its cell over the transparent surface,
//! the wallpaper of the compositor showing through.

use evidence::icons::AppIcon;
use evidence::listing::Entry;
use iced::widget::{Column, Stack, column, container, pin, space, stack, text};
use iced::{Alignment, Element, Length, Point, Vector};
use sherlock_ui::animated::reveal;
use sherlock_ui::component as ui;
use sherlock_ui::desktop as tokens;
use sherlock_ui::motion::Appear;
use sherlock_ui::typography;

use crate::app::{Desktop, Message};
use crate::grid::Slot;
use crate::pictures::Picture;

/// Opacity of an item left in its place while it is dragged.
const LEFT_BEHIND: f32 = 0.45;

impl Desktop {
    pub fn view(&self, _id: iced::window::Id) -> Element<'_, Message> {
        self.view_desktop()
    }

    /// The whole surface: the items, those moved with the pointer, the lasso.
    pub fn view_desktop(&self) -> Element<'_, Message> {
        let offset = self.drag_offset();
        let mut layers: Vec<Element<'_, Message>> =
            vec![space().width(Length::Fill).height(Length::Fill).into()];
        // Those leaving first, under the others.
        let now = self.now();
        for (entry, slot, left) in &self.leaving {
            let pose = Appear::ROW.leaving(now.saturating_sub(*left));
            layers.push(self.placed(
                entry,
                *slot,
                false,
                false,
                false,
                pose.opacity,
                pose.offset,
                Vector::ZERO,
            ));
        }
        // The items at rest, then those that show their whole name over their neighbours.
        let shown = self.shown_items();
        let open = |i: usize| self.selection.contains(i) || self.hovered == Some(i);
        for pass in [false, true] {
            for &i in shown.iter().filter(|&&i| open(i) == pass) {
                let entry = &self.entries[i];
                let (opacity, rise) = match self.arrival(entry) {
                    Some(elapsed) => {
                        let pose = Appear::ROW.entering(elapsed);
                        (pose.opacity, pose.offset)
                    }
                    None => (1.0, 0.0),
                };
                let moving = offset.is_some() && self.selection.contains(i);
                let opacity = if moving {
                    opacity * LEFT_BEHIND
                } else {
                    opacity
                };
                layers.push(self.placed(
                    entry,
                    self.slots[i],
                    self.selection.contains(i),
                    self.hovered == Some(i),
                    self.keyboard && self.selection.cursor() == Some(i),
                    opacity,
                    rise,
                    Vector::ZERO,
                ));
            }
        }
        // The items dragged, with the pointer.
        if let Some(offset) = offset {
            for i in self.selection.iter() {
                if let (Some(entry), Some(slot)) = (self.entries.get(i), self.slots.get(i)) {
                    layers.push(self.placed(entry, *slot, true, false, false, 0.9, 0.0, offset));
                }
            }
        }
        if let Some(lasso) = self.lasso() {
            let rect = container(space())
                .width(lasso.width)
                .height(lasso.height)
                .style(sherlock_ui::evidence::lasso);
            layers.push(pin(rect).x(lasso.x).y(lasso.y).into());
        }
        Stack::with_children(layers)
            .width(Length::Fill)
            .height(Length::Fill)
            .into()
    }

    #[allow(clippy::too_many_arguments)]
    fn placed<'a>(
        &'a self,
        entry: &'a Entry,
        slot: Slot,
        selected: bool,
        hovered: bool,
        ring: bool,
        opacity: f32,
        rise: f32,
        offset: Vector,
    ) -> Element<'a, Message> {
        let origin = self.grid.origin(slot) + offset;
        let tile = self.tile(entry, slot, selected, hovered, ring);
        let tile = reveal(tile).opacity(opacity).offset(0.0, rise);
        pin(tile).position(Point::new(origin.x, origin.y)).into()
    }

    /// An item: its picture in its square, its name under it.
    fn tile<'a>(
        &'a self,
        entry: &'a Entry,
        slot: Slot,
        selected: bool,
        hovered: bool,
        ring: bool,
    ) -> Element<'a, Message> {
        let icon = self.grid.icon;
        let side = icon + 2.0 * tokens::ICON_PADDING;
        let picture = container(self.picture(entry, icon)).center(side);
        let picture: Element<'a, Message> = if selected || hovered {
            container(picture).style(tokens::backdrop(selected)).into()
        } else {
            picture.into()
        };
        let picture: Element<'a, Message> = if ring {
            stack![
                picture,
                container(space())
                    .width(side)
                    .height(side)
                    .style(tokens::focus_ring)
            ]
            .into()
        } else {
            picture
        };
        let width = self.grid.cell.width - 2.0 * tokens::LABEL_PADDING[1] - 4.0;
        // The whole name when open, as many lines as the screen has room for below.
        let max = if selected || hovered {
            let line = self.grid.label * tokens::LABEL_LINE_HEIGHT;
            let label_top = self.grid.label_box(slot).y + tokens::ICON_PADDING;
            let room = self.size.height - label_top - tokens::LABEL_PADDING[0] * 2.0;
            ((room / line).floor() as usize).max(tokens::LABEL_LINES)
        } else {
            tokens::LABEL_LINES
        };
        let lines = self.labels.borrow_mut().lines(
            &evidence::pathbar::visible(&entry.name),
            self.grid.label,
            width,
            max,
        );
        let label = self.label(lines, selected);
        column![picture, label]
            .spacing(tokens::ICON_PADDING)
            .align_x(Alignment::Center)
            .width(self.grid.cell.width)
            .into()
    }

    /// The lines of a name: white with a shadow on the wallpaper, in the accent's pill when
    /// selected.
    fn label<'a>(&self, lines: Vec<String>, selected: bool) -> Element<'a, Message> {
        let size = self.grid.label;
        let line_height = text::LineHeight::Relative(tokens::LABEL_LINE_HEIGHT);
        let line = |content: String, tint: sherlock_ui::color::Color| {
            text(content)
                .size(size)
                .font(typography::UI_MEDIUM)
                .line_height(line_height)
                // The lines are cut already: never a third one from a font measured otherwise.
                .wrapping(text::Wrapping::None)
                .color(tint)
        };
        let column = |tint| {
            Column::with_children(lines.iter().map(|l| line(l.clone(), tint).into()))
                .align_x(Alignment::Center)
        };
        if selected {
            return container(column(tokens::LABEL))
                .padding(tokens::LABEL_PADDING)
                .style(tokens::label_pill)
                .into();
        }
        // A light halo around the text and a darker shadow below it, of the theme's colours
        // (`label_colors`): legible on its wallpapers without outlining the letters.
        let (v, h) = (tokens::LABEL_PADDING[0], tokens::LABEL_PADDING[1]);
        let at = |dx: f32, dy: f32| iced::Padding {
            top: v + dy,
            bottom: v + 2.0 * tokens::SHADOW_OFFSET - dy,
            left: h + dx,
            right: h + 2.0 * tokens::SHADOW_OFFSET - dx,
        };
        let o = tokens::SHADOW_OFFSET;
        let (tint, shadow, halo) = tokens::label_colors();
        let mut layers: Vec<Element<'a, Message>> = [
            (0.0, o, halo),
            (2.0 * o, o, halo),
            (o, 0.0, halo),
            (o, 2.0 * o, shadow),
        ]
        .into_iter()
        .map(|(dx, dy, tint)| container(column(tint)).padding(at(dx, dy)).into())
        .collect();
        layers.push(container(column(tint)).padding(at(o, o)).into());
        Stack::with_children(layers).into()
    }

    fn picture<'a>(&'a self, entry: &'a Entry, size: f32) -> Element<'a, Message> {
        match self.pictures.of(entry, self.face(entry)) {
            Picture::Thumbnail(handle) => iced::widget::image(handle)
                .width(size)
                .height(size)
                .content_fit(iced::ContentFit::Contain)
                .into(),
            Picture::Themed(AppIcon::Vector(handle)) => {
                iced::widget::svg(handle).width(size).height(size).into()
            }
            Picture::Themed(AppIcon::Raster(handle)) => iced::widget::image(handle)
                .width(size)
                .height(size)
                .content_fit(iced::ContentFit::Contain)
                .into(),
            Picture::Folder(face) => sherlock_ui::folder::icon(face, size),
            Picture::Glyph(glyph) => ui::icon(glyph, size, tokens::LABEL).into(),
        }
    }
}
