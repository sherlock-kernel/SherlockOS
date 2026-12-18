//! The panels of the bar, each an `xdg_popup` of the bar surface placed under its right end:
//! the control centre (the quick settings, opened by the indicators) and the calendar with the
//! notification centre under it (opened by the clock), as on a Mac. Their size, their place,
//! and their views.

use iced::widget::{Column, column, container, mouse_area, opaque, row, space, svg, text};
use std::time::Duration;

use iced::{Alignment, Element, Length, Padding};
use sherlock_ui::component::{self as ui};
use sherlock_ui::icon::Icon;
use sherlock_ui::panels::{self, text as words};
use sherlock_ui::rows::{self, Rows};
use sherlock_ui::scroll::scroll;
use sherlock_ui::surface::{self, Elevation};
use sherlock_ui::{metrics, strings, typography};

use crate::agenda::Agenda;
use crate::app::Message;
use crate::calendar::{Date, Month};
use crate::history::{self, Entry, Group};

/// Which panel.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Panel {
    /// Opened by the indicators: the quick settings.
    Control,
    /// Opened by the date and time: the calendar, and the notification centre under it.
    Calendar,
}

thread_local! {
    /// The logical height of the bar's screen, when the compositor gave it: a panel never goes
    /// past its bottom (UI-08). On the interface thread, set when a panel opens.
    static SCREEN_HEIGHT: std::cell::Cell<Option<f32>> = const { std::cell::Cell::new(None) };
    /// Whether the panel of the clock keeps room for « En cours de lecture » (D-79): set when
    /// a popup opens, from the players there then, and kept while it is open.
    static MEDIA: std::cell::Cell<bool> = const { std::cell::Cell::new(false) };
    /// The lines the agenda under the calendar keeps (lot IC-11): set when a popup opens, from
    /// the agenda read last, and kept while it is open.
    static AGENDA: std::cell::Cell<usize> = const { std::cell::Cell::new(1) };
}

/// Room kept free under a panel, above the bottom of the screen (where the dock may be).
pub const SCREEN_ROOM: f32 = 24.0;
/// The notification centre is never shorter than this under the calendar: below, both scroll
/// together in the panel.
pub const CENTER_MIN: f32 = 120.0;

/// Tells the panels the logical height of the screen (`None`: unknown, the board's sizes).
pub fn reserve_screen(height: Option<f32>) {
    SCREEN_HEIGHT.with(|cell| cell.set(height));
}

/// Tells the panel of the clock whether to keep room for « En cours de lecture ».
pub fn reserve_media(on: bool) {
    MEDIA.with(|cell| cell.set(on));
}

/// Tells the panel of the clock how many lines the agenda takes, from 1 to `AGENDA_LINES`.
pub fn reserve_agenda(lines: usize) {
    AGENDA.with(|cell| cell.set(lines.clamp(1, panels::AGENDA_LINES)));
}

/// The lines the agenda keeps.
pub fn agenda_lines() -> usize {
    AGENDA.with(std::cell::Cell::get)
}

/// The height of the calendar's glass: the board's, and a line more for each line of the
/// agenda past its first.
pub fn calendar_height() -> f32 {
    panels::CALENDAR_HEIGHT + agenda_lines().saturating_sub(1) as f32 * panels::AGENDA_LINE
}

/// The room « En cours de lecture » takes in the panel of the clock: its glass and the gap
/// above it, when the panel keeps room for it.
pub fn media_room() -> f32 {
    if MEDIA.with(std::cell::Cell::get) {
        panels::MEDIA_HEIGHT + panels::PANEL_GAP
    } else {
        0.0
    }
}

/// The height of the notification centre, and of everything, in the panel of the clock with or
/// without the card (`card`), within the panel's content: the centre takes the room the card
/// leaves (more when it left after the panel opened, less when it came), `CENTER_MIN` at least;
/// beyond, everything scrolls.
pub fn calendar_heights(card: bool) -> (f32, f32) {
    let (_, content) = Panel::Calendar.content_size();
    let above = calendar_height()
        + panels::PANEL_GAP
        + if card {
            panels::MEDIA_HEIGHT + panels::PANEL_GAP
        } else {
            0.0
        };
    let center = (content - above).max(CENTER_MIN);
    (center, above + center)
}

