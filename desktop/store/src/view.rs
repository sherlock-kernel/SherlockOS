//! The window (lot ST-04), after the boards `Labo.dc.html` and `Reglages.dc.html`: its title
//! bar; on the left the search field over the sections (« Découvrir », the categories,
//! « Installées », « Mises à jour »); on the right the page under its title, a grid of cards.

use app_catalog::Source;
use iced::widget::{
    Column, Row, Space, button, column, container, image, mouse_area, row, space, svg, text,
};
use iced::{Alignment, Element, Length, Padding};
use sherlock_ui::animated::reveal;
use sherlock_ui::app_icon::AppIcon;
use sherlock_ui::categories::Category;
use sherlock_ui::component as ui;
use sherlock_ui::focus::{self, Focusable};
use sherlock_ui::icon::Icon;
use sherlock_ui::scroll::scroll;
use sherlock_ui::store::{self as look, text as t};
use sherlock_ui::{color, metrics, theme, typography};

use crate::app::{App, Message, Section, WindowAction};
use crate::shelf::{Entry, Scope, Shelf};

mod act;
mod discover;
mod pages;
mod sheet;
pub use act::problem_words;
pub use sheet::source_words;

/// The search field's id.
pub const SEARCH: &str = "search";

impl Section {
    pub fn label(self) -> &'static str {
        match self {
            Self::Discover => t::DISCOVER.get(),
            Self::Category(category) => category.label(),
            Self::Installed => t::INSTALLED.get(),
            Self::Updates => t::UPDATES.get(),
        }
    }

    fn icon(self) -> Icon {
        match self {
            Self::Discover => Icon::Star,
            Self::Category(category) => category_icon(category),
            Self::Installed => Icon::Download,
            Self::Updates => Icon::Update,
        }
    }
}

/// The glyph of a category, in the column and on its tile.
pub fn category_icon(category: Category) -> Icon {
    match category {
        Category::Productivity => Icon::Document,
        Category::Creativity => Icon::Image,
        Category::Development => Icon::Cube,
        Category::Internet => Icon::Globe,
        Category::Multimedia => Icon::Music,
        Category::Games => Icon::Gamepad,
        Category::Utilities => Icon::Grid,
        Category::System => Icon::Gauge,
        Category::All | Category::Other => Icon::Package,
    }
}

