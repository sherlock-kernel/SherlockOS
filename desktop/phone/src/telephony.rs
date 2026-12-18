//! PipeWire's telephony service (`org.pipewire.Telephony` on the session bus): the hands-free
//! side of HFP that PipeWire's Bluetooth backend plays for a phone, its audio gateways (one per
//! phone) and their calls (ADR 0078, lot PL-06). Read in one pass of `GetManagedObjects`; pure
//! `Telephony::from_objects` for the tests.

use std::collections::HashMap;

use zbus::Connection;
use zbus::zvariant::{OwnedObjectPath, OwnedValue};

use crate::text;

pub const SERVICE: &str = "org.pipewire.Telephony";
pub const PATH: &str = "/org/pipewire/Telephony";
pub const AUDIO_GATEWAY: &str = "org.pipewire.Telephony.AudioGateway1";
pub const TRANSPORT: &str = "org.pipewire.Telephony.AudioGatewayTransport1";
pub const CALL: &str = "org.pipewire.Telephony.Call1";

/// The longest number and name kept from the phone.
pub const NUMBER_MAX: usize = 64;
pub const NAME_MAX: usize = 128;
/// The most calls read from one gateway.
pub const CALLS_MAX: usize = 16;

/// A call's state, as PipeWire names it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum State {
    Dialing,
    Alerting,
    Incoming,
    Waiting,
    Active,
    Held,
    Disconnected,
}

impl State {
    pub fn parse(value: &str) -> Option<Self> {
        Some(match value {
            "dialing" => Self::Dialing,
            "alerting" => Self::Alerting,
            "incoming" => Self::Incoming,
            "waiting" => Self::Waiting,
            "active" => Self::Active,
            "held" => Self::Held,
            "disconnected" => Self::Disconnected,
            _ => return None,
        })
    }

    pub fn key(self) -> &'static str {
        match self {
            Self::Dialing => "dialing",
            Self::Alerting => "alerting",
            Self::Incoming => "incoming",
            Self::Waiting => "waiting",
            Self::Active => "active",
            Self::Held => "held",
            Self::Disconnected => "disconnected",
        }
    }

    /// A call that rings here, waiting for « Répondre » or « Refuser ».
    pub fn rings(self) -> bool {
        matches!(self, Self::Incoming | Self::Waiting)
    }
}

/// An audio gateway: a phone PipeWire is the hands-free of.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Gateway {
    pub path: String,
    /// The phone's Bluetooth address.
    pub address: String,
    /// Whether the call's audio is on the computer (the transport `active`).
    pub audio_here: bool,
}

/// A call of a gateway.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Call {
    pub path: String,
    pub gateway: String,
    /// The number, cleaned; empty when hidden.
    pub number: String,
    /// The name the phone gives, cleaned; often empty.
    pub name: String,
    pub state: State,
}

/// What PipeWire's telephony says.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Telephony {
    pub gateways: Vec<Gateway>,
    pub calls: Vec<Call>,
}

pub type Objects = HashMap<OwnedObjectPath, HashMap<String, HashMap<String, OwnedValue>>>;

fn string(properties: &HashMap<String, OwnedValue>, name: &str) -> String {
    properties
        .get(name)
        .and_then(|v| v.try_clone().ok())
        .and_then(|v| String::try_from(v).ok())
        .unwrap_or_default()
}

