//! `sherlockos-phone`'s calls on a private bus: a fake BlueZ with a connected iPhone, a fake of
//! PipeWire's telephony that rings and takes calls, a fake notification daemon, a fake `wpctl`
//! and a fake « Téléphone », which `SHERLOCKOS_BIN` points at for this binary (`setup`).

// The helpers may unwrap like the tests (clippy.toml).
#![cfg(test)]

mod common;

use std::path::{Path, PathBuf};

use common::bluez::{self, Fake};
use common::telephony;
use common::{Bus, notifications, wait_for};
use zbus::blocking::Connection;

/// The fake « Téléphone » of this binary, which writes each run's arguments to the file
/// returned; set once, before any test starts a thread of its own. The tests take turns, held
/// by the guard, so that each sees its own runs of it.
fn setup() -> (std::sync::MutexGuard<'static, ()>, PathBuf) {
    static TURN: std::sync::Mutex<()> = std::sync::Mutex::new(());
    let turn = TURN
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner);
    static BIN: std::sync::OnceLock<PathBuf> = std::sync::OnceLock::new();
    BIN.get_or_init(|| {
        let root = std::env::temp_dir().join(format!("phone-calls-bin-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&root);
        std::fs::create_dir_all(&root).unwrap();
        recorder(&root.join("sherlockos-phone-app"), &root.join("opened"));
        // SAFETY: every test of this binary calls `setup` first, before it starts a thread;
        // the others wait on the lock meanwhile.
        unsafe { std::env::set_var("SHERLOCKOS_BIN", &root) };
        sherlock_ui::i18n::set_language(sherlock_ui::i18n::Language::French);
        root.join("opened")
    });
    let opened = BIN.get().unwrap().clone();
    let _ = std::fs::remove_file(&opened);
    (turn, opened)
}

fn start(bus: &Bus, root: &Path, wpctl: PathBuf, settings: &str) {
    let address = bus.address.clone();
    let conf = root.join("phone.conf");
    std::fs::write(&conf, settings).unwrap();
    std::thread::spawn(move || {
        async_io::block_on(async move {
            let connect = || async {
                zbus::connection::Builder::address(address.as_str())
                    .unwrap()
                    .method_timeout(std::time::Duration::from_secs(20))
                    .build()
                    .await
                    .unwrap()
            };
            let paths = phone::service::Paths {
                settings: Some(conf),
                folder: None,
                wpctl: Some(wpctl),
            };
            phone::service::serve(connect().await, connect().await, paths)
                .await
                .unwrap();
        })
    });
}

macro_rules! call {
    ($bus:expr, $method:expr, $body:expr) => {
        common::read(|| {
            $bus.call_method(
                Some(phone::bus::NAME),
                phone::bus::PATH,
                Some(phone::bus::INTERFACE),
                $method,
                $body,
            )
        })
    };
}

/// A method of `org.sherlockos.Phone1` that acts (`common::act`).
macro_rules! act {
    ($bus:expr, $method:expr, $body:expr) => {
        common::act(|| {
            $bus.call_method(
                Some(phone::bus::NAME),
                phone::bus::PATH,
                Some(phone::bus::INTERFACE),
                $method,
                $body,
            )
        })
    };
}

fn property<T: TryFrom<zbus::zvariant::OwnedValue>>(bus: &Connection, name: &str) -> Option<T> {
    common::read(|| {
        common::read(|| {
            bus.call_method(
                Some(phone::bus::NAME),
                phone::bus::PATH,
                Some("org.freedesktop.DBus.Properties"),
                "Get",
                &(phone::bus::INTERFACE, name),
            )
        })
    })
    .ok()
    .and_then(|r| r.body().deserialize::<zbus::zvariant::OwnedValue>().ok())
    .and_then(|v| T::try_from(v).ok())
}

type Listed = (String, String, String, String);

fn calls(bus: &Connection) -> Vec<Listed> {
    call!(bus, "CallList", &())
        .ok()
        .and_then(|r| r.body().deserialize().ok())
        .unwrap_or_default()
}

/// A script that writes its arguments, one run per line, to `log`.
fn recorder(path: &Path, log: &Path) {
    std::fs::write(
        path,
        format!("#!/bin/sh\necho \"$@\" >> '{}'\n", log.display()),
    )
    .unwrap();
    std::fs::set_permissions(path, std::os::unix::fs::PermissionsExt::from_mode(0o755)).unwrap();
}

fn lines(log: &Path) -> Vec<String> {
    std::fs::read_to_string(log)
        .unwrap_or_default()
        .lines()
        .map(str::to_owned)
        .collect()
}

#[test]
fn calls_ring_are_answered_muted_hung_up_and_dialled() {
    let (_turn, opened) = setup();
    let root = std::env::temp_dir().join(format!("phone-calls-files-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&root);
    std::fs::create_dir_all(&root).unwrap();
    let muted = root.join("muted");
    let wpctl = root.join("wpctl");
    recorder(&wpctl, &muted);

    let mut bus = Bus::start("calls");
    let (daemon, got) = notifications::start(&mut bus);
    let _bluez = Fake::start(&mut bus, true, None);
    let pipewire = telephony::Fake::start(&mut bus, bluez::ADDRESS);
    let reader = bus.connect_blocking();
    start(&bus, &root, wpctl, "contacts = false\nmessages = false\n");
    wait_for("the calls", || {
        property::<String>(&reader, "Calls").as_deref() == Some("on")
    });

    // A call rings: « Répondre » and « Refuser ».
    let first = pipewire.ring("+33 6 12 34 56 78");
    wait_for("the notification", || !got.lock().unwrap().shown.is_empty());
    let asked = got.lock().unwrap().shown[0].clone();
    assert_eq!(asked.app, "Téléphone");
    assert_eq!(asked.summary, "+33 6 12 34 56 78");
    assert_eq!(asked.body, "Appel entrant");
    assert_eq!(asked.actions, ["answer", "Répondre", "decline", "Refuser"]);
    assert_eq!(asked.urgency, Some(2));
    assert!(asked.resident);
    assert_eq!(
        calls(&reader),
        [(
            first.clone(),
            "+33 6 12 34 56 78".to_owned(),
            "+33 6 12 34 56 78".to_owned(),
            "incoming".to_owned()
        )]
    );

    // Answered from the notification: through PipeWire, the notification gone, « Téléphone »
    // opened on the call.
    notifications::click(&daemon, asked.id, "answer");
    wait_for("answered", || pipewire.seen().answered == [first.clone()]);
    wait_for("active", || {
        calls(&reader).first().is_some_and(|c| c.3 == "active")
    });
    wait_for("its notification closed", || {
        got.lock().unwrap().closed.contains(&asked.id)
    });
    wait_for("the call window", || lines(&opened) == ["--call"]);

    // Muted, the tones, the audio brought here.
    act!(reader, "SetMuted", &(true,)).unwrap();
    wait_for("muted", || {
        lines(&muted) == ["set-mute @DEFAULT_AUDIO_SOURCE@ 1"]
    });
    wait_for("the state muted", || {
        property::<bool>(&reader, "Muted") == Some(true)
    });
    act!(reader, "SendTones", &("12#",)).unwrap();
    wait_for("the tones", || pipewire.seen().tones == ["12#"]);
    assert!(act!(reader, "SendTones", &("1; rm",)).is_err());
    assert_eq!(property::<bool>(&reader, "AudioHere"), Some(false));
    act!(reader, "MoveAudioHere", &()).unwrap();
    wait_for("the audio here", || {
        property::<bool>(&reader, "AudioHere") == Some(true)
    });

    // Hung up: the microphone given back.
    act!(reader, "Hangup", &(first.as_str(),)).unwrap();
    wait_for("hung up", || pipewire.seen().hung_up == [first.clone()]);
    wait_for("no call", || calls(&reader).is_empty());
    wait_for("the microphone back", || lines(&muted).len() == 2);
    assert_eq!(lines(&muted)[1], "set-mute @DEFAULT_AUDIO_SOURCE@ 0");
    assert_eq!(property::<bool>(&reader, "Muted"), Some(false));

    // Dialled: the number as it can be dialled; what is not one is refused at once.
    act!(reader, "Dial", &("06 12 34 56 78",)).unwrap();
    wait_for("dialled", || pipewire.seen().dialled == ["0612345678"]);
    wait_for("dialing", || {
        calls(&reader).first().is_some_and(|c| c.3 == "dialing")
    });
    assert!(act!(reader, "Dial", &("Claire",)).is_err());
    act!(reader, "HangupAll", &()).unwrap();

    // Refused from the notification.
    let second = pipewire.ring("");
    wait_for("the second notification", || {
        got.lock().unwrap().shown.len() == 2
    });
    let asked = got.lock().unwrap().shown[1].clone();
    assert_eq!(asked.summary, "Numéro masqué");
    notifications::click(&daemon, asked.id, "decline");
    wait_for("refused", || pipewire.seen().hung_up.contains(&second));
    wait_for("its notification closed", || {
        got.lock().unwrap().closed.contains(&asked.id)
    });
    assert_eq!(lines(&opened).len(), 1, "a refused call opens nothing");
    let _ = std::fs::remove_dir_all(&root);
}

#[test]
fn with_ancs_up_the_iphones_own_call_notification_answers_through_hfp() {
    let (_turn, opened) = setup();
    let root = std::env::temp_dir().join(format!("phone-calls-ancs-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&root);
    std::fs::create_dir_all(&root).unwrap();
    let mut bus = Bus::start("calls-ancs");
    let (daemon, got) = notifications::start(&mut bus);
    let bluez = Fake::start(&mut bus, true, None);
    {
        let mut iphone = bluez.iphone.lock().unwrap();
        iphone.notifications.insert(
            7,
            (
                "com.apple.mobilephone".into(),
                "Claire Martin".into(),
                "Appel entrant".into(),
                "Accepter".into(),
                "Refuser".into(),
            ),
        );
        iphone
            .apps
            .insert("com.apple.mobilephone".into(), "Téléphone".into());
    }
    let pipewire = telephony::Fake::start(&mut bus, bluez::ADDRESS);
    let reader = bus.connect_blocking();
    start(
        &bus,
        &root,
        root.join("wpctl"),
        "contacts = false\nmessages = false\n",
    );
    wait_for("the calls", || {
        property::<String>(&reader, "Calls").as_deref() == Some("on")
    });
    bluez.add_ancs();
    wait_for("ANCS", || {
        property::<String>(&reader, "Notifications").as_deref() == Some("on")
    });

    // The call rings on both links: only the iPhone's own notification shows.
    let call = pipewire.ring("+33 6 12 34 56 78");
    wait_for("the call listed", || calls(&reader).len() == 1);
    bluez.event(phone::ancs::event_bytes(
        phone::ancs::Kind::Added,
        phone::ancs::Flags::POSITIVE_ACTION | phone::ancs::Flags::NEGATIVE_ACTION,
        1,
        7,
    ));
    wait_for("the notification", || !got.lock().unwrap().shown.is_empty());
    std::thread::sleep(std::time::Duration::from_millis(400));
    let shown = got.lock().unwrap().shown.clone();
    assert_eq!(shown.len(), 1, "one notification for one call");
    assert_eq!(shown[0].summary, "Claire Martin");
    assert_eq!(shown[0].urgency, Some(2));

    // « Accepter »: through PipeWire, so that the audio comes here, not through ANCS.
    let before = bluez.seen().written.len();
    notifications::click(&daemon, shown[0].id, "positive");
    wait_for("answered through HFP", || {
        pipewire.seen().answered == [call.clone()]
    });
    std::thread::sleep(std::time::Duration::from_millis(300));
    assert_eq!(bluez.seen().written.len(), before, "nothing through ANCS");
    wait_for("the call window", || {
        std::fs::read_to_string(&opened)
            .unwrap_or_default()
            .contains("--call")
    });
    let _ = std::fs::remove_dir_all(&root);
}
