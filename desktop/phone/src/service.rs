//! The session service `sherlockos-phone` (ADR 0078): one loop that follows BlueZ, the
//! desktop's notifications, the setting and the readers' requests, and keeps the phone's parts
//! running. Lot PL-03: the notifications (ANCS); lot PL-04: the messages (MAP, `messaging`); lot PL-05: the contacts
//! (PBAP, `contacts`); lot PL-06: the calls (HFP through PipeWire, `calls`).
//!
//! `serve` takes the system and session connections and the paths it uses (`Paths`), so that
//! the tests give it a private bus with a fake BlueZ, a fake obexd and a fake notification
//! daemon.

mod calls;
pub use calls::CallRequest;
mod contacts;
mod messaging;

use std::collections::HashSet;
use std::path::PathBuf;
use std::sync::{Arc, Mutex, PoisonError};
use std::time::{Duration, Instant, SystemTime};

use desktop_config::phone::Config;
use futures::channel::mpsc;
use futures::stream::{self, BoxStream, StreamExt};
use zbus::Connection;
use zbus::fdo::{RequestNameFlags, RequestNameReply};
use zbus::zvariant::{OwnedValue, Value};

use crate::bluez::{self, Ancs, View};
use crate::bus::{self, Part, Request, State};
use crate::center::{Center, Effect};
use crate::desktop::{self, Said};
use crate::messages::Store;
use crate::number::Book;
use crate::{advertising, ancs};
use crate::{obex, telephony};

/// The name of the battery source: `org.sherlockos.BatterySource.PhoneLink`.
pub const BATTERY_SOURCE: &str = "PhoneLink";
/// The longest a call to BlueZ, obexd or PipeWire may wait for its reply.
pub const CALL_TIMEOUT: Duration = Duration::from_secs(90);
/// How often the loop looks at time, the setting and BlueZ's changes.
const TICK: Duration = Duration::from_millis(250);
/// A failed advertisement or ANCS subscription is tried again after this.
const RETRY: Duration = Duration::from_secs(15);

/// What the loop is woken by.
enum Input {
    Bluez(zbus::Message),
    Desktop(Said),
    Tick,
    Request(Request),
    /// A thread subscribed to the ANCS characteristics of a device, or failed to.
    Subscribed(String, Result<(), String>),
    Obex(zbus::Message),
    /// A thread opened a MAP session with the phone at this address, or failed to.
    MapSession(String, Result<String, String>),
    /// A thread opened a PBAP session with the phone at this address, or failed to.
    PbapSession(String, Result<String, String>),
    /// A signal of PipeWire's telephony.
    Telephony,
}

/// The files the service uses.
#[derive(Debug, Clone, Default)]
pub struct Paths {
    /// `phone.conf`.
    pub settings: Option<PathBuf>,
    /// The folder of the files exchanged with obexd; without one, no messages nor contacts.
    pub folder: Option<obex::Folder>,
    /// `wpctl`, which mutes the microphone during a call; `None`: the one of the `PATH`.
    pub wpctl: Option<PathBuf>,
}

/// The ANCS link in use.
#[derive(Debug, Clone)]
struct Link {
    ancs: Ancs,
    subscribed: bool,
}

/// Why the service stopped.
#[derive(Debug)]
pub struct Stopped(pub String);

impl std::fmt::Display for Stopped {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(&self.0)
    }
}

impl std::error::Error for Stopped {}

impl From<zbus::Error> for Stopped {
    fn from(error: zbus::Error) -> Self {
        Self(error.to_string())
    }
}

impl From<zbus::names::Error> for Stopped {
    fn from(error: zbus::names::Error) -> Self {
        Self(error.to_string())
    }
}

impl From<zbus::fdo::Error> for Stopped {
    fn from(error: zbus::fdo::Error) -> Self {
        Self(error.to_string())
    }
}

