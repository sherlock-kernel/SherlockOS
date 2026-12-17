//! The desktop's view (lot DK-01): each item pinned at its cell over the transparent surface,
//! the wallpaper of the compositor showing through.

use evidence::icons::AppIcon;
use evidence::listing::Entry;
use iced::widget::{
    Column, Stack, button, column, container, mouse_area, pin, row, space, stack, text,
};
use iced::{Alignment, Element, Length, Point, Vector};
use sherlock_ui::animated::reveal;
use sherlock_ui::component as ui;
use sherlock_ui::component::Trailing;
use sherlock_ui::desktop as tokens;
use sherlock_ui::motion::Appear;
use sherlock_ui::surface::Elevation;
use sherlock_ui::typography;
use sherlock_ui::{color, metrics};

use crate::app::{Asking, Desktop, Message, OpenMenu, Toast};
use crate::menu::Line;
use crate::pictures::Picture;

/// Opacity of an item left in its place while it is dragged.
const LEFT_BEHIND: f32 = 0.45;

impl Desktop {
    pub fn view(&self, id: iced::window::Id) -> Element<'_, Message> {
        if let Some(menu) = &self.menu {
            if menu.popup == Some(id) {
                return in_popup(self.menu_panel(menu));
            }
            if menu.sub.as_ref().is_some_and(|s| s.popup == Some(id)) {
                return in_popup(self.submenu_panel(menu));
            }
        }
        if let Some(asking) = self.asking.as_ref().filter(|a| a.popup == Some(id)) {
            return in_popup(self.launcher_question(asking));
        }
        if let Some(shown) = self.toast.as_ref().filter(|t| t.popup == Some(id)) {
            return in_popup(toast(shown));
        }
        if Some(id) != self.surface && self.surface.is_some() {
            // A popup closing: nothing to draw any more.
            return space().into();
        }
        self.view_desktop()
    }

    /// The menu's box, as Evidence's context menus: glass, its lines, the one lit.
    pub fn menu_panel<'a>(&self, menu: &'a OpenMenu) -> Element<'a, Message> {
        let now = self.now();
        let (opacity, scale) = (menu.motion.opacity(now), menu.motion.scale(now));
        let open = menu.sub.as_ref().map(|s| s.from);
        color::with_opacity(opacity, || {
            let entries = menu.lines.iter().enumerate().map(|(i, line)| {
                let lit = menu.lit == Some(i) && (menu.sub.is_none() || open == Some(i));
                menu_line(line, lit, open == Some(i), false, i)
            });
            let panel = ui::floating_menu(entries, metrics::context_menu_width());
            reveal(panel)
                .opacity(opacity)
                .scale(scale, (0.0, 0.0))
                .into()
        })
    }

    /// The open submenu's box, beside its line.
    pub fn submenu_panel<'a>(&self, menu: &'a OpenMenu) -> Element<'a, Message> {
        let Some(sub) = &menu.sub else {
            return space().into();
        };
        let entries = sub
            .lines
            .iter()
            .enumerate()
            .map(|(i, line)| menu_line(line, sub.lit == Some(i), false, true, i));
        ui::floating_menu(entries, crate::commands::sub_width(sub.sub))
    }

    /// The whole surface: the items, those moved with the pointer, the lasso.
    pub fn view_desktop(&self) -> Element<'_, Message> {
        let offset = self.drag_offset();
        // Dragged out through Wayland: left behind, dimmed, while the drag lasts (lot DK-03).
        let out = self.out.as_ref().filter(|o| !o.ended);
        let target = self.over.as_ref().and_then(|o| o.target.as_ref());
        let mut layers: Vec<Element<'_, Message>> =
            vec![space().width(Length::Fill).height(Length::Fill).into()];
        // Those leaving first, under the others.
        let now = self.now();
        for (entry, origin, left) in &self.leaving {
            let pose = Appear::ROW.leaving(now.saturating_sub(*left));
            layers.push(self.placed(
                entry,
                *origin,
                false,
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
        let lit = |i: usize| target.is_some_and(|t| self.entries[i].path == *t);
        let open = |i: usize| self.selection.contains(i) || self.hovered == Some(i) || lit(i);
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
                let moving = offset.is_some() && self.selection.contains(i)
                    || out.is_some_and(|o| o.paths.contains(&entry.path));
                let opacity = if moving {
                    opacity * LEFT_BEHIND
                } else {
                    opacity
                };
                layers.push(self.placed(
                    entry,
                    self.origin_of(i),
                    self.selection.contains(i),
                    self.hovered == Some(i),
                    self.keyboard && self.selection.cursor() == Some(i),
                    lit(i),
                    opacity,
                    rise,
                    Vector::ZERO,
                ));
            }
        }
        // The items dragged, with the pointer.
        if let Some(offset) = offset {
            for i in self.selection.iter() {
                if let Some(entry) = self.entries.get(i) {
                    let origin = self.origin_of(i);
                    layers.push(
                        self.placed(entry, origin, true, false, false, false, 0.9, 0.0, offset),
                    );
                }
            }
        }
        if let Some(field) = self.rename_layer() {
            layers.push(field);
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
        origin: Point,
        selected: bool,
        hovered: bool,
        ring: bool,
        target: bool,
        opacity: f32,
        rise: f32,
        offset: Vector,
    ) -> Element<'a, Message> {
        let tile = self.tile(entry, origin, selected, hovered, ring, target);
        let origin = origin + offset;
        let tile = reveal(tile).opacity(opacity).offset(0.0, rise);
        pin(tile).position(Point::new(origin.x, origin.y)).into()
    }

    /// An item: its picture in its square, its name under it.
    fn tile<'a>(
        &'a self,
        entry: &'a Entry,
        origin: Point,
        selected: bool,
        hovered: bool,
        ring: bool,
        target: bool,
    ) -> Element<'a, Message> {
        let icon = self.grid.icon;
        let side = icon + 2.0 * tokens::ICON_PADDING;
        let picture = container(self.picture(entry, icon)).center(side);
        // The folder the dragged files would go into.
        let picture: Element<'a, Message> = if target {
            container(picture).style(tokens::drop_target).into()
        } else if selected || hovered {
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
        // New on the desktop (lot DK-05): a dot at the top right of its picture, a ring of the
        // accent as it lands.
        let picture: Element<'a, Message> = match self.mark(entry) {
            Some(pulse) => {
                let dot = container(
                    container(space())
                        .width(tokens::NEW_DOT)
                        .height(tokens::NEW_DOT)
                        .style(tokens::new_dot),
                )
                .width(side)
                .height(side)
                .align_right(side)
                .align_top(side)
                .padding(tokens::ICON_PADDING / 2.0);
                let mut layers: Vec<Element<'a, Message>> = vec![picture];
                if pulse > 0.0 {
                    layers.push(
                        container(space())
                            .width(side)
                            .height(side)
                            .style(tokens::new_ring(pulse))
                            .into(),
                    );
                }
                layers.push(dot.into());
                Stack::with_children(layers).into()
            }
            None => picture,
        };
        let width = self.grid.cell.width - 2.0 * tokens::LABEL_PADDING[1] - 4.0;
        // The whole name when open, as many lines as the screen has room for below.
        let max = if selected || hovered {
            let line = self.grid.label * tokens::LABEL_LINE_HEIGHT;
            let label_top = self.grid.label_box_at(origin).y + tokens::ICON_PADDING;
            let room = self.size.height - label_top - tokens::LABEL_PADDING[0] * 2.0;
            ((room / line).floor() as usize).max(tokens::LABEL_LINES)
        } else {
            tokens::LABEL_LINES
        };
        let lines = self.labels.borrow_mut().lines(
            &evidence::pathbar::visible(self.shown_name(entry)),
            self.grid.label,
            width,
            max,
        );
        // The rename field is laid over the desktop on its own (`rename_layer`).
        let label = match &self.renaming {
            Some(rename) if rename.path == entry.path => space().into(),
            _ => self.label(lines, selected),
        };
        column![picture, label]
            .spacing(tokens::ICON_PADDING)
            .align_x(Alignment::Center)
            .width(self.grid.cell.width)
            .into()
    }

    /// The field of a rename, in place of the name: a little wider than the cell, centred
    /// under the icon, kept inside the screen.
    fn rename_layer(&self) -> Option<Element<'_, Message>> {
        let rename = self.renaming.as_ref()?;
        let index = self.entries.iter().position(|e| e.path == rename.path)?;
        if index >= self.slots.len() {
            return None;
        }
        let label = self.label_box_of(index);
        let width = self.grid.cell.width + tokens::RENAME_EXTRA_WIDTH;
        let x = (label.center_x() - width / 2.0).clamp(0.0, (self.size.width - width).max(0.0));
        let field = container(self.rename_field(&rename.text)).width(width);
        Some(pin(field).position(Point::new(x, label.y)).into())
    }

    fn rename_field<'a>(&self, value: &'a str) -> Element<'a, Message> {
        ui::text_field("", value, Some(Message::RenameInput))
            .id(crate::commands::RENAME)
            .size(self.grid.label)
            .padding([2.0, 4.0])
            .on_submit(Message::RenameSubmit)
            .style(tokens::rename_field)
            .width(Length::Fill)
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
                .font(typography::ui_medium())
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

    /// The question before a launcher not allowed yet runs (lot Q-318), as GNOME's « Lanceur
    /// d'application non fiable »: its icon and its name, what it will run, « Annuler » and
    /// « Autoriser et lancer ».
    pub fn launcher_question<'a>(&'a self, asking: &'a Asking) -> Element<'a, Message> {
        let words = sherlock_ui::desktop::text::launcher_title(asking.launcher.name());
        let palette = color::palette();
        let title = text(words)
            .font(typography::ui_semibold())
            .size(typography::card_title_size())
            .color(palette.text_primary);
        let body = ui::description(sherlock_ui::desktop::text::LAUNCHER_BODY.get());
        let command = text(shortened(
            &asking.launcher.command(),
            tokens::ASK_COMMAND_CHARS,
        ))
        .font(typography::code())
        .size(typography::code_small_size())
        .color(palette.text_primary)
        .wrapping(text::Wrapping::None);
        let command = container(command)
            .padding([metrics::CODE_BLOCK_PADDING.0, metrics::CODE_BLOCK_PADDING.1])
            .width(Length::Fill)
            .style(sherlock_ui::theme::code_block);
        let picture = match self.entries.iter().find(|e| e.path == asking.path) {
            Some(entry) => match self.pictures.of(entry, self.face(entry)) {
                Picture::Glyph(glyph) => {
                    ui::icon(glyph, tokens::ASK_ICON, palette.text_primary).into()
                }
                _ => self.picture(entry, tokens::ASK_ICON),
            },
            None => ui::icon(
                sherlock_ui::icon::Icon::Shield,
                tokens::ASK_ICON,
                palette.text_primary,
            )
            .into(),
        };
        let buttons = row![
            space::horizontal(),
            ui::secondary_button(
                sherlock_ui::desktop::text::LAUNCHER_CANCEL.get(),
                Some(Message::LauncherCancel),
            ),
            ui::primary_button(
                sherlock_ui::desktop::text::LAUNCHER_ALLOW.get(),
                Some(Message::LauncherAllow),
            ),
        ]
        .spacing(metrics::GAP_INLINE)
        .align_y(Alignment::Center);
        let words = column![title, body, command]
            .spacing(metrics::GAP_TIGHT * 2.0)
            .width(Length::Fill);
        let top = row![picture, words]
            .spacing(metrics::GAP_INLINE * 2.0)
            .align_y(Alignment::Start);
        let card = container(column![top, space::vertical(), buttons].height(Length::Fill))
            .width(tokens::ASK_WIDTH)
            .height(tokens::ASK_HEIGHT)
            .padding(metrics::MENU_ITEM_PADDING + metrics::MENU_PADDING * 2.0)
            .style(sherlock_ui::theme::menu);
        sherlock_ui::surface::shadowed(card, metrics::MENU_RADIUS, Elevation::Menu).into()
    }

    fn picture<'a>(&'a self, entry: &'a Entry, size: f32) -> Element<'a, Message> {
        // A place: its picture in the theme, its glyph meanwhile (lot DK-04).
        let picture = match self.place(entry) {
            Some(place) => self.pictures.place(place),
            None => self.pictures.of(entry, self.face(entry)),
        };
        match picture {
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

/// A line of a menu: lit by the pointer or the keyboard, its submenu open.
fn menu_line<'a>(
    line: &'a Line,
    lit: bool,
    open: bool,
    in_sub: bool,
    index: usize,
) -> Element<'a, Message> {
    let light = |control: ui::Control<'a, Message>| {
        if lit {
            control.status(button::Status::Hovered)
        } else {
            control
        }
    };
    match line {
        Line::Separator => ui::menu_separator(),
        Line::Action {
            action,
            label,
            enabled,
            checked,
            shortcut,
        } => {
            let trailing = match (checked, shortcut) {
                (true, _) => Trailing::Checked,
                (false, Some(keys)) => Trailing::Shortcut(keys),
                (false, None) => Trailing::None,
            };
            let control = ui::menu_item(
                label,
                trailing,
                enabled.then_some(Message::MenuPick(*action)),
            );
            mouse_area(light(control))
                .on_enter(Message::MenuHover(in_sub, index))
                .into()
        }
        Line::Submenu { label, enabled, .. } => {
            let mut control = ui::menu_item(
                label,
                Trailing::Submenu,
                enabled.then_some(Message::MenuHover(in_sub, index)),
            );
            if open {
                control = ui::open(control);
            }
            mouse_area(light(control))
                .on_enter(Message::MenuHover(in_sub, index))
                .into()
        }
    }
}

