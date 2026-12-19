//! The window as the Terminal board draws it: the title bar, the tabs named by their project,
//! the panes, the project's sidebar on the right (recipes and containers), the bar of hints at
//! the bottom. A pane whose shell marks its commands shows them as blocks, its prompt in a
//! card at the bottom with the folder, the branch, the toolchain and the containers; a shell
//! without marks, or a program on the other screen (vim, htop), shows the classic grid.

use iced::widget::{
    Column, Row, Space, button, column, container, mouse_area, pane_grid, responsive, row, space,
    stack, svg, text,
};
use iced::{Alignment, Element, Length, Padding};
use sherlock_ui::component::{self as ui, Trailing};
use sherlock_ui::i18n::Tr;
use sherlock_ui::icon::Icon;
use sherlock_ui::terminal::{self as look, Pill, text as t};
use sherlock_ui::{color, metrics, theme, typography};

use crate::app::{
    App, BlockAction, Entry, Menu, MenuAction, Message, PALETTE_FIELD, PaletteMode, SEARCH_FIELD,
    WindowAction,
};
use crate::arrive::Overlay;
use crate::blocks::Block;
use crate::grid::{self, Highlights};
use crate::help::Help;
use crate::input::Action;
use crate::pane::{GridSize, Inside, Pane, PaneId};
use crate::project::{ServiceState, Toolchain};

/// An icon of the board's own paths (`look::FLASK`, `look::PLUS`).
pub(crate) fn path_icon<'a>(
    path: &str,
    size: f32,
    stroke: f32,
    tint: color::Color,
) -> Element<'a, Message> {
    svg(svg::Handle::from_memory(
        look::icon_svg(path, stroke).into_bytes(),
    ))
    .width(size)
    .height(size)
    .style(move |_, _| svg::Style {
        color: Some(tint.into()),
    })
    .into()
}

/// The width of a pane's cells in `width` of room: the prompt's line, the narrowest, when the
/// pane shows blocks, so that the blocks, the running command and the prompt draw every column
/// the shell is told; the classic grid's otherwise. A program on the other screen keeps the
/// blocks' width: entering and leaving it does not resize.
pub fn cells_width(width: f32, blocks: bool) -> f32 {
    if blocks {
        width - look::BLOCKS_INSET
    } else {
        width - 2.0 * look::GRID_INSET
    }
}

/// A small text of the interface.
fn small<'a>(content: impl text::IntoFragment<'a>, tint: color::Color) -> text::Text<'a> {
    text(content)
        .font(typography::ui())
        .size(typography::small_size())
        .color(tint)
}

/// A segment: its icon, its text in JetBrains Mono medium.
fn pill<'a>(kind: Pill, icon: Option<Icon>, label: String) -> Element<'a, Message> {
    let (_, ink) = kind.colors();
    let mut line = Row::new()
        .spacing(look::PILL_GAP)
        .align_y(Alignment::Center);
    if let Some(icon) = icon {
        line = line.push(ui::icon(icon, look::PILL_ICON, ink));
    }
    line = line.push(
        text(label)
            .font(typography::code_medium())
            .size(typography::scaled(look::PILL_TEXT))
            .color(ink)
            .wrapping(text::Wrapping::None),
    );
    container(line)
        .height(look::PILL_HEIGHT)
        .padding([0.0, look::PILL_PADDING])
        .center_y(look::PILL_HEIGHT)
        .style(look::pill(kind))
        .into()
}

/// The folder's pill of a block or of the prompt, that a click opens in the file manager (lot
/// T-07b), for a pane of this machine.
fn folder_pill<'a>(pane: &Pane, folder: &std::path::Path, label: String) -> Element<'a, Message> {
    let shown = pill(Pill::Folder, Some(Icon::Folder), label);
    if pane.inside.is_some() {
        return shown;
    }
    button(shown)
        .padding(0)
        .style(|_, _| iced::widget::button::Style::default())
        .on_press(Message::OpenFolder(pane.id, folder.to_path_buf()))
        .into()
}

/// A block's small button: « Copier », « Relancer », the fold's.
fn small_button<'a>(label: String, height: f32, message: Message) -> Element<'a, Message> {
    sherlock_ui::component::pressable(
        button(container(small(label, color::palette().text_secondary)).center_y(Length::Fill))
            .height(height)
            .padding([0.0, look::BLOCK_BUTTON_PADDING])
            .on_press(message)
            .style(look::small_button),
        true,
    )
}

/// `small_button` for what copies: its words become « Copié » with a check for a moment
/// once pressed (lot UX-33), and it sinks as a button of the kit does.
fn copy_button<'a>(label: &'a str, height: f32, message: Message) -> Element<'a, Message> {
    use sherlock_ui::confirm;
    let words = confirm::swap(
        confirm::words(
            label,
            typography::small_size(),
            color::palette().text_secondary,
        ),
        confirm::done_label(confirm::COPIED.get(), typography::small_size()),
    );
    let button = button(container(words).center_y(Length::Fill))
        .height(height)
        .padding([0.0, look::BLOCK_BUTTON_PADDING])
        .on_press(message)
        .style(look::small_button);
    confirm::said(ui::pressable(button, true)).into()
}

/// The name of a folder in a block's header: its last part, `~` for home.
fn folder_name(path: &std::path::Path) -> String {
    let tilde = crate::context::tilde(path);
    if tilde == "~" {
        return tilde;
    }
    path.file_name()
        .map_or(tilde, |n| n.to_string_lossy().into_owned())
}

fn toolchain_label(toolchain: &Toolchain) -> String {
    let (name, version) = match toolchain {
        Toolchain::Rust { channel } => ("Rust", channel.as_deref()),
        Toolchain::Node { version } => ("Node", version.as_deref()),
        Toolchain::Java => ("Java", None),
        Toolchain::Kotlin => ("Kotlin", None),
        Toolchain::Go { version } => ("Go", version.as_deref()),
        Toolchain::Python => ("Python", None),
        Toolchain::Php => ("PHP", None),
        Toolchain::Ruby => ("Ruby", None),
        Toolchain::Dotnet => (".NET", None),
    };
    look::toolchain(name, version)
}

