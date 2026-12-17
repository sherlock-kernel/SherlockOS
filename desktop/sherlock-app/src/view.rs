//! The window: its title bar, the list of the conversations on the left, the conversation open
//! on the right with the field at the bottom.

use iced::widget::{Column, Space, button, column, container, mouse_area, row, space, svg, text};
use iced::{Alignment, Element, Length, Padding};
use sherlock_ui::app_icon::AppIcon;
use sherlock_ui::component as ui;
use sherlock_ui::launcher::sherlock::text as steps;
use sherlock_ui::sherlock::steps as stream;
use sherlock_ui::sherlock_app::{self as look, text as t};
use sherlock_ui::{color, metrics, motion, theme, typography};

use crate::app::{App, Message, WindowAction};
use crate::project::Edit;
use crate::thread::{Failure, Part, Thread};
use sherlock_conversations::Source;

/// The field's id, for the focus; the search's; the new name's.
pub const FIELD: &str = "request";
pub const SEARCH: &str = "search";
pub const RENAME: &str = "rename";

impl App {
    /// The window of the Wayland daemon: there is only one.
    pub fn view_window(&self, _window: iced::window::Id) -> Element<'_, Message> {
        self.view()
    }

    pub fn view(&self) -> Element<'_, Message> {
        use crate::app::PanelPlace;
        // Three zones (lot SH-02): the list the whole height on the left, the conversation
        // with the header that is the window's title bar, the context panel on the right.
        let mut main = Column::new().width(Length::Fill).height(Length::Fill);
        main = main.push(self.header());
        main = main.push(self.conversation());
        let main: Element<'_, Message> = container(main)
            .width(Length::Fill)
            .height(Length::Fill)
            .style(look::thread)
            .into();
        let place = self.panel_place();
        let mut zones = iced::widget::Row::new().height(Length::Fill);
        if self.list_beside() {
            zones = zones.push(self.sidebar());
        }
        zones = zones.push(main);
        if place == PanelPlace::Beside {
            zones = zones.push(self.context_panel());
        }
        let mut layers = iced::widget::Stack::new()
            .width(Length::Fill)
            .height(Length::Fill)
            .push(zones);
        // On a narrow window the list folds away; shown, it lies over the conversation, and
        // a click beside it closes it (lot A-36).
        if self.narrow() && self.sidebar {
            layers = layers.push(row![self.sidebar(), veil(Message::Sidebar)]);
        }
        // The panel over the conversation when both do not fit, on the same veil.
        if place == PanelPlace::Over {
            layers = layers.push(row![veil(Message::Panel), self.context_panel()]);
        }
        // What a shortcut just did (lot UX-33): « Copié », for a moment.
        layers = layers.push(sherlock_ui::confirm::layer(&self.said));
        container(layers)
            .width(Length::Fill)
            .height(Length::Fill)
            .style(theme::window)
            .into()
    }

    /// The top of the list (lot SH-02): the button that folds it, Sherlock's badge and name;
    /// a drag there moves the window, as on the rest of the title bar.
    fn sidebar_head(&self) -> Element<'_, Message> {
        let line = row![
            ui::toolbar_button(
                sherlock_ui::icon::Icon::Sidebar,
                t::HIDE_LIST.get(),
                Some(Message::Sidebar)
            ),
            badge(),
            ui::body(t::APP_NAME.get()).font(typography::ui_semibold()),
            space::horizontal(),
        ]
        .spacing(metrics::GAP_ICON)
        .align_y(Alignment::Center);
        let head = container(line)
            .height(look::HEADER_HEIGHT)
            .width(Length::Fill)
            .align_y(Alignment::Center);
        mouse_area(head)
            .on_press(Message::Window(WindowAction::Drag))
            .on_double_click(Message::Window(WindowAction::Maximize))
            .into()
    }

    /// « Nouvelle conversation », the search, the projects, then the conversations, the most
    /// recent first under their day (lot A-31c), or those found with the line where the first
    /// word is.
    fn sidebar(&self) -> Element<'_, Message> {
        // A quiet row with its pen, as the navigations' (lot A-50): the green is the send's.
        let new: Element<'_, Message> = ui::nav_item(
            sherlock_ui::icon::Icon::Compose,
            t::NEW.get(),
            None,
            false,
            Some(Message::New),
        )
        .into();
        let width = look::SIDEBAR_WIDTH - 2.0 * look::SIDEBAR_PADDING;
        let search = ui::search_field(
            t::SEARCH.get(),
            &self.query,
            Some(Message::Search),
            SEARCH,
            width,
        );
        let shown = self.shown();
        let mut list = Column::new().spacing(look::ROW_GAP);
        // « Projets » first once there is one; until then under the conversations (lot A-37).
        let projects_first = !self.projects.is_empty();
        if projects_first {
            list = list.push(self.projects_section());
        }
        let section = self
            .picked()
            .map_or_else(|| t::CONVERSATIONS.get().to_owned(), |p| p.name.clone());
        list = list.push(container(panel_label(&section)).padding(Padding {
            top: look::DAY_PADDING,
            bottom: 2.0,
            left: metrics::NAV_ITEM_PADDING,
            right: 0.0,
        }));
        if shown.is_empty() {
            let empty = match self.hits {
                Some(_) => t::NOTHING_FOUND,
                None => t::NO_CONVERSATION,
            };
            list = list.push(
                container(ui::description(empty.get())).padding([0.0, metrics::NAV_ITEM_PADDING]),
            );
        }
        let today = day(appearance_config::epoch_now());
        let mut last_day = None;
        let label = |said: &str| {
            let label = text(said.to_owned())
                .size(look::excerpt_size())
                .font(typography::ui_semibold())
                .color(color::palette().text_tertiary);
            container(label).padding(Padding {
                top: look::DAY_PADDING,
                bottom: 2.0,
                left: metrics::NAV_ITEM_PADDING,
                right: 0.0,
            })
        };
        // The pinned ones first, under « Épinglées », unless a search ranks them (lot A-37).
        let ranked = self.hits.is_some();
        let (pinned, rest): (Vec<_>, Vec<_>) =
            shown.into_iter().partition(|(s, _)| s.pinned && !ranked);
        if !pinned.is_empty() {
            list = list.push(label(t::PINNED.get()));
        }
        let first_unpinned = pinned.len();
        for (index, (summary, excerpt)) in pinned.into_iter().chain(rest).enumerate() {
            let when = today
                .zip(day(summary.updated))
                .map(|(t, d)| look::Day::of(t, d));
            // Under their day, unless a search ranks them.
            if !ranked
                && index >= first_unpinned
                && let Some(when) = when
                && last_day.replace(when) != Some(when)
            {
                list = list.push(label(when.label()));
            }
            let active = self
                .open
                .as_ref()
                .is_some_and(|id| id.as_str() == summary.id);
            let title = if summary.title.is_empty() {
                t::UNTITLED.get().to_owned()
            } else {
                summary.title.clone()
            };
            let id = sherlock_conversations::Id::parse(&summary.id);
            // The words a search found, in the accent (lot A-52).
            let line = second_line(summary, excerpt, when).map(|line| {
                match ranked && excerpt.is_some_and(|e| e == line) {
                    true => highlights(&line, &self.query),
                    false => vec![(line, false)],
                }
            });
            let title = match ranked {
                true => highlights(&title, &self.query),
                false => vec![(title, false)],
            };
            let row = look::conversation_row_found(title, line, active, id.map(Message::Open));
            list = list.push(self.with_actions(&summary.id, row));
        }
        if !projects_first {
            list = list.push(Space::new().height(look::DAY_PADDING));
            list = list.push(self.projects_section());
        }
        let list = sherlock_ui::scroll::scroll(list).height(Length::Fill);
        // Sherlock's settings at the foot of the list (lot A-53).
        let settings: Element<'_, Message> = ui::nav_item(
            sherlock_ui::icon::Icon::Arrange,
            t::SETTINGS.get(),
            None,
            self.prefs,
            Some(Message::Settings),
        )
        .into();
        let side = column![new, search, list, settings]
            .spacing(metrics::GAP_TIGHT)
            .padding(Padding {
                top: 0.0,
                ..Padding::new(look::SIDEBAR_PADDING)
            });
        let side = column![
            container(self.sidebar_head()).padding([0.0, look::SIDEBAR_PADDING]),
            side
        ];
        let rule = container(Space::new())
            .width(metrics::BORDER_WIDTH)
            .height(Length::Fill)
            .style(look::divider);
        row![
            container(side)
                .width(look::SIDEBAR_WIDTH)
                .height(Length::Fill)
                .style(theme::sidebar),
            rule,
        ]
        .into()
    }

    /// The header, which is the window's title bar (lot SH-02): when the list is not beside
    /// it, the button that shows it and « Nouvelle conversation »; the title of the conversation
    /// open and where it is (a click renames it), the new name's field while it is renamed, the
    /// confirmation of a deletion; the context panel's button, the star and the bin; the
    /// window's buttons. A drag moves the window, a double click maximizes it.
    fn header(&self) -> Element<'_, Message> {
        use sherlock_ui::icon::Icon;
        let mut line = iced::widget::Row::new()
            .spacing(metrics::GAP_ICON)
            .align_y(Alignment::Center);
        if !self.list_beside() {
            line = line
                .push(ui::toolbar_button(
                    Icon::Sidebar,
                    t::SHOW_LIST.get(),
                    Some(Message::Sidebar),
                ))
                .push(ui::toolbar_button(
                    Icon::Compose,
                    t::NEW.get(),
                    Some(Message::New),
                ));
        }
        let open = self.open.is_some() && !self.prefs && self.settings.is_none();
        let title: Element<'_, Message> = match &self.renaming {
            Some(name) if open => row![
                ui::text_field(t::RENAME_FIELD.get(), name, Some(Message::RenameInput))
                    .id(RENAME)
                    .on_submit(Message::RenameDone),
                ui::primary_button(t::RENAME_DONE.get(), Some(Message::RenameDone)),
            ]
            .spacing(metrics::GAP_ICON)
            .align_y(Alignment::Center)
            .width(Length::Fill)
            .into(),
            _ if open && self.confirm_delete => row![
                ui::description(t::DELETE_LINE.get()).width(Length::Fill),
                ui::danger_button(t::DELETE_CONFIRM.get(), Some(Message::ConfirmDelete)),
            ]
            .spacing(metrics::GAP_ICON)
            .align_y(Alignment::Center)
            .width(Length::Fill)
            .into(),
            // A click on the title renames it (lot A-37).
            // Bare at rest, as a title; veiled under the pointer, as a button.
            _ if open => sherlock_ui::component::pressable(
                button(self.heading())
                    .padding([4.0, 6.0])
                    .style(|theme, status| match status {
                        button::Status::Active => button::Style {
                            background: None,
                            ..theme::toolbar_button(theme, status)
                        },
                        _ => theme::toolbar_button(theme, status),
                    })
                    .on_press(Message::Rename),
                true,
            ),
            _ => Space::new().into(),
        };
        line = line.push(container(title).width(Length::Fill).clip(true));
        if open && self.renaming.is_none() && !self.confirm_delete {
            let pinned = self.open_summary().is_some_and(|s| s.pinned);
            let pin = match pinned {
                true => t::UNPIN,
                false => t::PIN,
            };
            let panel = match self.panel {
                true => t::HIDE_PANEL,
                false => t::SHOW_PANEL,
            };
            line = line
                .push(ui::toolbar_toggle(
                    Icon::Inspector,
                    panel.get(),
                    self.panel,
                    Some(Message::Panel),
                ))
                .push(ui::toolbar_toggle(
                    Icon::Star,
                    pin.get(),
                    pinned,
                    Some(Message::Pin),
                ))
                .push(ui::toolbar_button(
                    Icon::Trash,
                    t::DELETE.get(),
                    Some(Message::Delete),
                ));
        }
        line = line.push(ui::window_controls(
            [t::MINIMIZE.get(), t::MAXIMIZE.get(), t::CLOSE.get()],
            [
                Message::Window(WindowAction::Minimize),
                Message::Window(WindowAction::Maximize),
                Message::Window(WindowAction::Close),
            ],
        ));
        let bar = container(line)
            .height(look::HEADER_HEIGHT)
            .width(Length::Fill)
            .padding([0.0, look::HEADER_PADDING])
            .align_y(Alignment::Center);
        let bar = mouse_area(bar)
            .on_press(Message::Window(WindowAction::Drag))
            .on_double_click(Message::Window(WindowAction::Maximize));
        // A hairline under it once a conversation scrolls below.
        let rule = container(Space::new())
            .height(metrics::BORDER_WIDTH)
            .width(Length::Fill)
            .style(match open {
                true => look::divider,
                false => look::thread,
            });
        column![bar, rule].into()
    }

    /// The title of the conversation open, semibold, and where it is after it, quieter: its
    /// project, or the launcher it came from (lot SH-02: one line, as a title bar's).
    fn heading(&self) -> Element<'_, Message> {
        let summary = self.open_summary();
        let title = summary
            .map(|s| s.title.clone())
            .filter(|title| !title.is_empty())
            .unwrap_or_else(|| t::UNTITLED.get().to_owned());
        let project = summary
            .and_then(|s| s.project.as_ref())
            .and_then(|id| self.projects.iter().find(|p| &p.id == id))
            .map(|p| p.name.clone());
        let from_launcher = summary.is_some_and(|s| s.source == Source::Launcher);
        let place = project.or_else(|| from_launcher.then(|| t::FROM_LAUNCHER.get().to_owned()));
        let mut heading = iced::widget::Row::new()
            .push(
                ui::ellipsis(title)
                    .font(typography::ui_semibold())
                    .size(look::header_title_size())
                    .color(color::palette().text_primary),
            )
            .spacing(metrics::GAP_TIGHT)
            .align_y(Alignment::Center);
        if let Some(place) = place {
            heading = heading.push(
                ui::ellipsis(format!("· {place}"))
                    .size(look::header_title_size())
                    .color(color::palette().text_tertiary),
            );
        }
        heading.into()
    }

    /// The conversation open, or the welcome, and the field; or a project's settings.
    fn conversation(&self) -> Element<'_, Message> {
        if self.grid && self.settings.is_none() {
            return container(self.project_grid())
                .width(Length::Fill)
                .height(Length::Fill)
                .style(look::thread)
                .into();
        }
        if self.prefs {
            return container(self.preferences())
                .width(Length::Fill)
                .height(Length::Fill)
                .style(look::thread)
                .into();
        }
        if let Some(settings) = &self.settings {
            return container(self.project_settings(settings))
                .width(Length::Fill)
                .height(Length::Fill)
                .style(look::thread)
                .into();
        }
        let content: Element<'_, Message> =
            if let (None, Some(project)) = (&self.open, self.picked()) {
                let open = Message::Project(Edit::Open(Some(project.id.clone())));
                let welcome = column![
                    text(project.name.clone())
                        .font(typography::title())
                        .size(look::welcome_size()),
                    ui::description(t::PROJECT_LINE.get()),
                    ui::secondary_button(t::PROJECT_SETTINGS.get(), Some(open)),
                ]
                .spacing(metrics::GAP_TIGHT)
                .align_x(Alignment::Center);
                container(welcome).center(Length::Fill).into()
            } else if self.open.is_none() {
                // The welcome holds the composer in its middle (lot SH-03).
                return self.welcome();
            } else {
                let parts = thread_with(&self.thread, self.now, true);
                // The words on the composer's width (lot SH-02).
                let parts = container(parts)
                    .max_width(look::THREAD_MAX_WIDTH + 2.0 * look::THREAD_PADDING)
                    .padding(look::THREAD_PADDING);
                // A conversation opened rises into place, as a page (lot A-50).
                let pose = self.opened.map_or(motion::Pose::REST, |at| {
                    motion::Appear::PAGE.entering(self.now.saturating_sub(at))
                });
                let parts = sherlock_ui::animated::reveal(parts)
                    .opacity(pose.opacity)
                    .offset(0.0, pose.offset);
                sherlock_ui::scroll::scroll(container(parts).center_x(Length::Fill))
                    .anchor_bottom()
                    .height(Length::Fill)
                    .width(Length::Fill)
                    .into()
            };
        column![content, self.composer()]
            .width(Length::Fill)
            .height(Length::Fill)
            .into()
    }

    /// The composer under the conversation, on the column's width (lot SH-02).
    fn composer(&self) -> Element<'_, Message> {
        container(self.composer_card())
            .center_x(Length::Fill)
            .padding(Padding {
                top: metrics::GAP_TIGHT,
                bottom: look::COMPOSER_PADDING,
                left: look::THREAD_PADDING,
                right: look::THREAD_PADDING,
            })
            .into()
    }

    /// The composer (lot SH-03): the files attached, the field, then its row: « Joindre des
    /// fichiers », the model, the keys, and « Envoyer » or « Arrêter »; what went wrong under it.
    /// The field takes two lines at rest and grows (« Entrée » sends, « Maj + Entrée » goes to
    /// the line), and stays writable while Sherlock answers: only sending waits (lot A-34).
    fn composer_card(&self) -> Element<'_, Message> {
        use sherlock_ui::icon::Icon;
        let waiting = self.thread.running || self.sending;
        let mentioning = self.mention.is_some();
        let field = iced::widget::text_editor(&self.field)
            .id(FIELD)
            .placeholder(t::FIELD.get())
            .on_action(Message::Edit)
            .key_binding(move |press| composer_keys(press, mentioning))
            .size(look::text_size())
            .font(typography::ui())
            .height(Length::Shrink)
            .min_height(look::COMPOSER_MIN_HEIGHT)
            .max_height(look::COMPOSER_MAX_HEIGHT)
            .padding([metrics::GAP_TIGHT, metrics::FIELD_PADDING])
            .style(look::composer_editor);
        // A round button (lot A-50): the arrow sends, the square stops.
        let action: Element<'_, Message> = if self.thread.running {
            look::send_button(Icon::Stop, t::STOP.get(), Some(Message::Stop)).into()
        } else {
            let send = (!self.composer.trim().is_empty() && !waiting).then_some(Message::Send);
            look::send_button(Icon::ArrowUp, t::SEND.get(), send).into()
        };
        let models: Vec<ModelChoice> = desktop_config::sherlock::Model::ALL
            .into_iter()
            .map(ModelChoice)
            .collect();
        let model = iced::widget::pick_list(models, Some(ModelChoice(self.model)), |m| {
            Message::Model(m.0)
        })
        .font(typography::ui())
        .text_size(look::action_size())
        .padding([4.0, metrics::GAP_TIGHT])
        .width(look::MODEL_WIDTH)
        .style(look::quiet_dropdown)
        .menu_style(theme::dropdown_menu);
        // « Agir » or « Expliquer » (lot SH-06a): in the second, only reads run.
        let mode = row![
            ui::chip(
                t::MODE_ACT.get(),
                !self.explain,
                Some(Message::Explain(false))
            ),
            ui::chip(
                t::MODE_EXPLAIN.get(),
                self.explain,
                Some(Message::Explain(true))
            ),
        ]
        .spacing(metrics::GAP_TIGHT);
        let mut controls = row![
            ui::toolbar_button(Icon::Plus, t::ATTACH.get(), Some(Message::Attach)),
            model,
            mode,
            space::horizontal(),
        ]
        .spacing(look::COMPOSER_ROW_GAP)
        .align_y(Alignment::Center);
        // The keys, while the column has room for them on the row.
        if self.column_width() >= look::HINT_FROM {
            controls = controls.push(
                text(t::HINT.get())
                    .size(look::hint_size())
                    .color(color::palette().text_tertiary),
            );
        }
        let controls = controls.push(action);
        let mut inside = Column::new().spacing(metrics::GAP_TIGHT / 2.0);
        if !self.attached.is_empty() {
            inside = inside.push(self.attachments());
        }
        if let Some(mention) = &self.mention {
            inside = inside.push(mention_list(mention));
        }
        let card = container(inside.push(field).push(controls))
            .padding(look::REQUEST_PADDING / 2.0)
            .width(Length::Fill)
            .style(look::composer);
        // Lifted a little above the conversation, as a card in a window.
        let card = sherlock_ui::surface::shadowed(
            card,
            look::COMPOSER_RADIUS,
            sherlock_ui::surface::Elevation::Card,
        );
        let mut under = Column::new().spacing(metrics::GAP_TIGHT).push(card);
        if self.explain {
            under = under.push(ui::description(t::EXPLAIN_LINE.get()));
        }
        // What went wrong, with a button that closes it (lot A-38).
        if let Some(notice) = self.notice {
            under = under.push(
                row![
                    ui::icon(
                        Icon::Warning,
                        metrics::ICON_SIZE_SMALL,
                        color::palette().amber_text
                    ),
                    ui::description(notice.get()).width(Length::Fill),
                    ui::icon_button(Icon::Close, t::DISMISS.get(), Some(Message::Dismiss)),
                ]
                .spacing(metrics::GAP_ICON)
                .align_y(Alignment::Center),
            );
        }
        container(under).max_width(look::THREAD_MAX_WIDTH).into()
    }
}

