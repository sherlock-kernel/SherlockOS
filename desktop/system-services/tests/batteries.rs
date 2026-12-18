//! The devices' batteries against fakes on a private bus (lot PH-01): UPower with a mouse and
//! the computer's battery, BlueZ with AirPods and a phone, the earbuds' service with the
//! AirPods' parts, and a phone's source; one list, then a change of the source heard.

#![allow(clippy::unwrap_used, clippy::expect_used)]

use std::io::{BufRead, BufReader};
use std::process::{Child, Command, Stdio};
use std::time::Duration;

use futures::StreamExt;
use system_services::batteries::{self, Given, Kind, Level, Part, Source};
use zbus::zvariant::OwnedObjectPath;

struct Bus {
    daemon: Child,
    address: String,
    dir: std::path::PathBuf,
}

impl Bus {
    fn start(name: &str) -> Self {
        let dir = std::env::temp_dir().join(format!("batteries-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let config = dir.join("bus.conf");
        std::fs::write(
            &config,
            format!(
                "<busconfig><type>session</type><listen>unix:dir={}</listen>\
                 <auth>EXTERNAL</auth><policy context=\"default\">\
                 <allow send_destination=\"*\" eavesdrop=\"true\"/><allow eavesdrop=\"true\"/>\
                 <allow own=\"*\"/></policy></busconfig>",
                dir.display()
            ),
        )
        .unwrap();
        let mut daemon = Command::new("dbus-daemon")
            .arg(format!("--config-file={}", config.display()))
            .args(["--nofork", "--print-address"])
            .stdout(Stdio::piped())
            .spawn()
            .expect("dbus-daemon is needed by these tests");
        let mut address = String::new();
        BufReader::new(daemon.stdout.take().unwrap())
            .read_line(&mut address)
            .unwrap();
        Self {
            daemon,
            address: address.trim().to_owned(),
            dir,
        }
    }

    fn connect(&self) -> zbus::Connection {
        zbus::block_on(async {
            zbus::connection::Builder::address(self.address.as_str())
                .unwrap()
                .method_timeout(Duration::from_secs(2))
                .build()
                .await
                .unwrap()
        })
    }
}

impl Drop for Bus {
    fn drop(&mut self) {
        let _ = self.daemon.kill();
        let _ = self.daemon.wait();
        let _ = std::fs::remove_dir_all(&self.dir);
    }
}

struct UPower;

#[zbus::interface(name = "org.freedesktop.UPower")]
impl UPower {
    fn enumerate_devices(&self) -> Vec<OwnedObjectPath> {
        ["battery_BAT0", "mouse_hidpp_battery_0"]
            .iter()
            .map(|d| OwnedObjectPath::try_from(format!("/org/freedesktop/UPower/devices/{d}")))
            .map(Result::unwrap)
            .collect()
    }
}

struct UPowerDevice {
    kind: u32,
    supply: bool,
    percent: f64,
    model: &'static str,
}

#[zbus::interface(name = "org.freedesktop.UPower.Device")]
impl UPowerDevice {
    #[zbus(property, name = "Type")]
    fn kind(&self) -> u32 {
        self.kind
    }
    #[zbus(property)]
    fn power_supply(&self) -> bool {
        self.supply
    }
    #[zbus(property)]
    fn is_present(&self) -> bool {
        true
    }
    #[zbus(property)]
    fn percentage(&self) -> f64 {
        self.percent
    }
    #[zbus(property)]
    fn state(&self) -> u32 {
        2
    }
    #[zbus(property)]
    fn native_path(&self) -> String {
        String::from("hidpp_battery_0")
    }
    #[zbus(property)]
    fn model(&self) -> String {
        self.model.to_owned()
    }
}

struct Device {
    address: &'static str,
    alias: &'static str,
    icon: &'static str,
}

#[zbus::interface(name = "org.bluez.Device1")]
impl Device {
    #[zbus(property)]
    fn address(&self) -> String {
        self.address.to_owned()
    }
    #[zbus(property)]
    fn alias(&self) -> String {
        self.alias.to_owned()
    }
    #[zbus(property)]
    fn icon(&self) -> String {
        self.icon.to_owned()
    }
    #[zbus(property)]
    fn connected(&self) -> bool {
        true
    }
}

struct Battery(u8);

#[zbus::interface(name = "org.bluez.Battery1")]
impl Battery {
    #[zbus(property)]
    fn percentage(&self) -> u8 {
        self.0
    }
}

struct Earbuds;

type Entry = (
    String,
    String,
    Vec<(String, u8, bool)>,
    Vec<String>,
    String,
    (String, String),
);

#[zbus::interface(name = "org.sherlockos.Earbuds")]
impl Earbuds {
    fn devices(&self) -> Vec<Entry> {
        vec![(
            String::from(AIRPODS),
            String::from("apple"),
            vec![
                (String::from("left"), 82, false),
                (String::from("right"), 15, false),
                (String::from("case"), 60, true),
            ],
            Vec::new(),
            String::new(),
            (String::new(), String::new()),
        )]
    }
}

const AIRPODS: &str = "/org/bluez/hci0/dev_A0_B1_C2_D3_E4_F5";
const PHONE: &str = "/org/bluez/hci0/dev_11_22_33_44_55_66";

fn phone(percent: u8, charging: bool) -> Vec<Given> {
    vec![Given {
        id: String::from("iphone"),
        name: String::from("iPhone"),
        kind: Kind::Phone,
        levels: vec![Level {
            part: Part::Main,
            percent,
            charging,
        }],
        address: Some(String::from("11:22:33:44:55:66")),
    }]
}

#[test]
fn every_device_once_with_its_richest_levels_and_a_change_heard() {
    let bus = Bus::start("read");
    let system = bus.connect();
    let session = bus.connect();
    let upower = bus.connect();
    let bluez = bus.connect();
    let earbuds = bus.connect();
    let link = bus.connect();
    let source = Source::default();
    zbus::block_on(async {
        let server = upower.object_server();
        server.at("/org/freedesktop/UPower", UPower).await.unwrap();
        let battery = UPowerDevice {
            kind: 2,
            supply: true,
            percent: 80.0,
            model: "",
        };
        let mouse = UPowerDevice {
            kind: 5,
            supply: false,
            percent: 42.0,
            model: "MX Master 3",
        };
        server
            .at("/org/freedesktop/UPower/devices/battery_BAT0", battery)
            .await
            .unwrap();
        server
            .at(
                "/org/freedesktop/UPower/devices/mouse_hidpp_battery_0",
                mouse,
            )
            .await
            .unwrap();
        upower.request_name("org.freedesktop.UPower").await.unwrap();

        let server = bluez.object_server();
        server.at("/", zbus::fdo::ObjectManager).await.unwrap();
        let pods = Device {
            address: "A0:B1:C2:D3:E4:F5",
            alias: "AirPods de Dorian",
            icon: "audio-headphones",
        };
        server.at(AIRPODS, pods).await.unwrap();
        let iphone = Device {
            address: "11:22:33:44:55:66",
            alias: "iPhone de Dorian",
            icon: "phone",
        };
        server.at(PHONE, iphone).await.unwrap();
        server.at(PHONE, Battery(50)).await.unwrap();
        bluez.request_name("org.bluez").await.unwrap();

        earbuds
            .object_server()
            .at("/org/sherlockos/Earbuds", Earbuds)
            .await
            .unwrap();
        earbuds
            .request_name("org.sherlockos.Earbuds")
            .await
            .unwrap();

        source.serve(&link, "PhoneLink").await.unwrap();
        source.set(&link, phone(64, false)).await.unwrap();
    });

    let devices = zbus::block_on(batteries::read(&system, &session));
    let summary: Vec<(String, Kind, Vec<u8>)> = devices
        .iter()
        .map(|d| {
            (
                d.name.clone(),
                d.kind,
                d.levels.iter().map(|l| l.percent).collect(),
            )
        })
        .collect();
    assert_eq!(
        summary,
        vec![
            (String::from("iPhone de Dorian"), Kind::Phone, vec![64]),
            (
                String::from("AirPods de Dorian"),
                Kind::Earbuds,
                vec![82, 15, 60]
            ),
            (String::from("MX Master 3"), Kind::Mouse, vec![42]),
        ],
        "the computer's battery is not listed; BlueZ's names; the phone's source over BlueZ"
    );
    assert_eq!(devices[1].levels[2].part, Part::Case);
    assert!(devices[1].levels[2].charging);
    assert_eq!(devices[0].bluez.as_deref(), Some(PHONE));

    // The phone charges: its source says so, the readers hear it.
    let mut changes = zbus::block_on(batteries::changes(&system, &session)).unwrap();
    zbus::block_on(source.set(&link, phone(65, true))).unwrap();
    zbus::block_on(async {
        let heard = futures::future::select(
            changes.next(),
            Box::pin(async_io::Timer::after(Duration::from_secs(5))),
        )
        .await;
        assert!(matches!(
            heard,
            futures::future::Either::Left((Some(()), _))
        ));
    });
    let devices = zbus::block_on(batteries::read(&system, &session));
    assert_eq!(devices[0].levels[0].percent, 65);
    assert!(devices[0].levels[0].charging);
}

#[test]
fn nothing_running_gives_no_device() {
    let bus = Bus::start("empty");
    let system = bus.connect();
    let session = bus.connect();
    assert!(zbus::block_on(batteries::read(&system, &session)).is_empty());
}