/// The height a panel may take under the bar, down to `SCREEN_ROOM` above the bottom of the
/// screen; unbounded when the screen is unknown.
pub fn available() -> f32 {
    let top = metrics::TOP_BAR_MARGIN_TOP + metrics::TOP_BAR_HEIGHT + panels::BELOW_BAR;
    SCREEN_HEIGHT
        .with(std::cell::Cell::get)
        .map_or(f32::INFINITY, |screen| {
            // A screen too small for anything still gets a panel it can scroll.
            (screen - top - SCREEN_ROOM).max(CENTER_MIN)
        })
}

/// The height of the notification centre under the calendar: the board's, else what the
/// screen leaves, `CENTER_MIN` at least.
pub fn center_height() -> f32 {
    let left = available() - calendar_height() - panels::PANEL_GAP - media_room();
    left.clamp(CENTER_MIN, panels::CENTER_HEIGHT)
}

impl Panel {
    /// Size of the panel itself, without the room for its shadow: its content's, within the
    /// height the screen leaves it (`available`). What does not fit scrolls.
    pub fn size(self) -> (f32, f32) {
        let (width, height) = self.content_size();
        (width, height.min(available()))
    }

    /// Size of the panel's content, as the board lays it out, the notification centre at
    /// `center_height`.
    pub fn content_size(self) -> (f32, f32) {
        match self {
            Self::Control => (panels::QUICK_WIDTH, panels::CONTROL_HEIGHT),
            Self::Calendar => (
                panels::CENTER_WIDTH,
                calendar_height() + panels::PANEL_GAP + media_room() + center_height(),
            ),
        }
    }
}

/// The room a panel takes in its surface. `shared`: on the GPU, where the room around the
/// panels is transparent, both panels share one surface the size of both, so that one turns
/// into the other without a popup closing and another opening (UI-01). In software the room
/// around a panel is black: each has a surface of its own size.
pub fn room(panel: Panel, shared: bool) -> (f32, f32) {
    if !shared {
        return panel.size();
    }
    let (control, calendar) = (Panel::Control.size(), Panel::Calendar.size());
    (control.0.max(calendar.0), control.1.max(calendar.1))
}

/// Room around the panel in its surface. In software, only the gap below the bar: the surface
/// is opaque and holds no shadow (ADR 0018). On the GPU, the panel shadow of the board, cut on
/// the right where the screen ends.
pub fn margins(gpu: bool) -> Padding {
    if !gpu {
        return Padding {
            top: panels::BELOW_BAR,
            ..Padding::ZERO
        };
    }
    let shadow = Elevation::Panel.margins();
    Padding {
        right: shadow.right.min(metrics::TOP_BAR_MARGIN_SIDE),
        ..shadow
    }
}

/// Size of the panel surface, `margins` included.
pub fn surface_size(panel: Panel, margins: Padding, shared: bool) -> (u32, u32) {
    let (width, height) = room(panel, shared);
    (
        (width + margins.left + margins.right).ceil() as u32,
        (height + margins.top + margins.bottom).ceil() as u32,
    )
}