impl App {
    /// The window of the Wayland daemon: there is only one.
    pub fn view_window(&self, _window: iced::window::Id) -> iced::Element<'_, Message> {
        self.view()
    }

    pub fn view(&self) -> Element<'_, Message> {
        let highlights = self.highlights();
        let mut body = Row::new().height(Length::Fill);
        if self.home.shown {
            // « Serveurs », a tab of its own (lot T-17).
            body = body.push(self.servers_home());
        } else {
            body = body.push(self.panes(highlights));
            if self.sidebar_shown() {
                body = body.push(rule_vertical()).push(self.sidebar());
            }
            if self.panel.as_ref().is_some_and(|p| p.shown) {
                body = body.push(self.panel());
            }
            if self.files.shown {
                body = body.push(rule_vertical()).push(self.files_panel());
            }
        }
        let window = column![
            self.title_bar(),
            self.tab_bar(),
            rule(),
            body,
            rule(),
            self.hint_bar(),
        ];
        let window = container(window)
            .width(Length::Fill)
            .height(Length::Fill)
            .style(theme::window);
        let mut layers: Vec<Element<'_, Message>> = vec![window.into()];
        if self.palette.is_some() {
            layers.push(self.palette_layer());
        }
        if let Some(editor) = &self.hosts.editor {
            layers.push(self.host_editor(editor));
        }
        if let Some(editor) = &self.home.keys.editor {
            layers.push(self.identity_editor(editor));
        }
        if let Some(editor) = &self.home.snippet {
            layers.push(self.snippet_editor(editor));
        }
        if let Some(prompt) = &self.hosts.prompt {
            layers.push(self.host_key_card(prompt));
        }
        if let Some(menu) = &self.menu {
            layers.push(self.menu_layer(menu));
        }
        if let Some(x) = self.home.menu {
            layers.push(self.new_tab_menu(x));
        }
        if let Some(menu) = self.tab_menu {
            layers.push(self.tab_menu_layer(menu));
        }
        // What a shortcut or a menu entry just did (lot UX-33): « Copié », for a moment.
        layers.push(sherlock_ui::confirm::layer(&self.said));
        stack(layers).into()
    }

    /// The board's title bar: the square of the application, its name, the project; the
    /// sidebar's switch, the search, the window's buttons.
    fn title_bar(&self) -> Element<'_, Message> {
        let p = color::palette();
        let icon = sherlock_ui::app_icon::AppIcon::Inquiry.at(look::TITLE_BADGE, 1.0);
        let badge = svg(svg::Handle::from_memory(icon.as_bytes()))
            .width(look::TITLE_BADGE)
            .height(look::TITLE_BADGE);
        let label = self
            .focused()
            .map(|pane| self.pane_name(pane))
            .unwrap_or_default();
        let controls = ui::window_controls(
            [t::MINIMIZE.get(), t::MAXIMIZE.get(), t::CLOSE.get()],
            [
                Message::Window(WindowAction::Minimize),
                Message::Window(WindowAction::Maximize),
                Message::Window(WindowAction::Close),
            ],
        );
        let mut line = row![
            badge,
            ui::body(t::APP_NAME.get()).font(typography::ui_semibold()),
            ui::ellipsis(label).color(p.text_tertiary),
            space::horizontal(),
        ]
        .spacing(metrics::GAP_ICON)
        .align_y(Alignment::Center);
        if let Some(notice) = &self.notice {
            line = line.push(ui::description(notice.clone()));
        }
        // Sherlock's panel of the tab (lot SH-09): his head, lit while the panel shows.
        let shown = self.panel.as_ref().is_some_and(|p| p.shown);
        let head = sherlock_ui::app_icon::AppIcon::Sherlock.at(look::PANEL_BUTTON_ICON, 1.0);
        let sherlock = button(
            container(
                svg(svg::Handle::from_memory(head.as_bytes()))
                    .width(look::PANEL_BUTTON_ICON)
                    .height(look::PANEL_BUTTON_ICON)
                    .opacity(if shown { 1.0 } else { look::PANEL_BUTTON_REST }),
            )
            .center(metrics::ICON_BUTTON),
        )
        .padding(0)
        .on_press(Message::TogglePanel)
        .style(move |theme, status| look::panel_button(theme, status, shown));
        let tip = container(small(
            if shown {
                t::PANEL_HIDE.get()
            } else {
                t::PANEL_SHOW.get()
            },
            p.text_primary,
        ))
        .padding(metrics::GAP_TIGHT)
        .style(theme::tooltip);
        let sherlock =
            iced::widget::tooltip(sherlock, tip, iced::widget::tooltip::Position::Bottom);
        let line = line
            .push(sherlock)
            .push(self.servers_button())
            .push(ui::icon_button(
                Icon::Folder,
                crate::files_panel::text::ACTION.get(),
                Some(Message::Action(Action::Files)),
            ))
            .push(ui::icon_button(
                Icon::Search,
                t::SEARCH.get(),
                Some(Message::Action(Action::Search)),
            ))
            .push(ui::icon_button(
                Icon::Sidebar,
                t::SIDEBAR.get(),
                Some(Message::Action(Action::ToggleSidebar)),
            ))
            .push(controls);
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

    /// What a pane is called: the container it opened in, its project, else its title.
    pub fn pane_name(&self, pane: &Pane) -> String {
        match &pane.inside {
            Some(Inside::Container(name)) => return look::container_tab(name),
            Some(Inside::Sandbox(name)) => return look::sandbox_tab(name),
            Some(Inside::Remote(remote)) => return remote.name.clone(),
            None => {}
        }
        if pane.session.integrated
            && let Some(project) = pane.context.project()
        {
            return project;
        }
        pane.label().unwrap_or_default()
    }

    /// The tabs: the active one underlined in green with its dot, a flask for a sandbox or a
    /// container, a cross on the active one and the one under the pointer; « + » at the end.
    fn tab_bar(&self) -> Element<'_, Message> {
        let p = color::palette();
        let now = sherlock_ui::animated::clock();
        let mut tabs = Row::new().spacing(metrics::GAP_TIGHT).height(Length::Fill);
        if self.home.open {
            tabs = tabs.push(self.home_tab());
        }
        for (index, tab) in self.tabs.iter().enumerate() {
            let active = index == self.active && !self.home.shown;
            let pane = tab.panes.get(tab.focus).and_then(|id| self.panes.get(id));
            let label = pane
                .map(|pane| self.pane_name(pane))
                .filter(|l| !l.is_empty())
                .unwrap_or_else(|| look::tab_number(index + 1));
            let mut name = Row::new()
                .spacing(metrics::GAP_ICON)
                .align_y(Alignment::Center);
            // A saved host's tab is marked with its color (lot T-05): its dot, and its line.
            let host_tint = pane.and_then(|pane| match &pane.inside {
                Some(Inside::Remote(remote)) => remote.color.map(crate::hosts::tint),
                _ => None,
            });
            // Its host's square, its system's letters in its colour (lot T-19).
            let host = pane.and_then(|pane| match &pane.inside {
                Some(Inside::Remote(remote)) => self.hosts.store.get(&remote.alias),
                _ => None,
            });
            let dot = (active || host_tint.is_some()) && host.is_none();
            if let Some(host) = host {
                name = name.push(crate::servers_view::os_badge(host, look::TAB_HOST_BADGE));
            } else if dot {
                name = name.push(
                    container(space())
                        .width(look::TAB_DOT)
                        .height(look::TAB_DOT)
                        .style(look::dot(host_tint.unwrap_or(p.accent))),
                );
            }
            let flask = pane.is_some_and(|pane| {
                matches!(pane.inside, Some(Inside::Container(_) | Inside::Sandbox(_)))
            });
            if flask {
                name = name.push(path_icon(
                    look::FLASK,
                    look::TAB_FLASK,
                    metrics::ICON_STROKE,
                    p.amber_text,
                ));
            }
            let font = if active {
                typography::ui_semibold()
            } else {
                typography::ui()
            };
            name = name.push(container(ui::ellipsis(label).font(font)).max_width(
                look::tab_name_room(dot || host.is_some(), flask || host.is_some()),
            ));
            // Unlike the board, a cross (#833): a touchpad has no middle button. The middle
            // click and Ctrl + Shift + W still close a tab.
            let shown = active || tab.hovered.on();
            let opacity = if active { 1.0 } else { tab.hovered.value(now) };
            let cross = look::tab_close_button(Message::CloseTab(index), opacity, shown);
            let name = row![name, cross]
                .spacing(look::TAB_CLOSE_GAP)
                .align_y(Alignment::Center);
            // Shown at the press, as in a browser, and held: dragged along the bar or out of
            // it (`tabs`). The cross keeps its own press.
            let held = mouse_area(
                container(name)
                    .center_y(Length::Fill)
                    .padding([0.0, look::TAB_PADDING]),
            )
            .on_press(Message::TabPress(index));
            let tab_button = button(held)
                .padding(0)
                .height(Length::Fill)
                .on_press(Message::SelectTab(index))
                .style(look::tab(active));
            // Moving over it, not only entering: a tab closed slides the next one under the
            // pointer, which then never enters it.
            let tab_button = mouse_area(tab_button)
                .on_middle_press(Message::CloseTab(index))
                .on_right_press(Message::TabMenu(index))
                .on_enter(Message::HoverTab(index, true))
                .on_move(move |_| Message::HoverTab(index, true))
                .on_exit(Message::HoverTab(index, false));
            let line = container(space())
                .width(Length::Fill)
                .height(look::TAB_LINE);
            let line = match host_tint {
                Some(tint) => line.style(look::dot(tint)),
                None if active => line.style(look::tab_line),
                None => line,
            };
            // Where a tab carried over the bar would go: a line before this one.
            if self.tab_slot == Some(index) {
                tabs = tabs.push(slot_mark());
            }
            tabs = tabs.push(crate::place::Placed::tab(
                index,
                &self.tab_places,
                column![tab_button, line]
                    .width(Length::Shrink)
                    .max_width(look::TAB_MAX_WIDTH),
            ));
        }
        if self.tab_slot.is_some_and(|slot| slot >= self.tabs.len()) {
            tabs = tabs.push(slot_mark());
        }
        let (width, height) = look::NEW_TAB_BUTTON;
        let plus =
            container(path_icon(look::PLUS, 14.0, 2.0, p.text_secondary)).center(Length::Fill);
        let new = sherlock_ui::component::pressable(
            button(plus)
                .width(width)
                .height(height)
                .padding(0)
                .on_press(Message::Action(Action::NewTab))
                .style(look::new_tab),
            true,
        );
        // Beside « + », its menu: a tab, « Serveurs », the recent hosts (lot T-17).
        let more = sherlock_ui::component::pressable(
            button(
                container(path_icon(look::CHEVRON_DOWN, 12.0, 2.0, p.text_secondary))
                    .center(Length::Fill),
            )
            .width(height * 0.75)
            .height(height)
            .padding(0)
            .on_press(Message::Home(crate::servers::HomeMsg::NewTabMenu))
            .style(look::new_tab),
            true,
        );
        let tabs = tabs.push(
            container(row![new, more].spacing(2.0))
                .center_y(Length::Fill)
                .padding(Padding {
                    left: metrics::GAP_TIGHT,
                    ..Padding::ZERO
                }),
        );
        let bar = container(tabs)
            .width(Length::Fill)
            .height(look::TAB_BAR_HEIGHT)
            .padding([0.0, metrics::GAP_ICON])
            .style(look::tab_bar);
        mouse_area(bar)
            .on_move(|at| Message::Home(crate::servers::HomeMsg::TabBarPointer(at.x)))
            .into()
    }

    /// The panes of the active tab, the search bar over the one with the keyboard.
    fn panes(&self, highlights: Option<Highlights>) -> Element<'_, Message> {
        let Some(tab) = self.tabs.get(self.active) else {
            return container(space())
                .width(Length::Fill)
                .height(Length::Fill)
                .style(look::screen)
                .into();
        };
        let several = tab.panes.len() > 1;
        let broadcast = tab.broadcast && several;
        let grid = pane_grid(&tab.panes, move |grid_pane, id, _| {
            let focused = grid_pane == tab.focus;
            let content: Element<'_, Message> = match self.panes.get(id) {
                Some(pane) => {
                    let lights = if focused { highlights.clone() } else { None };
                    self.pane_view(pane, focused, lights)
                }
                None => space().into(),
            };
            let content = container(content);
            let content = match broadcast {
                // Room for the ring: a pane's own background would cover it.
                true => content
                    .padding(2.0 * metrics::BORDER_WIDTH)
                    .style(look::pane_broadcast(focused)),
                false => content.style(look::pane(focused && several)),
            };
            pane_grid::Content::new(content)
        })
        .spacing(look::PANE_GAP)
        .on_resize(metrics::GAP_ICON, Message::Resized);
        let grid = container(grid)
            .width(Length::Fill)
            .height(Length::Fill)
            .style(look::screen);
        let grid: Element<'_, Message> = match broadcast {
            true => column![self.broadcast_band(tab.panes.len()), grid].into(),
            false => grid.into(),
        };
        let mut layers: Vec<Element<'_, Message>> = vec![grid];
        if let Some(search) = &self.search {
            layers.push(
                container(self.search_bar(search))
                    .align_right(Length::Fill)
                    .padding(metrics::GAP_ICON)
                    .into(),
            );
        }
        stack(layers)
            .width(Length::Fill)
            .height(Length::Fill)
            .into()
    }

    /// One pane: its blocks and prompt when its shell marks them, else the classic grid.
    fn pane_view<'a>(
        &'a self,
        pane: &'a Pane,
        focused: bool,
        highlights: Option<Highlights>,
    ) -> Element<'a, Message> {
        let font_size = self.shown_size();
        let keys = focused
            && !self.panel.as_ref().is_some_and(|p| p.shown && p.typing)
            && !(self.files.shown && self.files.keys)
            && self.palette.is_none()
            && self.hosts.editor.is_none()
            && self.hosts.prompt.is_none();
        let places = &self.places;
        responsive(move |room| {
            let cell = grid::cell_size(font_size);
            let size = GridSize::fitting(
                cells_width(room.width, pane.session.integrated),
                room.height - 2.0 * look::PADDING,
                cell,
            );
            let alternate = pane
                .mode()
                .contains(alacritty_terminal::term::TermMode::ALT_SCREEN);
            // Where the pane is drawn, for a drop (lot T-03).
            let content: Element<'a, Message> = if !pane.session.integrated || alternate {
                grid::grid(pane, keys, font_size, highlights.clone(), size)
                    .padding(look::GRID_INSET, look::PADDING)
                    .into()
            } else {
                self.blocks_view(pane, keys, size)
            };
            crate::place::Placed::new(pane.id, places, content).into()
        })
        .into()
    }

    /// The blocks of a pane, the running command's, and the prompt at the bottom.
    ///
    /// Each block's height is noted at layout, and the list has an id: the keyboard scrolls it
    /// to the block it chooses (lot T-09).
    fn blocks_view<'a>(
        &'a self,
        pane: &'a Pane,
        keys: bool,
        size: GridSize,
    ) -> Element<'a, Message> {
        use crate::place::{Placed, Spot};
        let heights = &self.heights;
        let mut list = Column::new().spacing(look::BLOCK_GAP);
        for block in &pane.session.blocks {
            list = list.push(Placed::height(
                pane.id,
                Spot::Block(block.id),
                heights,
                self.block_view(pane, block),
            ));
        }
        if let Some(running) = &pane.session.running {
            let header = self.header(
                pane,
                (running.directory.as_deref(), running.branch.clone()),
                &running.command,
                look::status(None, false, running.started.elapsed()),
                None,
                Vec::new(),
            );
            let (first, rows) = pane.output_rows(running.start);
            let live = grid::grid(pane, keys, self.shown_size(), None, size)
                .rows(rows)
                .from_row(first);
            list = list.push(Placed::height(
                pane.id,
                Spot::Running,
                heights,
                container(column![header, live].spacing(look::BLOCK_ROW_GAP))
                    .padding([look::BLOCK_PADDING.0, look::BLOCK_PADDING.1])
                    .width(Length::Fill)
                    .style(look::block(false)),
            ));
        }
        let (side, top) = look::BODY_PADDING;
        let list = sherlock_ui::scroll::scroll(list.padding(Padding {
            top,
            right: side,
            bottom: look::BLOCK_GAP,
            left: side,
        }))
        .anchor_bottom()
        .id(blocks_id(pane.id))
        .height(Length::Fill);
        let list = Placed::height(pane.id, Spot::Area, heights, list);
        let mut column = Column::new().push(list).height(Length::Fill);
        if pane.session.running.is_none() {
            // Sherlock's command asked in words, above the prompt (lot T-10).
            if let Some(help) = self.help.get(&(pane.id, crate::help::PROMPT)) {
                column = column.push(
                    container(self.sherlock(pane.id, crate::help::PROMPT, help))
                        .padding([0.0, side]),
                );
            }
            column = column.push(container(self.prompt(pane, keys, size)).padding([0.0, side]));
        }
        container(column)
            .width(Length::Fill)
            .height(Length::Fill)
            .style(look::body)
            .into()
    }

    /// A block's header: the folder (a click opens it) and the branch, the command; its status
    /// and its buttons.
    fn header<'a>(
        &self,
        pane: &Pane,
        (directory, branch): (Option<&std::path::Path>, Option<String>),
        command: &str,
        status: String,
        failed: Option<bool>,
        buttons: Vec<Element<'a, Message>>,
    ) -> Element<'a, Message> {
        let p = color::palette();
        let mut line = Row::new()
            .spacing(metrics::GAP_ICON)
            .align_y(Alignment::Center);
        if let Some(directory) = directory {
            line = line.push(folder_pill(pane, directory, folder_name(directory)));
        }
        if let Some(branch) = branch {
            line = line.push(pill(Pill::Branch, None, branch));
        }
        line = line.push(
            ui::ellipsis(command.to_owned())
                .font(typography::code_medium())
                .size(typography::scaled(look::FONT_SIZE))
                .color(p.text_primary)
                .width(Length::Fill),
        );
        let (tint, mark) = match failed {
            Some(true) => (p.salmon_text, Some(Icon::Close)),
            Some(false) => (p.accent_text, Some(Icon::Check)),
            None => (p.text_tertiary, None),
        };
        let mut state = Row::new().spacing(6.0).align_y(Alignment::Center);
        if let Some(mark) = mark {
            state = state.push(ui::icon(mark, look::STATUS_ICON, tint));
        }
        state = state.push(small(status, tint));
        line = line.push(state);
        for button in buttons {
            line = line.push(button);
        }
        line.into()
    }

    fn block_view<'a>(&'a self, pane: &'a Pane, block: &'a Block) -> Element<'a, Message> {
        let id = pane.id;
        let chosen = pane.session.chosen == Some(block.id);
        let failed = block.failed();
        let mut body = Column::new().spacing(look::BLOCK_ROW_GAP);
        if !block.command.is_empty() {
            let failed = block.code.map(|code| code != 0);
            let buttons = vec![
                copy_button(
                    t::BLOCK_COPY.get(),
                    look::BLOCK_BUTTON_HEIGHT,
                    Message::Block(id, block.id, BlockAction::Copy),
                ),
                small_button(
                    t::BLOCK_RERUN.get().to_owned(),
                    look::BLOCK_BUTTON_HEIGHT,
                    Message::Block(id, block.id, BlockAction::Rerun),
                ),
            ];
            // A click on the header chooses the block (lot T-09).
            body = body.push(
                iced::widget::mouse_area(self.header(
                    pane,
                    (block.directory.as_deref(), block.branch.clone()),
                    &block.command,
                    look::status(block.code, block.finished, block.duration),
                    failed,
                    buttons,
                ))
                .on_press(Message::Block(id, block.id, BlockAction::Choose)),
            );
        } else {
            body = body.push(small(t::INTRO.get(), color::palette().text_tertiary));
        }
        let fold = block.fold();
        if fold.shown > 0 {
            let rows = &block.output.rows[fold.hidden..];
            body = body.push(
                crate::output::output(
                    rows,
                    self.shown_size(),
                    (id, block.id),
                    block.directory.as_deref(),
                )
                .images(pane.images()),
            );
        }
        if fold.hidden > 0 {
            body = body.push(small_button(
                look::folded(fold.hidden),
                look::FOLD_BUTTON_HEIGHT,
                Message::Block(id, block.id, BlockAction::Fold),
            ));
        } else if block.expanded
            && block.output.len() > look::FOLD_FROM
            && !block.command.is_empty()
        {
            body = body.push(small_button(
                t::FOLD_HIDE.get().to_owned(),
                look::FOLD_BUTTON_HEIGHT,
                Message::Block(id, block.id, BlockAction::Fold),
            ));
        }
        if let Some(help) = self.help.get(&(id, block.id)) {
            body = body.push(self.sherlock(id, block.id, help));
        }
        container(body)
            .padding([look::BLOCK_PADDING.0, look::BLOCK_PADDING.1])
            .width(Length::Fill)
            .style(move |theme| {
                if chosen {
                    look::chosen_block(failed)(theme)
                } else {
                    look::block(failed)(theme)
                }
            })
            .into()
    }

    /// Sherlock under a failed block: his word and « Corriger » / « Expliquer »; his command
    /// once asked, which runs only on « Lancer ».
    fn sherlock<'a>(&self, pane: u64, block: u64, help: &'a Help) -> Element<'a, Message> {
        let p = color::palette();
        let ink = p.text_on_cream;
        let words = |content: String| {
            text(content)
                .font(typography::ui())
                .size(typography::ui_size())
                .color(ink)
                .width(Length::Fill)
        };
        let action = |label: &str, primary: bool, what: BlockAction| -> Element<'a, Message> {
            sherlock_ui::component::pressable(
                button(
                    container(
                        text(label.to_owned())
                            .font(typography::ui_semibold())
                            .size(typography::ui_size()),
                    )
                    .center_y(Length::Fill),
                )
                .height(look::SHERLOCK_BUTTON_HEIGHT)
                .padding([0.0, look::SHERLOCK_BUTTON_PADDING])
                .on_press(Message::Block(pane, block, what))
                .style(look::sherlock_button(primary)),
                true,
            )
        };
        let mark = svg(svg::Handle::from_memory(
            sherlock_ui::app_icon::AppIcon::Sherlock
                .at(look::SHERLOCK_MARK, 1.0)
                .as_bytes(),
        ))
        .width(look::SHERLOCK_MARK)
        .height(look::SHERLOCK_MARK);
        let content: Element<'a, Message> = match help {
            Help::Dismissed => return space().into(),
            Help::Said(said) => row![
                words(said.clone()),
                action(t::SHERLOCK_FIX.get(), true, BlockAction::Fix),
                action(t::SHERLOCK_EXPLAIN.get(), false, BlockAction::Explain),
            ]
            .spacing(look::SHERLOCK_GAP)
            .align_y(Alignment::Center)
            .into(),
            // The first `#` request (lot T-15): what is sent where, before anything is.
            Help::Explained => row![
                container(words(t::WORDS_FIRST.get().to_owned())).width(Length::Fill),
                action(t::WORDS_ASK.get(), true, BlockAction::RunFix),
                action(t::WORDS_OFF.get(), false, BlockAction::TurnOff),
            ]
            .spacing(look::SHERLOCK_GAP)
            .align_y(Alignment::Center)
            .into(),
            Help::Asking => row![words(t::SHERLOCK_ASKING.get().to_owned())]
                .align_y(Alignment::Center)
                .into(),
            Help::NoFix if block == crate::help::PROMPT => row![
                words(t::SHERLOCK_NO_COMMAND.get().to_owned()),
                action(t::SHERLOCK_CANCEL.get(), false, BlockAction::Dismiss),
            ]
            .spacing(look::SHERLOCK_GAP)
            .align_y(Alignment::Center)
            .into(),
            Help::NoFix => row![
                words(t::SHERLOCK_NO_FIX.get().to_owned()),
                action(t::SHERLOCK_EXPLAIN.get(), false, BlockAction::Explain),
            ]
            .spacing(look::SHERLOCK_GAP)
            .align_y(Alignment::Center)
            .into(),
            Help::Proposed {
                command,
                destructive,
            } => {
                let mut said = Column::new()
                    .spacing(4.0)
                    .push(words(
                        if block == crate::help::PROMPT {
                            t::SHERLOCK_PROPOSAL_WORDS.get()
                        } else {
                            t::SHERLOCK_PROPOSAL.get()
                        }
                        .to_owned(),
                    ))
                    .push(
                        text(command.clone())
                            .font(typography::code_medium())
                            .size(typography::scaled(look::FONT_SIZE))
                            .color(ink),
                    );
                if *destructive {
                    said = said.push(
                        text(t::SHERLOCK_DESTRUCTIVE.get())
                            .font(typography::ui())
                            .size(typography::small_size())
                            // On the cream, the light theme's salmon reads in both themes.
                            .color(color::Palette::LIGHT.salmon_text),
                    );
                }
                row![
                    said.width(Length::Fill),
                    // At the prompt, his command is typed on the line, not run.
                    action(
                        if block == crate::help::PROMPT {
                            t::SHERLOCK_INSERT.get()
                        } else {
                            t::SHERLOCK_RUN.get()
                        },
                        true,
                        BlockAction::RunFix,
                    ),
                    action(t::SHERLOCK_CANCEL.get(), false, BlockAction::Dismiss),
                ]
                .spacing(look::SHERLOCK_GAP)
                .align_y(Alignment::Center)
                .into()
            }
        };
        let [top, right, bottom, left] = look::SHERLOCK_PADDING;
        container(
            row![mark, content]
                .spacing(look::SHERLOCK_GAP)
                .align_y(Alignment::Center),
        )
        .padding(Padding {
            top,
            right,
            bottom,
            left,
        })
        .width(Length::Fill)
        .style(look::sherlock)
        .into()
    }

    /// The prompt: the segments of the folder, its branch and changes, its toolchain and
    /// containers, the time; then the line being typed, the history's suggestion after it.
    fn prompt<'a>(&'a self, pane: &'a Pane, keys: bool, size: GridSize) -> Element<'a, Message> {
        let p = color::palette();
        let context = &pane.context;
        let mut segments = Row::new()
            .spacing(look::PILL_GAP)
            .align_y(Alignment::Center);
        if let Some(folder) = pane.folder() {
            let label = crate::context::tilde(&folder);
            segments = segments.push(folder_pill(pane, &folder, label));
        }
        if let Some(git) = &context.git
            && let Some(name) = context.branch()
        {
            segments = segments.push(pill(
                Pill::Branch,
                None,
                look::branch(&name, git.changed, git.ahead, git.behind),
            ));
        }
        if let Some(toolchain) = &context.toolchain {
            segments = segments.push(pill(Pill::Toolchain, None, toolchain_label(toolchain)));
        }
        let running = context.running();
        if running > 0 {
            segments = segments.push(pill(
                Pill::Containers,
                Some(Icon::Cube),
                look::containers(running),
            ));
        }
        segments = segments.push(space::horizontal()).push(small(
            self.clock.clone().unwrap_or_else(crate::context::clock),
            p.text_tertiary,
        ));
        let typed = pane.typed();
        let ghost = match (&typed, pane.shell) {
            // fish suggests by itself.
            (_, crate::integration::Shell::Fish) => None,
            (Some((typed, true)), _) if !typed.trim().is_empty() => self
                .history
                .suggest(typed)
                .filter(|s| !s.contains('\n'))
                .map(|s| s[typed.len()..].to_owned()),
            _ => None,
        };
        let has_ghost = ghost.is_some();
        // An empty prompt says how to ask Sherlock (lot T-15), as long as it is on.
        let hint = self.words && matches!(&typed, Some((t, true)) if t.is_empty());
        // `# some words`: Enter asks Sherlock for a command, when the user chose it (lot T-10).
        let words = self.words
            && typed
                .as_ref()
                .and_then(|(t, _)| crate::help::words(t))
                .is_some();
        let live = grid::grid(pane, keys, self.shown_size(), None, size)
            .rows(pane.used_rows())
            .prompt(ghost)
            .words(words);
        let line = grid::cell_size(self.shown_size()).1;
        let chevron = container(path_icon(
            Icon::Chevron.path(),
            look::CHEVRON,
            look::CHEVRON_STROKE,
            p.accent_text,
        ))
        .center_y(line);
        let mut input = row![chevron, live]
            .spacing(metrics::GAP_ICON)
            .align_y(Alignment::Start);
        if has_ghost {
            let (vertical, horizontal) = look::CHIP_PADDING;
            input = input.push(
                container(
                    text(t::SUGGEST_ACCEPT.get())
                        .font(typography::ui())
                        .size(typography::badge_size()),
                )
                .padding([vertical, horizontal])
                .style(look::chip),
            );
        } else if hint {
            input = input.push(
                text(t::WORDS_HINT.get())
                    .font(typography::ui())
                    .size(typography::badge_size())
                    .color(p.text_tertiary),
            );
        }
        container(column![segments, input].spacing(look::PROMPT_GAP))
            .padding(look::PROMPT_PADDING)
            .width(Length::Fill)
            .style(look::prompt)
            .into()
    }

    /// The project's sidebar: its recipes, its containers, where the recipes come from.
    fn sidebar(&self) -> Element<'_, Message> {
        let p = color::palette();
        let context = self.focused().map(|pane| &pane.context);
        let mut list = Column::new().spacing(look::SIDEBAR_GAP);
        list = list.push(container(ui::section_label(t::RECIPES.get())).padding([0.0, 2.0]));
        let found = context.and_then(|c| c.recipes.as_ref());
        match found {
            Some(found) => {
                for recipe in &found.recipes {
                    let play = container(
                        svg(svg::Handle::from_memory(look::play_svg().into_bytes()))
                            .width(look::PLAY_GLYPH)
                            .height(look::PLAY_GLYPH)
                            .style(|_, _| svg::Style {
                                color: Some(color::DEEPEST.into()),
                            }),
                    )
                    .center(look::PLAY)
                    .style(look::dot(p.accent));
                    let mut words = Column::new().push(
                        ui::ellipsis(recipe.command())
                            .font(typography::code())
                            .size(typography::scaled(look::FONT_SIZE))
                            .color(p.text_primary),
                    );
                    if let Some(description) = &recipe.description {
                        words = words.push(
                            ui::ellipsis(description.clone())
                                .size(typography::badge_size())
                                .color(p.text_secondary),
                        );
                    }
                    list = list.push(sherlock_ui::component::pressable(
                        button(
                            row![play, words]
                                .spacing(metrics::GAP_ICON)
                                .align_y(Alignment::Center),
                        )
                        .width(Length::Fill)
                        .height(look::RECIPE_HEIGHT)
                        .padding([0.0, 10.0])
                        .on_press(Message::RunRecipe(recipe.command()))
                        .style(look::recipe),
                        true,
                    ));
                }
            }
            None => list = list.push(small(t::NO_RECIPES.get(), p.text_secondary)),
        }
        let services = context.map(|c| c.services.as_slice()).unwrap_or_default();
        if !services.is_empty() {
            list = list.push(
                container(ui::section_label(t::PROJECT_CONTAINERS.get())).padding(Padding {
                    top: 10.0,
                    left: 2.0,
                    ..Padding::ZERO
                }),
            );
            for service in services {
                let (tint, state) = match service.state {
                    ServiceState::Running => (p.accent, t::CONTAINER_RUNNING.get()),
                    ServiceState::Paused => (p.amber, t::CONTAINER_PAUSED.get()),
                    ServiceState::Stopped => (p.text_tertiary, t::CONTAINER_STOPPED.get()),
                };
                let head = row![
                    container(space())
                        .width(look::CONTAINER_DOT)
                        .height(look::CONTAINER_DOT)
                        .style(look::dot(tint)),
                    ui::ellipsis(service.name.clone())
                        .font(typography::code())
                        .size(typography::scaled(look::FONT_SIZE))
                        .color(p.text_primary)
                        .width(Length::Fill),
                    small(state, p.text_secondary),
                ]
                .spacing(metrics::GAP_ICON)
                .align_y(Alignment::Center);
                let mut card = Column::new().spacing(6.0).push(head);
                if service.state == ServiceState::Running
                    && let Some(container_name) = &service.container
                {
                    card = card.push(sherlock_ui::component::pressable(
                        button(
                            container(small(t::CONTAINER_OPEN.get(), p.text_primary))
                                .center_y(Length::Fill),
                        )
                        .height(look::OPEN_IN_HEIGHT)
                        .padding([0.0, 10.0])
                        .on_press(Message::OpenContainer(container_name.clone()))
                        .style(look::outlined),
                        true,
                    ));
                }
                let (vertical, horizontal) = look::CONTAINER_PADDING;
                list = list.push(
                    container(card)
                        .padding([vertical, horizontal])
                        .width(Length::Fill)
                        .style(look::container_card),
                );
            }
        }
        let mut side = Column::new().push(sherlock_ui::scroll::scroll(list).height(Length::Fill));
        if let Some(found) = found {
            let file = found
                .file
                .file_name()
                .map(|n| n.to_string_lossy().into_owned())
                .unwrap_or_default();
            side = side.push(
                container(
                    text(look::recipes_note(&file))
                        .font(typography::ui())
                        .size(typography::small_size())
                        .line_height(text::LineHeight::Relative(1.45))
                        .color(p.text_secondary),
                )
                .padding([0.0, 2.0]),
            );
        }
        let (vertical, horizontal) = look::SIDEBAR_PADDING;
        container(side)
            .width(look::SIDEBAR_WIDTH)
            .height(Length::Fill)
            .padding([vertical, horizontal])
            .style(look::sidebar)
            .into()
    }

    /// The bar of hints: the board's four keys, the shell on the right.
    fn hint_bar(&self) -> Element<'_, Message> {
        let tint = color::palette().text_tertiary;
        let mut line = Row::new()
            .spacing(look::HINT_GAP)
            .align_y(Alignment::Center);
        // « Serveurs » says its own keys (lot T-17).
        let hints: &[_] = if self.home.shown && self.home.section == crate::servers::Section::Hosts
        {
            &[
                crate::servers::text::HINT_MOVE,
                crate::servers::text::HINT_CONNECT,
                crate::servers::text::HINT_BACK,
                t::HINT_PALETTE,
            ]
        } else if self.home.shown {
            &[crate::servers::text::HINT_BACK, t::HINT_PALETTE]
        } else {
            &[
                t::HINT_COMPLETE,
                t::HINT_HISTORY,
                t::HINT_PALETTE,
                t::HINT_ASK,
            ]
        };
        for hint in hints {
            line = line.push(small(hint.get(), tint));
        }
        let shell = self
            .focused()
            .map(|pane| match pane.shell {
                crate::integration::Shell::Bash => "bash",
                crate::integration::Shell::Zsh => "zsh",
                crate::integration::Shell::Fish => "fish",
                crate::integration::Shell::Other => "",
            })
            .unwrap_or_default();
        line = line.push(space::horizontal()).push(small(shell, tint));
        container(line)
            .width(Length::Fill)
            .height(look::HINT_BAR_HEIGHT)
            .padding([0.0, look::HINT_PADDING])
            .center_y(look::HINT_BAR_HEIGHT)
            .style(look::sidebar)
            .into()
    }

    /// The palette, the history or the question to Sherlock, over a veil.
    fn palette_layer(&self) -> Element<'_, Message> {
        let Some(palette) = &self.palette else {
            return space().into();
        };
        let placeholder = match palette.mode {
            PaletteMode::Commands => t::PALETTE_FIELD.get(),
            PaletteMode::History => t::HISTORY_FIELD.get(),
            PaletteMode::Ask => t::ASK_FIELD.get(),
            PaletteMode::Hosts => crate::hosts::text::FIELD.get(),
            PaletteMode::Snippets => crate::snippets::text::FIELD.get(),
        };
        let field = ui::text_field(placeholder, &palette.query, Some(Message::PaletteInput))
            .id(PALETTE_FIELD)
            .on_submit(Message::PaletteSubmit)
            .width(Length::Fill);
        let mut list = Column::new().spacing(2.0);
        if palette.mode != PaletteMode::Ask {
            let entries = self.palette_entries();
            if entries.is_empty() {
                list = list.push(
                    container(ui::description(t::PALETTE_EMPTY.get()))
                        .padding([metrics::GAP_ICON, metrics::GAP_ICON]),
                );
            }
            let first = palette.chosen.saturating_sub(look::PALETTE_ITEMS - 1);
            for (index, entry) in entries
                .iter()
                .enumerate()
                .skip(first)
                .take(look::PALETTE_ITEMS)
            {
                let p = color::palette();
                let (label, detail, code) = match entry {
                    Entry::Action(_, label, keys) => {
                        ((*label).to_owned(), keys.map(str::to_owned), false)
                    }
                    Entry::Recipe(command, description) => {
                        (look::palette_recipe(command), description.clone(), false)
                    }
                    Entry::History(command) => (
                        command.lines().next().unwrap_or_default().to_owned(),
                        None,
                        true,
                    ),
                    Entry::Host(host) => (host.name.clone(), Some(host.address()), false),
                    Entry::Snippet(_, snippet) => (
                        snippet.name.clone(),
                        snippet.command.lines().next().map(str::to_owned),
                        false,
                    ),
                    Entry::NewHost | Entry::ImportHosts => (entry.label(), None, false),
                };
                let font = if code {
                    typography::code()
                } else {
                    typography::ui()
                };
                let mut line = Row::new()
                    .spacing(metrics::GAP_ICON)
                    .align_y(Alignment::Center);
                // A saved host: its color, and « Modifier » (lot T-05).
                if let Entry::Host(host) = entry {
                    let tint = host.color.map_or(p.text_tertiary, crate::hosts::tint);
                    line = line.push(
                        container(space())
                            .width(look::TAB_DOT)
                            .height(look::TAB_DOT)
                            .style(look::dot(tint)),
                    );
                }
                line = line.push(ui::ellipsis(label).font(font).width(Length::Fill));
                if let Some(detail) = detail {
                    line = line.push(small(detail, p.text_tertiary));
                }
                if let Entry::Host(host) = entry {
                    line = line.push(sherlock_ui::component::pressable(
                        button(small(
                            crate::hosts::text::EDIT.get().to_owned(),
                            p.text_secondary,
                        ))
                        .padding([1.0, metrics::GAP_ICON])
                        .on_press(Message::Hosts(crate::hosts::HostMsg::Edit(Some(
                            host.alias.clone(),
                        ))))
                        .style(look::outlined),
                        true,
                    ));
                }
                list = list.push(sherlock_ui::component::pressable(
                    button(container(line).center_y(Length::Fill))
                        .width(Length::Fill)
                        .height(look::PALETTE_ITEM_HEIGHT)
                        .padding([0.0, metrics::GAP_ICON])
                        .on_press(Message::PaletteChoose(index))
                        .style(look::palette_item(index == palette.chosen)),
                    true,
                ));
            }
        }
        let panel = ui::floating_panel(
            column![field, list].spacing(metrics::GAP_ICON),
            look::PALETTE_WIDTH,
        );
        let veil = mouse_area(
            container(space())
                .width(Length::Fill)
                .height(Length::Fill)
                .style(theme::scrim),
        )
        .on_press(Message::ClosePalette);
        let x = ((self.size.width - look::PALETTE_WIDTH) / 2.0).max(0.0);
        self.arriving(Overlay::Palette, veil, panel, (x, look::PALETTE_TOP))
    }

    fn search_bar(&self, search: &crate::app::Search) -> Element<'_, Message> {
        let count = if search.query.is_empty() {
            String::new()
        } else if search.count == 0 {
            t::NO_MATCH.get().to_owned()
        } else {
            look::matches(search.count)
        };
        let field = ui::text_field(
            t::SEARCH_FIELD.get(),
            &search.query,
            Some(Message::SearchInput),
        )
        .id(SEARCH_FIELD)
        .on_submit(Message::SearchNext(false))
        .width(Length::Fill);
        let line = row![
            field,
            ui::description(count),
            ui::icon_button(
                Icon::SortUp,
                t::PREVIOUS.get(),
                Some(Message::SearchNext(false))
            ),
            ui::icon_button(
                Icon::SortDown,
                t::NEXT.get(),
                Some(Message::SearchNext(true))
            ),
            ui::icon_button(Icon::Close, t::CLOSE.get(), Some(Message::CloseSearch)),
        ]
        .spacing(metrics::GAP_TIGHT)
        .align_y(Alignment::Center);
        container(line)
            .width(look::SEARCH_WIDTH)
            .height(look::SEARCH_HEIGHT)
            .padding([0.0, metrics::GAP_ICON])
            .center_y(look::SEARCH_HEIGHT)
            .style(theme::menu)
            .into()
    }

    /// Sherlock's panel of the tab (lot SH-09): his conversation as his application shows
    /// it, then a field to ask him, and what goes with the question only when the user says
    /// so: « Joindre la dernière commande ».
    fn panel(&self) -> Element<'_, Message> {
        let Some(panel) = &self.panel else {
            return space().into();
        };
        let p = color::palette();
        let mut head = row![
            text(t::PANEL_TITLE.get())
                .font(typography::ui_semibold())
                .size(typography::ui_size())
                .color(p.text_primary),
            space::horizontal(),
        ]
        .spacing(metrics::GAP_TIGHT)
        .align_y(Alignment::Center);
        if panel.id.is_some() {
            head = head.push(ui::toolbar_button(
                Icon::ArrowRight,
                t::PANEL_OPEN.get(),
                Some(Message::OpenInSherlock),
            ));
        }
        let head = head.push(ui::icon_button(
            Icon::Close,
            t::PANEL_CLOSE.get(),
            Some(Message::ClosePanel),
        ));
        let body: Element<'_, Message> = if panel.thread.parts.is_empty() && panel.id.is_none() {
            // Nothing asked yet: what he can do here, and what he sees.
            container(
                column![
                    ui::body(t::PANEL_EMPTY.get()),
                    ui::description(t::PANEL_LINE.get()),
                ]
                .spacing(metrics::GAP_TIGHT),
            )
            .padding([metrics::GAP_TIGHT, 0.0])
            .height(Length::Fill)
            .into()
        } else {
            let thread = sherlock_app::view::thread(&panel.thread, sherlock_ui::animated::clock())
                .map(|message| match message {
                    sherlock_app::app::Message::Link(url) => Message::OpenLink(url),
                    sherlock_app::app::Message::Copy(text) => Message::CopyText(text),
                    sherlock_app::app::Message::Insert(code) => Message::InsertCommand(code),
                    sherlock_app::app::Message::Run(code) => Message::RunAsked(code),
                    _ => Message::Nothing,
                });
            sherlock_ui::scroll::scroll(thread)
                .anchor_bottom()
                .height(Length::Fill)
                .into()
        };
        // What goes with the question: the user's choice, said with the command it names.
        let last = self.last_command();
        let context: Element<'_, Message> = match last {
            Some(command) => column![
                ui::checkbox(
                    t::PANEL_CONTEXT.get(),
                    panel.context,
                    Some(Message::PanelContext)
                ),
                text(format!("$ {}", ellipsized(&command)))
                    .font(typography::code())
                    .size(typography::small_size())
                    .color(p.text_tertiary)
                    .wrapping(text::Wrapping::None),
            ]
            .spacing(2)
            .into(),
            None => ui::description(t::PANEL_NO_CONTEXT.get()).into(),
        };
        let field = mouse_area(
            ui::text_field(
                t::PANEL_FIELD.get(),
                &panel.field,
                Some(Message::PanelInput),
            )
            .id(crate::app::PANEL_FIELD)
            .on_submit(Message::PanelSubmit),
        )
        .on_press(Message::PanelFocus);
        let send = ui::icon_button(
            Icon::ArrowRight,
            t::PANEL_SEND.get(),
            (!panel.field.trim().is_empty() && !panel.thread.running)
                .then_some(Message::PanelSubmit),
        );
        let mut composer = Column::new().spacing(metrics::GAP_TIGHT);
        // The passage chosen with « Demander à Sherlock », that the user can take off.
        if let Some(quote) = &panel.quote {
            let lines = quote.lines().count();
            composer = composer.push(
                container(
                    row![
                        column![
                            text(sherlock_ui::t!("terminal-panel-quote", lines = lines))
                                .size(typography::small_size())
                                .color(p.text_secondary),
                            text(ellipsized(quote))
                                .font(typography::code())
                                .size(typography::small_size())
                                .color(p.text_tertiary)
                                .wrapping(text::Wrapping::None),
                        ]
                        .spacing(2)
                        .width(Length::Fill),
                        ui::icon_button(
                            Icon::Close,
                            t::PANEL_UNQUOTE.get(),
                            Some(Message::PanelUnquote)
                        ),
                    ]
                    .spacing(metrics::GAP_TIGHT)
                    .align_y(Alignment::Center),
                )
                .padding([metrics::FIELD_PADDING / 2.0, metrics::FIELD_PADDING])
                .style(sherlock_ui::theme::inset),
            );
        }
        let composer = composer
            .push(
                row![field, send]
                    .spacing(metrics::GAP_TIGHT)
                    .align_y(Alignment::Center),
            )
            .push(context);
        let mut body = column![head, body].spacing(metrics::GAP_ICON);
        if let Some(command) = &panel.confirm {
            body = body.push(self.confirm_strip(command));
        }
        let body = body.push(composer);
        container(body)
            .width(look::PANEL_WIDTH)
            .height(Length::Fill)
            .padding(look::PANEL_PADDING)
            .style(look::panel)
            .into()
    }

    /// A command of Sherlock's that the user asked to run (lot SH-09): it runs in the tab only
    /// on « Lancer », the user's own click; « Annuler » or « Échap » takes it back.
    fn confirm_strip<'a>(&self, command: &'a str) -> Element<'a, Message> {
        let p = color::palette();
        let mut said = column![
            text(t::RUN_CONFIRM.get())
                .size(typography::ui_size())
                .color(p.text_primary),
            text(format!("$ {command}"))
                .font(typography::code())
                .size(typography::small_size())
                .color(p.text_secondary)
                .wrapping(text::Wrapping::WordOrGlyph),
        ]
        .spacing(4.0);
        if crate::help::destructive(command) {
            said = said.push(
                text(t::SHERLOCK_DESTRUCTIVE.get())
                    .size(typography::small_size())
                    .color(p.amber_text),
            );
        }
        let buttons = row![
            text(t::RUN_KEYS.get())
                .size(typography::small_size())
                .color(p.text_tertiary),
            space::horizontal(),
            ui::secondary_button(t::SHERLOCK_CANCEL.get(), Some(Message::RunCancelled)),
            ui::primary_button(t::SHERLOCK_RUN.get(), Some(Message::RunConfirmed)),
        ]
        .spacing(metrics::GAP_TIGHT)
        .align_y(Alignment::Center);
        container(column![said, buttons].spacing(metrics::FIELD_PADDING / 2.0))
            .padding(metrics::FIELD_PADDING)
            .width(Length::Fill)
            .style(sherlock_ui::theme::inset)
            .into()
    }

    /// The right-click menu where it was asked, over a veil that closes it.
    /// A tab's right-click menu (`tabs`): the tab into a window of its own, as in Chrome,
    /// Firefox and Safari, and its closing.
    fn tab_menu_layer(&self, menu: crate::tabs::TabMenu) -> Element<'_, Message> {
        let several = self.tabs.len() > 1;
        let entries: Vec<Element<'_, Message>> = vec![
            ui::menu_item(
                t::MOVE_TAB_TO_WINDOW.get(),
                Trailing::None,
                several.then_some(Message::MoveTabToWindow(menu.index)),
            )
            .into(),
            ui::menu_separator(),
            ui::menu_item(
                t::CLOSE_TAB.get(),
                Trailing::None,
                Some(Message::CloseTab(menu.index)),
            )
            .into(),
        ];
        let panel = ui::floating_menu(entries, look::MENU_WIDTH);
        let veil = mouse_area(container(space()).width(Length::Fill).height(Length::Fill))
            .on_press(Message::CloseTabMenu)
            .on_right_press(Message::CloseTabMenu);
        let x = menu
            .x
            .clamp(0.0, (self.size.width - look::MENU_WIDTH).max(0.0));
        let y = metrics::TITLE_BAR_HEIGHT + look::TAB_BAR_HEIGHT;
        self.arriving(Overlay::TabMenu, veil, panel, (x, y))
    }

    fn menu_layer(&self, menu: &Menu) -> Element<'_, Message> {
        let item =
            |label: &'static str, keys: Option<Tr>, action: MenuAction| -> Element<'_, Message> {
                let trailing = keys.map_or(Trailing::None, |keys| Trailing::Shortcut(keys.get()));
                ui::menu_item(label, trailing, Some(Message::Menu(action))).into()
            };
        let mut entries: Vec<Element<'_, Message>> = Vec::new();
        if let Some(link) = &menu.link {
            entries.push(item(
                t::OPEN_LINK.get(),
                None,
                MenuAction::OpenLink(link.clone()),
            ));
            entries.push(item(
                t::COPY_LINK.get(),
                None,
                MenuAction::CopyLink(link.clone()),
            ));
            entries.push(ui::menu_separator());
        }
        entries.extend([
            item(t::COPY.get(), Some(look::keys::COPY), MenuAction::Copy),
            item(t::PASTE.get(), Some(look::keys::PASTE), MenuAction::Paste),
            item(
                t::SELECT_ALL.get(),
                Some(look::keys::SELECT_ALL),
                MenuAction::SelectAll,
            ),
            ui::menu_separator(),
            item(
                t::SPLIT_RIGHT.get(),
                Some(look::keys::SPLIT_RIGHT),
                MenuAction::SplitRight,
            ),
            item(
                t::SPLIT_DOWN.get(),
                Some(look::keys::SPLIT_DOWN),
                MenuAction::SplitDown,
            ),
            item(
                t::SEARCH.get(),
                Some(look::keys::SEARCH),
                MenuAction::Search,
            ),
            ui::menu_separator(),
            item(
                t::EXPLAIN.get(),
                Some(look::keys::EXPLAIN),
                MenuAction::Explain,
            ),
        ]);
        if menu.selection {
            entries.push(item(t::ACTION_ASK.get(), None, MenuAction::AskSherlock));
        }
        entries.extend([
            ui::menu_separator(),
            item(
                t::CLOSE_PANE.get(),
                Some(look::keys::CLOSE_PANE),
                MenuAction::ClosePane,
            ),
        ]);
        let menu_panel = ui::floating_menu(entries, look::MENU_WIDTH);
        let veil = mouse_area(container(space()).width(Length::Fill).height(Length::Fill))
            .on_press(Message::CloseMenu)
            .on_right_press(Message::CloseMenu);
        // Inside the window, whatever the corner it was asked in.
        let items = entries_count(menu);
        let height = 2.0 * metrics::MENU_PADDING
            + items.0 as f32 * metrics::MENU_ITEM_HEIGHT
            + items.1 as f32 * (2.0 * metrics::MENU_SEPARATOR_MARGIN.0 + metrics::BORDER_WIDTH);
        let x = menu
            .at
            .x
            .min(self.size.width - look::MENU_WIDTH - metrics::MENU_PADDING)
            .max(0.0);
        let y = menu
            .at
            .y
            .min(self.size.height - height - metrics::MENU_PADDING)
            .max(0.0);
        self.arriving(Overlay::Menu, veil, menu_panel, (x, y))
    }
}

