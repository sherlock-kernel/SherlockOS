//! An application's sheet (lot ST-05, ADR 0065 « What a sheet shows »), drawn in place of the
//! page: its icon, name, developer and summary; the choice of its source when Arch and Flathub
//! both have it; its screenshots; its description, as data; its details: the source in words,
//! the licence, the developer, the homepage, and what a Flatpak's sandbox lets it reach.

use app_catalog::{Block, Component, Inline, Installation, Offer, Source, Style};
use iced::widget::{Column, Row, column, container, image, rich_text, row, space, span, text};
use iced::{Alignment, Element, Font, Length};
use sherlock_ui::component as ui;
use sherlock_ui::icon::Icon;
use sherlock_ui::scroll::scroll;
use sherlock_ui::store::{self as look, text as t};
use sherlock_ui::{color, metrics, typography};

use crate::app::{App, Message};
use crate::sandbox::{Files, Sandbox};
use crate::sheet::{self, Reading, Sheet};
use crate::shelf::Entry;

impl App {
    /// The sheet of `entry`.
    pub(super) fn sheet<'a>(&'a self, entry: &'a Entry, sheet: &'a Sheet) -> Element<'a, Message> {
        let offer = entry
            .app
            .offers
            .get(sheet.offer)
            .or(entry.app.offers.first());
        let Some(offer) = offer else {
            return space().into();
        };
        let main = entry.app.main();
        let back = ui::toolbar_button(Icon::Back, t::BACK.get(), Some(Message::CloseSheet));
        let mut parts = Column::new()
            .spacing(look::SHEET_GAP)
            .max_width(look::SHEET_MAX_WIDTH);
        parts = parts.push(self.sheet_head(entry, offer, sheet));
        if let Some(panel) = super::act::panel(sheet) {
            parts = parts.push(panel);
        }
        if main.end_of_life.is_some() {
            parts = parts.push(ui::warning(t::END_OF_LIFE.get()));
        }
        let choices = sheet::choices(&entry.app);
        if !choices.is_empty() {
            parts = parts.push(source_choice(entry, &choices, sheet.offer));
        }
        if self.settings.screenshots && !sheet.shots.is_empty() {
            parts = parts.push(shots(sheet));
        } else if self.settings.screenshots && !self.online {
            parts = parts.push(ui::description(t::SCREENSHOTS_OFFLINE.get()));
        }
        parts = parts.push(description(main));
        parts = parts.push(self.details(offer, sheet));
        column![back, scroll(parts)]
            .spacing(metrics::GAP_TIGHT)
            .height(Length::Fill)
            .into()
    }

    /// The icon, the name, the developer and Flathub's mark, the summary.
    fn sheet_head<'a>(
        &'a self,
        entry: &'a Entry,
        offer: &'a Offer,
        sheet: &'a Sheet,
    ) -> Element<'a, Message> {
        let p = color::palette();
        let picture: Element<'a, Message> = match self.icons.get(entry.id()) {
            Some(Some(handle)) => image(handle.clone())
                .width(look::SHEET_ICON)
                .height(look::SHEET_ICON)
                .into(),
            _ => super::initial(entry.name(), look::SHEET_ICON),
        };
        let mut byline = Row::new()
            .spacing(metrics::GAP_ICON)
            .align_y(Alignment::Center);
        if let Some(developer) = &entry.app.main().developer {
            byline = byline.push(ui::description(developer.as_str()));
        }
        if offer.component.verified {
            byline = byline.push(
                row![
                    ui::icon(Icon::Check, metrics::ICON_SIZE_SMALL, p.accent_text),
                    text(t::VERIFIED.get())
                        .size(typography::small_size())
                        .color(p.accent_text),
                ]
                .spacing(metrics::GAP_TIGHT)
                .align_y(Alignment::Center),
            );
        }
        let texts = column![
            ui::title(entry.name()),
            byline,
            ui::body(entry.summary()).color(p.text_secondary),
        ]
        .spacing(metrics::GAP_TIGHT)
        .width(Length::Fill);
        let mut head = row![picture, texts]
            .spacing(look::CARD_ICON_GAP)
            .align_y(Alignment::Start);
        if let Some(button) = super::act::button(offer, sheet) {
            head = head.push(button);
        }
        head.into()
    }

    /// The details: the source in words, the licence, the developer, the homepage, the sandbox
    /// of a Flatpak, and the screenshots' setting.
    fn details<'a>(&'a self, offer: &'a Offer, sheet: &'a Sheet) -> Element<'a, Message> {
        let component = &offer.component;
        let mut rows = Column::new().spacing(metrics::GAP_ICON);
        rows = rows.push(ui::body(t::DETAILS.get()).font(typography::ui_semibold()));
        rows = rows.push(detail(t::SOURCE.get(), ui::body(source_words(offer))));
        let licence = match (&component.license, component.proprietary) {
            (_, true) => t::PROPRIETARY.get().to_owned(),
            (Some(licence), false) => licence.clone(),
            (None, false) => t::LICENCE_UNKNOWN.get().to_owned(),
        };
        if let Some(Reading::Read(Ok(plan))) = &sheet.plan {
            if let Some(version) = super::act::version(plan, component.pkgname.as_deref()) {
                rows = rows.push(detail(t::VERSION.get(), ui::body(version)));
            }
            if let Some(size) = super::act::size(plan) {
                rows = rows.push(detail(t::SIZE.get(), ui::body(size)));
            }
        }
        rows = rows.push(detail(t::LICENCE.get(), ui::body(licence)));
        if let Some(developer) = &component.developer {
            rows = rows.push(detail(t::DEVELOPER.get(), ui::body(developer.as_str())));
        }
        if let Some(homepage) = &component.homepage {
            let open = Message::OpenHomepage(homepage.clone());
            let link =
                iced::widget::button(text(homepage.as_str()).color(color::palette().accent_text))
                    .padding(0)
                    .style(iced::widget::button::text)
                    .on_press(open.clone());
            // A stop of Tab (lot UX-09).
            let link = super::stop(link, open, metrics::ICON_BUTTON_RADIUS, None);
            // It sinks under a press (lot UX-32c).
            let link = ui::pressable(link, true);
            rows = rows.push(detail(t::HOMEPAGE.get(), link));
        }
        if let Some(sandbox) = &sheet.sandbox {
            rows = rows.push(detail(t::SANDBOX.get(), sandbox_lines(sandbox)));
        }
        rows = rows.push(ui::divider());
        rows = rows.push(ui::setting_row(
            t::SCREENSHOTS_LOAD.get(),
            t::SCREENSHOTS_HELP.get(),
            ui::toggle(self.settings.screenshots, Some(Message::ShowScreenshots)),
        ));
        ui::card(rows).width(Length::Fill).into()
    }
}