/// Anchor rectangle of the panel surface in the bar surface (x, y, width, height), for a bar
/// `bar_width` wide whose side margins are `margin_side`. The panel ends where the floating bar
/// ends, 12 from the right edge of the screen, and starts `BELOW_BAR` under it. As for the
/// menu, the shadow starts above the bar surface, where xdg_positioner forbids an anchor
/// rectangle: the rectangle ends at the centre of the top edge of the surface, which grows
/// down from there, centred (anchor and gravity `Bottom`).
pub fn anchor_rect(
    panel: Panel,
    margins: Padding,
    bar_width: f32,
    margin_side: f32,
    shared: bool,
) -> (i32, i32, u32, u32) {
    let (width, _) = surface_size(panel, margins, shared);
    let (panel_width, _) = room(panel, shared);
    let right = bar_width - (metrics::TOP_BAR_MARGIN_SIDE - margin_side).max(0.0);
    let left = right - panel_width - margins.left;
    let top = metrics::TOP_BAR_HEIGHT + panels::BELOW_BAR - margins.top;
    let centre = left.round() as i32 + (width / 2) as i32;
    (centre - 1, 0, 2, top.max(1.0) as u32)
}

/// The panel itself in its surface (x, y, width, height): the input region of the popup. The
/// panel sits at the top right of its room.
pub fn input_rect(panel: Panel, margins: Padding, shared: bool) -> (i32, i32, i32, i32) {
    let (width, height) = panel.size();
    let (room_width, _) = room(panel, shared);
    (
        (margins.left + room_width - width) as i32,
        margins.top as i32,
        width.ceil() as i32,
        height.ceil() as i32,
    )
}

/// One panel: `content` on the glass, `width` by `height`, over its shadow (on the GPU).
pub fn glass<'a>(
    content: impl Into<Element<'a, Message>>,
    width: f32,
    height: f32,
) -> Element<'a, Message> {
    let glass = container(content)
        .width(width)
        .height(height)
        .padding(panels::PADDING + metrics::BORDER_WIDTH)
        .style(panels::panel);
    opaque(surface::shadowed(glass, panels::RADIUS, Elevation::Panel))
}

/// A panel at the top right of its room `(width, height)`.
pub fn place<'a>(panel: Element<'a, Message>, (width, height): (f32, f32)) -> Element<'a, Message> {
    container(panel).align_right(width).height(height).into()
}

/// The panel in its surface, and a click on the room around it closing it, for a compositor
/// that would ignore the input region.
pub fn frame<'a>(panel: Element<'a, Message>, margins: Padding) -> Element<'a, Message> {
    let room = container(panel).padding(margins);
    mouse_area(room).on_press(Message::ClosePanel).into()
}

/// What the notification centre shows.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub enum History {
    /// Not read yet.
    #[default]
    Loading,
    Ready(Vec<Group>),
    /// The daemon does not answer.
    Unavailable,
}

/// The notification centre of the Panels board: its title and « Tout effacer », then a card per
/// application, newest first.
pub fn center<'a>(
    history: &'a History,
    shown: &'a history::Shown,
    options: Option<u32>,
    expanded: &std::collections::HashSet<String>,
) -> Element<'a, Message> {
    let empty = !matches!(history, History::Ready(groups) if !groups.is_empty());
    // A card cleared folds, one that comes opens its place (lot UX-12b).
    let now = sherlock_ui::animated::clock();
    let cards: Vec<Element<'a, Message>> = match history {
        History::Ready(groups) => shown
            .cards
            .drawn(groups.iter().map(|g| (&g.app, g)), now)
            .iter()
            .map(|row| {
                let group = row.value;
                let open = expanded.contains(&group.app);
                let lines = shown.entries.get(&group.app);
                rows::slot(row, card(group, lines, now, options, open))
            })
            .collect(),
        _ => Vec::new(),
    };
    let title = text(words::NOTIFICATIONS.get())
        .font(typography::title())
        .size(panels::title_size());
    let clear = panels::clear_button(
        words::CLEAR_ALL.get(),
        (!empty).then_some(Message::ClearHistory),
    );
    let header = row![title, space::horizontal(), clear]
        .align_y(Alignment::Center)
        .padding(Padding {
            left: 2.0,
            right: 2.0,
            bottom: 2.0,
            top: 0.0,
        });
    let body: Element<'_, Message> = match history {
        History::Ready(_) if !cards.is_empty() => {
            scroll(Column::with_children(cards).spacing(panels::CENTER_GAP))
                .height(Length::Fill)
                .into()
        }
        History::Unavailable => notice(words::CENTER_UNAVAILABLE.get()),
        History::Loading => space().height(Length::Fill).into(),
        History::Ready(_) => notice(words::NO_NOTIFICATION.get()),
    };
    column![header, body]
        .spacing(panels::CENTER_GAP)
        .width(Length::Fill)
        .height(Length::Fill)
        .into()
}