/// A line across the window, and down it.
/// A command as the panel's choice names it: its first line, 40 characters at most.
fn ellipsized(command: &str) -> String {
    let line = command.lines().next().unwrap_or_default();
    match line.char_indices().nth(look::PANEL_COMMAND_MAX) {
        Some((at, _)) => format!("{}…", &line[..at]),
        None => line.to_owned(),
    }
}

fn rule<'a>() -> Element<'a, Message> {
    container(Space::new())
        .width(Length::Fill)
        .height(metrics::BORDER_WIDTH)
        .style(look::rule)
        .into()
}

pub(crate) fn rule_vertical<'a>() -> Element<'a, Message> {
    container(Space::new())
        .width(metrics::BORDER_WIDTH)
        .height(Length::Fill)
        .style(look::rule)
        .into()
}

/// The entries and the separators of the menu.
fn entries_count(menu: &Menu) -> (usize, usize) {
    let (items, separators) = if menu.link.is_some() { (10, 4) } else { (8, 3) };
    (items + usize::from(menu.selection), separators)
}

/// The id of the list of blocks of pane `pane`, that the keyboard scrolls (lot T-09).
pub fn blocks_id(pane: PaneId) -> iced::widget::Id {
    iced::widget::Id::from(format!("blocks-{pane}"))
}

/// Where a tab carried over the bar would go: a line of the accent between two tabs.
fn slot_mark<'a>() -> Element<'a, Message> {
    let line = container(space())
        .width(look::TAB_LINE * 2.0)
        .height(look::TAB_BAR_HEIGHT / 2.0)
        .style(look::dot(color::palette().accent));
    container(line).center_y(Length::Fill).into()
}
