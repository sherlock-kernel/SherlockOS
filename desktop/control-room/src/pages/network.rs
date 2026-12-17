//! The « Réseau » page (lot D-26n, audit C2): Wi-Fi on or off, the networks around, joining one
//! (a password, WEP, or an enterprise network as eduroam: what the bar sends here), a hidden
//! network by its name, and forgetting the network in use. Every call goes to NetworkManager,
//! off the interface thread (`crate::network`); polkit asks where its policy wants it.
//!
//! The saved networks are apart (lot UX-30). Around: the one in use, « Réseaux connus », then
//! « Autres réseaux ». And « Réseaux enregistrés », every Wi-Fi connection NetworkManager
//! keeps, around or not, in the order it tries them: each opens on whether it is joined by
//! itself, whether it is metered, its password (shown once polkit let it, hidden again a
//! minute later or when the page is left) and « Oublier ce réseau », which asks first.

use std::time::Duration;

use iced::widget::{Column, container, row, space};
use iced::{Alignment, Element, Length, Task};
use sherlock_ui::component as ui;
use sherlock_ui::control_room::texts as t;
use sherlock_ui::icon::Icon;
use sherlock_ui::metrics;
use sherlock_ui::motion::Appear;
use sherlock_ui::rows::{self, Rows};
use system_services::Problem;
use system_services::network::{Credentials, Details, Eap, Network, Security, Wifi};
use system_services::saved_wifi::Saved;
use system_services::secret::Secret;

use crate::app::{App, Message};
use crate::network as nm;
use crate::search::Setting;
use crate::view::{busy_line, error_line};

/// What the page knows of the Wi-Fi.
#[derive(Debug, Default)]
pub struct Net {
    /// `None` while it is read the first time; `Some(None)`: NetworkManager does not answer.
    pub(crate) wifi: Option<Option<Wifi>>,
    /// The connected network's address, router and hardware address, to read and to copy
    /// (lot UX-33b); `None` while connected to none or until read.
    pub(crate) details: Option<Details>,
    pub(crate) form: Option<Form>,
    /// An action is on its way: the buttons wait.
    pub(crate) busy: bool,
    pub(crate) problem: Option<&'static str>,
    /// Every saved network; `None` until they are read, or when they cannot be.
    pub(crate) saved: Option<Vec<Saved>>,
    /// The saved network whose settings show, by its connection.
    pub(crate) opened: Option<String>,
    /// When they started to show, on the clock of the animations: they arrive as a row of a
    /// list does (`motion::Appear::ROW`). `None` at rest.
    pub(crate) opened_at: Option<Duration>,
    /// The saved network whose « Oublier ce réseau » waits for its confirmation.
    pub(crate) forgetting: Option<String>,
    /// The password shown, of which saved network, and the readings of the page it has left
    /// before it is hidden again (`SHOWN_FOR`).
    pub(crate) shown: Option<(String, Secret, u8)>,
    /// What went wrong with a saved network, said under its settings.
    pub(crate) saved_problem: Option<(String, &'static str)>,
    /// The networks around as rows that arrive and leave (lot UX-12c): one that comes in
    /// reach opens its place, one that goes out of reach folds.
    pub(crate) around: Rows<String, Network>,
}

/// How many readings of the page a password stays shown: a minute, at one every
/// `network::READ_EVERY`.
pub(crate) const SHOWN_FOR: u8 = 12;

/// How the network to join is protected, as the form asks it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Kind {
    Open,
    Password,
    Wep,
    Enterprise,
}

/// The form of a network to join: one of the list (`point`), or a hidden one by its name.
#[derive(Debug, Clone, PartialEq)]
pub struct Form {
    pub(crate) ssid: String,
    /// The network of the scan; `None` for a hidden one.
    pub(crate) network: Option<Network>,
    pub(crate) kind: Kind,
    pub(crate) method: Eap,
    pub(crate) identity: String,
    pub(crate) password: String,
    pub(crate) domain: String,
}

impl Form {
    fn new(network: Option<Network>, kind: Kind) -> Self {
        Self {
            ssid: network.as_ref().map(|n| n.ssid.clone()).unwrap_or_default(),
            network,
            kind,
            method: Eap::Peap,
            identity: String::new(),
            password: String::new(),
            domain: String::new(),
        }
    }