/// A card of the projects' grid (lot SH-08b): its tile, its words, a click.
fn project_card<'a>(
    glyph: sherlock_ui::icon::Icon,
    words: Element<'a, Message>,
    on_press: Message,
) -> Element<'a, Message> {
    let p = color::palette();
    let tile = container(ui::icon(glyph, metrics::ICON_SIZE, p.accent_text))
        .center(metrics::ICON_SIZE + 2.0 * metrics::GAP_TIGHT)
        .style(theme::inset);
    button(
        row![tile, words]
            .spacing(metrics::GAP_ICON)
            .align_y(Alignment::Center),
    )
    .width(Length::Fill)
    .padding(look::REQUEST_PADDING)
    .style(look::suggestion)
    .on_press(on_press)
    .into()
}

/// A model in the composer's dropdown, by its name (lot SH-03).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct ModelChoice(desktop_config::sherlock::Model);

impl std::fmt::Display for ModelChoice {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        let index = desktop_config::sherlock::Model::ALL
            .iter()
            .position(|m| *m == self.0)
            .unwrap_or_default();
        f.write_str(t::MODELS[index].0.get())
    }
}

/// « Entrée » sends the field, « Maj + Entrée » goes to the line; every other key as in any
/// field. While a mention's list shows (lot SH-06b), the arrows move in it and « Entrée » or
/// « Tab » picks.
fn composer_keys(
    press: iced::widget::text_editor::KeyPress,
    mentioning: bool,
) -> Option<iced::widget::text_editor::Binding<Message>> {
    use iced::keyboard::{Key, key::Named};
    use iced::widget::text_editor::{Binding, Status};
    let focused = matches!(press.status, Status::Focused { .. });
    if focused && mentioning && !press.modifiers.shift() {
        match press.key {
            Key::Named(Named::ArrowUp) => return Some(Binding::Custom(Message::MentionMove(-1))),
            Key::Named(Named::ArrowDown) => return Some(Binding::Custom(Message::MentionMove(1))),
            Key::Named(Named::Enter | Named::Tab) => {
                return Some(Binding::Custom(Message::MentionPick(None)));
            }
            _ => {}
        }
    }
    if focused && press.key == Key::Named(Named::Enter) && !press.modifiers.shift() {
        return Some(Binding::Custom(Message::Send));
    }
    Binding::from_key_press(press)
}