/// A detail: its label on the left, its value on the right.
fn detail<'a>(label: &'a str, value: impl Into<Element<'a, Message>>) -> Element<'a, Message> {
    row![
        ui::description(label).width(look::DETAIL_LABEL_WIDTH),
        container(value).width(Length::Fill),
    ]
    .spacing(metrics::GAP_ICON)
    .align_y(Alignment::Start)
    .into()
}

/// Where the offer installs from, in words (ADR 0065).
pub fn source_words(offer: &Offer) -> String {
    match (&offer.component.source, offer.installed) {
        (Source::SherlockOs, _) => t::FROM_SHERLOCKOS.get().to_owned(),
        (Source::Arch { .. }, _) => t::FROM_ARCH.get().to_owned(),
        (Source::Flathub, Some(Installation::User)) => {
            format!("{} · {}", t::FROM_FLATHUB.get(), t::FOR_YOU_ONLY.get())
        }
        (Source::Flathub, _) => t::FROM_FLATHUB.get().to_owned(),
    }
}

/// « Arch Linux » or « Flathub », the one shown chosen, and its words under it.
fn source_choice<'a>(entry: &'a Entry, choices: &[usize], shown: usize) -> Element<'a, Message> {
    let segments: Vec<(&'static str, bool, Option<Message>)> = choices
        .iter()
        .filter_map(|&place| {
            let offer = entry.app.offers.get(place)?;
            let label = match offer.component.source {
                Source::Arch { .. } => t::SOURCE_ARCH.get(),
                Source::Flathub => t::SOURCE_FLATHUB.get(),
                Source::SherlockOs => return None,
            };
            Some((label, place == shown, Some(Message::Choose(place))))
        })
        .collect();
    let words = entry
        .app
        .offers
        .get(shown)
        .map(source_words)
        .unwrap_or_default();
    column![
        container(ui::segmented(segments)).max_width(look::NOTICE_MAX_WIDTH / 1.4),
        ui::description(words),
    ]
    .spacing(metrics::GAP_TIGHT)
    .into()
}