/// A short line in the middle of an empty panel.
fn notice(line: &str) -> Element<'_, Message> {
    let line = ui::body(line)
        .style(panels::secondary_text)
        .align_x(Alignment::Center);
    container(line).center(Length::Fill).into()
}

/// The card of an application: its icon (or initial) and name and « × » that clears them all, then its newest
/// notifications, all of them once `open` (« N autres notifications », D-23d).
fn card<'a>(
    group: &'a Group,
    lines: Option<&'a Rows<u32, Entry>>,
    now: Duration,
    options: Option<u32>,
    open: bool,
) -> Element<'a, Message> {
    let initial: String = group
        .app
        .chars()
        .next()
        .map(|c| c.to_uppercase().collect())
        .unwrap_or_default();
    // The icon of the application the daemon found (lot Q-292), else its initial.
    let tile: Element<'_, Message> = match &group.icon {
        Some(icon) => svg(icon.clone())
            .width(panels::TILE)
            .height(panels::TILE)
            .into(),
        None => container(
            text(initial)
                .font(typography::ui_semibold())
                .size(panels::TILE_LETTER_SIZE),
        )
        .center(panels::TILE)
        .style(panels::tile)
        .into(),
    };
    let small = |s: &str| -> Element<'a, Message> {
        text(s.to_owned())
            .font(typography::ui())
            .size(typography::small_size())
            .style(panels::secondary_text)
            .into()
    };
    let single = group.entries.len() == 1;
    let app = ui::ellipsis(group.app.as_str())
        .size(typography::small_size())
        .style(panels::secondary_text)
        .width(Length::Fill);
    let mut header = row![tile, app]
        .spacing(panels::HEADER_GAP)
        .align_y(Alignment::Center);
    if let (true, Some(first)) = (single, group.entries.first()) {
        header = header.push(small(&first.when));
    }
    let ids: Vec<u32> = group.entries.iter().map(|e| e.id).collect();
    header = header.push(sherlock_ui::notifications::close_button(
        Message::RemoveNotifications(ids),
    ));
    let mut items = vec![header.into()];
    let shown = if open {
        group.entries.len()
    } else {
        panels::GROUP_MAX
    };
    let list = group.entries.iter().take(shown).map(|e| (&e.id, e));
    let line = |entry: &'a Entry| notification(entry, !single, options == Some(entry.id));
    match lines {
        // A notification cleared folds where it was (lot UX-12b).
        Some(lines) => items.extend(
            lines
                .drawn(list, now)
                .iter()
                .map(|row| rows::slot(row, line(row.value))),
        ),
        // A card that leaves, as it was.
        None => items.extend(list.map(|(_, entry)| line(entry))),
    }
    let hidden = group.entries.len().saturating_sub(panels::GROUP_MAX);
    if hidden > 0 {
        let label = if open {
            sherlock_ui::notifications::text::SHOW_LESS.get().to_owned()
        } else {
            words::more(hidden)
        };
        items.push(link(label, Message::ExpandGroup(group.app.clone(), !open)));
    }
    container(Column::with_children(items).spacing(panels::CARD_GAP))
        .width(Length::Fill)
        .padding(panels::CARD_PADDING)
        .style(panels::card)
        .into()
}

/// A line of small secondary text that does something when clicked.
fn link<'a>(label: String, message: Message) -> Element<'a, Message> {
    let label = text(label)
        .font(typography::ui())
        .size(typography::small_size());
    ui::text_link(label, message)
}

