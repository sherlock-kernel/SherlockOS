//! « Conteneurs », « Images », « Volumes », « Réseaux » (lot L-20): the shelves of what Docker
//! keeps, the Compose projects over the containers, a row per image, volume or network with
//! « Supprimer », the unused ones pruned, an image pulled.

use docker_engine::resources::{Image, Network, Removal, Volume};
use iced::widget::{Column, column, row};
use iced::{Alignment, Element, Length};
use sherlock_ui::component as ui;
use sherlock_ui::lab::{self as look, text as t};
use sherlock_ui::{color, metrics, typography};

use crate::app::{App, Dock, Message, Said, Shelf};

impl App {
    /// The shelves' control over what Docker keeps, then the shelf open.
    pub(super) fn docker_shelves<'a>(
        &'a self,
        containers: Vec<&'a docker_engine::Container>,
    ) -> Element<'a, Message> {
        let d = &self.docker;
        let choices = Shelf::ALL
            .iter()
            .map(|&shelf| {
                let label = match shelf {
                    Shelf::Containers => t::DK_CONTAINERS.get(),
                    Shelf::Images => t::DK_IMAGES.get(),
                    Shelf::Volumes => t::DK_VOLUMES.get(),
                    Shelf::Networks => t::DK_NETWORKS.get(),
                };
                (
                    label,
                    d.shelf == shelf,
                    Some(Message::Docker(Dock::Shelf(shelf))),
                )
            })
            .collect();
        let shelves = iced::widget::container(ui::segmented(choices)).width(look::SHELVES_WIDTH);
        let shelf: Element<'a, Message> = match d.shelf {
            Shelf::Containers => {
                let projects = self.compose_card();
                let list = self.container_list(containers);
                match projects {
                    Some(projects) => column![projects, list].spacing(metrics::GAP_ROW).into(),
                    None => list,
                }
            }
            shelf => match &d.resources {
                None => ui::busy_line(t::DK_READING.get()),
                Some((found, layers)) => {
                    let (images, volumes, cache) = found.room(*layers);
                    let mut page = Column::new().spacing(metrics::GAP_ROW);
                    page = page.push(ui::description(t::dk_room(images, volumes, cache)));
                    if shelf == Shelf::Images {
                        page = page.push(self.pull_line());
                    }
                    page = page.push(self.prune_line(shelf));
                    if let Some(said) = &d.said {
                        page = page.push(said_line(said, self.failure_details));
                    }
                    let rows: Vec<Element<'a, Message>> = match shelf {
                        Shelf::Images => found.images.iter().map(|i| self.image_row(i)).collect(),
                        Shelf::Volumes => {
                            found.volumes.iter().map(|v| self.volume_row(v)).collect()
                        }
                        _ => found.networks.iter().map(|n| self.network_row(n)).collect(),
                    };
                    let empty = match shelf {
                        Shelf::Images => t::DK_NO_IMAGE.get(),
                        Shelf::Volumes => t::DK_NO_VOLUME.get(),
                        _ => t::DK_NO_NETWORK.get(),
                    };
                    page.push(card_list(rows, empty)).into()
                }
            },
        };
        column![shelves, shelf]
            .spacing(metrics::GAP_ROW)
            .height(Length::Fill)
            .into()
    }

    /// The Compose projects, each with « Démarrer » or « Arrêter »; none when there is none.
    fn compose_card(&self) -> Option<Element<'_, Message>> {
        let projects = self.compose_projects();
        if projects.is_empty() {
            return None;
        }
        let p = color::palette();
        let d = &self.docker;
        let mut rows = Column::new().spacing(metrics::GAP_TIGHT);
        rows = rows.push(ui::section_label(t::DK_PROJECTS.get()));
        for project in projects {
            let dir = project.compose.dir.display().to_string();
            let line = match project.running {
                0 => t::dk_project_stopped(&dir),
                running => t::dk_project_running(running, project.total, &dir),
            };
            let names = column![
                ui::ellipsis(project.name).font(typography::code()),
                ui::ellipsis(line)
                    .size(typography::small_size())
                    .color(p.text_secondary),
            ]
            .spacing(2)
            .width(Length::Fill);
            let action: Element<'_, Message> = if d.composing.as_deref() == Some(project.name) {
                ui::description(t::WORKING.get()).into()
            } else {
                let free = d.composing.is_none();
                let (label, up) = match project.running {
                    0 => (t::START.get(), true),
                    _ => (t::STOP.get(), false),
                };
                let press =
                    free.then(|| Message::Docker(Dock::Compose(project.name.to_owned(), up)));
                ui::secondary_button(label, press).into()
            };
            rows = rows.push(
                row![names, action]
                    .spacing(metrics::GAP_ROW)
                    .align_y(Alignment::Center),
            );
            if let Some((_, message)) = d.compose_failed.as_ref().filter(|(n, _)| n == project.name)
            {
                // What happened in our words; Docker's own under « Détails » (lot UX-08).
                rows = rows.push(ui::failure(
                    t::failed_refused(message),
                    Some(message.as_str()),
                    self.failure_details,
                    Message::FailureDetails,
                ));
            }
        }
        Some(ui::card(rows).width(Length::Fill).into())
    }

    /// « Télécharger une image », its field and button, or the pull under way.
    fn pull_line(&self) -> Element<'_, Message> {
        let d = &self.docker;
        let free = d.pulling.is_none();
        let field = ui::text_field(
            t::DK_PULL_PLACEHOLDER.get(),
            &d.pull,
            free.then_some((|n| Message::Docker(Dock::PullName(n))) as fn(String) -> Message),
        )
        .on_submit_maybe(free.then_some(Message::Docker(Dock::Pull)))
        .font(typography::code())
        .width(look::NAME_FIELD_WIDTH);
        let action: Element<'_, Message> = match &d.pulling {
            Some(image) => ui::description(t::dk_pulling(image)).into(),
            None => ui::secondary_button(
                t::DK_PULL.get(),
                (!d.pull.trim().is_empty()).then_some(Message::Docker(Dock::Pull)),
            )
            .into(),
        };
        row![ui::body(t::DK_PULL_LABEL.get()), field, action]
            .spacing(metrics::GAP_ROW)
            .align_y(Alignment::Center)
            .into()
    }

    /// The shelf's prunes, or the confirmation of the one asked.
    fn prune_line(&self, shelf: Shelf) -> Element<'_, Message> {
        let d = &self.docker;
        let prunes: &[Removal] = match shelf {
            Shelf::Images => &[Removal::UnusedImages, Removal::Cache],
            Shelf::Volumes => &[Removal::UnusedVolumes],
            _ => &[Removal::UnusedNetworks],
        };
        if let Some(asked) = d.confirm.as_ref().filter(|r| prunes.contains(r)) {
            return self.confirm_line(prune_ask(asked));
        }
        if let Some(removing) = d.removing.as_ref().filter(|r| prunes.contains(r)) {
            return ui::description(t::dk_removing(prune_label(removing))).into();
        }
        let free = d.removing.is_none() && d.confirm.is_none();
        let mut line = row![].spacing(metrics::GAP_ICON);
        for prune in prunes {
            line = line.push(ui::secondary_button(
                prune_label(prune),
                free.then(|| Message::Docker(Dock::Ask(prune.clone()))),
            ));
        }
        line.into()
    }

    /// « Supprimer … ? » with « Supprimer » and « Annuler ».
    fn confirm_line(&self, ask: String) -> Element<'_, Message> {
        row![
            ui::body(ask).width(Length::Fill),
            ui::danger_button(t::DK_REMOVE.get(), Some(Message::Docker(Dock::Confirm))),
            ui::secondary_button(t::CANCEL.get(), Some(Message::Docker(Dock::Cancel))),
        ]
        .spacing(metrics::GAP_ICON)
        .align_y(Alignment::Center)
        .into()
    }

    /// A row: its name in the code font, its line, and « Supprimer » when `removable` (its
    /// confirmation in its place once asked, « En cours… » meanwhile).
    fn resource_row<'a>(
        &'a self,
        name: String,
        line: String,
        removal: Removal,
        removable: bool,
    ) -> Element<'a, Message> {
        let p = color::palette();
        let d = &self.docker;
        if d.confirm.as_ref() == Some(&removal) {
            return self.confirm_line(t::dk_remove_ask(&name));
        }
        let names = column![
            ui::ellipsis(name).font(typography::code()),
            ui::ellipsis(line)
                .size(typography::small_size())
                .color(p.text_secondary),
        ]
        .spacing(2)
        .width(Length::Fill);
        let action: Element<'a, Message> = if d.removing.as_ref() == Some(&removal) {
            ui::description(t::WORKING.get()).into()
        } else {
            let free = removable && d.removing.is_none() && d.confirm.is_none();
            ui::secondary_button(
                t::DK_REMOVE.get(),
                free.then(|| Message::Docker(Dock::Ask(removal))),
            )
            .into()
        };
        row![names, action]
            .spacing(metrics::GAP_ROW)
            .align_y(Alignment::Center)
            .height(look::ROW_HEIGHT)
            .into()
    }

    fn image_row<'a>(&'a self, image: &'a Image) -> Element<'a, Message> {
        let digits = image.id.trim_start_matches("sha256:");
        let name = match image.tags.as_slice() {
            [] => t::dk_untagged(&digits[..12]),
            tags => tags.join(", "),
        };
        let line = t::dk_image_line(image.size, image.containers, self.now - image.created);
        let removal = Removal::Image(image.id.clone());
        self.resource_row(name, line, removal, image.containers == 0)
    }

    fn volume_row<'a>(&'a self, volume: &'a Volume) -> Element<'a, Message> {
        let line = t::dk_volume_line(volume.size, volume.containers, volume.project.as_deref());
        let removal = Removal::Volume(volume.name.clone());
        self.resource_row(volume.name.clone(), line, removal, volume.containers == 0)
    }

    fn network_row<'a>(&'a self, network: &'a Network) -> Element<'a, Message> {
        let line = t::dk_network_line(&network.driver, network.containers, network.builtin);
        let removal = Removal::Network(network.id.clone());
        let removable = !network.builtin && network.containers == 0;
        self.resource_row(network.name.clone(), line, removal, removable)
    }
}