    /// Everything the network needs is typed.
    pub(crate) fn ready(&self) -> bool {
        let named = !self.ssid.trim().is_empty();
        named
            && match self.kind {
                Kind::Open => true,
                Kind::Password | Kind::Wep => !self.password.is_empty(),
                Kind::Enterprise => !self.identity.is_empty() && !self.password.is_empty(),
            }
    }

    pub(crate) fn credentials(&self) -> Credentials {
        match self.kind {
            Kind::Open => Credentials::None,
            Kind::Password => Credentials::Password(self.password.clone()),
            Kind::Wep => Credentials::Wep(self.password.clone()),
            Kind::Enterprise => Credentials::Enterprise {
                method: self.method,
                identity: self.identity.trim().to_owned(),
                password: self.password.clone(),
                domain: Some(self.domain.trim().to_owned()).filter(|d| !d.is_empty()),
            },
        }
    }
}

#[derive(Debug, Clone)]
pub enum Change {
    Read(Result<Wifi, Problem>),
    /// The connected network's details, read.
    Details(Result<Details, Problem>),
    Tick,
    Toggle(bool),
    Scan,
    Pick(Network),
    /// Joined through its saved connection (`true`), or a form must ask.
    Rejoined(Network, Result<bool, Problem>),
    Other,
    Ssid(String),
    Kind(Kind),
    Method(Eap),
    Identity(String),
    Password(String),
    Domain(String),
    Join,
    Cancel,
    Forget(String),
    Done(Result<(), Problem>),
    /// The saved networks, read.
    Saved(Result<Vec<Saved>, Problem>),
    /// A saved network opened, or closed when it was open.
    Open(String),
    Auto(String, bool),
    Metered(String, bool),
    AskForget(String),
    ConfirmForget(bool),
    /// A change of a saved network ended.
    Changed(String, Result<(), Problem>),
    ShowPassword(String),
    /// polkit's answer and the password read: `None` when none is kept.
    PasswordRead(String, Result<Option<Secret>, Problem>),
    HidePassword,
}

fn net(change: Change) -> Message {
    Message::Network(change)
}

fn read() -> Task<Message> {
    Task::batch([
        Task::perform(nm::read(), |read| net(Change::Read(read))),
        Task::perform(nm::saved(), |read| net(Change::Saved(read))),
    ])
}

/// What the page says of a problem.
fn say(problem: &Problem) -> &'static str {
    match problem {
        Problem::Refused(_) => t::NETWORK_REFUSED.get(),
        Problem::Failed(text) if text == nm::WRONG_PASSWORD => t::NETWORK_WRONG_PASSWORD.get(),
        _ => t::NETWORK_FAILED.get(),
    }
}

impl App {
    /// Reads the Wi-Fi when the page opens. What was left open the last time is closed: a
    /// password shown, a question waiting.
    pub(crate) fn open_network(&mut self) -> Task<Message> {
        self.network.hide();
        self.network.forgetting = None;
        self.network.saved_problem = None;
        read()
    }