struct Service {
    system: Connection,
    session: Connection,
    paths: Paths,
    config: Config,
    read_at: Option<SystemTime>,
    center: Center,
    view: View,
    dirty: bool,
    link: Option<Link>,
    failed: Option<(String, Instant)>,
    pair_asked: HashSet<String>,
    advertised: Option<String>,
    advertise_failed: Option<Instant>,
    state: Arc<Mutex<State>>,
    inputs: mpsc::UnboundedSender<Input>,
    messaging: messaging::Messaging,
    store: Arc<Mutex<Store>>,
    /// The contacts' names, in memory (lot PL-05).
    book: Book,
    contacts: contacts::Contacts,
    /// The contacts themselves, for the search of « Téléphone ».
    contacts_list: Arc<Mutex<Vec<crate::vcard::Contact>>>,
    calls: calls::Calls,
    batteries: system_services::batteries::Source,
}

/// BlueZ's signals: properties under `/org/bluez`, objects added and removed.
async fn bluez_signals(system: &Connection) -> zbus::Result<BoxStream<'static, Input>> {
    let properties = zbus::MatchRule::builder()
        .msg_type(zbus::message::Type::Signal)
        .sender(bluez::SERVICE)?
        .interface("org.freedesktop.DBus.Properties")?
        .member("PropertiesChanged")?
        .path_namespace("/org/bluez")?
        .build();
    let objects = zbus::MatchRule::builder()
        .msg_type(zbus::message::Type::Signal)
        .sender(bluez::SERVICE)?
        .interface("org.freedesktop.DBus.ObjectManager")?
        .path("/")?
        .build();
    let mut streams = Vec::new();
    for rule in [properties, objects] {
        let messages = zbus::MessageStream::for_match_rule(rule, system, Some(256)).await?;
        streams.push(
            messages
                .filter_map(|m| async move { m.ok().map(Input::Bluez) })
                .boxed(),
        );
    }
    Ok(stream::select_all(streams).boxed())
}

/// PipeWire's telephony's signals: gateways and calls added or removed, their properties.
async fn telephony_signals(session: &Connection) -> zbus::Result<BoxStream<'static, Input>> {
    let properties = zbus::MatchRule::builder()
        .msg_type(zbus::message::Type::Signal)
        .sender(telephony::SERVICE)?
        .interface("org.freedesktop.DBus.Properties")?
        .member("PropertiesChanged")?
        .path_namespace(telephony::PATH)?
        .build();
    let objects = zbus::MatchRule::builder()
        .msg_type(zbus::message::Type::Signal)
        .sender(telephony::SERVICE)?
        .interface("org.freedesktop.DBus.ObjectManager")?
        .build();
    // PipeWire restarted: its telephony again.
    let owner = zbus::MatchRule::builder()
        .msg_type(zbus::message::Type::Signal)
        .sender("org.freedesktop.DBus")?
        .member("NameOwnerChanged")?
        .arg(0, telephony::SERVICE)?
        .build();
    let mut streams = Vec::new();
    for rule in [properties, objects, owner] {
        let messages = zbus::MessageStream::for_match_rule(rule, session, Some(64)).await?;
        streams.push(messages.map(|_| Input::Telephony).boxed());
    }
    Ok(stream::select_all(streams).boxed())
}

/// obexd's signals: objects added (new messages), transfers' properties.
async fn obex_signals(session: &Connection) -> zbus::Result<BoxStream<'static, Input>> {
    let properties = zbus::MatchRule::builder()
        .msg_type(zbus::message::Type::Signal)
        .sender(obex::SERVICE)?
        .interface("org.freedesktop.DBus.Properties")?
        .member("PropertiesChanged")?
        .path_namespace(obex::CLIENT_PATH)?
        .build();
    let objects = zbus::MatchRule::builder()
        .msg_type(zbus::message::Type::Signal)
        .sender(obex::SERVICE)?
        .interface("org.freedesktop.DBus.ObjectManager")?
        .member("InterfacesAdded")?
        .build();
    let mut streams = Vec::new();
    for rule in [properties, objects] {
        let messages = zbus::MessageStream::for_match_rule(rule, session, Some(256)).await?;
        streams.push(
            messages
                .filter_map(|m| async move { m.ok().map(Input::Obex) })
                .boxed(),
        );
    }
    Ok(stream::select_all(streams).boxed())
}