/// The files and folders a mention offers (lot SH-06b), each with its icon, as the list's
/// entries; the highlighted one in the green of the entry chosen; a click picks one.
fn mention_list(mention: &crate::mention::Mention) -> Element<'_, Message> {
    let rows = mention.entries.iter().enumerate().map(|(i, entry)| {
        let glyph = match entry.folder {
            true => sherlock_ui::icon::Icon::Folder,
            false => sherlock_ui::icon::Icon::Document,
        };
        ui::nav_item(
            glyph,
            entry.written.as_str(),
            None,
            i == mention.selected,
            Some(Message::MentionPick(Some(i))),
        )
        .into()
    });
    Column::with_children(rows).into()
}

impl App {
    /// The three steps before the first request (lot SH-08c), when Claude Code is missing or
    /// not logged in: installed, logged in, Sherlock ready. A step done has its check; the
    /// first one left has its button (the installation page, a terminal running `claude` to log
    /// in), then « Vérifier à nouveau ».
    fn setup_steps(&self) -> Option<Element<'_, Message>> {
        use crate::setup::Setup;
        use sherlock_ui::icon::Icon;
        let p = color::palette();
        let done = match self.setup {
            Setup::Missing => 0,
            Setup::LoggedOut => 1,
            Setup::Unknown | Setup::Ready => return None,
        };
        let mut list = Column::new().spacing(look::SUGGESTION_GAP + metrics::GAP_TIGHT);
        for (index, (title, line)) in t::SETUP_STEPS.iter().enumerate() {
            // A step done, its check; one left, its number.
            let mark: Element<'_, Message> = match index < done {
                true => ui::icon(Icon::Check, metrics::ICON_SIZE, p.accent_text).into(),
                false => container(
                    text((index + 1).to_string())
                        .font(typography::ui_medium())
                        .color(p.text_tertiary),
                )
                .center(metrics::ICON_SIZE)
                .into(),
            };
            let words = column![
                text(title.get()).font(typography::ui_medium()),
                ui::description(line.get()),
            ]
            .spacing(2)
            .width(Length::Fill);
            let mut step = row![mark, words]
                .spacing(metrics::GAP_ICON)
                .align_y(Alignment::Center);
            if index == done {
                let (label, fix) = match done {
                    0 => (t::SETUP_INSTALL, crate::outside::Fix::Install),
                    _ => (t::SETUP_LOGIN, crate::outside::Fix::Login),
                };
                step = step.push(ui::primary_button(label.get(), Some(Message::Fix(fix))));
            }
            list = list.push(step);
        }
        list = list.push(row![
            space::horizontal(),
            ui::secondary_button(t::SETUP_CHECK.get(), Some(Message::CheckSetup)),
        ]);
        Some(ui::card(list).width(Length::Fill).into())
    }

    /// Nothing open (lot SH-03): his head and « Que puis-je faire pour toi ? » over the
    /// composer in the middle of the column, four suggestions from the machine under it as
    /// cards (a click puts one in the field, to send or to change; nothing is sent), then the
    /// keys.
    fn welcome(&self) -> Element<'_, Message> {
        let p = color::palette();
        let head = AppIcon::Sherlock.at(look::WELCOME_MARK, 1.0);
        let cards: Vec<Element<'_, Message>> = crate::welcome::suggestions(self.machine)
            .into_iter()
            .map(|suggestion| {
                let tile = container(ui::icon(suggestion.icon, metrics::ICON_SIZE, p.accent_text))
                    .center(metrics::ICON_SIZE + 2.0 * metrics::GAP_TIGHT)
                    .style(theme::inset);
                let words = column![
                    ui::ellipsis(suggestion.title)
                        .font(typography::ui_semibold())
                        .width(Length::Fill),
                    ui::ellipsis(suggestion.line)
                        .size(look::excerpt_size())
                        .color(p.text_tertiary)
                        .width(Length::Fill),
                ]
                .spacing(2)
                .width(Length::Fill);
                button(
                    container(
                        row![tile, words]
                            .spacing(metrics::GAP_ICON)
                            .align_y(Alignment::Center),
                    )
                    .height(Length::Fill)
                    .align_y(Alignment::Center),
                )
                .width(Length::Fill)
                .height(look::SUGGESTION_HEIGHT)
                .padding([0.0, look::REQUEST_PADDING])
                .style(look::suggestion)
                .on_press(Message::Suggest(suggestion.request))
                .into()
            })
            .collect();
        // Claude Code missing or not logged in (lot SH-08c): the steps in place of the
        // suggestions, each with its check or its button; the user logs in, never Sherlock.
        if let Some(steps) = self.setup_steps() {
            return container(
                column![
                    svg(svg::Handle::from_memory(head.as_bytes()))
                        .width(look::WELCOME_MARK)
                        .height(look::WELCOME_MARK),
                    text(t::SETUP_TITLE.get())
                        .font(typography::title())
                        .size(look::welcome_size()),
                    ui::description(t::SETUP_LINE.get()),
                    Space::new().height(metrics::GAP_TIGHT),
                    steps,
                ]
                .spacing(metrics::GAP_TIGHT)
                .max_width(look::THREAD_MAX_WIDTH)
                .align_x(Alignment::Center),
            )
            .padding([0.0, look::THREAD_PADDING])
            .center(Length::Fill)
            .into();
        }
        let mut grid = Column::new().spacing(look::SUGGESTION_GAP);
        let mut cards = cards.into_iter();
        while let Some(first) = cards.next() {
            let mut line = iced::widget::Row::new()
                .spacing(look::SUGGESTION_GAP)
                .push(first);
            if let Some(second) = cards.next() {
                line = line.push(second);
            }
            grid = grid.push(line);
        }
        let welcome = column![
            svg(svg::Handle::from_memory(head.as_bytes()))
                .width(look::WELCOME_MARK)
                .height(look::WELCOME_MARK),
            text(t::WELCOME.get())
                .font(typography::title())
                .size(look::welcome_size()),
            Space::new().height(metrics::GAP_TIGHT),
            self.composer_card(),
            Space::new().height(metrics::GAP_TIGHT),
            grid,
            Space::new().height(metrics::GAP_TIGHT),
            text(t::WELCOME_LINE.get())
                .size(typography::small_size())
                .color(p.text_tertiary),
        ]
        .spacing(metrics::GAP_TIGHT)
        .max_width(look::THREAD_MAX_WIDTH)
        .align_x(Alignment::Center);
        container(welcome)
            .padding([0.0, look::THREAD_PADDING])
            .center(Length::Fill)
            .into()
    }

    /// The files attached to the next request (lot A-28f): each by its name, with a button
    /// that takes it off, and the line that says Sherlock reads them.
    fn attachments(&self) -> Element<'_, Message> {
        let mut chips = iced::widget::Row::new().spacing(metrics::GAP_TIGHT);
        for (index, path) in self.attached.iter().enumerate() {
            let name = std::path::Path::new(path)
                .file_name()
                .map_or_else(|| path.clone(), |n| n.to_string_lossy().into_owned());
            let chip = row![
                ui::ellipsis(name),
                ui::icon_button(
                    sherlock_ui::icon::Icon::Close,
                    t::REMOVE.get(),
                    Some(Message::Remove(index))
                ),
            ]
            .spacing(metrics::GAP_TIGHT)
            .align_y(Alignment::Center);
            chips = chips.push(
                container(chip)
                    .padding([0.0, metrics::NAV_ITEM_PADDING])
                    .style(theme::inset),
            );
        }
        // In line with the field's words.
        container(
            column![chips.wrap(), ui::description(t::ATTACHED.get())].spacing(metrics::GAP_TIGHT),
        )
        .padding([
            metrics::GAP_TIGHT,
            metrics::FIELD_PADDING - metrics::GAP_TIGHT,
        ])
        .into()
    }
}

