//! « Manettes » (lot J-52, `docs/design/game-mode-ux.md` 6.10): what its cards say besides a
//! controller's name, how it is joined and whether it charges, and the one pressed last, tagged
//! « Utilisée »; the parts the controller reaches on the page.
//!
//! « Appairer une manette Bluetooth » (lot J-52b), its second page: BlueZ looks for devices
//! around while it is open (`StartDiscovery`, the adapter switched on first when it is off), the
//! controllers found and not paired yet are listed, A pairs one through
//! `system_services::bluetooth::pair` (its agent, then `Trusted` and `Connect`), as the bar and
//! Control Room do. A code the agent asks to confirm is confirmed with A, refused with B. The
//! page follows what BlueZ announces; leaving it stops the scan and cancels a pairing.

use std::collections::HashMap;

use iced::Task;
use iced::futures::StreamExt;
use iced::futures::stream::{self, BoxStream};
use sherlock_ui::games::text as t;
use sherlock_ui::i18n::Tr;
use system_services::Problem;
use system_services::bluetooth::{self, Asked, Bluetooth, Pairing, Reply, Trouble};

use super::{App, Message, Target};
use crate::pad::{self, Controller, Details};

/// What the controllers told besides their names.
#[derive(Debug, Default)]
pub struct Pads {
    /// The event device of the controller pressed last, while it is plugged in.
    pub used: Option<String>,
    /// How each controller is joined and whether it charges, by its event device.
    pub details: HashMap<String, Details>,
    /// « Appairer une manette Bluetooth », while it is open.
    pub search: Option<Search>,
}

/// What the pairing page knows of BlueZ.
#[derive(Debug, Default, PartialEq, Eq)]
pub enum Found {
    #[default]
    Reading,
    Ready(Bluetooth),
    /// No BlueZ, or no adapter.
    Absent,
}

/// The pairing page.
#[derive(Debug, Default)]
pub struct Search {
    pub found: Found,
    /// The adapter a scan runs on.
    pub scanning: Option<String>,
    /// The adapter was asked to switch on.
    powering: bool,
    /// The controller being paired.
    pub busy: Option<String>,
    /// The agent's question while it pairs, and how to answer it.
    pub asked: Option<(Asked, Reply)>,
    /// What failed last, said under the title.
    pub failure: Option<Tr>,
    pairing: Option<iced::task::Handle>,
}

impl Search {
    /// The controllers found, by their BlueZ path and name.
    pub fn found(&self) -> &[bluetooth::Device] {
        match &self.found {
            Found::Ready(read) => &read.devices,
            _ => &[],
        }
    }
}

/// What the page's parts do.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Pick {
    /// « Appairer une manette Bluetooth »: the page opens.
    Open,
    /// A controller found: it pairs.
    Device(String),
    /// « Confirmer » the agent's code.
    Confirm,
}

/// What BlueZ answers.
#[derive(Debug, Clone)]
pub enum Bt {
    Read(Result<Bluetooth, Problem>),
    /// BlueZ announced a change: read again.
    Changed,
    Pairing(Pairing),
    /// The adapter switched on, or the scan started or stopped.
    Done(Result<(), Problem>),
}

fn read() -> Task<Message> {
    Task::perform(
        async {
            let bus = system_services::bus::system().await?;
            bluetooth::controllers_found(&bus).await
        },
        |read| Message::Bluetooth(Bt::Read(read)),
    )
}