/// One notification of a card: title, body, and its buttons while it is open. `timed`: its
/// time on the right of its title, when the card holds several.
fn notification(entry: &Entry, timed: bool, options: bool) -> Element<'_, Message> {
    // A long title ends with « … »; the body below wraps.
    let title = ui::ellipsis(entry.summary.as_str())
        .font(typography::ui_semibold())
        .width(Length::Fill);
    let mut head = row![title.width(Length::Fill)]
        .spacing(panels::HEADER_GAP)
        .align_y(Alignment::Center);
    if timed {
        let when = text(entry.when.as_str())
            .font(typography::ui())
            .size(typography::small_size())
            .style(panels::secondary_text);
        head = head
            .push(when)
            .push(sherlock_ui::notifications::close_button(
                Message::RemoveNotifications(vec![entry.id]),
            ));
    }
    let mut lines: Vec<Element<'_, Message>> = vec![head.into()];
    if !entry.body.is_empty() {
        lines.push(
            ui::body(entry.body.as_str())
                .wrapping(text::Wrapping::WordOrGlyph)
                .style(panels::secondary_text)
                .into(),
        );
    }
    // Their row shares the width, « Options » beyond three, as in a bubble (D-23c).
    let actions: Vec<(&str, Message)> = entry
        .actions
        .iter()
        .filter(|(key, _)| entry.open && key != "default")
        .map(|(key, label)| (label.as_str(), Message::InvokeAction(entry.id, key.clone())))
        .collect();
    if !actions.is_empty() {
        let toggle = Message::NotificationOptions(entry.id);
        let actions = sherlock_ui::notifications::action_row(actions, options, toggle);
        lines.push(
            container(actions)
                .padding(Padding {
                    top: 2.0,
                    ..Padding::ZERO
                })
                .into(),
        );
    }
    // A click on it runs its default action, as on a bubble, and clears it (D-23d); « × » on
    // the right of its title clears it alone.
    let body = Column::with_children(lines).spacing(panels::CARD_GAP);
    let area = mouse_area(body)
        .on_press(Message::OpenNotification(entry.id))
        .interaction(iced::mouse::Interaction::Pointer);
    // It sinks under a press, its veil with it (lot UX-32c).
    ui::pressable_area(area, sherlock_ui::metrics::MENU_ITEM_RADIUS)
}

/// The calendar: the month shown and its arrows, the weekday heads, six weeks with today
/// marked, then the agenda (lot IC-11) in the lines kept for it.
pub fn calendar(month: Month, today: Option<Date>, agenda: &Agenda) -> Element<'static, Message> {
    let title = text(words::month_title(month.month, month.year))
        .font(typography::title())
        .size(panels::title_size());
    let previous = ui::icon_button(
        Icon::Back,
        words::PREVIOUS_MONTH.get(),
        Some(Message::ShowMonth(month.previous())),
    );
    let next = ui::icon_button(
        Icon::Chevron,
        words::NEXT_MONTH.get(),
        Some(Message::ShowMonth(month.next())),
    );
    let head = row![title, space::horizontal(), previous, next]
        .spacing(metrics::GAP_TIGHT)
        .align_y(Alignment::Center)
        .height(panels::MONTH_ROW);
    let weekdays = row(words::WEEKDAYS.iter().map(|day| {
        let day = text(*day)
            .font(typography::ui_medium())
            .size(typography::small_size())
            .style(panels::weekday_text);
        container(day)
            .center_x(panels::DAY_CELL)
            .center_y(panels::WEEKDAY_ROW)
            .into()
    }));
    let cells = month.grid(panels::WEEKS);
    let weeks = cells.chunks(7).map(|week| {
        row(week.iter().map(|cell| {
            let label = text(cell.date.day.to_string())
                .font(typography::ui())
                .size(typography::ui_size());
            let day: Element<'static, Message> = if Some(cell.date) == today {
                container(label.font(typography::ui_semibold()))
                    .center(panels::DAY_MARK)
                    .style(panels::today)
                    .into()
            } else {
                label.style(panels::day_text(cell.in_month)).into()
            };
            container(day).center(panels::DAY_CELL).into()
        }))
        .into()
    });
    let lines = agenda_lines();
    let agenda = column![
        ui::section_label(words::AGENDA.get()),
        agenda_view(&agenda.within(lines)),
    ]
    .spacing(metrics::GAP_TIGHT * 2.0)
    .padding(Padding {
        top: metrics::GAP_INLINE,
        ..Padding::ZERO
    })
    .width(Length::Fill)
    .height(panels::AGENDA_HEIGHT + lines.saturating_sub(1) as f32 * panels::AGENDA_LINE);
    column![
        head,
        space().height(panels::CALENDAR_GAP),
        weekdays,
        Column::with_children(weeks),
        space().height(metrics::GAP_SECTION),
        ui::divider(),
        agenda,
    ]
    .width(Length::Fill)
    .align_x(Alignment::Center)
    .into()
}