    pub(crate) fn update_network(&mut self, change: Change) -> Task<Message> {
        let now = self.now();
        let n = &mut self.network;
        let device = n
            .wifi
            .as_ref()
            .and_then(|w| w.as_ref())
            .and_then(|w| w.device.clone());
        let act = |n: &mut Net, task: Task<Message>| {
            n.busy = true;
            n.problem = None;
            task
        };
        match change {
            Change::Read(read) => {
                n.wifi = Some(read.map_err(|e| tracing::warn!(%e, "Wi-Fi not read")).ok());
                let on = n
                    .wifi
                    .as_ref()
                    .and_then(|w| w.as_ref())
                    .filter(|w| w.enabled);
                match on.and_then(|w| w.device.clone().filter(|_| w.connected().is_some())) {
                    Some(device) => {
                        return Task::perform(nm::details(device), |r| net(Change::Details(r)));
                    }
                    None => n.details = None,
                }
            }
            Change::Details(read) => {
                n.details = read
                    .map_err(|e| tracing::debug!(%e, "details not read"))
                    .ok();
            }
            Change::Tick => {
                // A password does not stay on the screen.
                let left = n.shown.as_mut().map(|(_, _, left)| {
                    *left = left.saturating_sub(1);
                    *left
                });
                if left == Some(0) {
                    n.hide();
                }
                if !n.busy {
                    return read();
                }
            }
            Change::Toggle(on) => {
                let done = Task::perform(nm::enable(on), |r| net(Change::Done(r)));
                return act(n, done);
            }
            Change::Scan => {
                if let Some(device) = device {
                    let done = Task::perform(nm::scan(device), |r| net(Change::Done(r)));
                    return act(n, done);
                }
            }
            Change::Pick(network) => {
                let Some(device) = device else {
                    return Task::none();
                };
                n.form = None;
                if network.security == Security::Open {
                    let done = nm::join(
                        device,
                        network.ssid.clone(),
                        Some(network.path.clone()),
                        Credentials::None,
                    );
                    return act(n, Task::perform(done, |r| net(Change::Done(r))));
                }
                let again = network.clone();
                let done = Task::perform(nm::rejoin(device, network), move |r| {
                    net(Change::Rejoined(again.clone(), r))
                });
                return act(n, done);
            }
            Change::Rejoined(network, joined) => {
                n.busy = false;
                match joined {
                    Ok(true) => return read(),
                    Ok(false) => {
                        // WEP and 802.1X say the same flags: the form starts on the one met most.
                        let kind = match network.security {
                            Security::Other => Kind::Enterprise,
                            _ => Kind::Password,
                        };
                        n.form = Some(Form::new(Some(network), kind));
                    }
                    Err(problem) => n.problem = Some(say(&problem)),
                }
            }
            Change::Other => n.form = Some(Form::new(None, Kind::Password)),
            Change::Cancel => n.form = None,
            Change::Ssid(text) => edit(n, |f| f.ssid = bounded(text, 32)),
            Change::Kind(kind) => edit(n, |f| f.kind = kind),
            Change::Method(method) => edit(n, |f| f.method = method),
            Change::Identity(text) => edit(n, |f| f.identity = bounded(text, 256)),
            Change::Password(text) => edit(n, |f| f.password = bounded(text, 256)),
            Change::Domain(text) => edit(n, |f| f.domain = bounded(text, 256)),
            Change::Join => {
                let (Some(form), Some(device)) = (n.form.clone(), device) else {
                    return Task::none();
                };
                if !form.ready() {
                    return Task::none();
                }
                let task = match (&form.network, form.kind) {
                    // Visible, with a password: WPA2 or WPA3 as the network says.
                    (Some(network), Kind::Password) => {
                        let done = nm::connect(device, network.clone(), form.password.clone());
                        Task::perform(done, |r| net(Change::Done(r)))
                    }
                    (network, _) => {
                        let point = network.as_ref().map(|n| n.path.clone());
                        let done = nm::join(
                            device,
                            form.ssid.trim().to_owned(),
                            point,
                            form.credentials(),
                        );
                        Task::perform(done, |r| net(Change::Done(r)))
                    }
                };
                n.form = None;
                return act(n, task);
            }
            Change::Forget(ssid) => {
                let done = Task::perform(nm::forget(ssid), |r| net(Change::Done(r)));
                return act(n, done);
            }
            Change::Done(result) => {
                n.busy = false;
                if let Err(problem) = result {
                    tracing::warn!(%problem, "Wi-Fi action");
                    n.problem = Some(say(&problem));
                }
                return read();
            }
            Change::Saved(read) => {
                n.saved = read
                    .map_err(|e| tracing::warn!(%e, "saved networks not read"))
                    .ok();
                // What was open on a network that is no longer saved closes.
                let saved = n.saved.as_deref().unwrap_or_default();
                let kept = |path: &String| saved.iter().any(|s| s.path == *path);
                if n.opened.as_ref().is_some_and(|path| !kept(path)) {
                    n.opened = None;
                }
                if n.forgetting.as_ref().is_some_and(|path| !kept(path)) {
                    n.forgetting = None;
                }
                if n.shown.as_ref().is_some_and(|(path, _, _)| !kept(path)) {
                    n.hide();
                }
            }
            Change::Open(path) => {
                n.hide();
                n.forgetting = None;
                n.saved_problem = None;
                n.opened = (n.opened.as_deref() != Some(path.as_str())).then_some(path);
                n.opened_at = n.opened.as_ref().map(|_| now);
            }
            Change::Auto(path, on) => {
                let changed = path.clone();
                let done = Task::perform(nm::set_auto(path, on), move |r| {
                    net(Change::Changed(changed.clone(), r))
                });
                n.saved_problem = None;
                return act(n, done);
            }
            Change::Metered(path, on) => {
                let changed = path.clone();
                let done = Task::perform(nm::set_metered(path, on), move |r| {
                    net(Change::Changed(changed.clone(), r))
                });
                n.saved_problem = None;
                return act(n, done);
            }
            Change::AskForget(path) => {
                n.saved_problem = None;
                n.forgetting = Some(path);
            }
            Change::ConfirmForget(yes) => {
                let Some(path) = n.forgetting.take().filter(|_| yes) else {
                    return Task::none();
                };
                n.hide();
                let changed = path.clone();
                let done = Task::perform(nm::forget_saved(path), move |r| {
                    net(Change::Changed(changed.clone(), r))
                });
                return act(n, done);
            }
            Change::Changed(path, result) => {
                n.busy = false;
                if let Err(problem) = result {
                    tracing::warn!(%problem, "saved network");
                    let line = match problem {
                        Problem::Refused(_) => t::NETWORK_REFUSED.get(),
                        _ => t::SAVED_FAILED.get(),
                    };
                    n.saved_problem = Some((path, line));
                }
                return read();
            }
            Change::ShowPassword(path) => {
                n.hide();
                n.saved_problem = None;
                let asked = path.clone();
                let done = Task::perform(nm::password(path), move |r| {
                    net(Change::PasswordRead(asked.clone(), r))
                });
                return act(n, done);
            }
            Change::PasswordRead(path, read) => {
                n.busy = false;
                // Asked for a network that was closed or forgotten meanwhile: not shown.
                if n.opened.as_deref() != Some(path.as_str()) {
                    return Task::none();
                }
                match read {
                    Ok(Some(password)) => n.shown = Some((path, password, SHOWN_FOR)),
                    Ok(None) => n.saved_problem = Some((path, t::NO_PASSWORD_KEPT.get())),
                    Err(problem) => {
                        tracing::warn!(%problem, "a saved network's password");
                        n.saved_problem = Some((path, t::PASSWORD_NOT_SHOWN.get()));
                    }
                }
            }
            Change::HidePassword => n.hide(),
        }
        Task::none()
    }

