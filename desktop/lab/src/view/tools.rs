//! « Outils » (lot L-13): the project's folder, a row per tool (its pin, whether it is
//! installed, « Fixer… » and « Installer »), the form of a pin, and the install's output.

use iced::widget::{Column, column, container, row, text};
use iced::{Alignment, Element, Length};
use sherlock_ui::component as ui;
use sherlock_ui::lab::{self as look, text as t};
use sherlock_ui::theme::{self, Tone};
use sherlock_ui::{color, metrics, typography};

use crate::app::{App, Message, Run};
use crate::tools::install::End;
use crate::tools::{self, PinFailure, Pinned, Report, Row, Tool};

impl App {
    /// « Choisir le projet… », beside the section's title.
    pub(super) fn choose_project(&self) -> Element<'_, Message> {
        let tools = &self.tools;
        let free = !tools.choosing && !tools.running();
        ui::secondary_button(
            t::CHOOSE_PROJECT.get(),
            free.then_some(Message::ChooseProject),
        )
        .into()
    }

    /// The project and its tools, the hint on mise, then the install; scrolled together.
    pub(super) fn tools_section(&self) -> Element<'_, Message> {
        iced::widget::responsive(move |size| {
            let narrow = size.width < look::NARROW_TOOLS;
            let tools = &self.tools;
            let p = color::palette();
            let mut content = Column::new().spacing(look::PAGE_GAP);
            let mut project = match &tools.folder {
                None => column![
                    ui::body(t::NO_PROJECT.get()).font(typography::ui_semibold()),
                    ui::description(t::NO_PROJECT_LINE.get()),
                ],
                Some(folder) => column![
                    ui::ellipsis(folder.display().to_string())
                        .font(typography::code())
                        .size(typography::small_size())
                ],
            }
            .spacing(metrics::GAP_TIGHT);
            if tools.chooser_failed {
                project =
                    project.push(ui::description(t::CHOOSER_FAILED.get()).color(p.salmon_text));
            }
            match (&tools.folder, &tools.report) {
                (Some(_), None) => {
                    project = project.push(ui::description(t::PROJECT_READING.get()))
                }
                (Some(_), Some(report)) => {
                    let mut rows = Column::new().spacing(look::ROW_GAP);
                    for (n, row) in report.rows.iter().enumerate() {
                        if n > 0 {
                            rows = rows.push(ui::divider());
                        }
                        rows = rows.push(self.tool_row(report, row, narrow));
                    }
                    project = project.push(rows);
                }
                (None, _) => {}
            }
            content =
                content.push(ui::card(project.spacing(metrics::GAP_ICON)).width(Length::Fill));
            content = content.push(ui::description(t::TOOLS_HINT.get()));
            if let Some(run) = &tools.run {
                content = content.push(run_view(run));
            }
            sherlock_ui::scroll::scroll(content)
                .height(Length::Fill)
                .into()
        })
        .into()
    }

    /// A tool: its name, its pin and state, its buttons; its form when open.
    fn tool_row<'a>(
        &'a self,
        report: &Report,
        tool_row: &Row,
        narrow: bool,
    ) -> Element<'a, Message> {
        let p = color::palette();
        let tools = &self.tools;
        let tool = tool_row.tool;
        let free = !tools.running();
        let manager = report.manager(tool);
        let pin = match &tool_row.pinned {
            Pinned::Nothing => t::TOOL_NOT_PINNED.get().to_owned(),
            Pinned::Version { version, file } => t::tool_pinned(version, file),
            Pinned::Unreadable(file) => t::tool_unreadable(file),
        };
        let mut name = row![ui::body(tool.name()).font(typography::ui_semibold())]
            .spacing(metrics::GAP_ICON)
            .align_y(Alignment::Center);
        let pinned = matches!(tool_row.pinned, Pinned::Version { .. });
        if pinned && manager {
            name = name.push(match tool_row.installed {
                true => ui::badge(t::TOOL_INSTALLED.get(), Tone::Success, false),
                false => ui::badge(t::TOOL_MISSING.get(), Tone::Warning, false),
            });
        }
        let mut texts = column![name, ui::description(pin)]
            .spacing(2)
            .width(Length::Fill);
        if !manager {
            texts = texts.push(ui::description(manager_missing(tool)).color(p.amber_text));
        }
        let mut buttons = row![ui::secondary_button(
            t::PIN.get(),
            (free && tools.folder.is_some()).then_some(Message::EditPin(tool))
        )]
        .spacing(metrics::GAP_ICON)
        .align_y(Alignment::Center);
        if pinned && manager && !tool_row.installed {
            buttons = buttons.push(ui::primary_button(
                t::INSTALL.get(),
                free.then_some(Message::Install(tool)),
            ));
        }
        let line: Element<'a, Message> = match narrow {
            true => column![texts, buttons].spacing(metrics::GAP_ICON).into(),
            false => row![texts, buttons]
                .spacing(metrics::GAP_ROW)
                .align_y(Alignment::Center)
                .into(),
        };
        let mut lines = column![line].spacing(metrics::GAP_ICON);
        if let Some(form) = self.pin_form(tool) {
            lines = lines.push(form);
        }
        container(lines).padding([metrics::GAP_ICON, 0.0]).into()
    }

    /// The version typed, « Fixer » and « Annuler »; under them, what is wrong, else the file
    /// it goes in.
    fn pin_form(&self, tool: Tool) -> Option<Element<'_, Message>> {
        let tools = &self.tools;
        let (_, version) = tools.editing.as_ref().filter(|(t, _)| *t == tool)?;
        let p = color::palette();
        let valid = tools::valid_version(version);
        let ready = valid && !tools.running();
        let field = ui::text_field(
            t::VERSION.get(),
            version,
            Some(Message::PinVersion as fn(String) -> Message),
        )
        .on_submit_maybe(ready.then_some(Message::SetPin))
        .width(look::VERSION_FIELD_WIDTH);
        let line = row![
            field,
            ui::primary_button(t::SET_PIN.get(), ready.then_some(Message::SetPin)),
            ui::secondary_button(t::CANCEL.get(), Some(Message::CancelPin)),
        ]
        .spacing(metrics::GAP_ICON)
        .align_y(Alignment::Center)
        .wrap()
        .vertical_spacing(metrics::GAP_ICON);
        let file = match tool {
            Tool::Rust => "rust-toolchain.toml",
            _ => ".tool-versions",
        };
        let said = match tools.pin_failed.filter(|(t, _)| *t == tool) {
            Some((_, failure)) => ui::description(pin_failure(tool, failure)).color(p.salmon_text),
            None if !version.is_empty() && !valid => {
                ui::description(t::VERSION_RULE.get()).color(p.salmon_text)
            }
            None => ui::description(t::pin_in(file)),
        };
        Some(column![line, said].spacing(metrics::GAP_TIGHT).into())
    }
}