/// The rows in one scrolling card, divided; a line when there is none.
fn card_list<'a>(rows: Vec<Element<'a, Message>>, empty: &'a str) -> Element<'a, Message> {
    if rows.is_empty() {
        return ui::description(empty).into();
    }
    let mut list = Column::new().spacing(look::ROW_GAP);
    for (n, r) in rows.into_iter().enumerate() {
        if n > 0 {
            list = list.push(ui::divider());
        }
        list = list.push(r);
    }
    sherlock_ui::scroll::scroll(ui::card(list).width(Length::Fill))
        .height(Length::Fill)
        .into()
}

fn prune_label(removal: &Removal) -> &'static str {
    match removal {
        Removal::UnusedImages => t::DK_PRUNE_IMAGES.get(),
        Removal::Cache => t::DK_PRUNE_CACHE.get(),
        Removal::UnusedVolumes => t::DK_PRUNE_VOLUMES.get(),
        _ => t::DK_PRUNE_NETWORKS.get(),
    }
}

fn prune_ask(removal: &Removal) -> String {
    match removal {
        Removal::UnusedImages => t::DK_PRUNE_IMAGES_ASK.get(),
        Removal::Cache => t::DK_PRUNE_CACHE_ASK.get(),
        Removal::UnusedVolumes => t::DK_PRUNE_VOLUMES_ASK.get(),
        _ => t::DK_PRUNE_NETWORKS_ASK.get(),
    }
    .to_owned()
}

/// What was done last: a pull, the room freed, a removal; or why not, in our words, with
/// Docker's own under « Détails » (`details`: unfolded).
fn said_line<'a>(said: &'a Said, details: bool) -> Element<'a, Message> {
    let p = color::palette();
    match said {
        Said::Pulled(image) => ui::description(t::dk_pulled(image)).into(),
        Said::Freed(bytes) => ui::description(t::dk_freed(*bytes)).into(),
        Said::Removed => ui::description(t::DK_REMOVED.get()).into(),
        Said::PullInvalid => ui::description(t::DK_PULL_INVALID.get())
            .color(p.salmon_text)
            .into(),
        Said::Failed(failure) => ui::failure(
            super::containers::failure_text(failure),
            super::containers::failure_raw(failure),
            details,
            Message::FailureDetails,
        ),
    }
}