    pub(crate) fn network_page(&self, width: f32) -> Vec<Element<'_, Message>> {
        let n = &self.network;
        let note = |text| {
            let note = container(ui::description(text)).padding([metrics::GAP_ICON, 0.0]);
            vec![self.card(None, vec![note.into()])]
        };
        let wifi = match &n.wifi {
            None => return note(t::NETWORK_LOADING),
            Some(None) => return note(t::NETWORK_UNAVAILABLE),
            Some(Some(wifi)) => wifi,
        };
        if wifi.device.is_none() {
            return note(t::NO_WIFI);
        }
        let switch: fn(bool) -> Message = |on| net(Change::Toggle(on));
        let toggle = ui::toggle(
            wifi.enabled,
            (!n.busy && !wifi.hardware_off).then_some(switch),
        );
        let help = match wifi.hardware_off {
            true => t::WIFI_HARDWARE_OFF,
            false => t::WIFI_HELP,
        };
        let mut first = vec![self.row(Setting::Wifi, width, help.get(), toggle.into(), false)];
        // The network in use: its addresses, each copied by its button (lot UX-33b).
        if let Some(details) = n.details.as_ref().filter(|_| wifi.connected().is_some()) {
            // The address without its prefix (`/24`): what is typed elsewhere.
            let address = details
                .address
                .as_deref()
                .map(|a| a.split('/').next().unwrap_or(a).to_owned());
            let lines = [
                (t::IP_ADDRESS.get(), address),
                (t::ROUTER.get(), details.gateway.clone()),
                (t::HARDWARE_ADDRESS.get(), details.hardware.clone()),
            ];
            for (label, value) in lines {
                if let Some(value) = value {
                    first.push(Self::copy_line(label, value));
                }
            }
        }
        if n.busy {
            first.push(busy_line(t::WORKING));
        } else if let Some(problem) = n.problem {
            first.push(error_line(problem));
        }
        let mut cards = vec![self.card(None, first)];
        if !wifi.enabled {
            // The saved networks are managed with the Wi-Fi off too.
            cards.extend(self.saved_card(wifi));
            return cards;
        }
        let mut rows: Vec<Element<'_, Message>> = Vec::new();
        if wifi.networks.is_empty() {
            rows.push(ui::description(t::NO_NETWORK).into());
        }
        // The one in use first, then the saved ones around, then the others (lot UX-30):
        // `network::arranged` gave them in that order, a label opens each of the two groups.
        let mut group = None;
        // A network that comes in reach opens its place, one that goes folds (lot UX-12c).
        let drawn = n
            .around
            .drawn(wifi.networks.iter().map(|n| (&n.path, n)), self.now());
        for row in &drawn {
            let network = row.value;
            let label = match (network.active, network.saved) {
                (true, _) => None,
                (false, true) => Some(t::KNOWN_NETWORKS),
                (false, false) => Some(t::OTHER_NETWORKS),
            };
            // A network that leaves keeps no label of its own.
            if let Some(label) = label.filter(|label| !row.leaving && group != Some(*label)) {
                group = Some(label);
                rows.push(section(label.get()));
            }
            let detail = match (network.active, network.security) {
                (true, _) => t::CONNECTED,
                (_, Security::Open) => t::OPEN_NETWORK,
                (_, Security::Other) => t::ENTERPRISE_NETWORK,
                _ => t::PROTECTED_NETWORK,
            };
            let trailing: Option<Element<'_, Message>> = network.active.then(|| {
                let forget = (!n.busy).then(|| net(Change::Forget(network.ssid.clone())));
                ui::secondary_button(t::FORGET.get(), forget).into()
            });
            let pick = (!n.busy && !network.active).then(|| net(Change::Pick(network.clone())));
            let item = ui::list_item(
                Icon::Network,
                &network.ssid,
                Some(detail.get()),
                trailing,
                pick,
            );
            rows.push(rows::slot(row, item));
            if let Some(form) = &n.form
                && form
                    .network
                    .as_ref()
                    .is_some_and(|f| f.path == network.path)
            {
                rows.push(self.form(form));
            }
        }
        if let Some(form) = n.form.as_ref().filter(|f| f.network.is_none()) {
            rows.push(self.form(form));
        }
        let scan = (!n.busy).then(|| net(Change::Scan));
        let other = (!n.busy && n.form.is_none()).then(|| net(Change::Other));
        let buttons = row![
            ui::secondary_button(t::SCAN.get(), scan),
            ui::secondary_button(t::OTHER_NETWORK.get(), other),
            space::horizontal(),
        ]
        .spacing(metrics::GAP_ICON);
        rows.push(container(buttons).padding([metrics::GAP_ICON, 0.0]).into());
        cards.push(self.card(Some(t::NETWORKS.get()), rows));
        cards.extend(self.saved_card(wifi));
        cards
    }

    /// « Réseaux enregistrés »: every saved network, the one opened with its settings.
    /// Nothing when they could not be read.
    fn saved_card<'a>(&'a self, wifi: &'a Wifi) -> Option<Element<'a, Message>> {
        let n = &self.network;
        let saved = n.saved.as_ref()?;
        let mut rows: Vec<Element<'_, Message>> =
            vec![ui::description(t::SAVED_NETWORKS_HELP).into()];
        if saved.is_empty() {
            rows.push(ui::description(t::NO_SAVED_NETWORK).into());
        }
        for network in saved {
            let around = wifi.networks.iter().find(|a| a.ssid == network.ssid);
            // With the Wi-Fi off nothing is around, and nothing is said of it.
            let detail = match around {
                Some(around) if around.active => Some(t::CONNECTED),
                Some(_) => Some(t::IN_RANGE),
                None if wifi.enabled => Some(t::OUT_OF_RANGE),
                None => None,
            };
            let open = n.opened.as_deref() == Some(network.path.as_str());
            let chevron = ui::icon(
                if open {
                    Icon::ChevronDown
                } else {
                    Icon::Chevron
                },
                metrics::ICON_SIZE_SMALL,
                sherlock_ui::color::palette().text_tertiary,
            );
            rows.push(
                ui::list_item(
                    Icon::Network,
                    &network.ssid,
                    detail.map(|detail| detail.get()),
                    Some(chevron.into()),
                    Some(net(Change::Open(network.path.clone()))),
                )
                .into(),
            );
            if open {
                rows.push(self.saved_settings(network));
            }
        }
        Some(self.card(Some(t::SAVED_NETWORKS.get()), rows))
    }

    /// What a saved network opens on: joined by itself, metered, its password, forgotten.
    fn saved_settings<'a>(&'a self, network: &'a Saved) -> Element<'a, Message> {
        let n = &self.network;
        let path = &network.path;
        let free = !n.busy;
        let line = |name: &'static str, help: &'static str, control: Element<'a, Message>| {
            row![
                iced::widget::column![ui::body(name), ui::description(help)]
                    .spacing(metrics::GAP_TIGHT)
                    .width(Length::Fill),
                control,
            ]
            .spacing(metrics::GAP_ROW)
            .align_y(Alignment::Center)
        };
        let auto = free.then(|| net(Change::Auto(path.clone(), !network.auto)));
        let metered = free.then(|| net(Change::Metered(path.clone(), !network.metered)));
        let mut lines = Column::new()
            .spacing(metrics::GAP_ICON)
            .push(line(
                t::AUTO_JOIN.get(),
                t::AUTO_JOIN_HELP.get(),
                ui::toggle_to(network.auto, auto).into(),
            ))
            .push(line(
                t::METERED.get(),
                t::METERED_HELP.get(),
                ui::toggle_to(network.metered, metered).into(),
            ));
        if network.password {
            let shown = n.shown.as_ref().filter(|(of, _, _)| of == path);
            lines = lines.push(match shown {
                Some((_, password, _)) => row![
                    iced::widget::column![
                        ui::body(t::WIFI_PASSWORD.get()),
                        ui::body(password.as_str()).font(sherlock_ui::typography::code()),
                    ]
                    .spacing(metrics::GAP_TIGHT)
                    .width(Length::Fill),
                    ui::secondary_button(t::HIDE_PASSWORD.get(), Some(net(Change::HidePassword))),
                ]
                .spacing(metrics::GAP_ROW)
                .align_y(Alignment::Center),
                None => {
                    let show = free.then(|| net(Change::ShowPassword(path.clone())));
                    line(
                        t::WIFI_PASSWORD.get(),
                        t::WIFI_PASSWORD_HELP.get(),
                        ui::secondary_button(t::SHOW_PASSWORD.get(), show).into(),
                    )
                }
            });
        }
        if let Some((_, problem)) = n.saved_problem.as_ref().filter(|(of, _)| of == path) {
            lines = lines.push(error_line(*problem));
        }
        if n.forgetting.as_deref() == Some(path.as_str()) {
            let buttons = row![
                ui::danger_button(
                    t::FORGET.get(),
                    free.then(|| net(Change::ConfirmForget(true)))
                ),
                ui::secondary_button(t::CANCEL.get(), Some(net(Change::ConfirmForget(false)))),
            ]
            .spacing(metrics::GAP_ICON);
            lines = lines
                .push(ui::description(t::forget_network_question(&network.ssid)))
                .push(buttons);
        } else {
            let ask = free.then(|| net(Change::AskForget(path.clone())));
            lines = lines.push(row![
                ui::danger_button(t::FORGET_NETWORK.get(), ask),
                space::horizontal()
            ]);
        }
        let settings = container(lines)
            .width(Length::Fill)
            .padding([metrics::GAP_ICON, metrics::LIST_ROW_PADDING]);
        // They arrive as a row of a list does; with « Réduire les animations », at once.
        match n.opened_at {
            Some(at) => sherlock_ui::animated::reveal(settings)
                .pose(Appear::ROW.entering(self.now().saturating_sub(at)))
                .into(),
            None => settings.into(),
        }
    }

    /// The fields a network needs, then « Annuler » and « Rejoindre ».
    fn form<'a>(&'a self, form: &'a Form) -> Element<'a, Message> {
        let mut lines = Column::new().spacing(metrics::GAP_ICON);
        let visible = form.network.as_ref();
        if visible.is_none() {
            lines = lines.push(ui::text_field(
                t::NETWORK_NAME.get(),
                &form.ssid,
                Some(|s| net(Change::Ssid(s))),
            ));
        }
        let kinds: &[(Kind, &str)] = match visible.map(|n| n.security) {
            None => &[
                (Kind::Open, t::SECURITY_NONE.get()),
                (Kind::Password, t::SECURITY_PASSWORD.get()),
                (Kind::Wep, t::SECURITY_WEP.get()),
                (Kind::Enterprise, t::SECURITY_ENTERPRISE.get()),
            ],
            Some(Security::Other) => &[
                (Kind::Enterprise, t::SECURITY_ENTERPRISE.get()),
                (Kind::Wep, t::SECURITY_WEP.get()),
            ],
            Some(_) => &[],
        };
        if !kinds.is_empty() {
            let choices = kinds
                .iter()
                .map(|(kind, label)| (*label, form.kind == *kind, Some(net(Change::Kind(*kind)))))
                .collect();
            lines = lines.push(ui::segmented(choices));
        }
        if form.kind == Kind::Enterprise {
            let methods = [(Eap::Peap, t::PEAP), (Eap::Ttls, t::TTLS)]
                .into_iter()
                .map(|(m, label)| (label, form.method == m, Some(net(Change::Method(m)))))
                .collect();
            lines = lines.push(ui::segmented(methods)).push(ui::text_field(
                t::IDENTITY.get(),
                &form.identity,
                Some(|s| net(Change::Identity(s))),
            ));
        }
        if form.kind != Kind::Open {
            let label = match form.kind {
                Kind::Wep => t::WEP_KEY,
                _ => t::PASSWORD,
            };
            let field = ui::text_field(
                label.get(),
                &form.password,
                Some(|s| net(Change::Password(s))),
            )
            .secure(true)
            .on_submit(net(Change::Join));
            lines = lines.push(field);
        }
        if form.kind == Kind::Enterprise {
            lines = lines
                .push(ui::text_field(
                    t::DOMAIN.get(),
                    &form.domain,
                    Some(|s| net(Change::Domain(s))),
                ))
                .push(ui::description(t::DOMAIN_HELP));
        }
        let join = (form.ready() && !self.network.busy).then(|| net(Change::Join));
        let buttons = row![
            space::horizontal(),
            ui::secondary_button(t::CANCEL.get(), Some(net(Change::Cancel))),
            ui::primary_button(t::JOIN.get(), join),
        ]
        .spacing(metrics::GAP_ICON)
        .align_y(Alignment::Center);
        container(lines.push(buttons))
            .width(Length::Fill)
            .padding([metrics::GAP_ICON, metrics::LIST_ROW_PADDING])
            .into()
    }
}