/// The parts of a conversation, in order: each request on the right; under it, Sherlock's
/// mark, the stream of his steps and his words. What came live comes in (lot A-31). Inquiry's
/// panel of Sherlock (lot T-01) shows it without the actions under the answers.
pub fn thread(thread: &Thread, now: std::time::Duration) -> Element<'_, Message> {
    thread_in(thread, now, false, true)
}

/// The conversation, and with `actions` under each answer « Copier la réponse », and
/// « Réessayer » under the last one once it ended (lot A-34).
pub fn thread_with(
    thread: &Thread,
    now: std::time::Duration,
    actions: bool,
) -> Element<'_, Message> {
    thread_in(thread, now, actions, false)
}

/// The conversation; with `run`, a one-line shell block has « Exécuter » (Inquiry, lot SH-09).
fn thread_in(
    thread: &Thread,
    now: std::time::Duration,
    actions: bool,
    run: bool,
) -> Element<'_, Message> {
    let p = color::palette();
    let words = |said: &str| {
        text(said.to_owned())
            .size(look::text_size())
            .wrapping(text::Wrapping::WordOrGlyph)
    };
    let mut parts = Column::new().spacing(look::PART_GAP).width(Length::Fill);
    // The place of the request whose answer is shown.
    let mut asked: Option<usize> = None;
    for (place, part) in thread.parts.iter().enumerate() {
        if matches!(part, Part::Request(_)) {
            if actions && let Some(row) = asked.and_then(|from| answer_actions(thread, from, false))
            {
                parts = parts.push(row);
            }
            asked = Some(place);
        }
        let born = thread.born.get(&place).copied();
        let t = stream::arrived(born, now);
        // No mark above his words (lot SH-04): his answer starts the turn, as in the
        // assistants people know; his face stays on the welcome and beside his thinking.
        let shown: Element<'_, Message> = match part {
            Part::Request(asked) => {
                let inside = match thread.rendered.get(&place) {
                    Some(rendered) => crate::markdown::view(rendered.items(), run),
                    None => words(asked).into(),
                };
                let bubble = container(inside)
                    .padding(look::REQUEST_PADDING)
                    .style(look::request);
                container(bubble).align_right(Length::Fill).into()
            }
            Part::Said(said) => match thread.rendered.get(&place) {
                Some(rendered) => crate::markdown::view(rendered.items(), run),
                None => words(said).into(),
            },
            // Once ended, the steps fold into one line that opens them (lot A-51); live,
            // each shows. Inquiry's panel (without `actions`) shows them all.
            Part::Steps(steps) if actions && folds(steps, now) => {
                let open = thread.unfolded.contains(&place);
                let line = folded_steps(steps, open, place);
                match open {
                    true => column![line, work(thread, steps, place, now)]
                        .spacing(metrics::GAP_TIGHT)
                        .into(),
                    false => line,
                }
            }
            // Live, the plan's progress and the cards of the calls (lot SH-05).
            Part::Steps(steps) if actions => work(thread, steps, place, now),
            Part::Steps(steps) => stream::view(steps, now),
            Part::Failed(failure) => failure_card(*failure, actions),
        };
        parts = parts.push(
            sherlock_ui::animated::reveal(shown)
                .opacity(t)
                .offset(0.0, stream::APPEAR_OFFSET * (1.0 - t)),
        );
    }
    // A step that runs says it already: « Sherlock réfléchit… » only when none does.
    let busy = thread
        .parts
        .last()
        .is_some_and(|part| matches!(part, Part::Steps(steps) if steps.busy(now)));
    if !thread.writing.is_empty() {
        let t = stream::arrived(thread.writing_born, now);
        // The words being written, and under them a dot: more is coming (lot SH-04).
        parts = parts.push(
            sherlock_ui::animated::reveal(
                column![
                    crate::markdown::view(thread.writing_rendered.items(), run),
                    container(Space::new())
                        .width(look::CARET_WIDTH)
                        .height(look::CARET_HEIGHT)
                        .style(look::caret),
                ]
                .spacing(metrics::GAP_TIGHT),
            )
            .opacity(t),
        );
    } else if thread.running && !busy {
        parts = parts.push(
            row![
                mark(),
                ui::spinner(stream::MARK),
                words(t::THINKING.get()).color(p.text_tertiary),
            ]
            .spacing(metrics::GAP_ICON)
            .align_y(Alignment::Center),
        );
    }
    if actions
        && !thread.running
        && let Some(row) = asked.and_then(|from| answer_actions(thread, from, true))
    {
        parts = parts.push(row);
    }
    parts.into()
}

