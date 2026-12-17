//! The window: its title bar, the sections on the left over the card of Docker's engine, the
//! section open on the right under its title (the Labo board).

use docker_engine::Engine;
use iced::widget::{Column, Space, column, container, mouse_area, row, space, svg};
use iced::{Alignment, Color, Element, Length, Padding};
use sherlock_ui::app_icon::AppIcon;
use sherlock_ui::component as ui;
use sherlock_ui::icon::Icon;
use sherlock_ui::lab::{self as look, text as t};
use sherlock_ui::{color, metrics, theme, typography};

use crate::app::{App, Message, Section, WindowAction};

mod containers;
mod docker;
mod sandbox_page;
mod sandboxes;
mod templates;
mod tools;

impl Section {
    pub fn label(self) -> &'static str {
        match self {
            Self::Sandboxes => t::SANDBOXES.get(),
            Self::Containers => t::CONTAINERS.get(),
            Self::Templates => t::TEMPLATES.get(),
            Self::Tools => t::TOOLS.get(),
        }
    }

    /// The line under the section's title.
    pub fn line(self) -> &'static str {
        match self {
            Self::Sandboxes => t::SANDBOXES_LINE.get(),
            Self::Containers => t::CONTAINERS_LINE.get(),
            Self::Templates => t::TEMPLATES_LINE.get(),
            Self::Tools => t::TOOLS_LINE.get(),
        }
    }

    fn icon(self) -> Icon {
        match self {
            Self::Sandboxes => Icon::Cube,
            Self::Containers => Icon::Package,
            Self::Templates => Icon::Folder,
            Self::Tools => Icon::Chip,
        }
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
        let icon = AppIcon::Lab.at(metrics::APP_BADGE, 1.0);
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

    /// The sections, then the card of the engine at the foot.
    fn sidebar(&self) -> Element<'_, Message> {
        let mut sections = Column::new().spacing(metrics::GAP_TIGHT);
        for (section, key) in Section::ALL.into_iter().zip(t::KEY_SECTIONS) {
            let count = match section {
                Section::Templates | Section::Tools => None,
                Section::Sandboxes => self.sandboxes.listed().map(|s| s.len().to_string()),
                Section::Containers => self.listed().map(|c| c.len().to_string()),
            };
            sections = sections.push(
                ui::nav_item(
                    section.icon(),
                    section.label(),
                    count,
                    self.section == section,
                    Some(Message::Open(section)),
                )
                .tooltip(key.get()),
            );
        }
        let (vertical, horizontal) = look::SIDEBAR_PADDING;
        // Docker's card on « Conteneurs » only (lot L-43): on the other pages it spoke of an
        // engine they do not use.
        let mut side = column![sections, space::vertical()];
        if self.section == Section::Containers {
            side = side.push(self.engine_card());
        }
        container(side)
            .width(look::SIDEBAR_WIDTH)
            .height(Length::Fill)
            .padding([vertical, horizontal])
            .style(theme::sidebar)
            .into()
    }

    /// Docker's engine: a dot and its state, as the board's « Docker natif ».
    fn engine_card(&self) -> Element<'_, Message> {
        let p = color::palette();
        let (tint, state): (Color, String) = match &self.engine {
            None => (p.text_tertiary.into(), t::DOCKER_READING.get().to_owned()),
            Some(Engine::Running { version, .. }) if !version.is_empty() => (
                p.accent.into(),
                format!("{} · {version}", t::ENGINE_RUNNING.get()),
            ),
            Some(Engine::Running { .. }) => (p.accent.into(), t::ENGINE_RUNNING.get().to_owned()),
            Some(Engine::Absent) => (p.text_tertiary.into(), t::ENGINE_ABSENT.get().to_owned()),
            Some(Engine::Stopped) => (p.amber.into(), t::ENGINE_STOPPED.get().to_owned()),
            Some(Engine::Denied) => (p.amber.into(), t::ENGINE_DENIED.get().to_owned()),
        };
        let dot = container(Space::new())
            .width(look::DOT)
            .height(look::DOT)
            .style(look::dot(tint));
        let title = row![
            dot,
            ui::body(t::DOCKER.get()).font(typography::ui_semibold())
        ]
        .spacing(metrics::GAP_ICON)
        .align_y(Alignment::Center);
        container(column![title, ui::description(state)].spacing(metrics::GAP_TIGHT))
            .width(Length::Fill)
            .padding(look::ENGINE_PADDING)
            .style(look::engine)
            .into()
    }

    /// The section open: its title and line, then what it holds.
    fn page(&self) -> Element<'_, Message> {
        let (heading, content) = match (self.section, self.open_logs()) {
            (Section::Containers, Some(logs)) => (self.logs_heading(logs), self.logs_view(logs)),
            (Section::Containers, None) => {
                let refresh = self.listed().map(|_| {
                    ui::secondary_button(t::REFRESH.get(), Some(Message::Refresh))
                        .tooltip(t::KEY_REFRESH.get())
                        .into()
                });
                (
                    heading(self.section.label(), self.section.line(), refresh),
                    self.containers_section(),
                )
            }
            (Section::Sandboxes, _) if let Some((page, sandbox)) = self.open_page() => {
                (self.page_heading(sandbox), self.sandbox_page(page, sandbox))
            }
            (Section::Sandboxes, _) => {
                let s = &self.sandboxes;
                let new = (s.ready() && s.form.is_none() && s.listed().is_some()).then(|| {
                    row![
                        ui::secondary_button(
                            t::SBX_IMPORT.get(),
                            (!s.importing).then_some(Message::Sandbox(crate::app::Bac::Import)),
                        ),
                        ui::primary_button(
                            t::NEW_SANDBOX.get(),
                            Some(Message::Sandbox(crate::app::Bac::New)),
                        )
                        .tooltip(t::KEY_NEW.get()),
                    ]
                    .spacing(metrics::GAP_ICON)
                    .into()
                });
                (
                    heading(self.section.label(), self.section.line(), new),
                    self.sandboxes_section(),
                )
            }
            (Section::Templates, _) => (
                heading(self.section.label(), self.section.line(), None),
                self.templates_section(),
            ),
            (Section::Tools, _) => (
                heading(
                    self.section.label(),
                    self.section.line(),
                    Some(self.choose_project()),
                ),
                self.tools_section(),
            ),
        };
        let (vertical, horizontal) = look::PAGE_PADDING;
        let page = column![heading, content].spacing(look::PAGE_GAP);
        // It rises into place while it fades in when it just took another's place (lot UX-11).
        let pose = self.page_pose();
        let page: Element<'_, Message> = if pose.is_rest() {
            page.into()
        } else {
            sherlock_ui::animated::reveal(page).pose(pose).into()
        };
        container(page)
            .width(Length::Fill)
            .height(Length::Fill)
            .padding([vertical, horizontal])
            .into()
    }

    /// « Conteneurs »: Docker's state when it cannot list them, with what to do.
    fn containers_section(&self) -> Element<'_, Message> {
        match self.listed() {
            Some(containers) => self.docker_shelves(containers),
            None => self.engine_notice(),
        }
    }

    /// Docker's state when it does not run, with what to do.
    pub(crate) fn engine_notice(&self) -> Element<'_, Message> {
        match &self.engine {
            None | Some(Engine::Running { .. }) => ui::busy_line(t::DOCKER_READING.get()),
            Some(Engine::Absent) => {
                notice(t::DOCKER_ABSENT.get(), t::DOCKER_ABSENT_LINE.get(), None)
            }
            Some(Engine::Denied) => notice(
                t::DOCKER_DENIED.get(),
                t::docker_denied_line(&self.user),
                None,
            ),
            Some(Engine::Stopped) => {
                let start: Element<'_, Message> = match self.starting {
                    true => ui::description(t::STARTING.get()).into(),
                    false => {
                        ui::secondary_button(t::START_DOCKER.get(), Some(Message::StartDocker))
                            .into()
                    }
                };
                let mut action = column![start].spacing(metrics::GAP_TIGHT);
                if self.start_refused {
                    action = action.push(
                        ui::description(t::START_REFUSED.get()).color(color::palette().salmon_text),
                    );
                }
                notice(
                    t::DOCKER_STOPPED.get(),
                    t::DOCKER_STOPPED_LINE.get(),
                    Some(action.into()),
                )
            }
        }
    }
}

/// A section's title and line, with its button on the right.
pub(crate) fn heading<'a>(
    title: impl Into<String>,
    line: impl Into<String>,
    action: Option<Element<'a, Message>>,
) -> Element<'a, Message> {
    let texts = column![ui::title(title.into()), ui::description(line.into())]
        .spacing(metrics::GAP_TIGHT)
        .width(Length::Fill);
    let mut line = row![texts]
        .spacing(metrics::GAP_ROW)
        .align_y(Alignment::End);
    if let Some(action) = action {
        line = line.push(action);
    }
    line.into()
}

/// A card that says why Docker cannot be used, what to do, and the button that does it.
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
