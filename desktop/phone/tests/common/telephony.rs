//! A fake of PipeWire's telephony: one audio gateway for the fake iPhone, calls that ring, are
//! answered, refused, dialled; what it was asked, recorded.

use std::sync::{Arc, Mutex, PoisonError};

use zbus::object_server::{ObjectServer, SignalEmitter};

pub const GATEWAY: &str = "/org/pipewire/Telephony/ag0";

#[derive(Debug, Default)]
pub struct Seen {
    pub dialled: Vec<String>,
    pub tones: Vec<String>,
    pub answered: Vec<String>,
    pub hung_up: Vec<String>,
    pub activated: u32,
    next: u32,
}

pub type Shared = Arc<Mutex<Seen>>;

fn lock(seen: &Shared) -> std::sync::MutexGuard<'_, Seen> {
    seen.lock().unwrap_or_else(PoisonError::into_inner)
}

pub struct Call {
    seen: Shared,
    number: String,
    name: String,
    state: String,
}

#[zbus::interface(name = "org.pipewire.Telephony.Call1")]
impl Call {
    #[zbus(property)]
    fn line_identification(&self) -> String {
        self.number.clone()
    }

    #[zbus(property)]
    fn name(&self) -> String {
        self.name.clone()
    }

    #[zbus(property)]
    fn state(&self) -> String {
        self.state.clone()
    }

    async fn answer(
        &mut self,
        #[zbus(header)] header: zbus::message::Header<'_>,
        #[zbus(signal_emitter)] emitter: SignalEmitter<'_>,
    ) {
        lock(&self.seen)
            .answered
            .push(header.path().unwrap().to_string());
        self.state = "active".into();
        self.state_changed(&emitter).await.unwrap();
    }

    async fn hangup(
        &self,
        #[zbus(header)] header: zbus::message::Header<'_>,
        #[zbus(object_server)] server: &ObjectServer,
    ) {
        let path = header.path().unwrap().to_string();
        lock(&self.seen).hung_up.push(path.clone());
        // Removed after the reply, as PipeWire does once the phone says so.
        let server = server.clone();
        std::thread::spawn(move || {
            std::thread::sleep(std::time::Duration::from_millis(20));
            zbus::block_on(server.remove::<Call, _>(path.as_str())).unwrap();
        });
    }
}

pub struct Gateway {
    seen: Shared,
    address: String,
}

/// Adds a call to the gateway.
async fn add(server: &ObjectServer, seen: &Shared, number: &str, state: &str) -> String {
    let n = {
        let mut seen = lock(seen);
        seen.next += 1;
        seen.next
    };
    let path = format!("{GATEWAY}/call{n}");
    let call = Call {
        seen: seen.clone(),
        number: number.to_owned(),
        name: String::new(),
        state: state.to_owned(),
    };
    server.at(path.as_str(), call).await.unwrap();
    path
}

#[zbus::interface(name = "org.pipewire.Telephony.AudioGateway1")]
impl Gateway {
    #[zbus(property)]
    fn address(&self) -> String {
        self.address.clone()
    }

    async fn dial(&self, number: String, #[zbus(object_server)] server: &ObjectServer) {
        lock(&self.seen).dialled.push(number.clone());
        add(server, &self.seen, &number, "dialing").await;
    }

    fn send_tones(&self, tones: String) {
        lock(&self.seen).tones.push(tones);
    }

    fn hangup_all(&self) {}
}

pub struct Transport {
    seen: Shared,
    state: String,
}

#[zbus::interface(name = "org.pipewire.Telephony.AudioGatewayTransport1")]
impl Transport {
    #[zbus(property)]
    fn state(&self) -> String {
        self.state.clone()
    }

    async fn activate(&mut self, #[zbus(signal_emitter)] emitter: SignalEmitter<'_>) {
        lock(&self.seen).activated += 1;
        self.state = "active".into();
        self.state_changed(&emitter).await.unwrap();
    }
}

pub struct Fake {
    pub connection: zbus::blocking::Connection,
    pub seen: Shared,
}

impl Fake {
    pub fn start(bus: &mut super::Bus, address: &str) -> Self {
        let seen = Shared::default();
        let connection = zbus::blocking::connection::Builder::address(bus.address.as_str())
            .unwrap()
            .name("org.pipewire.Telephony")
            .unwrap()
            .serve_at("/org/pipewire/Telephony", zbus::fdo::ObjectManager)
            .unwrap()
            .serve_at(GATEWAY, zbus::fdo::ObjectManager)
            .unwrap()
            .serve_at(
                GATEWAY,
                Gateway {
                    seen: seen.clone(),
                    address: address.to_owned(),
                },
            )
            .unwrap()
            .serve_at(
                GATEWAY,
                Transport {
                    seen: seen.clone(),
                    state: "idle".into(),
                },
            )
            .unwrap()
            .build()
            .unwrap();
        bus.served.push(connection.clone());
        Self { connection, seen }
    }

    /// A call from `number` rings.
    pub fn ring(&self, number: &str) -> String {
        let server = self.connection.object_server().inner().clone();
        zbus::block_on(add(&server, &self.seen, number, "incoming"))
    }

    pub fn seen(&self) -> std::sync::MutexGuard<'_, Seen> {
        lock(&self.seen)
    }
}