/// The quiet buttons under the answer to the request at `parts[from]`: « Copier la réponse »
/// when Sherlock said something, « Réessayer » under the `last` one.
fn answer_actions(thread: &Thread, from: usize, last: bool) -> Option<Element<'_, Message>> {
    let mut row = iced::widget::Row::new()
        .spacing(metrics::GAP_TIGHT)
        .align_y(Alignment::Center);
    let actions = answer_actions_of(thread, from, last);
    let any = !actions.is_empty();
    for (glyph, label, message) in actions {
        row = row.push(action(glyph, label, message));
    }
    // Pulled up to the words it acts on.
    any.then(|| {
        container(row)
            .padding(Padding {
                top: -look::PART_GAP + look::ACTION_GAP,
                ..Padding::ZERO
            })
            .into()
    })
}

/// The buttons under the answer to the request at `parts[from]`, in order: each its icon, its
/// words (its tooltip) and what it does.
pub fn answer_actions_of(
    thread: &Thread,
    from: usize,
    last: bool,
) -> Vec<(sherlock_ui::icon::Icon, &'static str, Message)> {
    let answer = thread.answer_after(from);
    let mut actions = Vec::new();
    if !answer.is_empty() {
        actions.push((
            sherlock_ui::icon::Icon::Copy,
            t::COPY_ANSWER.get(),
            Message::Copy(answer),
        ));
    }
    if last {
        actions.push((
            sherlock_ui::icon::Icon::Restart,
            t::RETRY.get(),
            Message::Retry,
        ));
    }
    actions
}

impl App {
    /// What the buttons under the last answer say, as `thread_with` shows them: none while
    /// Sherlock answers (lot A-50: their words are tooltips).
    pub fn last_answer_actions(&self) -> Vec<&'static str> {
        let last = self
            .thread
            .parts
            .iter()
            .rposition(|part| matches!(part, Part::Request(_)));
        match last {
            Some(from) if !self.thread.running => answer_actions_of(&self.thread, from, true)
                .into_iter()
                .map(|(_, label, _)| label)
                .collect(),
            _ => Vec::new(),
        }
    }

    /// What the round button of the field says: « Arrêter » while a request runs, else
    /// « Envoyer ».
    pub fn composer_action(&self) -> &'static str {
        match self.thread.running {
            true => t::STOP.get(),
            false => t::SEND.get(),
        }
    }
}

/// The work of a request in the application (lot SH-05): how far its plan is, on one line
/// that opens the context panel, then its calls as cards, each opened by a click.
fn work<'a>(
    thread: &'a Thread,
    steps: &'a stream::Steps,
    place: usize,
    now: std::time::Duration,
) -> Element<'a, Message> {
    let p = color::palette();
    let mut work = Column::new()
        .spacing(metrics::GAP_TIGHT)
        .width(Length::Fill);
    let plan = steps.plan();
    if !plan.is_empty() {
        let done = plan
            .iter()
            .filter(|l| l.state == stream::State::Done)
            .count();
        let line = row![
            ui::icon(sherlock_ui::icon::Icon::Rows, stream::MARK, p.text_tertiary),
            text(format!(
                "{} · {}",
                t::PANEL_PLAN.get(),
                t::plan_progress(done, plan.len())
            ))
            .size(stream::text_size())
            .color(p.text_secondary),
            ui::icon(
                sherlock_ui::icon::Icon::Chevron,
                stream::MARK,
                p.text_tertiary
            ),
        ]
        .spacing(metrics::GAP_ICON)
        .align_y(Alignment::Center);
        work = work.push(
            button(line)
                .padding([2.0, stream::LINE_PADDING])
                .on_press(Message::Panel)
                .style(theme::icon_button),
        );
    }
    work.push(sherlock_ui::sherlock::cards::view(
        steps,
        now,
        |index| thread.cards_open.contains(&(place, index)),
        move |index| Message::Card(place, index),
    ))
    .into()
}

/// Whether a stream of steps folds into one line (lot A-51): it ended (none runs nor waits
/// for the consent) and holds more than one step.
pub fn folds(steps: &stream::Steps, now: std::time::Duration) -> bool {
    use stream::State;
    steps.lines.len() > 1
        && steps
            .lines
            .iter()
            .all(|line| !matches!(line.shown(now), State::Running | State::Waiting))
}

/// An ended stream folded into one line (lot A-51): a green check when every step was done, a
/// salmon cross when one was refused or failed, a grey one when the request stopped first;
/// how many steps; the chevron that opens them.
fn folded_steps(steps: &stream::Steps, open: bool, place: usize) -> Element<'static, Message> {
    use stream::State;
    let p = color::palette();
    let states = || steps.lines.iter().map(|line| line.state);
    let (glyph, tint) = if states().all(|s| s == State::Done) {
        (sherlock_ui::icon::Icon::Check, p.accent_text)
    } else if states().any(|s| matches!(s, State::Failed | State::Refused)) {
        (sherlock_ui::icon::Icon::Close, p.salmon_text)
    } else {
        (sherlock_ui::icon::Icon::Close, p.text_tertiary)
    };
    let chevron = match open {
        true => sherlock_ui::icon::Icon::ChevronDown,
        false => sherlock_ui::icon::Icon::Chevron,
    };
    let line = row![
        ui::icon(glyph, stream::MARK, tint),
        text(t::steps_count(steps.lines.len()))
            .size(stream::text_size())
            .color(p.text_secondary),
        ui::icon(chevron, stream::MARK, p.text_tertiary),
    ]
    .spacing(metrics::GAP_ICON)
    .align_y(Alignment::Center);
    let label = match open {
        true => t::FOLD.get(),
        false => t::UNFOLD.get(),
    };
    iced::widget::tooltip(
        sherlock_ui::component::pressable(
            button(line)
                .padding([2.0, stream::LINE_PADDING])
                .on_press(Message::Fold(place))
                .style(theme::icon_button),
            true,
        ),
        container(text(label).size(typography::small_size()))
            .padding(metrics::GAP_TIGHT)
            .style(theme::tooltip),
        iced::widget::tooltip::Position::Bottom,
    )
    .into()
}

/// A quiet button under an answer (lot A-50): its icon, its words as its tooltip.
fn action(
    glyph: sherlock_ui::icon::Icon,
    label: &'static str,
    message: Message,
) -> Element<'static, Message> {
    // The one that copies turns into a check for a moment (lot UX-33).
    if glyph == sherlock_ui::icon::Icon::Copy {
        return sherlock_ui::confirm::copy_icon_button(label, Some(message)).into();
    }
    ui::icon_button(glyph, label, Some(message)).into()
}

/// Why a request has no answer (lot A-38): stopped or interrupted, a quiet line; anything
/// else a soft amber card with its warning, and with `actions` the button that fixes it when
/// one does (the network's settings, Claude Code opened to log in, its installation page).
fn failure_card(failure: Failure, actions: bool) -> Element<'static, Message> {
    let p = color::palette();
    let said = text(failure_text(failure))
        .size(look::text_size())
        .wrapping(text::Wrapping::WordOrGlyph);
    if matches!(failure, Failure::Stopped | Failure::Interrupted) {
        return said.color(p.text_secondary).into();
    }
    let fix = match failure {
        Failure::Offline => Some((t::FIX_NETWORK, crate::outside::Fix::Network)),
        Failure::NotLoggedIn => Some((t::FIX_LOGIN, crate::outside::Fix::Login)),
        Failure::NotInstalled => Some((t::FIX_INSTALL, crate::outside::Fix::Install)),
        _ => None,
    };
    let mut inside = column![
        row![
            ui::icon(
                sherlock_ui::icon::Icon::Warning,
                metrics::ICON_SIZE,
                p.amber_text
            ),
            said.width(Length::Fill),
        ]
        .spacing(metrics::GAP_ICON)
        .align_y(Alignment::Start)
    ]
    .spacing(metrics::GAP_TIGHT);
    if actions && let Some((label, fix)) = fix {
        inside = inside.push(
            container(ui::secondary_button(label.get(), Some(Message::Fix(fix)))).padding(
                Padding {
                    left: metrics::ICON_SIZE + metrics::GAP_ICON,
                    ..Padding::ZERO
                },
            ),
        );
    }
    container(inside)
        .padding(look::FAILURE_PADDING)
        .width(Length::Fill)
        .style(look::failure)
        .into()
}