/// Serves `org.sherlockos.Phone1` on `session` and runs Phone Link until the session ends.
/// When another service holds the name already, returns at once.
pub async fn serve(system: Connection, session: Connection, paths: Paths) -> Result<(), Stopped> {
    let dbus = zbus::fdo::DBusProxy::new(&session).await?;
    let reply = dbus
        .request_name(
            zbus::names::WellKnownName::from_static_str(bus::NAME)?,
            RequestNameFlags::DoNotQueue.into(),
        )
        .await?;
    if reply != RequestNameReply::PrimaryOwner {
        tracing::info!("another Phone Link service runs: this one stops");
        return Ok(());
    }
    let (inputs, requests) = mpsc::unbounded::<Input>();
    let (asked, asks) = mpsc::unbounded::<Request>();
    let state = Arc::new(Mutex::new(State::default()));
    let store = Arc::new(Mutex::new(Store::default()));
    let contacts_list = Arc::new(Mutex::new(Vec::new()));
    if let Some(folder) = &paths.folder
        && let Err(error) = folder.prepare()
    {
        tracing::warn!(%error, "the runtime folder not made: no messages nor contacts");
    }
    session
        .object_server()
        .at(
            bus::PATH,
            bus::Phone {
                state: state.clone(),
                store: store.clone(),
                contacts: contacts_list.clone(),
                requests: asked,
            },
        )
        .await?;
    let batteries = system_services::batteries::Source::default();
    if let Err(error) = batteries.serve(&session, BATTERY_SOURCE).await {
        tracing::warn!(%error, "the iPhone's battery not given to « Batteries »");
    }
    if let Err(error) = advertising::serve(&system).await {
        tracing::warn!(%error, "the advertisement not served: the iPhone must connect by itself");
    }
    let signals = bluez_signals(&system).await?;
    let said = match desktop::said(&session).await {
        Ok(said) => said.map(Input::Desktop).boxed(),
        Err(error) => {
            tracing::warn!(%error, "the desktop's buttons not followed");
            stream::pending().boxed()
        }
    };
    let obexd = match obex_signals(&session).await {
        Ok(obexd) => obexd,
        Err(error) => {
            tracing::warn!(%error, "obexd not followed");
            stream::pending().boxed()
        }
    };
    let calls = match telephony_signals(&session).await {
        Ok(calls) => calls,
        Err(error) => {
            tracing::warn!(%error, "PipeWire's telephony not followed");
            stream::pending().boxed()
        }
    };
    let ticks = async_io::Timer::interval(TICK).map(|_| Input::Tick).boxed();
    let mut all = stream::select_all([
        signals,
        obexd,
        calls,
        said,
        ticks,
        requests.boxed(),
        asks.map(Input::Request).boxed(),
    ]);
    let mut service = Service {
        system,
        session,
        paths,
        config: Config::default(),
        read_at: None,
        center: Center::default(),
        view: View::default(),
        dirty: true,
        link: None,
        failed: None,
        pair_asked: HashSet::new(),
        advertised: None,
        advertise_failed: None,
        state,
        inputs,
        messaging: messaging::Messaging::default(),
        store,
        book: Book::default(),
        contacts: contacts::Contacts::default(),
        contacts_list,
        calls: calls::Calls {
            dirty: true,
            ..Default::default()
        },
        batteries,
    };
    service.read_settings();
    while let Some(input) = all.next().await {
        service.on(input).await;
    }
    service.stop().await;
    Ok(())
}

