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
        // On a narrow window the list folds away; shown, it lies over the conversation, and
        // a click beside it closes it (lot A-36).
        let body: Element<'_, Message> = match (self.narrow(), self.sidebar) {
            (false, _) => row![self.sidebar(), self.conversation()]
                .height(Length::Fill)
                .into(),
            (true, false) => self.conversation(),
            (true, true) => iced::widget::stack![
                self.conversation(),
                row![
                    self.sidebar(),
                    mouse_area(
                        container(Space::new())
                            .width(Length::Fill)
                            .height(Length::Fill)
                            .style(theme::scrim)
                    )
                    .on_press(Message::Sidebar),
                ],
            ]
            .into(),
        };
        container(column![self.title_bar(), body])
            .width(Length::Fill)
            .height(Length::Fill)
            .style(theme::window)
            .into()
    }

    fn title_bar(&self) -> Element<'_, Message> {
        let icon = AppIcon::Sherlock.at(metrics::APP_BADGE, 1.0);
        let badge = svg(svg::Handle::from_memory(icon.as_bytes()))
            .width(metrics::APP_BADGE)
            .height(metrics::APP_BADGE);
        let title = self
            .open_summary()
            .map(|s| s.title.clone())
            .filter(|title| !title.is_empty());
        let controls = ui::window_controls(
            [t::MINIMIZE.get(), t::MAXIMIZE.get(), t::CLOSE.get()],
            [
                Message::Window(WindowAction::Minimize),
                Message::Window(WindowAction::Maximize),
                Message::Window(WindowAction::Close),
            ],
        );
        let mut line = iced::widget::Row::new();
        if self.narrow() {
            line = line.push(ui::toolbar_button(
                sherlock_ui::icon::Icon::Sidebar,
                t::SHOW_LIST.get(),
                Some(Message::Sidebar),
            ));
        }
        let line = line
            .push(
                row![
                    badge,
                    ui::body(t::APP_NAME.get()).font(typography::UI_SEMIBOLD),
                    ui::ellipsis(title.unwrap_or_default()).color(color::palette().text_tertiary),
                    space::horizontal(),
                    controls,
                ]
                .spacing(metrics::GAP_ICON)
                .align_y(Alignment::Center),
            )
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
        list = list.push(ui::nav_section(&section));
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
                .size(look::EXCERPT_SIZE)
                .font(typography::UI_SEMIBOLD)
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
            .padding(look::SIDEBAR_PADDING);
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

    /// Above the conversation open: its title, « Renommer » and « Supprimer »; the new name's
    /// field while it is renamed; the confirmation of a deletion.
    fn header(&self) -> Element<'_, Message> {
        let title = self
            .open_summary()
            .map(|s| s.title.clone())
            .filter(|title| !title.is_empty())
            .unwrap_or_else(|| t::UNTITLED.get().to_owned());
        let line: Element<'_, Message> = match &self.renaming {
            Some(name) => row![
                ui::text_field(t::RENAME_FIELD.get(), name, Some(Message::RenameInput))
                    .id(RENAME)
                    .on_submit(Message::RenameDone),
                ui::primary_button(t::RENAME_DONE.get(), Some(Message::RenameDone)),
            ]
            .spacing(metrics::GAP_ICON)
            .align_y(Alignment::Center)
            .into(),
            None if self.confirm_delete => row![
                ui::description(t::DELETE_LINE.get()).width(Length::Fill),
                ui::danger_button(t::DELETE_CONFIRM.get(), Some(Message::ConfirmDelete)),
            ]
            .spacing(metrics::GAP_ICON)
            .align_y(Alignment::Center)
            .into(),
            None => row![
                // A click on the title renames it (lot A-37), as « Renommer » did.
                button(self.heading(title))
                    .padding(0)
                    .width(Length::Fill)
                    .style(|_, _| button::Style {
                        text_color: color::palette().text_primary.into(),
                        ..button::Style::default()
                    })
                    .on_press(Message::Rename),
                // Into a project, or out of any (lot A-28g); not on a narrow window.
                (!self.narrow()).then(|| ui::dropdown(
                    self.places(),
                    self.place(),
                    |place| Message::Project(Edit::Move(place)),
                    look::PLACE_WIDTH,
                )),
                // The journal of the conversation, or of everything (lot A-28e): a quiet icon
                // beside the others (lot A-50).
                ui::toolbar_toggle(
                    sherlock_ui::icon::Icon::History,
                    steps::JOURNAL.get(),
                    self.journal.is_some(),
                    Some(Message::Journal)
                ),
                // Quiet icons, the deletion confirmed in their place (lot A-37).
                {
                    let pinned = self.open_summary().is_some_and(|s| s.pinned);
                    let label = if pinned { t::UNPIN } else { t::PIN };
                    ui::toolbar_toggle(
                        sherlock_ui::icon::Icon::Star,
                        label.get(),
                        pinned,
                        Some(Message::Pin),
                    )
                },
                ui::toolbar_button(
                    sherlock_ui::icon::Icon::Trash,
                    t::DELETE.get(),
                    Some(Message::Delete)
                ),
            ]
            .spacing(metrics::GAP_ICON)
            .align_y(Alignment::Center)
            .into(),
        };
        let header = container(line)
            .height(look::HEADER_HEIGHT)
            .width(Length::Fill)
            .padding([0.0, look::HEADER_PADDING])
            .center_y(look::HEADER_HEIGHT);
        // A hairline under it: the conversation scrolls below.
        let rule = container(Space::new())
            .height(metrics::BORDER_WIDTH)
            .width(Length::Fill)
            .style(look::divider);
        column![header, rule].into()
    }

    /// The title of the conversation open, in the titles' font, and where it is: its project,
    /// or the launcher it came from.
    fn heading(&self, title: String) -> Element<'_, Message> {
        let summary = self.open_summary();
        let project = summary
            .and_then(|s| s.project.as_ref())
            .and_then(|id| self.projects.iter().find(|p| &p.id == id))
            .map(|p| p.name.clone());
        let from_launcher = summary.is_some_and(|s| s.source == Source::Launcher);
        let place = project.or_else(|| from_launcher.then(|| t::FROM_LAUNCHER.get().to_owned()));
        let mut heading = column![
            ui::ellipsis(title)
                .font(typography::TITLE)
                .size(look::HEADER_TITLE_SIZE)
        ];
        if let Some(place) = place {
            heading = heading.push(
                ui::ellipsis(place)
                    .size(look::EXCERPT_SIZE)
                    .color(color::palette().text_tertiary),
            );
        }
        heading.width(Length::Fill).into()
    }

    /// The conversation open, or the welcome, and the field; or a project's settings.
    fn conversation(&self) -> Element<'_, Message> {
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
                        .font(typography::TITLE)
                        .size(look::WELCOME_SIZE),
                    ui::description(t::PROJECT_LINE.get()),
                    ui::secondary_button(t::PROJECT_SETTINGS.get(), Some(open)),
                ]
                .spacing(metrics::GAP_TIGHT)
                .align_x(Alignment::Center);
                container(welcome).center(Length::Fill).into()
            } else if self.open.is_none() {
                self.welcome()
            } else if self.journal.is_some() {
                self.journal_view()
            } else {
                let parts = thread_with(&self.thread, self.now, true);
                let parts = container(parts)
                    .max_width(look::THREAD_MAX_WIDTH)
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
        let mut side = Column::new().height(Length::Fill);
        if self.open.is_some() {
            side = side.push(self.header());
        }
        let side = side.push(content).push(self.composer());
        container(side)
            .width(Length::Fill)
            .height(Length::Fill)
            .style(look::thread)
            .into()
    }

    /// The field, and « Envoyer » or « Arrêter »; what went wrong under it. The field takes
    /// several lines (« Entrée » sends, « Maj + Entrée » goes to the line) and stays writable while
    /// Sherlock answers: only sending waits (lot A-34). The files attached sit in its card.
    fn composer(&self) -> Element<'_, Message> {
        let waiting = self.thread.running || self.sending;
        let line = typography::UI_SIZE * typography::LINE_HEIGHT;
        let vertical = ((metrics::FIELD_HEIGHT - line) / 2.0).max(0.0);
        let field = iced::widget::text_editor(&self.field)
            .id(FIELD)
            .placeholder(t::FIELD.get())
            .on_action(Message::Edit)
            .key_binding(enter_sends)
            .size(look::TEXT_SIZE)
            .font(typography::UI)
            .height(Length::Shrink)
            .max_height(look::COMPOSER_MAX_HEIGHT)
            .padding([vertical, metrics::FIELD_PADDING])
            .style(look::composer_editor);
        // A round button (lot A-50): the arrow sends, the square stops.
        let action: Element<'_, Message> = if self.thread.running {
            look::send_button(
                sherlock_ui::icon::Icon::Stop,
                t::STOP.get(),
                Some(Message::Stop),
            )
            .into()
        } else {
            let send = (!self.composer.trim().is_empty() && !waiting).then_some(Message::Send);
            look::send_button(sherlock_ui::icon::Icon::ArrowUp, t::SEND.get(), send).into()
        };
        // A single line beside the button's middle; several, the button at their foot.
        let several = self.composer.contains('\n');
        let line = row![field, action]
            .spacing(metrics::GAP_ICON)
            .align_y(match several {
                true => Alignment::End,
                false => Alignment::Center,
            });
        let mut inside = Column::new().spacing(metrics::GAP_TIGHT);
        if !self.attached.is_empty() {
            inside = inside.push(self.attachments());
        }
        let card = container(inside.push(line))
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
        // What went wrong, with a button that closes it (lot A-38).
        if let Some(notice) = self.notice {
            under = under.push(
                row![
                    ui::icon(
                        sherlock_ui::icon::Icon::Warning,
                        metrics::ICON_SIZE_SMALL,
                        color::palette().amber_text
                    ),
                    ui::description(notice.get()).width(Length::Fill),
                    ui::icon_button(
                        sherlock_ui::icon::Icon::Close,
                        t::DISMISS.get(),
                        Some(Message::Dismiss)
                    ),
                ]
                .spacing(metrics::GAP_ICON)
                .align_y(Alignment::Center),
            );
        }
        container(container(under).max_width(look::THREAD_MAX_WIDTH))
            .center_x(Length::Fill)
            .padding(look::COMPOSER_PADDING)
            .into()
    }
}