/// The toast: what was done, and « Annuler » when it can be undone.
pub fn toast(toast: &Toast) -> Element<'_, Message> {
    let words = text(toast.text.clone())
        .font(typography::ui())
        .size(typography::ui_size())
        .color(color::palette().text_primary)
        .width(Length::Fill)
        .wrapping(text::Wrapping::None);
    let mut line = row![words]
        .spacing(metrics::GAP_INLINE)
        .align_y(Alignment::Center);
    if toast.undo {
        line = line.push(ui::secondary_button(
            sherlock_ui::desktop::text::UNDO.get(),
            Some(Message::ToastUndo),
        ));
    }
    let card = container(line)
        .width(tokens::TOAST_WIDTH)
        .height(tokens::TOAST_HEIGHT)
        .padding([0.0, metrics::MENU_ITEM_PADDING + metrics::MENU_PADDING])
        .align_y(Alignment::Center)
        .style(sherlock_ui::theme::menu);
    sherlock_ui::surface::shadowed(card, metrics::MENU_RADIUS, Elevation::Menu).into()
}

/// A box in its popup, the room of its shadow around it.
fn in_popup(panel: Element<'_, Message>) -> Element<'_, Message> {
    container(panel)
        .padding(Elevation::Menu.margins())
        .width(Length::Fill)
        .height(Length::Fill)
        .into()
}

/// `command` cut to `chars` characters, an ellipsis at the end when it is longer.
pub fn shortened(command: &str, chars: usize) -> String {
    let command = command.trim();
    if command.chars().count() <= chars {
        return command.to_owned();
    }
    let kept: String = command.chars().take(chars.saturating_sub(1)).collect();
    format!("{}…", kept.trim_end())
}