impl Service {
    async fn on(&mut self, input: Input) {
        match input {
            Input::Bluez(message) => self.bluez(message).await,
            Input::Desktop(Said::Action(id, key)) => {
                if self.opened(id, &key) || self.call_action(id, &key).await {
                    return;
                }
                if let Some(command) = self.center.action(id, &key) {
                    self.write(&command).await;
                }
            }
            Input::Desktop(Said::Replied(id, text)) => self.replied(id, &text).await,
            Input::Desktop(Said::Closed(id)) => {
                self.center.closed(id);
                self.messaging.notes.remove(&id);
                self.calls.notes.remove(&id);
                self.calls.ancs_ring.remove(&id);
            }
            Input::Telephony => self.calls.dirty = true,
            Input::Request(Request::Call(request)) => self.call_request(request).await,
            Input::Obex(message) => self.obex(message).await,
            Input::MapSession(address, created) => self.map_session(address, created).await,
            Input::PbapSession(address, created) => self.pbap_session(address, created).await,
            Input::Request(Request::Send { number, text }) => self.send(&number, &text, None).await,
            Input::Request(Request::Retry(id)) => self.retry(id).await,
            Input::Request(Request::MarkRead(key)) => {
                self.store
                    .lock()
                    .unwrap_or_else(PoisonError::into_inner)
                    .mark_read(&key);
                self.changed().await;
            }
            Input::Tick => {
                let now = Instant::now();
                let due =
                    |at: Option<Instant>| at.is_some_and(|at| now.duration_since(at) >= RETRY);
                if self.messaging.due(now) || self.contacts.due(now) {
                    self.dirty = true;
                }
                self.calls.due(now);
                if due(self.failed.as_ref().map(|f| f.1)) || due(self.advertise_failed) {
                    self.failed = None;
                    self.advertise_failed = None;
                    self.dirty = true;
                }
                if self.read_settings() {
                    self.dirty = true;
                }
                if self.dirty {
                    self.dirty = false;
                    self.look().await;
                    // The phone may have come or gone: its gateway chosen again.
                    self.calls.dirty = true;
                }
                if self.calls.dirty {
                    self.look_calls().await;
                }
                let config = self.config.clone();
                let effects = self
                    .center
                    .tick(Instant::now(), &|app| config.is_muted(app));
                self.apply(effects).await;
            }
            Input::Request(Request::ClearAll) => {
                let effects = self.center.clear();
                self.apply(effects).await;
                self.store
                    .lock()
                    .unwrap_or_else(PoisonError::into_inner)
                    .clear();
                // The contacts come back at the next connection of the phone.
                self.forget_contacts();
                for id in std::mem::take(&mut self.messaging.notes).into_keys() {
                    let _ = desktop::close(&self.session, id).await;
                }
                tracing::info!("everything of the phone forgotten");
                self.publish().await;
            }
            Input::Subscribed(device, result) => {
                match (&mut self.link, result) {
                    (Some(link), Ok(())) if link.ancs.device == device => {
                        tracing::info!(device, "ANCS subscribed: the iPhone's notifications come");
                        link.subscribed = true;
                    }
                    (_, Err(error)) => {
                        tracing::warn!(device, %error, "ANCS not subscribed");
                        if self.link.as_ref().is_some_and(|l| l.ancs.device == device) {
                            self.link = None;
                        }
                        self.failed = Some((device, Instant::now()));
                    }
                    _ => {}
                }
                self.dirty = true;
                self.publish().await;
            }
        }
    }

    /// Reads `phone.conf` again when it changed: whether it did.
    fn read_settings(&mut self) -> bool {
        let Some(path) = &self.paths.settings else {
            return false;
        };
        let modified = std::fs::metadata(path).and_then(|m| m.modified()).ok();
        if modified == self.read_at && self.read_at.is_some() {
            return false;
        }
        self.read_at = modified;
        let config = match Config::read_lenient(path) {
            Ok((config, problems)) => {
                for problem in problems {
                    tracing::warn!(%problem, "phone.conf");
                }
                config
            }
            Err(error) => {
                tracing::warn!(%error, "phone.conf not read: everything on");
                Config::default()
            }
        };
        let changed = config != self.config;
        self.config = config;
        changed
    }