/// Sherlock's head beside « Sherlock réfléchit… » (lot SH-04: no longer above each answer).
fn mark() -> Element<'static, Message> {
    let head = AppIcon::Sherlock.at(look::MARK_SIZE, 1.0);
    svg(svg::Handle::from_memory(head.as_bytes()))
        .width(look::MARK_SIZE)
        .height(look::MARK_SIZE)
        .into()
}

impl App {
    /// A row of the list with its actions (lot A-52): under the pointer, or held open by a
    /// right click, the star, the pen and the bin beside it.
    fn with_actions<'a>(
        &'a self,
        id: &str,
        row: sherlock_ui::component::Control<'a, Message>,
    ) -> Element<'a, Message> {
        let shown = self.hovered.as_deref() == Some(id) || self.menu.as_deref() == Some(id);
        let mut line = iced::widget::Row::new()
            .push(row)
            .align_y(Alignment::Center)
            .spacing(metrics::GAP_TIGHT / 2.0);
        if shown {
            for (glyph, label, action) in row_actions(self.is_pinned(id)) {
                line = line.push(ui::icon_button(
                    glyph,
                    label,
                    Some(Message::Row(id.to_owned(), action)),
                ));
            }
        }
        mouse_area(line)
            .on_enter(Message::Hover(id.to_owned()))
            .on_exit(Message::Unhover(id.to_owned()))
            .on_right_press(Message::RowMenu(id.to_owned()))
            .into()
    }
}

/// A row's actions, in order (lot A-52): the star that pins it or unpins it (`pinned`), the
/// pen that renames it, the bin that deletes it.
pub fn row_actions(
    pinned: bool,
) -> [(sherlock_ui::icon::Icon, &'static str, crate::app::RowAction); 3] {
    use crate::app::RowAction;
    use sherlock_ui::icon::Icon;
    let pin = match pinned {
        true => t::UNPIN.get(),
        false => t::PIN.get(),
    };
    [
        (Icon::Star, pin, RowAction::Pin),
        (Icon::Compose, t::RENAME.get(), RowAction::Rename),
        (Icon::Trash, t::DELETE.get(), RowAction::Delete),
    ]
}

/// `line` in pieces, each with whether a word of `query` is there (lot A-52): compared as the
/// search does, in lower case and without accents, one character of `line` at a time.
pub fn highlights(line: &str, query: &str) -> Vec<(String, bool)> {
    use sherlock_conversations::fold::fold;
    // Each character's folded form, and where it starts in the folded line.
    let chars: Vec<char> = line.chars().collect();
    let mut folded = String::new();
    let mut starts = Vec::with_capacity(chars.len());
    for c in &chars {
        starts.push(folded.len());
        folded.push_str(&fold(&c.to_string()));
    }
    let mut found = vec![false; chars.len()];
    for word in query.split_whitespace().map(fold).filter(|w| !w.is_empty()) {
        let mut from = 0;
        while let Some(at) = folded[from..].find(&word) {
            let (begin, end) = (from + at, from + at + word.len());
            for (index, start) in starts.iter().enumerate() {
                if *start >= begin && *start < end {
                    found[index] = true;
                }
            }
            from = end;
        }
    }
    let mut pieces: Vec<(String, bool)> = Vec::new();
    for (c, on) in chars.into_iter().zip(found) {
        match pieces.last_mut() {
            Some((words, was)) if *was == on => words.push(c),
            _ => pieces.push((c.to_string(), on)),
        }
    }
    pieces
}

/// Days since 1970 in the local time zone, for `epoch`.
fn day(epoch: i64) -> Option<i64> {
    let tm = appearance_config::local(epoch).ok()?;
    Some((epoch + tm.tm_gmtoff).div_euclid(86_400))
}

/// The second line of a conversation in the list: the line a search found, unless it only
/// repeats the title; else its time today or yesterday, and « lanceur » when it came from there.
fn second_line(
    summary: &sherlock_conversations::Summary,
    excerpt: Option<&str>,
    when: Option<look::Day>,
) -> Option<String> {
    if let Some(excerpt) = excerpt.filter(|e| *e != summary.title) {
        return Some(excerpt.to_owned());
    }
    let time = matches!(when, Some(look::Day::Today | look::Day::Yesterday))
        .then(|| appearance_config::local(summary.updated).ok())
        .flatten()
        .map(|tm| {
            sherlock_ui::i18n::Region::current().clock(
                u8::try_from(tm.tm_hour).unwrap_or_default(),
                u8::try_from(tm.tm_min).unwrap_or_default(),
            )
        });
    let from = (summary.source == Source::Launcher).then(|| t::FROM_LAUNCHER.get().to_owned());
    match (time, from) {
        (Some(time), Some(from)) => Some(format!("{time} · {from}")),
        (time, from) => time.or(from),
    }
}

/// Why a request has no answer, in the session's language.
fn failure_text(failure: Failure) -> &'static str {
    match failure {
        Failure::Offline => steps::OFFLINE.get(),
        Failure::NotInstalled => steps::NOT_INSTALLED.get(),
        Failure::NotLoggedIn => steps::NOT_LOGGED_IN.get(),
        Failure::NoSherlockd => steps::NO_SHERLOCKD.get(),
        Failure::Other => steps::FAILED_ANSWER.get(),
        Failure::Stopped => t::STOPPED.get(),
        Failure::Interrupted => t::INTERRUPTED.get(),
    }
}

