//! The « À propos » page (lot D-26e): the system's version, the name of its major and its
//! build, a link to the release notes, and the machine: its model, processor, memory, memory
//! swap (lot S-40), graphics cards, system disk and kernel (`about.rs`). Nothing to change: what cannot be read is left
//! out.

use iced::Element;
use iced::widget::Column;
use sherlock_ui::component as ui;
use sherlock_ui::control_room::{self as cr, texts as t};
use sherlock_ui::metrics;

use crate::app::{App, Message};
use crate::search::Setting;

impl App {
    pub(crate) fn about_page(&self, width: f32) -> Vec<Element<'_, Message>> {
        let Some(about) = &self.about else {
            let loading = ui::description(t::ABOUT_LOADING);
            return vec![self.card(None, vec![loading.into()])];
        };
        let value = |text: &str| -> Element<'_, Message> { ui::body(text.to_owned()).into() };
        // What each card's « Copier » puts on the clipboard, a line a value (lot UX-33b), as
        // the « À propos » of Windows copies its specifications.
        let line = |setting: Setting, value: &str| t::copied_line(setting.entry().1, value);
        let mut said = Vec::new();
        let mut system = Vec::new();
        if let Some(version) = &about.version {
            let help = match &about.codename {
                Some(name) => t::codename(name),
                None => t::VERSION_HELP.get().to_owned(),
            };
            said.push(line(Setting::Version, version));
            system.push(self.row(Setting::Version, width, help, value(version), false));
        }
        if let Some(build) = &about.build {
            let help = t::BUILD_HELP.get();
            said.push(line(Setting::Build, build));
            system.push(self.row(Setting::Build, width, help, value(build), false));
        }
        if let Some(kernel) = &about.kernel {
            let help = t::KERNEL_HELP.get();
            said.push(line(Setting::Kernel, kernel));
            system.push(self.row(Setting::Kernel, width, help, value(kernel), false));
        }
        let notes = ui::secondary_button(
            t::OPEN.get(),
            self.browser_for(about.home.as_deref())
                .map(|_| Message::OpenReleaseNotes),
        );
        system.push(self.row(
            Setting::ReleaseNotes,
            width,
            t::RELEASE_NOTES_HELP.get(),
            notes.into(),
            false,
        ));
        system.extend(copy_row(&about.name, said));

        // Long names go under their label in a narrow page.
        let long = width < cr::STACK_WIDTH;
        let mut said = Vec::new();
        let mut machine = Vec::new();
        if let Some(model) = &about.machine {
            let help = t::MACHINE_HELP.get();
            said.push(line(Setting::Machine, model));
            machine.push(self.row(Setting::Machine, width, help, value(model), long));
        }
        if let Some((name, cores)) = &about.processor {
            let help = t::cores(*cores);
            said.push(line(Setting::Processor, name));
            machine.push(self.row(Setting::Processor, width, help, value(name), long));
        }
        if let Some(gib) = about.memory_gib {
            let help = t::MEMORY_SIZE_HELP.get();
            said.push(line(Setting::Memory, &t::gigabytes(gib)));
            let size = value(&t::gigabytes(gib));
            machine.push(self.row(Setting::Memory, width, help, size, false));
        }
        // zram first, then the swap file (lot S-40): their sum, and each in the help.
        if let Some(swap) = &about.swap {
            let total: u64 = swap.iter().map(|s| s.tenths).sum();
            let (shown, help) = match total {
                0 => (
                    t::SWAP_NONE.get().to_owned(),
                    t::SWAP_NONE_HELP.get().to_owned(),
                ),
                _ => {
                    let parts: Vec<String> = swap
                        .iter()
                        .map(|s| t::swap_part(s.kind.into(), &t::gigabyte_tenths(s.tenths)))
                        .collect();
                    (t::gigabyte_tenths(total), parts.join(" "))
                }
            };
            said.push(line(Setting::Swap, &shown));
            machine.push(self.row(Setting::Swap, width, help, value(&shown), false));
        }
        for card in &about.graphics {
            said.push(line(Setting::Graphics, card));
        }
        if !about.graphics.is_empty() {
            let cards = about
                .graphics
                .iter()
                .map(|card| ui::body(card.as_str()).into());
            let cards = Column::with_children(cards)
                .spacing(metrics::GAP_TIGHT)
                .align_x(match long {
                    true => iced::Alignment::Start,
                    false => iced::Alignment::End,
                });
            let help = t::GRAPHICS_HELP.get();
            machine.push(self.row(Setting::Graphics, width, help, cards.into(), long));
        }
        if let Some((total, free)) = about.disk {
            let help = t::free_room(&sherlock_ui::texts::size(free));
            said.push(line(Setting::Disk, &sherlock_ui::texts::size(total)));
            let size = value(&sherlock_ui::texts::size(total));
            machine.push(self.row(Setting::Disk, width, help, size, false));
        }
        let mut cards = vec![self.card(Some(about.name.as_str()), system)];
        if !machine.is_empty() {
            machine.extend(copy_row(t::THIS_COMPUTER.get(), said));
            cards.push(self.card(Some(t::THIS_COMPUTER.get()), machine));
        }
        cards
    }
}

/// The card's « Copier », at the end on the right: its title, then its lines (lot UX-33b).
/// The button says « Copié » itself. Nothing when there is nothing to copy.
fn copy_row<'a>(title: &str, lines: Vec<String>) -> Option<Element<'a, Message>> {
    if lines.is_empty() {
        return None;
    }
    let text = std::iter::once(title.to_owned())
        .chain(lines)
        .collect::<Vec<_>>()
        .join("\n");
    let copy = sherlock_ui::confirm::copy_button(
        sherlock_ui::confirm::COPY.get(),
        Some(Message::Copy(text)),
    );
    Some(
        iced::widget::row![iced::widget::space::horizontal(), copy]
            .padding([metrics::GAP_TIGHT, 0.0])
            .into(),
    )
}