    async fn bluez(&mut self, message: zbus::Message) {
        let header = message.header();
        let is_value = header
            .member()
            .is_some_and(|m| m.as_str() == "PropertiesChanged");
        let path = header.path().map(|p| p.to_string()).unwrap_or_default();
        let link = self
            .link
            .as_ref()
            .filter(|l| l.subscribed)
            .map(|l| l.ancs.clone());
        if is_value && let Some(ancs) = link {
            let source = if path == ancs.notification_source {
                Some(true)
            } else if path == ancs.data_source {
                Some(false)
            } else {
                None
            };
            if let Some(notification_source) = source {
                type Changed = (
                    String,
                    std::collections::HashMap<String, OwnedValue>,
                    Vec<String>,
                );
                let Ok((interface, changed, _)) = message.body().deserialize::<Changed>() else {
                    return;
                };
                let value: Option<Vec<u8>> = changed
                    .get("Value")
                    .and_then(|v| v.try_clone().ok())
                    .and_then(|v| Vec::<u8>::try_from(v).ok());
                if interface != bluez::CHARACTERISTIC {
                    return;
                }
                let Some(value) = value else {
                    return;
                };
                let now = Instant::now();
                let config = self.config.clone();
                let effects = if notification_source {
                    match self.center.event(&value, now) {
                        Ok(effects) => effects,
                        Err(error) => {
                            tracing::debug!(%error, "an event of the phone left out");
                            Vec::new()
                        }
                    }
                } else {
                    self.center.data(&value, now, &|app| config.is_muted(app))
                };
                self.apply(effects).await;
                return;
            }
        }
        self.dirty = true;
    }

    /// BlueZ read again: the link, the pairing, the advertisement made to match.
    async fn look(&mut self) {
        let objects = match bluez::objects(&self.system).await {
            Ok(objects) => objects,
            Err(error) => {
                tracing::debug!(%error, "BlueZ not read");
                Default::default()
            }
        };
        self.view = bluez::view(&objects, self.config.phone);
        let on = self.config.notifications;
        let wanted = self.view.ancs.clone().filter(|_| on);
        let now = Instant::now();
        // The link: kept, changed or dropped.
        let same = match (&self.link, &wanted) {
            (Some(link), Some(ancs)) => {
                link.ancs == *ancs || {
                    // A change of battery or name keeps the subscription.
                    link.ancs.device == ancs.device
                        && link.ancs.notification_source == ancs.notification_source
                        && link.ancs.data_source == ancs.data_source
                        && link.ancs.control_point == ancs.control_point
                        && ancs.paired
                }
            }
            (None, None) => true,
            _ => false,
        };
        if !same {
            if self.link.take().is_some() {
                tracing::info!("the ANCS link went");
                self.center.unlinked();
            }
            if let Some(ancs) = wanted.filter(|a| a.paired) {
                let failed_lately = self
                    .failed
                    .as_ref()
                    .is_some_and(|(d, at)| *d == ancs.device && now.duration_since(*at) < RETRY);
                if !failed_lately {
                    self.subscribe(&ancs);
                    self.link = Some(Link {
                        ancs,
                        subscribed: false,
                    });
                }
            }
        } else if let (Some(link), Some(ancs)) = (&mut self.link, wanted.clone()) {
            link.ancs = ancs;
        }
        // An iPhone that offers ANCS without being paired: a pairing asked once, which the
        // session's agent shows to the user (nothing pairs without his « Confirmer »).
        if let Some(ancs) = self.view.ancs.as_ref().filter(|a| on && !a.paired)
            && self.pair_asked.insert(ancs.device.clone())
        {
            self.pair(&ancs.device);
        }
        self.advertise(now).await;
        self.reconcile_messages().await;
        self.reconcile_contacts();
        self.publish().await;
    }

    /// Subscribes to the Data Source then the Notification Source (Apple's order), on a thread:
    /// the first one may wait for the pairing the user confirms.
    fn subscribe(&self, ancs: &Ancs) {
        let system = zbus::blocking::Connection::from(self.system.clone());
        let inputs = self.inputs.clone();
        let ancs = ancs.clone();
        let spawned = std::thread::Builder::new()
            .name("phone-ancs".into())
            .spawn(move || {
                let result = [&ancs.data_source, &ancs.notification_source]
                    .into_iter()
                    .try_for_each(|path| {
                        system
                            .call_method(
                                Some(bluez::SERVICE),
                                path.as_str(),
                                Some(bluez::CHARACTERISTIC),
                                "StartNotify",
                                &(),
                            )
                            .map(|_| ())
                    })
                    .map_err(|e| e.to_string());
                let _ = inputs.unbounded_send(Input::Subscribed(ancs.device, result));
            });
        if let Err(error) = spawned {
            tracing::warn!(%error, "no thread for ANCS");
        }
    }