/// The screenshots, `SHOTS_PER_ROW` a row: each drawn, or a frame while it loads; a line when
/// none could be had.
fn shots(sheet: &Sheet) -> Element<'_, Message> {
    let shown: Vec<&Reading<_>> = sheet
        .shots
        .iter()
        .map(|(_, shot)| shot)
        .filter(|shot| !matches!(shot, Reading::Missing))
        .collect();
    if shown.is_empty() {
        return ui::description(t::SCREENSHOTS_FAILED.get()).into();
    }
    let mut rows = Column::new().spacing(look::CARD_GAP);
    for pair in shown.chunks(look::SHOTS_PER_ROW) {
        let mut line = Row::new().spacing(look::CARD_GAP);
        for place in 0..look::SHOTS_PER_ROW {
            let cell: Element<'_, Message> = match pair.get(place) {
                Some(Reading::Read(drawn)) => image(drawn.handle.clone())
                    .width(Length::Fill)
                    .height(look::SHOT_HEIGHT)
                    .content_fit(iced::ContentFit::Contain)
                    .into(),
                Some(_) => container(ui::busy_line(t::SCREENSHOTS_LOADING.get()))
                    .center_x(Length::Fill)
                    .center_y(look::SHOT_HEIGHT)
                    .style(look::card)
                    .into(),
                None => space().width(Length::Fill).into(),
            };
            line = line.push(container(cell).width(Length::FillPortion(1)));
        }
        rows = rows.push(line);
    }
    rows.into()
}

/// The description, as data (ADR 0065): its paragraphs and lists, plain, emphasized or code.
fn description(component: &Component) -> Element<'_, Message> {
    if component.description.is_empty() {
        return ui::description(t::DESCRIPTION_NONE.get()).into();
    }
    let mut blocks = Column::new().spacing(metrics::GAP_ICON);
    for block in &component.description {
        blocks = blocks.push(match block {
            Block::Paragraph(runs) => runs_text(runs),
            Block::List { ordered, items } => {
                let mut list = Column::new().spacing(metrics::GAP_TIGHT);
                for (place, item) in items.iter().enumerate() {
                    let mark = match ordered {
                        true => format!("{}.", place + 1),
                        false => String::from("•"),
                    };
                    list = list.push(
                        row![
                            ui::body(mark).width(look::CARD_ICON_GAP * 2.0),
                            runs_text(item)
                        ]
                        .align_y(Alignment::Start),
                    );
                }
                list.into()
            }
        });
    }
    blocks.into()
}

/// Runs of text in one paragraph: `em` a little heavier, `code` in the code font; plain text
/// alone as a plain text.
fn runs_text(runs: &[Inline]) -> Element<'_, Message> {
    if runs.iter().all(|run| run.style == Style::Plain) {
        let plain: String = runs.iter().map(|run| run.text.as_str()).collect();
        return ui::body(plain).width(Length::Fill).into();
    }
    let spans: Vec<iced::widget::text::Span<'_, Message>> = runs
        .iter()
        .map(|run| {
            let font: Font = match run.style {
                Style::Plain => typography::ui(),
                Style::Emphasis => typography::ui_medium(),
                Style::Code => typography::code(),
            };
            span(run.text.as_str()).font(font)
        })
        .collect();
    rich_text(spans)
        .size(typography::ui_size())
        .color(color::palette().text_primary)
        .width(Length::Fill)
        .into()
}

/// What the sandbox lets it reach, a line each.
fn sandbox_lines(sandbox: &Reading<Sandbox>) -> Element<'_, Message> {
    let sandbox = match sandbox {
        Reading::Asked => return ui::description(t::SANDBOX_READING.get()).into(),
        Reading::Missing => return ui::description(t::SANDBOX_UNKNOWN.get()).into(),
        Reading::Read(sandbox) => sandbox,
    };
    let mut lines: Vec<String> = Vec::new();
    lines.push(match sandbox.network {
        true => t::SANDBOX_NETWORK.get().to_owned(),
        false => t::SANDBOX_NO_NETWORK.get().to_owned(),
    });
    lines.push(match &sandbox.files {
        Files::Host => t::SANDBOX_HOST.get().to_owned(),
        Files::Home => t::SANDBOX_HOME.get().to_owned(),
        Files::None => t::SANDBOX_NO_FILES.get().to_owned(),
        Files::Folders(folders) => {
            let named: Vec<&str> = folders.iter().map(|f| folder_name(f)).collect();
            t::sandbox_folders(&named.join(", "))
        }
    });
    if sandbox.devices {
        lines.push(t::SANDBOX_DEVICES.get().to_owned());
    }
    if sandbox.sound {
        lines.push(t::SANDBOX_SOUND.get().to_owned());
    }
    Column::with_children(lines.into_iter().map(|line| ui::body(line).into()))
        .spacing(metrics::GAP_TIGHT)
        .into()
}

/// A folder of the metadata in words: the XDG ones by their name, the others as written.
fn folder_name(folder: &str) -> &str {
    match folder {
        "xdg-download" => t::FOLDER_DOWNLOAD.get(),
        "xdg-music" => t::FOLDER_MUSIC.get(),
        "xdg-pictures" => t::FOLDER_PICTURES.get(),
        "xdg-videos" => t::FOLDER_VIDEOS.get(),
        "xdg-documents" => t::FOLDER_DOCUMENTS.get(),
        "xdg-desktop" => t::FOLDER_DESKTOP.get(),
        other => other,
    }
}
