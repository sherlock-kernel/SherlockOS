//! « Installées » and « Mises à jour » (lot ST-06). « Installées » lists the catalog's
//! applications installed, by where they come from, each with « Retirer » when the store may
//! remove it. « Mises à jour » says what `sherlockos-update`'s state says, the catalog's
//! applications its last check would update, and Flathub's applications with a new version;
//! updates stay whole, in Control Room (ADR 0065).

use app_catalog::{Installation, Source};
use iced::widget::{Column, column, image, row, space};
use iced::{Alignment, Element, Length};
use sherlock_ui::component as ui;
use sherlock_ui::scroll::scroll;
use sherlock_ui::store::{self as look, text as t};
use sherlock_ui::{color, metrics, typography};

use crate::app::{App, Message};
use crate::shelf::{Entry, Shelf};
use crate::updates::Outcome;

/// Where an installed application comes from, in the order of « Installées ».
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum From {
    Arch,
    Flathub,
    User,
    SherlockOs,
}

impl From {
    const ALL: [Self; 4] = [Self::Arch, Self::Flathub, Self::User, Self::SherlockOs];

    fn of(entry: &Entry) -> Option<Self> {
        let offer = entry.app.installed()?;
        Some(match (&offer.component.source, offer.installed) {
            (Source::SherlockOs, _) => Self::SherlockOs,
            (Source::Arch { .. }, _) => Self::Arch,
            (Source::Flathub, Some(Installation::User)) => Self::User,
            (Source::Flathub, _) => Self::Flathub,
        })
    }

    fn label(self) -> &'static str {
        match self {
            Self::Arch => t::INSTALLED_ARCH.get(),
            Self::Flathub => t::INSTALLED_FLATHUB.get(),
            Self::User => t::INSTALLED_USER.get(),
            Self::SherlockOs => t::INSTALLED_SHERLOCKOS.get(),
        }
    }

    /// Whether the store removes it: not our programs, not a user's own Flatpak.
    fn removable(self) -> bool {
        matches!(self, Self::Arch | Self::Flathub)
    }
}

impl App {
    /// « Installées »: the installed applications by where they come from.
    pub(super) fn installed_page<'a>(&'a self, shelf: &'a Shelf) -> Element<'a, Message> {
        let entries: Vec<&Entry> = self.results.iter().filter_map(|&i| shelf.get(i)).collect();
        if entries.is_empty() {
            return ui::description(t::NOTHING_INSTALLED.get()).into();
        }
        let mut groups = Column::new().spacing(look::SHEET_GAP);
        for from in From::ALL {
            let held: Vec<&Entry> = entries
                .iter()
                .copied()
                .filter(|e| From::of(e) == Some(from))
                .collect();
            if held.is_empty() {
                continue;
            }
            let mut group = Column::new().spacing(metrics::GAP_TIGHT);
            group = group.push(ui::nav_section(from.label()));
            for entry in held {
                group = group.push(self.installed_row(entry, from));
            }
            groups = groups.push(group);
        }
        scroll(groups).into()
    }