    fn pair(&self, device: &str) {
        let system = zbus::blocking::Connection::from(self.system.clone());
        let device = device.to_owned();
        tracing::info!(device, "an iPhone offers its notifications: pairing asked");
        let spawned = std::thread::Builder::new()
            .name("phone-pair".into())
            .spawn(move || {
                let paired = system.call_method(
                    Some(bluez::SERVICE),
                    device.as_str(),
                    Some(bluez::DEVICE),
                    "Pair",
                    &(),
                );
                if let Err(error) = paired {
                    tracing::info!(device, %error, "not paired");
                }
            });
        if let Err(error) = spawned {
            tracing::warn!(%error, "no thread for the pairing");
        }
    }

    /// The advertisement registered while notifications are on and no ANCS link is up.
    async fn advertise(&mut self, now: Instant) {
        let adapter = self
            .view
            .adapter
            .clone()
            .filter(|_| self.view.advertises && self.view.powered);
        let up = self.link.as_ref().is_some_and(|l| l.subscribed);
        let wanted = adapter.filter(|_| self.config.notifications && !up);
        if wanted == self.advertised {
            return;
        }
        if let Some(adapter) = self.advertised.take() {
            match advertising::unregister(&self.system, &adapter).await {
                Ok(()) => tracing::info!("advertisement withdrawn"),
                Err(error) => tracing::debug!(%error, "advertisement not withdrawn"),
            }
        }
        let Some(adapter) = wanted else {
            return;
        };
        if self
            .advertise_failed
            .is_some_and(|at| now.duration_since(at) < RETRY)
        {
            return;
        }
        // The iPhone bonds over LE before it shares its notifications: an adapter that is not
        // pairable refuses it, and « Partager les notifications système » never shows.
        if let Err(problem) = system_services::bluetooth::pairable(&self.system).await {
            tracing::warn!(%problem, "the adapter could not be made pairable");
        }
        match advertising::register(&self.system, &adapter).await {
            Ok(()) => {
                tracing::info!(adapter, "advertising for the iPhone's notifications");
                self.advertised = Some(adapter);
                self.advertise_failed = None;
            }
            Err(error) => {
                tracing::warn!(%error, "advertisement not registered");
                self.advertise_failed = Some(now);
            }
        }
    }

    async fn write(&self, command: &ancs::Command) {
        let Some(link) = &self.link else {
            return;
        };
        let mut options: std::collections::HashMap<&str, Value<'_>> = Default::default();
        options.insert("type", Value::from("request"));
        let written = self
            .system
            .call_method(
                Some(bluez::SERVICE),
                link.ancs.control_point.as_str(),
                Some(bluez::CHARACTERISTIC),
                "WriteValue",
                &(command.bytes(), options),
            )
            .await;
        if let Err(error) = written {
            tracing::debug!(%error, "a command to the phone not written");
        }
    }

    fn phone_name(&self) -> String {
        self.view
            .phone
            .as_ref()
            .map(|p| p.name.clone())
            .or_else(|| self.view.ancs.as_ref().map(|a| a.name.clone()))
            .filter(|n| !n.is_empty())
            .unwrap_or_else(|| "iPhone".to_owned())
    }

    async fn apply(&mut self, effects: Vec<Effect>) {
        for effect in effects {
            match effect {
                Effect::Write(command) => self.write(&command).await,
                Effect::Show(shown) => {
                    let mut spec = desktop::spec_of(&shown, &self.phone_name());
                    // A message of the iPhone's Messages: « Répondre », typed in the bubble when
                    // the desktop can (lot AN-04b), else opening its conversation.
                    let reply = shown.app == messaging::SMS_APP && self.messaging.up();
                    if reply {
                        let inline = desktop::inline_reply(&self.session).await;
                        let actions = messaging::reply_actions(inline);
                        spec.actions.splice(0..0, actions);
                    }
                    match desktop::notify(&self.session, &spec).await {
                        Ok(id) => {
                            self.center.shown(shown.uid, id);
                            if shown.category == ancs::Category::IncomingCall {
                                self.calls.ancs_ring.insert(id);
                            }
                            if reply {
                                let title = shown.notification.title.clone();
                                self.messaging
                                    .notes
                                    .insert(id, messaging::Opens::Titled(title));
                            }
                        }
                        Err(error) => {
                            tracing::warn!(%error, "a notification of the phone not shown")
                        }
                    }
                }
                Effect::Close(id) => {
                    if let Err(error) = desktop::close(&self.session, id).await {
                        tracing::debug!(%error, "a notification of the phone not closed");
                    }
                }
            }
        }
        let apps = self.center.apps();
        let changed = {
            let mut state = self.state.lock().unwrap_or_else(PoisonError::into_inner);
            let changed = state.apps != apps;
            state.apps = apps;
            changed
        };
        if changed {
            self.changed().await;
        }
    }