/// « Entrée » sends the field, « Maj + Entrée » goes to the line; every other key as in any
/// field.
fn enter_sends(
    press: iced::widget::text_editor::KeyPress,
) -> Option<iced::widget::text_editor::Binding<Message>> {
    use iced::keyboard::{Key, key::Named};
    use iced::widget::text_editor::{Binding, Status};
    let focused = matches!(press.status, Status::Focused { .. });
    if focused && press.key == Key::Named(Named::Enter) && !press.modifiers.shift() {
        return Some(Binding::Custom(Message::Send));
    }
    Binding::from_key_press(press)
}

impl App {
    /// Nothing open (lot A-38): his head, « Demande à Sherlock » and what he does, four
    /// requests to start from (a click puts one in the field, to send or to change), and the
    /// keys.
    fn welcome(&self) -> Element<'_, Message> {
        let head = AppIcon::Sherlock.at(look::WELCOME_HEAD, 1.0);
        let mut suggestions = iced::widget::Row::new().spacing(metrics::GAP_TIGHT);
        for suggestion in t::SUGGESTIONS {
            let said = suggestion.get();
            suggestions = suggestions.push(ui::secondary_button(
                said,
                Some(Message::Suggest(said.to_owned())),
            ));
        }
        let welcome = column![
            svg(svg::Handle::from_memory(head.as_bytes()))
                .width(look::WELCOME_HEAD)
                .height(look::WELCOME_HEAD),
            text(t::WELCOME.get())
                .font(typography::TITLE)
                .size(look::WELCOME_SIZE),
            ui::description(t::WELCOME_LINE.get()).align_x(Alignment::Center),
            Space::new().height(metrics::GAP_TIGHT),
            suggestions
                .wrap()
                .vertical_spacing(metrics::GAP_TIGHT)
                .align_x(Alignment::Center),
            Space::new().height(metrics::GAP_TIGHT),
            text(t::WELCOME_KEYS.get())
                .size(typography::SMALL_SIZE)
                .color(color::palette().text_tertiary),
        ]
        .spacing(metrics::GAP_TIGHT)
        .max_width(look::WELCOME_WIDTH)
        .align_x(Alignment::Center);
        container(welcome).center(Length::Fill).into()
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
        column![chips.wrap(), ui::description(t::ATTACHED.get())]
            .spacing(metrics::GAP_TIGHT)
            .into()
    }
}