/// The agenda's lines, each `AGENDA_LINE` high: the days' names, their events after a bar of
/// their calendar's colour with their times on the right; or « Calendriers ».
fn agenda_view(agenda: &Agenda) -> Element<'static, Message> {
    let line = |content: Element<'static, Message>| -> Element<'static, Message> {
        container(content)
            .height(panels::AGENDA_LINE)
            .align_y(Alignment::Center)
            .width(Length::Fill)
            .into()
    };
    let small = |s: String| {
        text(s)
            .font(typography::ui())
            .size(typography::small_size())
            .style(panels::secondary_text)
    };
    let days = match agenda {
        Agenda::Setup => {
            let link = ui::text_link(
                text(words::AGENDA_CALENDARS.get())
                    .font(typography::ui())
                    .size(typography::small_size()),
                Message::Quick(crate::quick::Message::OpenSettings(Some("apple"))),
            );
            return line(
                row![
                    small(words::AGENDA_SETUP.get().to_owned()),
                    space::horizontal(),
                    link
                ]
                .align_y(Alignment::Center)
                .into(),
            );
        }
        Agenda::Days(days) => days,
    };
    if days.iter().all(|d| d.items.is_empty()) {
        return line(small(words::AGENDA_NOTHING.get().to_owned()).into());
    }
    let mut lines: Vec<Element<'static, Message>> = Vec::new();
    for (i, day) in days.iter().enumerate() {
        lines.push(line(
            text(day.label.clone())
                .font(typography::ui_semibold())
                .size(typography::small_size())
                .style(panels::secondary_text)
                .into(),
        ));
        if i == 0 && day.items.is_empty() {
            lines.push(line(
                small(words::AGENDA_NOTHING_TODAY.get().to_owned()).into(),
            ));
        }
        for item in &day.items {
            let tint = item.color;
            let bar = container(space().width(3.0).height(14.0)).style(move |_| container::Style {
                background: tint.map(iced::Background::from),
                border: iced::Border::default().rounded(1.5),
                ..container::Style::default()
            });
            let title = ui::ellipsis(item.title.clone())
                .size(typography::small_size())
                .width(Length::Fill);
            lines.push(line(
                row![bar, title, small(item.when.clone())]
                    .spacing(metrics::GAP_TIGHT * 2.0)
                    .align_y(Alignment::Center)
                    .into(),
            ));
        }
    }
    Column::with_children(lines).width(Length::Fill).into()
}

/// The date of today from the bar's clock, for the calendar.
pub fn today(clock: Option<&crate::source::clock::LocalTime>) -> Option<Date> {
    clock.map(|c| Date {
        year: c.year,
        month: c.month,
        day: c.day,
    })
}