impl App {
    /// The window of the Wayland daemon: there is only one.
    pub fn view_window(&self, _window: iced::window::Id) -> Element<'_, Message> {
        self.view()
    }

    pub fn view(&self) -> Element<'_, Message> {
        let rule = container(Space::new())
            .width(metrics::BORDER_WIDTH)
            .height(Length::Fill)
            .style(look::divider);
        let body = row![self.sidebar(), rule, self.page()].height(Length::Fill);
        container(column![self.title_bar(), body])
            .width(Length::Fill)
            .height(Length::Fill)
            .style(theme::window)
            .into()
    }

    fn title_bar(&self) -> Element<'_, Message> {
        let icon = AppIcon::Supplies.at(metrics::APP_BADGE, 1.0);
        let badge = svg(svg::Handle::from_memory(icon.as_bytes()))
            .width(metrics::APP_BADGE)
            .height(metrics::APP_BADGE);
        let controls = ui::window_controls(
            [t::MINIMIZE.get(), t::MAXIMIZE.get(), t::CLOSE.get()],
            [
                Message::Window(WindowAction::Minimize),
                Message::Window(WindowAction::Maximize),
                Message::Window(WindowAction::Close),
            ],
        );
        let line = row![
            badge,
            ui::body(t::APP_NAME.get()).font(typography::ui_semibold()),
            ui::ellipsis(t::TAGLINE.get()).color(color::palette().text_tertiary),
            space::horizontal(),
            controls,
        ]
        .spacing(metrics::GAP_ICON)
        .align_y(Alignment::Center);
        let (left, right) = metrics::TITLE_BAR_PADDING;
        let bar = container(line)
            .width(Length::Fill)
            .height(metrics::TITLE_BAR_HEIGHT)
            .padding(Padding {
                left,
                right,
                ..Padding::ZERO
            })
            .align_y(Alignment::Center)
            .style(theme::title_bar);
        mouse_area(bar)
            .on_press(Message::Window(WindowAction::Drag))
            .on_double_click(Message::Window(WindowAction::Maximize))
            .into()
    }

    /// The search field, then the sections; the categories once the catalog is there, those
    /// that hold an application only, each with its count.
    fn sidebar(&self) -> Element<'_, Message> {
        let (vertical, horizontal) = look::SIDEBAR_PADDING;
        let search = ui::search_field(
            t::SEARCH.get(),
            &self.query,
            Some(Message::Search),
            SEARCH,
            look::SIDEBAR_WIDTH - 2.0 * horizontal,
        );
        let mut nav = Column::new().spacing(metrics::GAP_TIGHT);
        nav = nav.push(self.nav(Section::Discover, None));
        if let Some(shelf) = &self.shelf {
            let held: Vec<(Category, usize)> = Category::STORE
                .into_iter()
                .map(|c| (c, shelf.count(Scope::Category(c))))
                .filter(|(_, count)| *count > 0)
                .collect();
            if !held.is_empty() {
                nav = nav.push(ui::nav_section(t::CATEGORIES.get()));
            }
            for (category, count) in held {
                nav = nav.push(self.nav(Section::Category(category), Some(count)));
            }
        }
        // « Installées » and « Mises à jour » stay at the foot of the column, whatever its
        // height: the categories scroll above them.
        let installed = self.shelf.as_ref().map(|s| s.count(Scope::Installed));
        let waiting = self.updates.as_ref().map(|u| {
            let system = match u.system.outcome {
                Some(crate::updates::Outcome::Available) => u.system.available as usize,
                _ => 0,
            };
            system + u.flathub.as_ref().map_or(0, Vec::len)
        });
        let foot = column![
            self.nav(Section::Installed, installed),
            self.nav(Section::Updates, waiting.filter(|n| *n > 0)),
        ]
        .spacing(metrics::GAP_TIGHT);
        let column = column![search, container(scroll(nav)).height(Length::Fill), foot]
            .spacing(look::SEARCH_GAP);
        container(column)
            .width(look::SIDEBAR_WIDTH)
            .height(Length::Fill)
            .padding([vertical, horizontal])
            .style(theme::sidebar)
            .into()
    }

    fn nav(&self, section: Section, count: Option<usize>) -> Element<'_, Message> {
        // The section stays marked while a search shows its results over every application.
        let active = self.section == section && !self.searching();
        ui::nav_item(
            section.icon(),
            section.label(),
            count.map(|c| c.to_string()),
            active,
            Some(Message::Open(section)),
        )
        .into()
    }

    /// The page: its title and line, then what it holds; or the sheet open over it.
    fn page(&self) -> Element<'_, Message> {
        let (vertical, horizontal) = look::PAGE_PADDING;
        // What takes the place of a page arrives as a page (lot UX-02): the sheet too.
        let pose = self.page_pose();
        if let Some((entry, sheet)) = self.sheet_app() {
            return container(reveal(self.sheet(entry, sheet)).pose(pose))
                .width(Length::Fill)
                .height(Length::Fill)
                .padding([vertical, horizontal])
                .into();
        }
        let (title, line, content): (String, String, Element<'_, Message>) = match &self.shelf {
            None => (
                self.section.label().to_owned(),
                String::new(),
                ui::busy_line(t::LOADING.get()),
            ),
            Some(shelf) if shelf.is_empty() => (
                self.section.label().to_owned(),
                String::new(),
                notice(t::EMPTY.get(), t::EMPTY_LINE.get(), None),
            ),
            Some(shelf) if self.searching() => (
                t::results(self.query.trim()),
                t::count(self.results.len()),
                self.cards_or(shelf, t::no_result(self.query.trim())),
            ),
            Some(shelf) => match self.section {
                Section::Discover => (
                    t::DISCOVER.get().to_owned(),
                    t::DISCOVER_LINE.get().to_owned(),
                    self.discover(shelf),
                ),
                Section::Category(category) => (
                    category.label().to_owned(),
                    t::count(self.results.len()),
                    self.cards_or(shelf, String::new()),
                ),
                Section::Installed => (
                    t::INSTALLED.get().to_owned(),
                    t::INSTALLED_LINE.get().to_owned(),
                    self.installed_page(shelf),
                ),
                Section::Updates => (
                    t::UPDATES.get().to_owned(),
                    t::UPDATES_LINE.get().to_owned(),
                    self.updates_page(shelf),
                ),
            },
        };
        let mut texts = column![ui::title(title)].spacing(metrics::GAP_TIGHT);
        if !line.is_empty() {
            texts = texts.push(ui::description(line));
        }
        container(reveal(column![texts, content].spacing(look::PAGE_GAP)).pose(pose))
            .width(Length::Fill)
            .height(Length::Fill)
            .padding([vertical, horizontal])
            .into()
    }

    /// « Découvrir »: a tile per category that holds an application. The modules and the
    /// project's choices come above them with lot ST-06.
    /// The cards of the page, « Afficher plus » under them while some are left; `nothing` when
    /// it lists none.
    fn cards_or<'a>(&'a self, shelf: &'a Shelf, nothing: String) -> Element<'a, Message> {
        if self.results.is_empty() {
            return ui::description(nothing).into();
        }
        grid(look::CARD_MIN_WIDTH, move |columns| {
            let entries: Vec<&Entry> = self
                .cards()
                .iter()
                .filter_map(|&index| shelf.get(index))
                .collect();
            let mut cards = placed(entries, columns, |entry, place| self.card(entry, place));
            if self.results.len() > self.shown {
                cards.push(
                    container(ui::secondary_button(t::MORE.get(), Some(Message::More)))
                        .height(look::CARD_HEIGHT)
                        .center_y(look::CARD_HEIGHT)
                        .into(),
                );
            }
            cards
        })
    }

    /// An application: its icon, its name, its summary, its sources in words, and
    /// « Installée » when it is. A click opens its sheet.
    fn card(&self, entry: &Entry, place: Place) -> Element<'_, Message> {
        let p = color::palette();
        let picture: Element<'_, Message> = match self.icons.get(entry.id()) {
            Some(Some(handle)) => image(handle.clone())
                .width(look::CARD_ICON)
                .height(look::CARD_ICON)
                .into(),
            _ => initial(entry.name(), look::CARD_ICON),
        };
        let mut foot = row![
            text(sources(entry))
                .size(typography::small_size())
                .color(p.text_tertiary),
            space::horizontal(),
        ]
        .align_y(Alignment::Center);
        if entry.installed() {
            foot = foot.push(
                text(t::INSTALLED_MARK.get())
                    .size(typography::small_size())
                    .color(p.accent_text),
            );
        }
        let texts = column![
            ui::ellipsis(entry.name().to_owned()).font(typography::ui_semibold()),
            ui::ellipsis(entry.summary().to_owned()).color(p.text_secondary),
            space::vertical(),
            foot,
        ]
        .spacing(look::CARD_LINE_GAP)
        .width(Length::Fill);
        let open = Message::OpenSheet(entry.id().to_owned());
        let card = sherlock_ui::component::pressable(
            button(
                row![picture, texts]
                    .spacing(look::CARD_ICON_GAP)
                    .align_y(Alignment::Start),
            )
            .width(Length::Fill)
            .height(look::CARD_HEIGHT)
            .padding(look::CARD_PADDING)
            .style(look::tile)
            .on_press(open.clone()),
            true,
        );
        stop(card, open, look::CARD_RADIUS, Some(place))
    }
}

