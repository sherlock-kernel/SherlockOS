//! The Android phone's calls (lot AN-09): the fake phone of `common::fake` sends
//! `kdeconnect.telephony` as kdeconnect-android's `TelephonyPlugin.kt` does (`isCancel` as the
//! string `"true"`, `missedCall` after the cancel of a call that rang), and the test reads
//! `org.sherlockos.Android1.Phone` on a private bus as « Téléphone » does, with a fake
//! notification daemon and, for the call HFP rings too, a fake `sherlockos-phone`.

#![allow(clippy::unwrap_used, clippy::expect_used)]

mod common;

use std::sync::atomic::AtomicBool;
use std::sync::{Arc, Mutex};
use std::thread;
use std::time::{Duration, Instant};

use android_link::calls::{self, CallsPlugin};
use android_link::messages::Messages;
use android_link::telephone::{self, Telephone};
use android_link::vault::Memory;
use common::Bus;
use common::fake::{Phone, Running, pair};
use kdeconnect::{Link, Packet};
use serde_json::{Value, json};

type CallLine = (String, String, String, bool, i64, Vec<u8>);
type RecentLine = (String, String, String, i64);
/// A line of `sherlockos-phone`'s `CallList`: path, number, title, state.
type HfpLine = (String, String, String, String);

const MARIE: &str = "+33 6 12 34 56 78";
const PAUL: &str = "+33 6 98 76 54 32";

fn until<T>(what: &str, mut wanted: impl FnMut() -> Option<T>) -> T {
    let deadline = Instant::now() + Duration::from_secs(10);
    loop {
        if let Some(found) = wanted() {
            return found;
        }
        assert!(Instant::now() < deadline, "{what} never came");
        thread::sleep(Duration::from_millis(20));
    }
}

/// The next packet of `kind` the phone gets; the others are left.
fn next(link: &mut Link, kind: &str) -> Packet {
    loop {
        let packet = Phone::receive(link);
        if packet.kind == kind {
            return packet;
        }
    }
}

/// What Android's `TelephonyPlugin` sends: the contact's name when it can read the contacts.
fn telephony(event: &str, number: &str, name: &str) -> Packet {
    let mut body = json!({"event": event, "phoneNumber": number});
    if !name.is_empty() {
        body["contactName"] = Value::from(name);
    }
    Packet::with(calls::TELEPHONY, body)
}

/// The last packet again, over: as Android writes it, a string.
fn cancel(mut packet: Packet) -> Packet {
    packet.body.insert("isCancel".into(), json!("true"));
    packet
}

struct Client {
    bus: zbus::Connection,
    at: String,
}

impl Client {
    fn call<B, R>(&self, method: &str, body: &B) -> zbus::Result<R>
    where
        B: serde::Serialize + zbus::zvariant::DynamicType,
        R: for<'d> serde::Deserialize<'d> + zbus::zvariant::Type,
    {
        let reply = zbus::block_on(self.bus.call_method(
            Some(self.at.as_str()),
            android_link::bus::PATH,
            Some(telephone::INTERFACE),
            method,
            body,
        ))?;
        reply.body().deserialize()
    }

    fn calls(&self) -> Vec<CallLine> {
        self.call("CallList", &()).unwrap()
    }

    fn recent(&self) -> Vec<RecentLine> {
        self.call("Recent", &()).unwrap()
    }
}

/// A fake `sherlockos-phone`: the calls HFP rings.
struct FakeHfp(Arc<Mutex<Vec<HfpLine>>>);

#[zbus::interface(name = "org.sherlockos.Phone1")]
impl FakeHfp {
    fn call_list(&self) -> Vec<HfpLine> {
        self.0.lock().unwrap().clone()
    }
}