/// Runs `call` on the system bus for actions; its end comes back as `Bt::Done`.
fn act<F>(call: impl FnOnce(zbus::Connection) -> F + Send + 'static) -> Task<Message>
where
    F: Future<Output = system_services::Result<()>> + Send,
{
    Task::perform(
        async move {
            let bus = system_services::bus::system_for_actions().await?;
            call(bus).await
        },
        |done| Message::Bluetooth(Bt::Done(done)),
    )
}

/// What BlueZ announces, while the page is open; nothing without a bus.
pub fn changes() -> BoxStream<'static, Message> {
    stream::once(async {
        let changes = match system_services::bus::system().await {
            Ok(bus) => bluetooth::changes(&bus).await,
            Err(problem) => Err(problem),
        };
        match changes {
            Ok(changes) => changes.map(|()| Message::Bluetooth(Bt::Changed)).boxed(),
            Err(problem) => {
                tracing::warn!(%problem, "the pairing page will not follow BlueZ");
                stream::empty().boxed()
            }
        }
    })
    .flatten()
    .boxed()
}

impl Pads {
    /// A controller told something besides its presses.
    pub fn event(&mut self, event: pad::Event) {
        match event {
            pad::Event::Details(device, details) => {
                self.details.insert(device, details);
            }
            pad::Event::Used(device) => self.used = Some(device),
            pad::Event::Gone(device) => {
                self.details.remove(&device);
                if self.used.as_deref() == Some(device.as_str()) {
                    self.used = None;
                }
            }
            _ => {}
        }
    }

    pub fn details(&self, pad: &Controller) -> Details {
        self.details.get(&pad.device).copied().unwrap_or_default()
    }

    /// Whether `pad` is the one pressed last.
    pub fn is_used(&self, pad: &Controller) -> bool {
        self.used.as_deref() == Some(pad.device.as_str())
    }
}

impl App {
    /// The rows of « Manettes »: each card's « Tester la vibration » when it can vibrate, then
    /// « Appairer une manette Bluetooth ». On the pairing page: « Confirmer » while the agent
    /// asks, the controllers found otherwise.
    pub(crate) fn controllers_rows(&self) -> Vec<Vec<Target>> {
        if let Some(search) = &self.pads.search {
            if search.asked.is_some() {
                return vec![vec![Target::Pair(Pick::Confirm)]];
            }
            return search
                .found()
                .iter()
                .map(|d| vec![Target::Pair(Pick::Device(d.path.clone()))])
                .collect();
        }
        let mut rows: Vec<Vec<Target>> = self
            .controllers
            .iter()
            .map(|pad| {
                if pad.rumble {
                    vec![Target::Rumble(pad.device.clone())]
                } else {
                    Vec::new()
                }
            })
            .collect();
        rows.push(vec![Target::Pair(Pick::Open)]);
        rows
    }

    /// A part of « Manettes » or of its pairing page chosen.
    pub(crate) fn pick(&mut self, pick: Pick) -> Task<Message> {
        match pick {
            Pick::Open => {
                self.pads.search = Some(Search::default());
                self.focus = Default::default();
                read()
            }
            Pick::Device(path) => {
                let Some(search) = &mut self.pads.search else {
                    return Task::none();
                };
                if search.busy.is_some() {
                    return Task::none();
                }
                search.busy = Some(path.clone());
                search.failure = None;
                let pairing = stream::once(system_services::bus::system_for_actions())
                    .flat_map(move |bus| match bus {
                        Ok(bus) => bluetooth::pair(bus, path.clone()),
                        Err(problem) => stream::iter([Pairing::Done(Err(problem))]).boxed(),
                    })
                    .boxed();
                let (task, handle) =
                    Task::run(pairing, |p| Message::Bluetooth(Bt::Pairing(p))).abortable();
                search.pairing = Some(handle);
                task
            }
            Pick::Confirm => {
                self.answer(true);
                Task::none()
            }
        }
    }

    /// The agent's question answered: `yes` with A, no with B.
    fn answer(&mut self, yes: bool) {
        if let Some((_, reply)) = self.pads.search.as_mut().and_then(|s| s.asked.take()) {
            reply.send(yes);
        }
        self.focus = self.focus.clamp(&self.rows());
    }