impl App {
    /// « Projets »: each project, chosen by a click (a second click shows every
    /// conversation again), then « Nouveau projet » (lot A-28g).
    fn projects_section(&self) -> Element<'_, Message> {
        // « Projets », a quiet button: the projects as cards (lot SH-08b).
        let label = button(panel_label(t::PROJECTS.get()))
            .padding(0)
            .style(iced::widget::button::text)
            .on_press(Message::ProjectGrid);
        let mut section = column![container(label).padding(Padding {
            top: look::DAY_PADDING,
            bottom: 2.0,
            left: metrics::NAV_ITEM_PADDING,
            right: 0.0,
        })]
        .spacing(look::ROW_GAP);
        if self.project.is_some() {
            section = section.push(ui::nav_item_with(
                Space::new().width(0),
                t::ALL_CONVERSATIONS.get(),
                None,
                false,
                Some(Message::Project(Edit::Pick(None))),
            ));
        }
        for project in &self.projects {
            let active = self.project.as_ref() == Some(&project.id);
            let pick = (!active).then(|| project.id.clone());
            // How many conversations it holds, on the right (lot A-31c).
            let count = self
                .list
                .iter()
                .filter(|s| s.project.as_ref() == Some(&project.id))
                .count();
            section = section.push(ui::nav_item_owned(
                sherlock_ui::icon::Icon::Folder,
                project.name.clone(),
                (count > 0).then(|| count.to_string()),
                active,
                Some(Message::Project(Edit::Pick(pick))),
            ));
        }
        section
            .push(ui::nav_item_with(
                Space::new().width(0),
                t::NEW_PROJECT.get(),
                None,
                false,
                Some(Message::Project(Edit::Open(None))),
            ))
            .into()
    }

    /// The projects as a grid of cards (lot SH-08b): each its name, its folder, how many
    /// conversations it holds and when it was last spoken in; a click chooses it, as in the
    /// list. « Nouveau projet » last. « Échap » closes the grid.
    fn project_grid(&self) -> Element<'_, Message> {
        use sherlock_ui::icon::Icon;
        let p = color::palette();
        let today = day(appearance_config::epoch_now());
        let home = std::env::var("HOME").unwrap_or_default();
        let mut cards: Vec<Element<'_, Message>> = Vec::new();
        for project in &self.projects {
            let held: Vec<_> = self
                .list
                .iter()
                .filter(|s| s.project.as_ref() == Some(&project.id))
                .collect();
            let last = held.iter().map(|s| s.updated).max();
            let when = last
                .and_then(day)
                .zip(today)
                .map(|(d, t)| look::Day::of(t, d).label());
            let line = t::project_card_line(held.len(), when);
            let folder = project
                .folder
                .as_deref()
                .map(|f| match f.strip_prefix(&home) {
                    Some(rest) if !home.is_empty() => format!("~{rest}"),
                    _ => f.to_owned(),
                })
                .unwrap_or_else(|| t::NO_FOLDER.get().to_owned());
            let words = column![
                ui::ellipsis(project.name.as_str())
                    .font(typography::ui_semibold())
                    .width(Length::Fill),
                ui::ellipsis(folder)
                    .size(look::excerpt_size())
                    .color(p.text_secondary)
                    .width(Length::Fill),
                ui::ellipsis(line)
                    .size(look::excerpt_size())
                    .color(p.text_tertiary)
                    .width(Length::Fill),
            ]
            .spacing(2);
            cards.push(project_card(
                Icon::Folder,
                words.into(),
                Message::Project(Edit::Pick(Some(project.id.clone()))),
            ));
        }
        cards.push(project_card(
            Icon::Plus,
            text(t::NEW_PROJECT.get())
                .font(typography::ui_semibold())
                .into(),
            Message::Project(Edit::Open(None)),
        ));
        let mut grid = Column::new().spacing(look::SUGGESTION_GAP);
        let mut cards = cards.into_iter().peekable();
        while cards.peek().is_some() {
            let mut line = iced::widget::Row::new().spacing(look::SUGGESTION_GAP);
            for _ in 0..2 {
                line = match cards.next() {
                    Some(card) => line.push(card),
                    None => line.push(Space::new().width(Length::Fill)),
                };
            }
            grid = grid.push(line);
        }
        let page = column![
            text(t::PROJECTS.get())
                .font(typography::title())
                .size(look::welcome_size()),
            ui::description(t::PROJECTS_LINE.get()),
            Space::new().height(metrics::GAP_TIGHT),
            grid,
        ]
        .spacing(metrics::GAP_TIGHT);
        let page = container(page)
            .max_width(look::SETTINGS_MAX_WIDTH)
            .padding(look::THREAD_PADDING);
        sherlock_ui::scroll::scroll(container(page).center_x(Length::Fill))
            .height(Length::Fill)
            .into()
    }

    /// A project's settings: its name, its folder, its instructions, the facts of its memory;
    /// « Garder », « Annuler », « Supprimer le projet » and the question of its conversations.
    fn project_settings<'a>(
        &'a self,
        settings: &'a crate::project::Settings,
    ) -> Element<'a, Message> {
        fn name(value: String) -> Message {
            Message::Project(Edit::Name(value))
        }
        fn folder(value: String) -> Message {
            Message::Project(Edit::Folder(value))
        }
        let mut form = column![
            text(t::PROJECT_SETTINGS.get())
                .font(typography::title())
                .size(look::welcome_size()),
            ui::section_label(t::PROJECT_NAME.get()),
            ui::text_field(t::PROJECT_NAME.get(), &settings.name, Some(name)),
            ui::section_label(t::PROJECT_FOLDER_LABEL.get()),
            ui::text_field(t::PROJECT_FOLDER.get(), &settings.folder, Some(folder)),
            ui::description(t::PROJECT_FOLDER_LINE.get()),
            ui::section_label(t::PROJECT_INSTRUCTIONS.get()),
            iced::widget::text_editor(&settings.instructions)
                .on_action(|action| Message::Project(Edit::Instructions(action)))
                .height(look::INSTRUCTIONS_HEIGHT)
                .style(look::editor),
            ui::description(t::PROJECT_INSTRUCTIONS_LINE.get()),
        ]
        .spacing(metrics::GAP_TIGHT);
        if settings.id.is_some() {
            form = form.push(ui::section_label(t::PROJECT_MEMORY.get()));
            if settings.facts.is_empty() {
                form = form.push(ui::description(t::PROJECT_MEMORY_EMPTY.get()));
            }
            for (index, fact) in settings.facts.iter().enumerate() {
                let forget = Message::Project(Edit::Forget(index));
                form = form.push(
                    row![
                        ui::body(fact.clone()).width(Length::Fill),
                        ui::secondary_button(t::FORGET.get(), Some(forget)),
                    ]
                    .spacing(metrics::GAP_ICON)
                    .align_y(Alignment::Center),
                );
            }
        }
        if settings.invalid {
            form = form.push(ui::description(t::PROJECT_INVALID.get()));
        }
        let save = (!settings.name.trim().is_empty()).then_some(Message::Project(Edit::Save));
        let mut actions = row![
            ui::primary_button(t::PROJECT_SAVE.get(), save),
            ui::secondary_button(
                t::PROJECT_CANCEL.get(),
                Some(Message::Project(Edit::Cancel))
            ),
            space::horizontal(),
        ]
        .spacing(metrics::GAP_ICON)
        .align_y(Alignment::Center);
        if settings.id.is_some() && !settings.confirm_delete {
            let delete = Message::Project(Edit::Delete);
            actions = actions.push(ui::danger_button(t::PROJECT_DELETE.get(), Some(delete)));
        }
        form = form.push(actions);
        if settings.confirm_delete {
            form = form.push(
                row![
                    ui::description(t::PROJECT_DELETE_LINE.get()).width(Length::Fill),
                    ui::danger_button(
                        t::PROJECT_DELETE_ALL.get(),
                        Some(Message::Project(Edit::ConfirmDelete(true)))
                    ),
                    ui::secondary_button(
                        t::PROJECT_DELETE_KEEP.get(),
                        Some(Message::Project(Edit::ConfirmDelete(false)))
                    ),
                ]
                .spacing(metrics::GAP_ICON)
                .align_y(Alignment::Center),
            );
        }
        let form = container(form)
            .max_width(look::SETTINGS_MAX_WIDTH)
            .padding(look::THREAD_PADDING);
        sherlock_ui::scroll::scroll(container(form).center_x(Length::Fill))
            .height(Length::Fill)
            .into()
    }
}

