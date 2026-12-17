//! The local pane of the two panes (lot E-39): its path, as segments to go back up, then its
//! items, folders first, with their sizes. The pane with the keyboard has the accent's line
//! under its path.

use std::path::{Path, PathBuf};

use iced::widget::{Column, Row, column, container, mouse_area, row, space};
use iced::{Alignment, Element, Length};
use sherlock_ui::animated::hoverable;
use sherlock_ui::component as ui;
use sherlock_ui::ellipsis::ellipsis;
use sherlock_ui::evidence as more;
use sherlock_ui::icon::Icon;
use sherlock_ui::scroll::scroll;
use sherlock_ui::texts::evidence as t;
use sherlock_ui::{color, metrics, typography};

use crate::app::{App, Message, SIDE_ROWS, Side, SideMessage, side_id};
use crate::listing::Kind;

fn send(message: SideMessage) -> Message {
    Message::Side(message)
}

/// The segments of `dir` the pane shows, from home when it is under it: each folder with its
/// name, the last ones only.
fn crumbs(dir: &Path, home: &Path) -> Vec<(String, PathBuf)> {
    let mut all: Vec<(String, PathBuf)> = Vec::new();
    let mut at = Some(dir);
    while let Some(path) = at {
        if path == home {
            all.push((t::HOME.get().to_owned(), path.to_path_buf()));
            break;
        }
        let name = path
            .file_name()
            .map_or_else(|| "/".to_owned(), |n| n.to_string_lossy().into_owned());
        all.push((name, path.to_path_buf()));
        at = path.parent();
    }
    all.truncate(more::SIDE_CRUMBS);
    all.reverse();
    all
}

impl App {
    /// The local pane, `width` wide, its rule on the right included.
    pub(crate) fn side_pane<'a>(&'a self, side: &'a Side, width: f32) -> Element<'a, Message> {
        let parent = side.dir.parent().map(Path::to_path_buf);
        let up = ui::icon_button(
            Icon::Back,
            t::PARENT_FOLDER.get(),
            parent.map(|p| send(SideMessage::Go(p))),
        );
        let trail = crumbs(&side.dir, &self.config.home);
        let last = trail.len().saturating_sub(1);
        let mut path = Row::new()
            .push(up)
            .spacing(metrics::BREADCRUMB_GAP)
            .align_y(Alignment::Center);
        for (i, (name, dir)) in trail.into_iter().enumerate() {
            if i > 0 {
                path = path.push(ui::icon(
                    Icon::Chevron,
                    metrics::ICON_SIZE_TINY,
                    color::palette().text_tertiary,
                ));
            }
            let current = i == last;
            path = path.push(ui::crumb(
                name,
                current,
                (!current).then(|| send(SideMessage::Go(dir))),
            ));
        }
        let head = container(path)
            .width(Length::Fill)
            .height(metrics::LIST_HEADER_HEIGHT - more::SIDE_MARK_HEIGHT)
            .padding([0.0, metrics::LIST_ROW_PADDING])
            .align_y(Alignment::Center)
            .clip(true);
        let mark = container(space())
            .width(Length::Fill)
            .height(more::SIDE_MARK_HEIGHT)
            .style(more::side_mark(side.active));
        let content: Element<'a, Message> = if side.unreadable || side.entries.is_empty() {
            let words = match side.unreadable {
                true => t::SIDE_UNREADABLE,
                false => t::EMPTY_FOLDER,
            };
            container(ui::description(words))
                .center(Length::Fill)
                .into()
        } else {
            let rows = Column::new()
                .push(space().height(metrics::LIST_TOP_GAP))
                .extend(
                    side.entries
                        .iter()
                        .enumerate()
                        .map(|(i, entry)| self.side_row(side, i, entry)),
                )
                .width(Length::Fill);
            scroll(rows)
                .id(SIDE_ROWS)
                .on_scroll(|v| {
                    send(SideMessage::Scrolled(
                        v.absolute_offset().y,
                        v.bounds().height,
                    ))
                })
                .height(Length::Fill)
                .into()
        };
        let content = mouse_area(container(content).width(Length::Fill).height(Length::Fill))
            .on_press(send(SideMessage::Activate));
        let pane = column![head, mark, content]
            .width(Length::Fill)
            .height(Length::Fill)
            .padding([0.0, metrics::LIST_PADDING]);
        // Files dragged from the server light the pane: a drop copies them into its folder.
        let place = crate::app::DropPlace::Folder(side.dir.clone());
        let pane = match self.place_light(&place) {
            Some(light) => container(pane).style(sherlock_ui::drag::target(light)),
            None => container(pane),
        };
        let pane = pane
            .id(side_id())
            .width(width - metrics::BORDER_WIDTH)
            .height(Length::Fill);
        row![pane, super::vline()].into()
    }

    /// A row of the local pane: its picture, its name, its size or how many items it holds.
    fn side_row<'a>(
        &'a self,
        side: &Side,
        i: usize,
        entry: &'a crate::listing::Entry,
    ) -> Element<'a, Message> {
        let chosen = side.chosen == Some(i);
        let size = match entry.kind {
            Kind::Folder | Kind::File => entry.labels.size.as_str(),
            Kind::Link | Kind::Special => "",
        };
        let line = row![
            self.entry_picture(entry, metrics::LIST_ICON),
            ellipsis(crate::pathbar::visible(&entry.name))
                .font(typography::ui_medium())
                .width(Length::Fill),
            ui::body(size).color(color::palette().text_secondary),
        ]
        .spacing(metrics::GAP_ICON)
        .align_y(Alignment::Center);
        let line = container(line)
            .width(Length::Fill)
            .height(metrics::LIST_ROW_HEIGHT)
            .padding([0.0, metrics::LIST_ROW_PADDING])
            .align_y(Alignment::Center)
            .style(more::side_row(chosen, side.active));
        let line = hoverable(line, color::palette().hover, metrics::LIST_ROW_RADIUS).key(i as u64);
        mouse_area(line)
            .on_press(send(SideMessage::Press(i)))
            .on_double_click(send(SideMessage::Open(i)))
            .into()
    }
}