    /// B on the pairing page: a question refused, else the page closes on « Manettes »; false
    /// when it is not open.
    pub(crate) fn search_back(&mut self) -> Option<Task<Message>> {
        let search = self.pads.search.as_ref()?;
        if search.asked.is_some() {
            self.answer(false);
            return Some(Task::none());
        }
        let task = self.close_search();
        let pair = Target::Pair(Pick::Open);
        if let Some(row) = self.targets().iter().position(|r| r.contains(&pair)) {
            self.focus = crate::focus::Focus::at(row, 0);
        }
        Some(task)
    }

    /// The pairing page closes: the pairing under way cancelled, the scan stopped.
    fn close_search(&mut self) -> Task<Message> {
        let Some(mut search) = self.pads.search.take() else {
            return Task::none();
        };
        if let Some(handle) = search.pairing.take() {
            handle.abort();
        }
        if let Some((_, reply)) = search.asked.take() {
            reply.send(false);
        }
        match search.scanning.take() {
            Some(adapter) => {
                act(move |bus| async move { bluetooth::discover(&bus, &adapter, false).await })
            }
            None => Task::none(),
        }
    }

    /// What BlueZ answered, while the page is open.
    pub(crate) fn bluetooth(&mut self, message: Bt) -> Task<Message> {
        let Some(search) = &mut self.pads.search else {
            return Task::none();
        };
        match message {
            Bt::Read(Ok(read)) => {
                let adapter = read.adapter.clone();
                let powered = read.powered;
                search.found = Found::Ready(read);
                self.focus = self.focus.clamp(&self.rows());
                let Some(search) = &mut self.pads.search else {
                    return Task::none();
                };
                if !powered && !search.powering {
                    search.powering = true;
                    return act(
                        move |bus| async move { bluetooth::power(&bus, &adapter, true).await },
                    );
                }
                if powered && search.scanning.is_none() {
                    search.scanning = Some(adapter.clone());
                    return act(move |bus| async move {
                        bluetooth::discover(&bus, &adapter, true).await
                    });
                }
            }
            Bt::Read(Err(problem)) => {
                tracing::warn!(%problem, "no Bluetooth to pair a controller");
                search.found = Found::Absent;
            }
            Bt::Changed => return read(),
            Bt::Done(Ok(())) => return read(),
            Bt::Done(Err(problem)) => {
                tracing::warn!(%problem, "Bluetooth refused the scan");
                search.scanning = None;
                search.failure = Some(t::PAIR_SEARCH_FAILED);
            }
            Bt::Pairing(Pairing::Ask(asked, reply)) => {
                search.asked = Some((asked, reply));
                self.focus = Default::default();
            }
            Bt::Pairing(Pairing::Canceled) => {
                search.asked = None;
                self.focus = self.focus.clamp(&self.rows());
            }
            Bt::Pairing(Pairing::Done(Ok(()))) => {
                search.pairing = None;
                let task = self.close_search();
                self.focus = self.focus.clamp(&self.rows());
                return Task::batch([task, self.say(t::PAIRED.get().to_owned())]);
            }
            Bt::Pairing(Pairing::Done(Err(problem))) => {
                tracing::warn!(%problem, "the controller did not pair");
                search.pairing = None;
                search.busy = None;
                search.asked = None;
                // Why, when BlueZ says (lot Q-284); « mode appairage » otherwise.
                search.failure = Some(match bluetooth::trouble(&problem) {
                    Trouble::Rejected => t::PAIR_REJECTED,
                    Trouble::InProgress => t::PAIR_BUSY,
                    Trouble::ServiceDown | Trouble::NotReady => t::PAIR_SERVICE_DOWN,
                    _ => t::PAIR_FAILED,
                });
                return read();
            }
        }
        Task::none()
    }

    /// The controller the header shows: the one pressed last, else one of the family whose
    /// marks are drawn.
    pub(crate) fn shown_controller(&self) -> Option<&Controller> {
        self.controllers
            .iter()
            .find(|c| self.pads.is_used(c))
            .or_else(|| self.controllers.iter().find(|c| c.kind == self.kind))
            .or(self.controllers.first())
    }
}