/// The install: what it installs and how it ended, its last lines, « Annuler » or « Fermer ».
fn run_view(run: &Run) -> Element<'_, Message> {
    let p = color::palette();
    let name = run.tool.name().get();
    let (said, failed) = match run.end {
        None => (t::installing(name, &run.version), false),
        Some(End::Done) => (t::install_done(name, &run.version), false),
        Some(End::Failed(Some(code))) => (t::install_failed(code), true),
        Some(End::Failed(None)) => (t::INSTALL_STOPPED.get().to_owned(), true),
        Some(End::Missing) => (manager_missing(run.tool).to_owned(), true),
        Some(End::Cancelled) => (t::INSTALL_CANCELLED.get().to_owned(), false),
    };
    let mut title = ui::body(said).font(typography::ui_semibold());
    if failed {
        title = title.color(p.salmon_text);
    }
    let button = match run.end {
        None => ui::secondary_button(t::CANCEL.get(), Some(Message::CancelInstall)),
        Some(_) => ui::secondary_button(t::CLOSE.get(), Some(Message::CloseInstall)),
    };
    let head = row![container(title).width(Length::Fill), button]
        .spacing(metrics::GAP_ROW)
        .align_y(Alignment::Center);
    let shown = run
        .lines
        .iter()
        .map(String::as_str)
        .collect::<Vec<_>>()
        .join("\n");
    let output = text(shown)
        .font(typography::code())
        .size(typography::code_small_size())
        .line_height(text::LineHeight::Absolute(
            typography::code_line_height().into(),
        ))
        .color(p.text_code);
    let (vertical, horizontal) = metrics::CODE_BLOCK_PADDING;
    let area = sherlock_ui::scroll::scroll(
        container(output)
            .width(Length::Fill)
            .padding([vertical, horizontal]),
    )
    .anchor_bottom()
    .height(look::INSTALL_HEIGHT);
    let block = container(area).width(Length::Fill).style(theme::code_block);
    ui::card(column![head, block].spacing(metrics::GAP_ICON))
        .width(Length::Fill)
        .into()
}

/// What to do when rustup or mise is not there.
fn manager_missing(tool: Tool) -> &'static str {
    match tool {
        Tool::Rust => t::RUSTUP_MISSING.get(),
        _ => t::MISE_MISSING.get(),
    }
}

fn pin_failure(tool: Tool, failure: PinFailure) -> String {
    match failure {
        PinFailure::Version => t::VERSION_RULE.get().to_owned(),
        PinFailure::Elsewhere(file) => t::pin_elsewhere(tool.name().get(), file),
        PinFailure::Denied => t::PROJECT_DENIED.get().to_owned(),
        PinFailure::Failed => t::PIN_FAILED.get().to_owned(),
    }
}