impl Telephony {
    /// The gateways and calls among `objects`; a call whose gateway is not among them, or
    /// whose state is unknown, is left out. Sorted by path.
    pub fn from_objects(objects: &Objects) -> Self {
        let mut gateways: Vec<Gateway> = objects
            .iter()
            .filter_map(|(path, interfaces)| {
                let gateway = interfaces.get(AUDIO_GATEWAY)?;
                let audio_here = interfaces
                    .get(TRANSPORT)
                    .is_some_and(|t| string(t, "State") == "active");
                Some(Gateway {
                    path: path.to_string(),
                    address: text::clean_str(&string(gateway, "Address"), 17).to_uppercase(),
                    audio_here,
                })
            })
            .collect();
        gateways.sort_by(|a, b| a.path.cmp(&b.path));
        let mut calls: Vec<Call> = objects
            .iter()
            .filter_map(|(path, interfaces)| {
                let call = interfaces.get(CALL)?;
                let path = path.to_string();
                let gateway = gateways
                    .iter()
                    .find(|g| path.starts_with(&format!("{}/", g.path)))?
                    .path
                    .clone();
                Some(Call {
                    number: text::one_line(&text::clean_str(
                        &string(call, "LineIdentification"),
                        NUMBER_MAX,
                    )),
                    name: text::one_line(&text::clean_str(&string(call, "Name"), NAME_MAX)),
                    state: State::parse(&string(call, "State"))?,
                    gateway,
                    path,
                })
            })
            .collect();
        calls.sort_by(|a, b| a.path.cmp(&b.path));
        let mut kept = Vec::new();
        for gateway in &gateways {
            kept.extend(
                calls
                    .iter()
                    .filter(|c| c.gateway == gateway.path)
                    .take(CALLS_MAX)
                    .cloned(),
            );
        }
        Self {
            gateways,
            calls: kept,
        }
    }

    /// The gateway of the phone at `address`; without an address, the only one.
    pub fn gateway(&self, address: Option<&str>) -> Option<&Gateway> {
        match address {
            Some(address) => self
                .gateways
                .iter()
                .find(|g| g.address.eq_ignore_ascii_case(address)),
            None if self.gateways.len() == 1 => self.gateways.first(),
            None => None,
        }
    }

    pub fn calls_of<'a>(&'a self, gateway: &'a str) -> impl Iterator<Item = &'a Call> + 'a {
        self.calls.iter().filter(move |c| c.gateway == gateway)
    }
}

async fn managed(session: &Connection, path: &str) -> zbus::Result<Objects> {
    let reply = session
        .call_method(
            Some(SERVICE),
            path,
            Some("org.freedesktop.DBus.ObjectManager"),
            "GetManagedObjects",
            &(),
        )
        .await?;
    reply.body().deserialize()
}

/// PipeWire's gateways, then each one's calls (each gateway is an object manager of its own).
pub async fn look(session: &Connection) -> zbus::Result<Telephony> {
    let mut objects = managed(session, PATH).await?;
    let gateways: Vec<String> = objects
        .iter()
        .filter(|(_, interfaces)| interfaces.contains_key(AUDIO_GATEWAY))
        .map(|(path, _)| path.to_string())
        .collect();
    for gateway in gateways {
        match managed(session, &gateway).await {
            Ok(calls) => objects.extend(calls),
            Err(error) => tracing::debug!(%error, gateway, "a gateway's calls not read"),
        }
    }
    Ok(Telephony::from_objects(&objects))
}

/// A method without arguments of `interface` on `path`.
pub async fn call(
    session: &Connection,
    path: &str,
    interface: &str,
    method: &str,
) -> zbus::Result<()> {
    session
        .call_method(Some(SERVICE), path, Some(interface), method, &())
        .await?;
    Ok(())
}

/// `number` dialled by the gateway.
pub async fn dial(session: &Connection, gateway: &str, number: &str) -> zbus::Result<()> {
    session
        .call_method(
            Some(SERVICE),
            gateway,
            Some(AUDIO_GATEWAY),
            "Dial",
            &(number,),
        )
        .await?;
    Ok(())
}

/// DTMF tones sent during a call.
pub async fn send_tones(session: &Connection, gateway: &str, tones: &str) -> zbus::Result<()> {
    session
        .call_method(
            Some(SERVICE),
            gateway,
            Some(AUDIO_GATEWAY),
            "SendTones",
            &(tones,),
        )
        .await?;
    Ok(())
}