/// The age of Flathub's catalog in days, when it is older than a week (ADR 0065, « Offline »).
fn flathub_age(shelf: &Shelf) -> Option<u64> {
    let elapsed = shelf.flathub_updated?.elapsed().ok()?;
    (elapsed > crate::app::OLD_AFTER).then_some(elapsed.as_secs() / 86_400)
}

/// What `build` makes, in rows: as many columns as `min_width` lets the page hold,
/// `look::MAX_COLUMNS` at most; the last row keeps the width of the others.
fn grid<'a>(
    min_width: f32,
    build: impl Fn(usize) -> Vec<Element<'a, Message>> + 'a,
) -> Element<'a, Message> {
    iced::widget::responsive(move |size| {
        let columns = columns(size.width, min_width);
        scroll(rows(columns, build(columns))).into()
    })
    .into()
}

/// How many columns `width` holds of items `min_width` wide, `look::MAX_COLUMNS` at most.
fn columns(width: f32, min_width: f32) -> usize {
    let fit = ((width + look::CARD_GAP) / (min_width + look::CARD_GAP)).floor();
    (fit.max(1.0) as usize).min(look::MAX_COLUMNS)
}

/// `items` in rows of `columns`; the last row keeps the width of the others.
fn rows<'a>(columns: usize, items: Vec<Element<'a, Message>>) -> Column<'a, Message> {
    let mut rows = Column::new().spacing(look::CARD_GAP);
    let mut items = items.into_iter().peekable();
    while items.peek().is_some() {
        let mut line = Row::new().spacing(look::CARD_GAP);
        for _ in 0..columns {
            line = line.push(match items.next() {
                Some(item) => container(item).width(Length::FillPortion(1)).into(),
                None => Element::from(space().width(Length::FillPortion(1))),
            });
        }
        rows = rows.push(line);
    }
    rows
}