    async fn publish(&self) {
        let notifications = if !self.config.notifications {
            Part::Off
        } else if self.view.adapter.is_none() {
            Part::Unavailable
        } else if self.link.as_ref().is_some_and(|l| l.subscribed) {
            Part::On
        } else if self.view.ancs.as_ref().is_some_and(|a| !a.paired)
            || self.link.as_ref().is_some_and(|l| !l.subscribed)
        {
            Part::Pairing
        } else {
            Part::Waiting
        };
        self.give_battery().await;
        let phone = self.view.phone.as_ref();
        let new = State {
            phone: phone.map(|p| p.name.clone()).unwrap_or_default(),
            address: phone.map(|p| p.address.clone()).unwrap_or_default(),
            connected: phone.is_some_and(|p| p.connected)
                || self.link.as_ref().is_some_and(|l| l.subscribed),
            notifications,
            messages: self.messages_part(),
            contacts: self.contacts_part(),
            calls: self.calls_part(),
            call_list: self.call_list(),
            muted: self.calls.muted,
            audio_here: self.gateway().is_some_and(|g| g.audio_here),
            contacts_count: self
                .contacts_list
                .lock()
                .unwrap_or_else(PoisonError::into_inner)
                .len() as u32,
            battery: phone
                .and_then(|p| p.battery)
                .or_else(|| self.view.ancs.as_ref().and_then(|a| a.battery)),
            apps: self.center.apps(),
        };
        let changed = {
            let mut state = self.state.lock().unwrap_or_else(PoisonError::into_inner);
            let changed = *state != new;
            *state = new;
            changed
        };
        if changed {
            self.changed().await;
        }
    }

    /// The iPhone's level for the desktop's « Batteries »: BlueZ's `Battery1` on the phone
    /// (HFP's indicator), else on its LE side (the Battery Service, at another address), given
    /// with the phone's own address and name so that it is one device. iOS says nothing of the
    /// charging over either: it is given as not charging. Nothing while the phone is away.
    async fn give_battery(&self) {
        let phone = self.view.phone.as_ref();
        let percent = phone
            .filter(|p| p.connected)
            .and_then(|p| p.battery)
            .or_else(|| {
                self.view
                    .ancs
                    .as_ref()
                    .filter(|a| a.connected)
                    .and_then(|a| a.battery)
            });
        let given = match (phone, percent) {
            (Some(phone), Some(percent)) if percent <= 100 => {
                vec![system_services::batteries::Given {
                    id: String::from("iphone"),
                    name: phone.name.clone(),
                    kind: system_services::batteries::Kind::Phone,
                    levels: vec![system_services::batteries::Level {
                        part: system_services::batteries::Part::Main,
                        percent,
                        charging: false,
                    }],
                    address: Some(phone.address.clone()),
                }]
            }
            _ => Vec::new(),
        };
        if let Err(error) = self.batteries.set(&self.session, given).await {
            tracing::debug!(%error, "the battery's change not said");
        }
    }

    async fn changed(&self) {
        let emitter = match zbus::object_server::SignalEmitter::new(&self.session, bus::PATH) {
            Ok(emitter) => emitter,
            Err(error) => {
                tracing::debug!(%error, "no emitter");
                return;
            }
        };
        if let Err(error) = bus::Phone::changed(&emitter).await {
            tracing::debug!(%error, "Changed not sent");
        }
    }

    async fn stop(&mut self) {
        self.config.messages = false;
        self.view.phone = None;
        self.reconcile_messages().await;
        if let Some(adapter) = self.advertised.take() {
            let _ = advertising::unregister(&self.system, &adapter).await;
        }
    }
}