/// The parts of a conversation, in order: each request on the right; under it, Sherlock's
/// mark, the stream of his steps and his words. What came live comes in (lot A-31). Inquiry's
/// panel of Sherlock (lot T-01) shows it without the actions under the answers.
pub fn thread(thread: &Thread, now: std::time::Duration) -> Element<'_, Message> {
    thread_with(thread, now, false)
}

/// The conversation, and with `actions` under each answer « Copier la réponse », and
/// « Réessayer » under the last one once it ended (lot A-34).
pub fn thread_with(
    thread: &Thread,
    now: std::time::Duration,
    actions: bool,
) -> Element<'_, Message> {
    let p = color::palette();
    let words = |said: &str| {
        text(said.to_owned())
            .size(look::TEXT_SIZE)
            .wrapping(text::Wrapping::WordOrGlyph)
    };
    let mut parts = Column::new().spacing(look::PART_GAP).width(Length::Fill);
    let mut marked = false;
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
        // Sherlock's mark, once above what he says after a request.
        if !matches!(part, Part::Request(_)) && !std::mem::replace(&mut marked, true) {
            parts = parts.push(sherlock_ui::animated::reveal(mark()).opacity(t));
        }
        let shown: Element<'_, Message> = match part {
            Part::Request(asked) => {
                marked = false;
                let inside = match thread.rendered.get(&place) {
                    Some(rendered) => crate::markdown::view(rendered.items()),
                    None => words(asked).into(),
                };
                let bubble = container(inside)
                    .padding(look::REQUEST_PADDING)
                    .style(look::request);
                container(bubble).align_right(Length::Fill).into()
            }
            Part::Said(said) => match thread.rendered.get(&place) {
                Some(rendered) => crate::markdown::view(rendered.items()),
                None => words(said).into(),
            },
            // Once ended, the steps fold into one line that opens them (lot A-51); live,
            // each shows. Inquiry's panel (without `actions`) shows them all.
            Part::Steps(steps) if actions && folds(steps, now) => {
                let open = thread.unfolded.contains(&place);
                let line = folded_steps(steps, open, place);
                match open {
                    true => column![line, stream::view(steps, now)]
                        .spacing(metrics::GAP_TIGHT)
                        .into(),
                    false => line,
                }
            }
            Part::Steps(steps) => stream::view(steps, now),
            Part::Failed(failure) => failure_card(*failure, actions),
        };
        parts = parts.push(
            sherlock_ui::animated::reveal(shown)
                .opacity(t)
                .offset(0.0, stream::APPEAR_OFFSET * (1.0 - t)),
        );
    }
    if thread.running && !marked {
        parts = parts.push(mark());
    }
    // A step that runs says it already: « Sherlock réfléchit… » only when none does.
    let busy = thread
        .parts
        .last()
        .is_some_and(|part| matches!(part, Part::Steps(steps) if steps.busy(now)));
    if !thread.writing.is_empty() {
        let t = stream::arrived(thread.writing_born, now);
        parts = parts.push(
            sherlock_ui::animated::reveal(crate::markdown::view(thread.writing_rendered.items()))
                .opacity(t),
        );
    } else if thread.running && !busy {
        parts = parts.push(
            row![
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
            .size(stream::TEXT_SIZE)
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
        button(line)
            .padding([2.0, stream::LINE_PADDING])
            .on_press(Message::Fold(place))
            .style(theme::icon_button),
        container(text(label).size(typography::SMALL_SIZE))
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
    ui::icon_button(glyph, label, Some(message)).into()
}

/// Why a request has no answer (lot A-38): stopped or interrupted, a quiet line; anything
/// else a soft amber card with its warning, and with `actions` the button that fixes it when
/// one does (the network's settings, Claude Code opened to log in, its installation page).
fn failure_card(failure: Failure, actions: bool) -> Element<'static, Message> {
    let p = color::palette();
    let said = text(failure_text(failure))
        .size(look::TEXT_SIZE)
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

/// Sherlock's mark above his words: his logo and his name.
fn mark() -> Element<'static, Message> {
    // His head, as the launcher shows it (lot A-34): the colour logo read as a spinner.
    let head = AppIcon::Sherlock.at(look::MARK_SIZE, 1.0);
    row![
        svg(svg::Handle::from_memory(head.as_bytes()))
            .width(look::MARK_SIZE)
            .height(look::MARK_SIZE),
        text(t::APP_NAME.get())
            .font(typography::UI_SEMIBOLD)
            .size(typography::SMALL_SIZE)
            .color(color::palette().text_secondary),
    ]
    .spacing(metrics::GAP_TIGHT)
    .align_y(Alignment::Center)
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
        let mut section = column![ui::nav_section(t::PROJECTS.get())].spacing(look::ROW_GAP);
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
                .font(typography::TITLE)
                .size(look::WELCOME_SIZE),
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
                .font(typography::TITLE)
                .size(look::WELCOME_SIZE),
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
        form = form.push(Space::new().height(metrics::GAP_TIGHT));
        form = form.push(
            row![
                ui::description(t::MORE_SETTINGS_LINE.get()).width(Length::Fill),
                ui::secondary_button(
                    t::MORE_SETTINGS.get(),
                    Some(Message::Fix(crate::outside::Fix::Settings))
                ),
            ]
            .spacing(metrics::GAP_ICON)
            .align_y(Alignment::Center),
        );
        let form = container(form)
            .max_width(look::SETTINGS_MAX_WIDTH)
            .padding(look::THREAD_PADDING);
        sherlock_ui::scroll::scroll(container(form).center_x(Length::Fill))
            .height(Length::Fill)
            .into()
    }

    /// The journal (lot A-28e), as in the launcher's panel: « Tout ce que Sherlock fait est
    /// noté », « Cette conversation » or « Tout », then each decision, the newest first, with
    /// its time.
    fn journal_view(&self) -> Element<'_, Message> {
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
        let mut list = column![ui::section_label(steps::JOURNAL_SUBTITLE.get()), filters]
            .spacing(look::PART_GAP)
            .width(Length::Fill);
        let shown = self.journal_shown();
        if shown.is_empty() {
            list = list.push(ui::description(steps::JOURNAL_EMPTY.get()));
        }
        for entry in shown {
            list = list.push(
                row![
                    text(crate::journal::time(entry))
                        .size(typography::SMALL_SIZE)
                        .color(p.text_tertiary)
                        .width(look::JOURNAL_TIME),
                    ui::ellipsis(crate::journal::line(entry)).width(Length::Fill),
                ]
                .spacing(metrics::GAP_ICON)
                .align_y(Alignment::Center),
            );
        }
        let list = container(list)
            .max_width(look::THREAD_MAX_WIDTH)
            .padding(look::THREAD_PADDING);
        sherlock_ui::scroll::scroll(container(list).center_x(Length::Fill))
            .height(Length::Fill)
            .width(Length::Fill)
            .into()
    }
}
