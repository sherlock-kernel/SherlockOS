//! Earbuds in the Bluetooth devices of the control centre (ADR 0073, lot EB-04a): under the line
//! of connected earbuds, the batteries of each part with their charge and the listening mode as a
//! segmented control. Read from the session service `sherlockos-earbuds`
//! (`org.sherlockos.Earbuds`) when the panel opens and at each change it announces; without it,
//! the line stays what BlueZ says.

use ::earbuds::bus::{self as service, Entry};
use ::earbuds::{Mode, State};
use iced::futures::StreamExt;
use iced::futures::stream::{self, BoxStream};
use iced::widget::{column, row, space};
use iced::{Alignment, Element, Task};
use sherlock_ui::component as ui;
use sherlock_ui::earbuds as look;
use sherlock_ui::metrics;

use super::{Message, Quick};

/// What the control centre knows of the earbuds.
#[derive(Debug, Clone, Default)]
pub struct Earbuds {
    /// By BlueZ path.
    pub entries: Vec<(String, State)>,
    /// A mode asked and not confirmed yet: its device and the mode.
    pub asking: Option<(String, Mode)>,
    /// The device whose last mode could not be asked.
    pub failed: Option<String>,
}

#[derive(Debug, Clone)]
pub enum Event {
    /// The service announced a change, started or stopped: read again.
    Changed,
    Read(Vec<Entry>),
    /// A listening mode chosen for a device.
    Choose(String, look::Mode),
    /// The service took the mode asked, or refused it.
    Asked(String, Result<(), String>),
}

impl Quick {
    pub(super) fn read_earbuds(&self) -> Task<Message> {
        Task::perform(
            async {
                let session = crate::bus::session().await?;
                service::devices(&session).await
            },
            |read| match read {
                Ok(entries) => Message::Earbuds(Event::Read(entries)),
                Err(error) => {
                    tracing::debug!(%error, "the earbuds not read");
                    Message::Earbuds(Event::Read(Vec::new()))
                }
            },
        )
    }

    pub(super) fn earbuds_event(&mut self, event: Event) -> Task<Message> {
        match event {
            Event::Changed => return self.read_earbuds(),
            Event::Read(entries) => {
                self.earbuds.entries = entries
                    .into_iter()
                    .map(|e| {
                        let state = e.state();
                        (e.device, state)
                    })
                    .collect();
                // The mode asked shows once the earbuds confirm it, or another one instead.
                let confirmed = self.earbuds.asking.as_ref().is_some_and(|(path, mode)| {
                    self.earbuds_of(path)
                        .is_none_or(|state| state.mode == Some(*mode))
                });
                if confirmed {
                    self.earbuds.asking = None;
                }
            }
            Event::Choose(path, mode) => {
                let Some(mode) = back(mode) else {
                    return Task::none();
                };
                // One change at a time; the current mode is not asked again.
                let current = self.earbuds_of(&path).and_then(|state| state.mode);
                if self.earbuds.asking.is_some() || current == Some(mode) {
                    return Task::none();
                }
                self.earbuds.failed = None;
                self.earbuds.asking = Some((path.clone(), mode));
                return Task::perform(
                    async move {
                        let asked = async {
                            let session = crate::bus::session().await?;
                            service::set_mode(&session, &path, mode).await
                        };
                        let result = asked.await.map_err(|e| e.to_string());
                        (path, result)
                    },
                    |(path, result)| Message::Earbuds(Event::Asked(path, result)),
                );
            }
            Event::Asked(_, Ok(())) => {}
            Event::Asked(path, Err(error)) => {
                tracing::warn!(%error, "the listening mode not asked");
                self.earbuds.asking = None;
                self.earbuds.failed = Some(path);
            }
        }
        Task::none()
    }

    pub(super) fn earbuds_of(&self, path: &str) -> Option<&State> {
        self.earbuds
            .entries
            .iter()
            .find(|(p, _)| p == path)
            .map(|(_, state)| state)
    }

    /// The batteries and the listening mode of the earbuds at `path`, under their line; nothing
    /// for a device the service does not talk to.
    pub(super) fn earbuds_view(&self, path: &str) -> Option<Element<'_, Message>> {
        let state = self.earbuds_of(path)?;
        let parts = parts(state);
        if parts.is_empty() && state.modes.is_empty() {
            return None;
        }
        let mut block = column![].spacing(metrics::GAP_ICON);
        if !parts.is_empty() {
            block = block.push(look::batteries(&parts));
        }
        if !state.modes.is_empty() {
            let asking = self.earbuds.asking.as_ref();
            let current = asking
                .filter(|(p, _)| p == path)
                .map(|(_, m)| *m)
                .or(state.mode)
                .and_then(shown);
            let offered: Vec<look::Mode> = state.modes.iter().filter_map(|m| shown(*m)).collect();
            let device = path.to_owned();
            let choose =
                move |mode: look::Mode| Message::Earbuds(Event::Choose(device.clone(), mode));
            let control = look::modes(&offered, current, true, choose);
            let name = current.map(look::Mode::name).unwrap_or_default();
            let head = row![
                ui::description(look::LISTENING_MODE.get()),
                space::horizontal(),
                ui::description(name),
            ]
            .align_y(Alignment::Center);
            block = block.push(column![head, control].spacing(metrics::GAP_TIGHT * 2.0));
        }
        if self.earbuds.failed.as_deref() == Some(path) {
            block = block.push(ui::description(look::MODE_FAILED.get()));
        }
        Some(
            iced::widget::container(block)
                .padding([metrics::GAP_TIGHT * 2.0, metrics::MENU_ITEM_PADDING])
                .into(),
        )
    }
}

/// The parts whose battery is known, in the order they show: left, right, case, or the headset.
pub fn parts(state: &State) -> Vec<(look::Part, u8, bool)> {
    state
        .batteries
        .known()
        .filter_map(|(id, b)| Some((look::Part::from_id(id)?, b.level, b.charging)))
        .collect()
}

/// The same mode, as the screen names it (the earbuds' bus gives both their names).
fn shown(mode: Mode) -> Option<look::Mode> {
    look::Mode::from_id(mode.id())
}

fn back(mode: look::Mode) -> Option<Mode> {
    Mode::from_id(mode.id())
}

/// The service's changes while the control centre is open: its signal, its arrival and its
/// departure. Without a session bus, nothing.
pub fn watch() -> BoxStream<'static, ()> {
    stream::once(async {
        match crate::bus::session().await {
            Ok(session) => service::changes(&session).await.ok(),
            Err(_) => None,
        }
    })
    .flat_map(|changes| changes.unwrap_or_else(|| stream::empty().boxed()))
    .boxed()
}