/// When a notification came, as the centre shows it: its time on the day of `today`, its
/// short date before.
pub fn when(received: i64, today: Option<Date>) -> String {
    let Ok(tm) = appearance_config::local(received) else {
        return String::new();
    };
    let field = |v: i32| u8::try_from(v).unwrap_or_default();
    let date = Date {
        year: tm.tm_year + 1900,
        month: field(tm.tm_mon + 1),
        day: field(tm.tm_mday),
    };
    if Some(date) == today {
        strings::clock(field(tm.tm_hour), field(tm.tm_min))
    } else {
        let weekday = if tm.tm_wday == 0 {
            7
        } else {
            field(tm.tm_wday)
        };
        strings::short_date(weekday, date.day, date.month).unwrap_or_default()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Where the panel lands on the screen, from its surface and its margins, under a bar
    /// floating on the reference screen.
    fn on_screen(panel: Panel, margins: Padding, shared: bool) -> (f32, f32) {
        let side = metrics::TOP_BAR_MARGIN_SIDE;
        let bar_width = metrics::REFERENCE_SCREEN.0 - 2.0 * side;
        let (width, _) = surface_size(panel, margins, shared);
        let (x, _, w, top) = anchor_rect(panel, margins, bar_width, side, shared);
        assert_eq!(w, 2);
        assert_eq!(width % 2, 0, "an odd width cannot be centred exactly");
        let surface_left = side + (x + 1) as f32 - (width / 2) as f32;
        let surface_top = metrics::TOP_BAR_MARGIN_TOP + top as f32;
        let (ix, iy, _, _) = input_rect(panel, margins, shared);
        (surface_left + ix as f32, surface_top + iy as f32)
    }

    /// Every reference screen, as logical heights: 1280 × 720, 1366 × 768 at 1.25,
    /// 1920 × 1080 at 1.5, 1280 × 800 at 1.5, 4K at 2 and at 1.
    const SCREENS: [f32; 6] = [720.0, 614.4, 720.0, 533.3, 1080.0, 2160.0];

    #[test]
    fn the_panels_fit_in_every_screen_and_scroll_what_does_not() {
        let top = metrics::TOP_BAR_MARGIN_TOP + metrics::TOP_BAR_HEIGHT + panels::BELOW_BAR;
        {
            // Unknown screen: the board's sizes.
            reserve_screen(None);
            for panel in [Panel::Control, Panel::Calendar] {
                assert_eq!(panel.size(), panel.content_size());
            }
            assert_eq!(center_height(), panels::CENTER_HEIGHT);
            for screen in SCREENS {
                reserve_screen(Some(screen));
                for panel in [Panel::Control, Panel::Calendar] {
                    let (_, height) = panel.size();
                    assert!(
                        top + height + SCREEN_ROOM <= screen + 0.01,
                        "{panel:?} on {screen}: {height}"
                    );
                    // What is cut scrolls; nothing is cut on a screen tall enough.
                    let (_, full) = panel.content_size();
                    if screen >= 1080.0 {
                        assert_eq!(height, full, "{panel:?} on {screen}");
                    }
                }
                let center = center_height();
                assert!((CENTER_MIN..=panels::CENTER_HEIGHT).contains(&center));
            }
        }
        // On 1366 × 768 at 1.25, the centre gives up some height but the calendar stays whole
        // above it, without scrolling.
        reserve_screen(Some(614.4));
        let (_, height) = Panel::Calendar.size();
        assert_eq!(height, Panel::Calendar.content_size().1);
        assert!(center_height() < panels::CENTER_HEIGHT);
        reserve_screen(None);
    }

    #[test]
    fn the_media_card_takes_its_room_from_the_screen_then_from_the_centre() {
        let top = metrics::TOP_BAR_MARGIN_TOP + metrics::TOP_BAR_HEIGHT + panels::BELOW_BAR;
        reserve_media(true);
        // On the 1440 × 900 reference screen everything fits, the centre whole.
        reserve_screen(Some(900.0));
        let (_, height) = Panel::Calendar.size();
        assert_eq!(height, Panel::Calendar.content_size().1);
        assert!(top + height + SCREEN_ROOM <= 900.0);
        assert_eq!(center_height(), panels::CENTER_HEIGHT);
        assert_eq!(calendar_heights(true), (panels::CENTER_HEIGHT, height));
        // The player quits while the panel is open: the centre takes its room.
        let (center, all) = calendar_heights(false);
        assert_eq!(all, height);
        assert_eq!(
            center,
            panels::CENTER_HEIGHT + panels::MEDIA_HEIGHT + panels::PANEL_GAP
        );
        // On every screen, the panel within it.
        for screen in SCREENS {
            reserve_screen(Some(screen));
            let (_, height) = Panel::Calendar.size();
            assert!(top + height + SCREEN_ROOM <= screen + 0.01, "{screen}");
        }
        // A player came after the panel opened without room for it: the centre gives it room.
        reserve_media(false);
        reserve_screen(None);
        let (center, all) = calendar_heights(true);
        assert_eq!(all, Panel::Calendar.content_size().1);
        assert_eq!(
            center,
            panels::CENTER_HEIGHT - panels::MEDIA_HEIGHT - panels::PANEL_GAP
        );
        assert!(center >= CENTER_MIN);
    }

    #[test]
    fn the_panels_land_where_the_board_puts_them_with_or_without_their_shadow() {
        let right = metrics::REFERENCE_SCREEN.0 - metrics::TOP_BAR_MARGIN_SIDE;
        for gpu in [false, true] {
            let margins = margins(gpu);
            for panel in [Panel::Control, Panel::Calendar] {
                let (left, top) = on_screen(panel, margins, gpu);
                assert_eq!(left + panel.size().0, right, "{panel:?}, gpu: {gpu}");
                assert_eq!(top, 54.0, "{panel:?}, gpu: {gpu}");
                let (x, y, _, height) = anchor_rect(panel, margins, right - 12.0, 12.0, gpu);
                assert!(x >= 0 && y >= 0 && height >= 1);
                assert!(height as f32 <= metrics::TOP_BAR_HEIGHT);
                // The input region is the panel alone.
                let (_, iy, iw, ih) = input_rect(panel, margins, gpu);
                assert_eq!(iy, margins.top as i32);
                assert_eq!(
                    (iw, ih),
                    (panel.size().0 as i32, panel.size().1.ceil() as i32)
                );
            }
            // On the GPU both panels share a surface: the same size, the same place.
            if gpu {
                let control = surface_size(Panel::Control, margins, true);
                assert_eq!(control, surface_size(Panel::Calendar, margins, true));
                let rect = |p| anchor_rect(p, margins, right - 12.0, 12.0, true);
                assert_eq!(rect(Panel::Control), rect(Panel::Calendar));
            }
        }
        // The board's quick settings at 1092.
        assert_eq!(on_screen(Panel::Control, margins(false), false).0, 1092.0);
    }

    #[test]
    fn under_an_attached_bar_the_panel_keeps_its_distance_to_the_edge() {
        let screen = metrics::REFERENCE_SCREEN.0;
        let margins = margins(false);
        let (x, _, _, _) = anchor_rect(Panel::Calendar, margins, screen, 0.0, false);
        let (width, _) = surface_size(Panel::Calendar, margins, false);
        let left = (x + 1) as f32 - (width / 2) as f32;
        assert_eq!(left + Panel::Calendar.size().0, screen - 12.0);
    }

    #[test]
    fn the_time_of_a_notification_of_today_and_of_another_day() {
        // 2026-11-24 20:44 UTC: the local date is read from the clock of the machine.
        let received = 1_795_553_040;
        let Ok(tm) = appearance_config::local(received) else {
            panic!("local time");
        };
        let today = Date {
            year: tm.tm_year + 1900,
            month: (tm.tm_mon + 1) as u8,
            day: tm.tm_mday as u8,
        };
        assert_eq!(
            when(received, Some(today)),
            strings::clock(tm.tm_hour as u8, tm.tm_min as u8)
        );
        let other = Date { day: 1, ..today };
        assert!(when(received, Some(other)).contains("nov."));
    }
}