impl Net {
    /// After a message, at `now`: the networks around, as read. Nothing is listed while the
    /// Wi-Fi is off or not read, so that the list shown next is there whole.
    pub(crate) fn sync_rows(&mut self, now: Duration) {
        match &self.wifi {
            Some(Some(wifi)) if wifi.enabled => {
                let networks = wifi.networks.iter().map(|n| (n.path.clone(), n.clone()));
                self.around.sync(networks.collect(), now);
            }
            _ => self.around = Rows::new(),
        }
    }

    /// Whether the settings of the network opened are still arriving: frames are needed.
    pub(crate) fn arriving(&self, now: Duration) -> bool {
        self.opened_at
            .is_some_and(|at| !Appear::ROW.entered(now.saturating_sub(at)))
    }

    /// The password shown goes, and the memory that held it is wiped.
    pub(crate) fn hide(&mut self) {
        if let Some((_, mut password, _)) = self.shown.take() {
            password.wipe();
        }
    }
}

/// The label of a group of networks.
fn section<'a>(label: &str) -> Element<'a, Message> {
    container(ui::section_label(label))
        .padding([metrics::GAP_ICON, 0.0])
        .into()
}

fn edit(n: &mut Net, change: impl FnOnce(&mut Form)) {
    if let Some(form) = n.form.as_mut() {
        change(form);
    }
}

/// `text` cut to `max` bytes, on a character.
fn bounded(mut text: String, max: usize) -> String {
    while text.len() > max {
        text.pop();
    }
    text
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_form_is_ready_once_its_network_has_what_it_needs() {
        let mut form = Form::new(None, Kind::Enterprise);
        assert!(!form.ready());
        form.ssid = String::from("eduroam");
        form.identity = String::from("moi@universite.fr");
        assert!(!form.ready());
        form.password = String::from("secret");
        assert!(form.ready());
        let Credentials::Enterprise { domain, .. } = form.credentials() else {
            panic!("enterprise");
        };
        assert_eq!(domain, None);
        form.kind = Kind::Open;
        assert_eq!(form.credentials(), Credentials::None);
        assert_eq!(bounded("é".repeat(20), 5), "éé");
    }
}