/// Where an application comes from, in words: « Arch Linux · Flathub ».
fn sources(entry: &Entry) -> String {
    let words: Vec<&str> = entry
        .sources()
        .map(|source| match source {
            Source::SherlockOs => t::SOURCE_SHERLOCKOS.get(),
            Source::Arch { .. } => t::SOURCE_ARCH.get(),
            Source::Flathub => t::SOURCE_FLATHUB.get(),
        })
        .collect();
    words.join(" · ")
}

/// A category on « Découvrir »: its glyph, its name and its count; opens it.
/// The place of a cell in a grid: its index, how many cells, in rows of how many.
pub(super) type Place = (usize, usize, usize);

/// `items` as the cells of a grid in rows of `columns`, each told its place.
pub(super) fn placed<'a, T>(
    items: Vec<T>,
    columns: usize,
    cell: impl Fn(T, Place) -> Element<'a, Message>,
) -> Vec<Element<'a, Message>> {
    let count = items.len();
    items
        .into_iter()
        .enumerate()
        .map(|(index, item)| cell(item, (index, count, columns)))
        .collect()
}

/// `content`, a button drawn by hand, made a stop of Tab that Enter and Space press, with
/// the focus ring (lot UX-09: until then the cards, the tiles and the rows of Supplies took
/// the pointer only). In a grid, the arrows go to the cell they point at.
pub(super) fn stop<'a>(
    content: impl Into<Element<'a, Message>>,
    press: Message,
    radius: f32,
    place: Option<Place>,
) -> Element<'a, Message> {
    let stop = Focusable::new(content, Some(press), radius);
    match place {
        Some((index, count, columns)) => stop
            .on_arrow(move |arrow| {
                focus::grid_step(arrow, index, count, columns)
                    .map(|(direction, steps)| Message::Step(direction, steps))
            })
            .into(),
        None => stop.into(),
    }
}

fn category_tile<'a>(category: Category, count: usize, place: Place) -> Element<'a, Message> {
    let p = color::palette();
    let content = column![
        ui::icon(
            category_icon(category),
            metrics::ICON_SIZE,
            p.text_secondary
        ),
        ui::body(category.label()).font(typography::ui_semibold()),
        ui::description(t::count(count)),
    ]
    .spacing(metrics::GAP_TIGHT);
    let open = Message::Open(Section::Category(category));
    let tile = sherlock_ui::component::pressable(
        button(content)
            .width(Length::Fill)
            .height(look::TILE_HEIGHT)
            .padding(look::CARD_PADDING)
            .style(look::tile)
            .on_press(open.clone()),
        true,
    );
    stop(tile, open, look::CARD_RADIUS, Some(place))
}

/// The initial of an application without an icon, on a tile `side` wide.
fn initial<'a>(name: &str, side: f32) -> Element<'a, Message> {
    let letter: String = name
        .chars()
        .next()
        .map(|c| c.to_uppercase().collect())
        .unwrap_or_default();
    container(
        text(letter)
            .font(typography::ui_semibold())
            .size(side * look::LETTER_RATIO)
            .color(color::palette().text_secondary),
    )
    .center(side)
    .style(look::initial)
    .into()
}

/// A card that says what is, what to do, and the button that does it.
fn notice<'a>(
    title: &'a str,
    line: impl Into<String>,
    action: Option<Element<'a, Message>>,
) -> Element<'a, Message> {
    let mut lines = column![
        ui::body(title).font(typography::ui_semibold()),
        ui::description(line.into()),
    ]
    .spacing(metrics::GAP_TIGHT);
    if let Some(action) = action {
        lines = lines.push(action);
    }
    ui::card(lines.spacing(metrics::GAP_ICON))
        .max_width(look::NOTICE_MAX_WIDTH)
        .width(Length::Fill)
        .into()
}