impl App {
    /// Sherlock's settings (lot A-53): the model of Claude Code, each with what it is for, the
    /// one chosen marked; then the way to the rest of his settings in Control Room.
    fn preferences(&self) -> Element<'_, Message> {
        use desktop_config::sherlock::Model;
        let mut form = column![
            text(t::SETTINGS_TITLE.get())
                .font(typography::title())
                .size(look::welcome_size()),
            ui::section_label(t::MODEL.get()),
            ui::description(t::MODEL_LINE.get()),
        ]
        .spacing(metrics::GAP_TIGHT);
        let mut models = Column::new().spacing(metrics::GAP_TIGHT);
        for (model, (name, line)) in Model::ALL.into_iter().zip(t::MODELS) {
            models = models.push(
                row![
                    ui::radio(name.get(), self.model == model, Some(Message::Model(model))),
                    ui::description(line.get()),
                ]
                .spacing(metrics::GAP_ICON)
                .align_y(Alignment::Center),
            );
        }
        form = form.push(ui::card(models).width(Length::Fill));
        // The user's MCP servers and their state (lot SH-08a), managed in Control Room.
        form = form.push(Space::new().height(metrics::GAP_TIGHT));
        form = form.push(ui::section_label(t::SERVERS.get()));
        form = form.push(ui::description(t::SERVERS_LINE.get()));
        let mut servers = Column::new().spacing(metrics::GAP_TIGHT);
        if self.servers.is_empty() {
            servers = servers.push(ui::description(t::NO_SERVERS.get()));
        }
        for server in &self.servers {
            servers = servers.push(
                row![
                    text(server.name.as_str())
                        .font(typography::ui_medium())
                        .width(Length::Fill),
                    ui::description(server.state.said()),
                ]
                .spacing(metrics::GAP_ICON)
                .align_y(Alignment::Center),
            );
        }
        let manage = ui::secondary_button(
            t::MORE_SETTINGS.get(),
            Some(Message::Fix(crate::outside::Fix::Settings)),
        );
        servers = servers.push(
            row![
                ui::description(t::MORE_SETTINGS_LINE.get()).width(Length::Fill),
                manage
            ]
            .spacing(metrics::GAP_ICON)
            .align_y(Alignment::Center),
        );
        form = form.push(ui::card(servers).width(Length::Fill));
        // What asks the user, and where (lot SH-08a): the consent window is the system's.
        form = form.push(Space::new().height(metrics::GAP_TIGHT));
        form = form.push(ui::section_label(t::PERMISSIONS.get()));
        form = form.push(
            ui::card(
                column![
                    ui::description(t::PERMISSIONS_READ.get()),
                    ui::description(t::PERMISSIONS_ACT.get()),
                    ui::description(t::PERMISSIONS_ALWAYS.get()),
                ]
                .spacing(metrics::GAP_TIGHT),
            )
            .width(Length::Fill),
        );
        // About (lot SH-08a).
        form = form.push(Space::new().height(metrics::GAP_TIGHT));
        form = form.push(ui::section_label(t::ABOUT.get()));
        form = form.push(ui::description(t::about(env!("CARGO_PKG_VERSION"))));
        let form = container(form)
            .max_width(look::SETTINGS_MAX_WIDTH)
            .padding(look::THREAD_PADDING);
        sherlock_ui::scroll::scroll(container(form).center_x(Length::Fill))
            .height(Length::Fill)
            .into()
    }

    /// The context panel (lot SH-02): beside the conversation or over it, its name and the
    /// button that closes it, then the conversation's project, its plan as a checklist that
    /// follows the broker, its files, and the journal (lot A-28e, which took the
    /// conversation's place before).
    fn context_panel(&self) -> Element<'_, Message> {
        let head = row![
            text(t::PANEL.get())
                .font(typography::ui_semibold())
                .size(look::header_title_size()),
            space::horizontal(),
            ui::toolbar_button(
                sherlock_ui::icon::Icon::Close,
                t::HIDE_PANEL.get(),
                Some(Message::Panel)
            ),
        ]
        .align_y(Alignment::Center);
        let head = container(head)
            .height(look::HEADER_HEIGHT)
            .padding([0.0, look::PANEL_PADDING])
            .align_y(Alignment::Center);
        let sections = column![
            self.panel_project(),
            self.panel_plan(),
            self.panel_files(),
            self.panel_journal(),
        ]
        .spacing(look::PANEL_GAP)
        .padding(Padding {
            top: metrics::GAP_TIGHT,
            ..Padding::new(look::PANEL_PADDING)
        })
        .width(Length::Fill);
        let rule = container(Space::new())
            .width(metrics::BORDER_WIDTH)
            .height(Length::Fill)
            .style(look::divider);
        let inside = column![
            head,
            sherlock_ui::scroll::scroll(sections).height(Length::Fill)
        ];
        row![
            rule,
            container(inside)
                .width(look::PANEL_WIDTH)
                .height(Length::Fill)
                .style(theme::sidebar),
        ]
        .into()
    }

    /// The conversation's project, chosen here (lot A-28g's dropdown, out of the header).
    fn panel_project(&self) -> Element<'_, Message> {
        let mut section = column![panel_label(t::PANEL_PROJECT.get())]
            .spacing(metrics::GAP_TIGHT)
            .width(Length::Fill);
        section = section.push(ui::dropdown(
            self.places(),
            self.place(),
            |place| Message::Project(Edit::Move(place)),
            look::PANEL_WIDTH - 2.0 * look::PANEL_PADDING,
        ));
        if self
            .open_summary()
            .is_some_and(|s| s.source == Source::Launcher)
        {
            section = section.push(ui::description(t::FROM_LAUNCHER.get()));
        }
        section.into()
    }

    /// The plan of the last request as a checklist: each step with the state of the call that
    /// took it, and how far it is.
    fn panel_plan(&self) -> Element<'_, Message> {
        use stream::State;
        let p = color::palette();
        let plan = self
            .thread
            .parts
            .iter()
            .rev()
            .find_map(|part| match part {
                Part::Steps(steps) if !steps.plan().is_empty() => Some(steps.plan()),
                _ => None,
            })
            .unwrap_or_default();
        let done = plan.iter().filter(|l| l.state == State::Done).count();
        let mut title =
            row![panel_label(t::PANEL_PLAN.get()), space::horizontal()].align_y(Alignment::Center);
        if !plan.is_empty() {
            title = title.push(
                text(t::plan_progress(done, plan.len()))
                    .size(typography::small_size())
                    .color(p.text_tertiary),
            );
        }
        let mut section = column![title]
            .spacing(metrics::GAP_TIGHT)
            .width(Length::Fill);
        if plan.is_empty() {
            return section.push(ui::description(t::PANEL_NO_PLAN.get())).into();
        }
        for line in plan {
            let state = line.shown(self.now);
            let mark: Element<'_, Message> = match state {
                State::Running => ui::spinner(stream::MARK),
                State::Waiting => {
                    ui::icon(sherlock_ui::icon::Icon::Lock, stream::MARK, p.amber_text).into()
                }
                State::Done => {
                    ui::icon(sherlock_ui::icon::Icon::Check, stream::MARK, p.accent_text).into()
                }
                State::Failed | State::Refused => {
                    ui::icon(sherlock_ui::icon::Icon::Close, stream::MARK, p.salmon_text).into()
                }
                State::Stopped => ui::icon(
                    sherlock_ui::icon::Icon::Close,
                    stream::MARK,
                    p.text_tertiary,
                )
                .into(),
                State::Planned => container(Space::new())
                    .width(stream::RING)
                    .height(stream::RING)
                    .style(look::plan_ring)
                    .into(),
            };
            let tint = match state {
                State::Planned | State::Stopped => p.text_tertiary,
                State::Done => p.text_secondary,
                _ => p.text_primary,
            };
            let mut words = column![
                text(line.text.as_str())
                    .size(stream::text_size())
                    .color(tint)
                    .wrapping(text::Wrapping::WordOrGlyph)
            ];
            if let Some(word) = state.word() {
                let tint = match state {
                    State::Waiting => p.amber_text,
                    State::Failed | State::Refused => p.salmon_text,
                    _ => p.text_tertiary,
                };
                words = words.push(text(word).size(stream::word_size()).color(tint));
            }
            section = section.push(
                row![
                    container(mark).center(stream::MARK_BOX),
                    words.width(Length::Fill)
                ]
                .spacing(metrics::GAP_ICON)
                .align_y(Alignment::Start),
            );
        }
        section.into()
    }

    /// The files attached to the conversation: each by its name, its folder under it.
    fn panel_files(&self) -> Element<'_, Message> {
        let p = color::palette();
        let mut section = column![panel_label(t::PANEL_FILES.get())]
            .spacing(metrics::GAP_TIGHT)
            .width(Length::Fill);
        if self.attached.is_empty() {
            return section
                .push(ui::description(t::PANEL_NO_FILES.get()))
                .into();
        }
        for path in &self.attached {
            let path = std::path::Path::new(path);
            let name = path.file_name().map_or_else(
                || path.display().to_string(),
                |n| n.to_string_lossy().into(),
            );
            let folder = path
                .parent()
                .map(|f| f.display().to_string())
                .unwrap_or_default();
            section = section.push(
                row![
                    ui::icon(
                        sherlock_ui::icon::Icon::Document,
                        metrics::ICON_SIZE_SMALL,
                        p.text_secondary
                    ),
                    column![
                        ui::ellipsis(name).width(Length::Fill),
                        ui::ellipsis(folder)
                            .size(look::excerpt_size())
                            .color(p.text_tertiary)
                            .width(Length::Fill),
                    ]
                    .width(Length::Fill),
                ]
                .spacing(metrics::GAP_ICON)
                .align_y(Alignment::Center),
            );
        }
        section.into()
    }

    /// The journal (lot A-28e), as in the launcher's panel: « Tout ce que Sherlock fait est
    /// noté », « Cette conversation » or « Tout », then each decision, the newest first, with
    /// its time, on two lines at most.
    fn panel_journal(&self) -> Element<'_, Message> {
        let p = color::palette();
        let all = self.journal_all;
        let filters = row![
            ui::chip(
                steps::THIS_CONVERSATION.get(),
                !all,
                Some(Message::JournalAll(false))
            ),
            ui::chip(
                steps::EVERYTHING.get(),
                all,
                Some(Message::JournalAll(true))
            ),
        ]
        .spacing(metrics::GAP_TIGHT);
        let mut list = column![
            panel_label(steps::JOURNAL.get()),
            ui::description(steps::JOURNAL_SUBTITLE.get()),
            filters
        ]
        .spacing(metrics::GAP_TIGHT)
        .width(Length::Fill);
        let shown = self.journal_shown();
        if shown.is_empty() {
            list = list.push(ui::description(steps::JOURNAL_EMPTY.get()));
        }
        for entry in shown {
            list = list.push(
                row![
                    text(crate::journal::time(entry))
                        .size(typography::small_size())
                        .color(p.text_tertiary)
                        .width(look::JOURNAL_TIME),
                    text(crate::journal::line(entry))
                        .size(typography::small_size())
                        .wrapping(text::Wrapping::WordOrGlyph)
                        .width(Length::Fill),
                ]
                .spacing(metrics::GAP_TIGHT)
                .align_y(Alignment::Start),
            );
        }
        list.into()
    }
}

/// The name of a section of the panel or of the list: in sentence case, semibold, quiet
/// (lot SH-02; the kit's section labels are in capitals).
fn panel_label(words: &str) -> Element<'static, Message> {
    text(words.to_owned())
        .size(look::excerpt_size() + 0.5)
        .font(typography::ui_semibold())
        .color(color::palette().text_secondary)
        .into()
}

/// A veil over what is under an overlay (the folded list, the panel): a click closes it.
fn veil(close: Message) -> Element<'static, Message> {
    mouse_area(
        container(Space::new())
            .width(Length::Fill)
            .height(Length::Fill)
            .style(theme::scrim),
    )
    .on_press(close)
    .into()
}

/// Sherlock's badge, as at the top of every window.
fn badge() -> Element<'static, Message> {
    let icon = AppIcon::Sherlock.at(metrics::APP_BADGE, 1.0);
    svg(svg::Handle::from_memory(icon.as_bytes()))
        .width(metrics::APP_BADGE)
        .height(metrics::APP_BADGE)
        .into()
}