    /// An installed application: its icon, name and summary; « Retirer » when the store may.
    fn installed_row<'a>(&'a self, entry: &'a Entry, from: From) -> Element<'a, Message> {
        let picture: Element<'a, Message> = match self.icons.get(entry.id()) {
            Some(Some(handle)) => image(handle.clone())
                .width(look::ROW_ICON)
                .height(look::ROW_ICON)
                .into(),
            _ => super::initial(entry.name(), look::ROW_ICON),
        };
        let texts = column![
            ui::ellipsis(entry.name().to_owned()).font(typography::ui_semibold()),
            ui::ellipsis(entry.summary().to_owned()).color(color::palette().text_secondary),
        ]
        .width(Length::Fill);
        let sheet = Message::OpenSheet(entry.id().to_owned());
        let open = iced::widget::button(
            row![picture, texts]
                .spacing(look::CARD_ICON_GAP)
                .align_y(Alignment::Center),
        )
        .width(Length::Fill)
        .padding(0)
        .style(iced::widget::button::text)
        .on_press(sheet.clone());
        // A stop of Tab (lot UX-09): Enter opens the application's sheet.
        let open = super::stop(open, sheet, metrics::ICON_BUTTON_RADIUS, None);
        // It sinks under a press, its veil with it (lot UX-32c).
        let open = ui::pressable_area(open, metrics::ICON_BUTTON_RADIUS);
        let mut line = row![open]
            .spacing(metrics::GAP_ICON)
            .align_y(Alignment::Center);
        if from.removable() {
            line = line.push(ui::danger_button(
                t::REMOVE.get(),
                Some(Message::RemoveApp(entry.id().to_owned())),
            ));
        }
        ui::card(line).width(Length::Fill).into()
    }

    /// « Mises à jour »: the system's state, the catalog's applications it brings, Flathub's,
    /// and Control Room's button.
    pub(super) fn updates_page<'a>(&'a self, shelf: &'a Shelf) -> Element<'a, Message> {
        let mut action = column![ui::secondary_button(
            t::OPEN_CONTROL_ROOM.get(),
            Some(Message::OpenUpdates)
        )]
        .spacing(metrics::GAP_TIGHT);
        if self.open_failed {
            action = action
                .push(ui::description(t::OPEN_FAILED.get()).color(color::palette().salmon_text));
        }
        let Some(updates) = &self.updates else {
            return column![ui::busy_line(t::UPDATES_READING.get()), action]
                .spacing(look::SHEET_GAP)
                .into();
        };
        let system = &updates.system;
        let words = match (system.outcome, system.restart) {
            (_, true) => t::UPDATES_RESTART.get().to_owned(),
            (None | Some(Outcome::NoRelease), _) => t::UPDATES_NEVER.get().to_owned(),
            (Some(Outcome::UpToDate), _) => t::UPDATES_UP_TO_DATE.get().to_owned(),
            (Some(Outcome::Available), _) => t::updates_waiting(system.available.max(1)),
            (Some(Outcome::Ready), _) => t::UPDATES_READY.get().to_owned(),
            (Some(Outcome::Installed), false) => t::UPDATES_UP_TO_DATE.get().to_owned(),
            (Some(Outcome::Problem), _) => t::UPDATES_PROBLEM.get().to_owned(),
        };
        let mut parts = Column::new().spacing(look::SHEET_GAP);
        let mut head = column![
            ui::body(words).font(typography::ui_semibold()),
            ui::description(t::UPDATES_NOTICE_LINE.get()),
        ]
        .spacing(metrics::GAP_ICON);
        head = head.push(action);
        parts = parts.push(ui::card(head).width(Length::Fill));
        // The catalog's Arch applications whose package the last check would update.
        let waiting = matches!(system.outcome, Some(Outcome::Available | Outcome::Ready));
        let brought: Vec<Element<'a, Message>> = system
            .plan
            .iter()
            .filter(|_| waiting)
            .filter_map(|planned| {
                let entry = shelf.entries().iter().find(|e| {
                    e.app.offers.iter().any(|o| {
                        o.installed.is_some()
                            && matches!(o.component.source, Source::Arch { .. })
                            && o.component.pkgname.as_deref() == Some(planned.name.as_str())
                    })
                })?;
                Some(version_line(
                    entry.name(),
                    format!("{} → {}", planned.old, planned.new),
                ))
            })
            .collect();
        if !brought.is_empty() {
            parts = parts.push(
                column![ui::nav_section(t::UPDATES_APPS.get())]
                    .extend(brought)
                    .spacing(metrics::GAP_TIGHT),
            );
        }
        let mut flathub =
            column![ui::nav_section(t::UPDATES_FLATHUB.get())].spacing(metrics::GAP_TIGHT);
        if system.flatpak_failed {
            flathub = flathub.push(ui::warning(t::UPDATES_FLATHUB_FAILED.get()));
        }
        flathub = match &updates.flathub {
            None => flathub.push(ui::description(t::UPDATES_FLATHUB_OFFLINE.get())),
            Some(ids) => {
                let named: Vec<Element<'a, Message>> = ids
                    .iter()
                    .filter_map(|id| shelf.get(shelf.position(id)?))
                    .map(|entry| version_line(entry.name(), String::new()))
                    .collect();
                match named.is_empty() {
                    true => flathub.push(ui::description(t::UPDATES_FLATHUB_NONE.get())),
                    false => flathub.extend(named),
                }
            }
        };
        parts = parts.push(flathub);
        scroll(parts).into()
    }
}

/// An application and the versions of its update.
fn version_line<'a>(name: &str, versions: String) -> Element<'a, Message> {
    row![
        ui::body(name.to_owned()),
        space::horizontal(),
        ui::description(versions)
    ]
    .align_y(Alignment::Center)
    .into()
}