#[test]
fn a_call_rings_with_its_name_is_silenced_answered_and_missed() {
    let bus = Bus::start("calls");
    let (daemon, got) = common::notifications::start(&bus);
    // HFP's service, on the bus under its name, ringing nothing yet.
    let hfp_calls = Arc::new(Mutex::new(Vec::new()));
    let hfp = bus.connect();
    zbus::block_on(async {
        hfp.object_server()
            .at(phone::bus::PATH, FakeHfp(hfp_calls.clone()))
            .await
            .unwrap();
        hfp.request_name(phone::bus::NAME).await.unwrap();
    });
    let served = bus.connect();
    let at = served.unique_name().unwrap().to_string();
    let shared = Telephone::new(served.clone());
    let vault = Memory::default();
    let phone = Phone::new();
    let running = Running::with(
        Arc::new(vault.clone()),
        phone.udp.local_addr().unwrap(),
        Arc::new(AtomicBool::new(true)),
        42_100..=42_150,
        vec![
            Box::new(Messages::new(served.clone(), shared.clone())),
            Box::new(
                CallsPlugin::new(served, shared.clone()).with_grace(Duration::from_millis(300)),
            ),
        ],
    );
    let client = Client {
        bus: bus.connect(),
        at,
    };
    let (mut link, _) = pair(&running, &phone, &vault);
    until("the phone shown", || {
        let id: zbus::Result<zbus::zvariant::OwnedValue> = zbus::block_on(client.bus.call_method(
            Some(client.at.as_str()),
            android_link::bus::PATH,
            Some("org.freedesktop.DBus.Properties"),
            "Get",
            &(telephone::INTERFACE, "Device"),
        ))
        .and_then(|r| r.body().deserialize());
        id.ok()
            .and_then(|v| String::try_from(v).ok())
            .filter(|d| d == phone.id())
    });
    assert!(client.calls().is_empty());
    assert!(
        client.call::<_, ()>("SilenceRinger", &()).is_err(),
        "nothing rings"
    );

    // Marie calls: the phone says it with her name; after HFP's moment, the notification.
    let ringing = telephony("ringing", MARIE, "Marie Curie");
    link.send(&ringing).unwrap();
    let calls_now = until("the call", || {
        let c = client.calls();
        (!c.is_empty()).then_some(c)
    });
    assert_eq!(calls_now[0].0, MARIE);
    assert_eq!(calls_now[0].1, "Marie Curie");
    assert_eq!(calls_now[0].2, "ringing");
    assert!(!calls_now[0].3);
    let shown = until("its notification", || {
        got.lock().unwrap().shown.last().cloned()
    });
    assert_eq!(shown.summary, "Marie Curie");
    assert!(shown.body.contains("Appel entrant sur"), "{}", shown.body);
    assert!(shown.body.contains(MARIE));
    assert_eq!(shown.urgency, Some(2), "critical, as a call");
    assert_eq!(
        shown.actions,
        ["default", "Téléphone", "silence", "Couper la sonnerie"]
    );

    // « Couper la sonnerie »: the phone asked to mute its ringer, the notification says so.
    common::notifications::click(&daemon, shown.id, "silence");
    let mute = next(&mut link, calls::REQUEST_MUTE);
    assert_eq!(mute.body["action"], json!("mute"));
    let again = until("the notification without its button", || {
        let got = got.lock().unwrap();
        got.shown
            .iter()
            .rev()
            .find(|s| s.replaces == shown.id)
            .cloned()
    });
    assert!(again.body.contains("Sonnerie coupée"));
    assert_eq!(again.actions, ["default", "Téléphone"]);
    until("the call said silenced", || {
        client.calls()[0].3.then_some(())
    });

    // Answered on the phone: under way, the notification gone.
    let talking = telephony("talking", MARIE, "Marie Curie");
    link.send(&talking).unwrap();
    until("the call under way", || {
        (client.calls().first().map(|c| c.2.as_str()) == Some("talking")).then_some(())
    });
    until("the notification closed", || {
        got.lock().unwrap().closed.contains(&shown.id).then_some(())
    });
    link.send(&cancel(talking)).unwrap();
    until("the call over", || client.calls().is_empty().then_some(()));
    let recent = client.recent();
    assert_eq!(recent.len(), 1);
    assert_eq!(
        (
            recent[0].0.as_str(),
            recent[0].1.as_str(),
            recent[0].2.as_str()
        ),
        (MARIE, "Marie Curie", "incoming")
    );

    // Paul calls and nobody answers: the cancel, then the missed call; no notification of
    // ours for it, the phone's dialer gives one.
    let before = got.lock().unwrap().shown.len();
    let paul = telephony("ringing", PAUL, "");
    link.send(&paul).unwrap();
    let paul_shown = until("Paul's notification", || {
        let got = got.lock().unwrap();
        (got.shown.len() > before).then(|| got.shown.last().cloned().unwrap())
    });
    assert_eq!(paul_shown.summary, PAUL, "the number without a name");
    link.send(&cancel(paul)).unwrap();
    link.send(&telephony("missedCall", PAUL, "")).unwrap();
    let recent = until("the missed call", || {
        let r = client.recent();
        (r.len() == 2).then_some(r)
    });
    assert_eq!(recent[0].2, "missed");
    until("Paul's notification closed", || {
        got.lock()
            .unwrap()
            .closed
            .contains(&paul_shown.id)
            .then_some(())
    });
    thread::sleep(Duration::from_millis(500));
    assert_eq!(
        got.lock().unwrap().shown.len(),
        before + 1,
        "no notification for the missed call"
    );

    // The same call rings over HFP too (the phone paired over Bluetooth): HFP's notification,
    // which answers, is the only one.
    hfp_calls.lock().unwrap().push((
        "/org/pipewire/Telephony/ag0/call1".into(),
        "+33612345678".into(),
        "Marie Curie".into(),
        "incoming".into(),
    ));
    let before = got.lock().unwrap().shown.len();
    link.send(&telephony("ringing", MARIE, "Marie Curie"))
        .unwrap();
    until("the call", || (!client.calls().is_empty()).then_some(()));
    thread::sleep(Duration::from_millis(900));
    assert_eq!(
        got.lock().unwrap().shown.len(),
        before,
        "HFP's notification only"
    );
    // Its ringer is still silenced from « Téléphone ».
    client.call::<_, ()>("SilenceRinger", &()).unwrap();
    next(&mut link, calls::REQUEST_MUTE);

    // The link lost: no call is known under way.
    drop(link);
    until("the call gone with the link", || {
        client.calls().is_empty().then_some(())
    });
    assert_eq!(client.recent().len(), 2, "the session's calls stay");
    drop(running);
}
