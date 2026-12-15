//! Installing and removing from the sheet (lot ST-05b), never for real: `sherlockos-update` is a
//! script that answers the plans written by the test; systemd and NetworkManager are fakes on a
//! private bus (its own `dbus-daemon`, never the machine's), the fake systemd standing for
//! polkit too: it refuses a call without the flag that lets polkit ask the password, or when the
//! test says the password was not given; a unit it starts writes the run's state as
//! `sherlockos-update` does, and the package it installs in pacman's database of the fixture.

use std::io::{BufRead, BufReader};
use std::path::Path;
use std::process::{Child, Command, Stdio};
use std::sync::{Arc, Mutex};

use zbus::message::{Flags, Header};
use zbus::zvariant::OwnedObjectPath;

use super::tests::{clicked, loaded, settle_sheet, shows, simulator};
use super::*;
use app_catalog::load_catalog;

use crate::apply::{Failure, Outcome};
use crate::fixture::{self, System};
use crate::sheet::{Action, Problem};

/// A private bus, killed on drop.
struct Bus {
    daemon: Child,
    address: String,
    served: Vec<zbus::blocking::Connection>,
}

impl Bus {
    fn start(dir: &Path) -> Self {
        let config = dir.join("bus.conf");
        std::fs::write(
            &config,
            format!(
                "<busconfig><type>system</type><listen>unix:dir={}</listen>\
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
            .expect("dbus-daemon (package dbus-daemon) is needed by these tests");
        let mut address = String::new();
        BufReader::new(daemon.stdout.take().unwrap())
            .read_line(&mut address)
            .unwrap();
        Self {
            daemon,
            address: address.trim().to_owned(),
            served: Vec::new(),
        }
    }
}

impl Drop for Bus {
    fn drop(&mut self) {
        self.served.clear();
        let _ = self.daemon.kill();
        let _ = self.daemon.wait();
    }
}

/// What the fake systemd was asked, and what it answers.
#[derive(Default)]
struct Asked {
    units: Vec<String>,
    not_interactive: usize,
    /// polkit: the password not given.
    refuse: bool,
    /// The state the unit's run writes, then what it installs: a pacman package.
    state: String,
    installs: Option<(std::path::PathBuf, String)>,
}

type Shared = Arc<Mutex<Asked>>;

#[derive(Debug, zbus::DBusError)]
#[zbus(prefix = "org.freedesktop.DBus.Error")]
enum Refusal {
    #[zbus(error)]
    ZBus(zbus::Error),
    AccessDenied(String),
    InteractiveAuthorizationRequired(String),
}

struct Systemd(Shared, std::path::PathBuf);

#[zbus::interface(name = "org.freedesktop.systemd1.Manager")]
impl Systemd {
    fn start_unit(
        &self,
        #[zbus(header)] header: Header<'_>,
        name: String,
        mode: String,
    ) -> Result<OwnedObjectPath, Refusal> {
        let mut asked = self.0.lock().unwrap();
        if !header
            .primary()
            .flags()
            .contains(Flags::AllowInteractiveAuth)
        {
            asked.not_interactive += 1;
            return Err(Refusal::InteractiveAuthorizationRequired("no".into()));
        }
        if asked.refuse {
            return Err(Refusal::AccessDenied("Access denied".into()));
        }
        asked.units.push(format!("{name} {mode}"));
        std::fs::create_dir_all(self.1.parent().unwrap()).unwrap();
        std::fs::write(&self.1, &asked.state).unwrap();
        if let Some((desc, text)) = &asked.installs {
            std::fs::create_dir_all(desc.parent().unwrap()).unwrap();
            std::fs::write(desc, text).unwrap();
        }
        Ok(OwnedObjectPath::try_from("/org/freedesktop/systemd1/job/1").unwrap())
    }
}

struct Network(u32);

#[zbus::interface(name = "org.freedesktop.NetworkManager")]
impl Network {
    #[zbus(property)]
    fn connectivity(&self) -> u32 {
        self.0
    }
}

/// The fake systemd and NetworkManager (its connectivity) on a private bus.
fn serve(system: &System, connectivity: u32) -> (Bus, Shared) {
    let mut bus = Bus::start(&system.dir);
    let shared = Shared::default();
    let systemd = zbus::blocking::connection::Builder::address(bus.address.as_str())
        .unwrap()
        .name("org.freedesktop.systemd1")
        .unwrap()
        .serve_at(
            "/org/freedesktop/systemd1",
            Systemd(shared.clone(), system.paths.app_state.clone()),
        )
        .unwrap()
        .build()
        .unwrap();
    let network = zbus::blocking::connection::Builder::address(bus.address.as_str())
        .unwrap()
        .name("org.freedesktop.NetworkManager")
        .unwrap()
        .serve_at("/org/freedesktop/NetworkManager", Network(connectivity))
        .unwrap()
        .build()
        .unwrap();
    bus.served.extend([systemd, network]);
    (bus, shared)
}

const FINGERPRINT: &str = "0123456789abcdef";

/// `sherlockos-update`: `app plan <verb> <target>` answers `plans/<verb>-<target>`, or its
/// `.err` with status 1; anything else is refused.
fn update(system: &System, plans: &[(&str, &str)]) {
    use std::os::unix::fs::PermissionsExt;
    let dir = system.dir.join("plans");
    std::fs::create_dir_all(&dir).unwrap();
    for (name, text) in plans {
        std::fs::write(dir.join(name), text).unwrap();
    }
    let script = Path::new(&system.paths.update);
    std::fs::write(
        script,
        format!(
            "#!/bin/sh\n[ \"$1 $2\" = \"app plan\" ] || exit 2\n\
             echo \"$*\" >> '{dir}/asked'\n\
             cat '{dir}/'\"$3-$4\" 2>/dev/null && exit 0\n\
             cat '{dir}/'\"$3-$4.err\" >&2 2>/dev/null\nexit 1\n",
            dir = dir.display()
        ),
    )
    .unwrap();
    std::fs::set_permissions(script, std::fs::Permissions::from_mode(0o755)).unwrap();
}

fn inkscape_plan() -> String {
    format!(
        "app=arch:inkscape\naction=add\nrepository=extra\n\
         install gsl 2.8-1 1100000\ninstall inkscape 1.4.2-3 52000000\n\
         download=53100000\ndisk=198000000\nnetwork=yes\nfingerprint={FINGERPRINT}\n\
         unit=sherlockos-app@add-arch:inkscape-{FINGERPRINT}.service\n"
    )
}

fn state(app: &str, result: &str, more: &str) -> String {
    format!(
        "changed=2026-12-14T10:00:01Z\naction=add\napp={app}\nfingerprint={FINGERPRINT}\n\
         result={result}\n{more}"
    )
}

/// The sheet of `id`, its plan made as its task does.
fn sheet_of(app: &mut App, system: &System, id: &str) {
    let _ = app.update(Message::OpenSheet(id.into()));
    settle_sheet(app, system);
    settle_plan(app);
}

/// What the plan's task does, now.
fn settle_plan(app: &mut App) {
    let Some((entry, sheet)) = app.sheet_app() else {
        return;
    };
    if !matches!(sheet.plan, Some(Reading::Asked)) {
        return;
    }
    let offer = &entry.app.offers[sheet.offer];
    let verb = crate::sheet::verb(offer).unwrap();
    let target = app_catalog::App::target(offer).unwrap();
    let plan = crate::plan::plan(&app.paths, verb, &target);
    let id = entry.id().to_owned();
    let offer = sheet.offer;
    let data = match (verb, target.strip_prefix("flathub:"), &app.home) {
        (crate::plan::Verb::Remove, Some(flatpak), Some(home)) => {
            crate::apply::data_dir(home, flatpak).map(|d| {
                let size = crate::apply::weigh(&d);
                (d, size)
            })
        }
        _ => None,
    };
    let _ = app.update(Message::Planned(id, offer, plan, data));
}

#[test]
fn an_installation_shows_its_plan_asks_the_password_and_follows_its_run() {
    let mut system = fixture::system("install");
    let (bus, asked) = serve(&system, 4);
    system.paths.bus = Some(bus.address.clone());
    update(&system, &[("add-arch:inkscape", &inkscape_plan())]);
    let mut app = loaded(&system);
    sheet_of(&mut app, &system, "org.inkscape.Inkscape");
    // The size and the version from the plan, in the details.
    assert!(shows(&app, "1.4.2-3"));
    assert!(shows(&app, "53,1 Mo à télécharger, 198 Mo sur le disque"));
    assert!(matches!(clicked(&app, "Installer")[..], [Message::Ask]));
    let _ = app.update(Message::Ask);
    // NetworkManager asked, as the task would.
    let online = crate::apply::online(&app.paths);
    let _ = app.update(Message::Online(online));
    assert!(shows(&app, "Ce qui est ajouté"));
    assert!(shows(&app, "inkscape 1.4.2-3") && shows(&app, "gsl 2.8-1"));
    assert!(shows(&app, "52 Mo"));
    assert!(shows(
        &app,
        "Le mot de passe administrateur va être demandé."
    ));
    let confirm = clicked(&app, "Installer");
    assert!(
        matches!(confirm[..], [Message::Confirm]),
        "the plan's button, the head's hidden: {confirm:?}"
    );

    // The unit starts, its run writes the state and installs the package.
    let desc = system
        .locations
        .root
        .join("var/lib/pacman/local/inkscape-1.4.2-3/desc");
    {
        let mut asked = asked.lock().unwrap();
        asked.state = state("arch:inkscape", "running", "step=install\nsnapshot=12\n");
        asked.installs = Some((desc, "%NAME%\ninkscape\n".into()));
    }
    let task = app.update(Message::Confirm);
    assert!(matches!(
        app.sheet.as_ref().unwrap().action,
        Action::Starting(_)
    ));
    assert!(shows(&app, "En attente du mot de passe…"));
    drop(task);
    let unit = app.sheet.as_ref().unwrap().plan.clone();
    let Some(Reading::Read(Ok(plan))) = unit else {
        panic!("a plan")
    };
    let started = crate::apply::start(&app.paths, plan.unit.as_deref().unwrap());
    let _ = app.update(Message::Unit(started));
    assert_eq!(
        asked.lock().unwrap().units,
        [format!(
            "sherlockos-app@add-arch:inkscape-{FINGERPRINT}.service replace"
        )]
    );
    assert_eq!(asked.lock().unwrap().not_interactive, 0);
    assert!(app.following());
    let _ = app.update(Message::Tick);
    assert!(shows(&app, "Installation…"));
    assert!(shows(
        &app,
        "Tu peux fermer Supplies\u{a0}: l'opération continue."
    ));
    std::fs::write(
        &system.paths.app_state,
        state("arch:inkscape", "done", "snapshot=12\n").replace("10:00:01", "10:00:09"),
    )
    .unwrap();
    let _ = app.update(Message::Tick);
    assert_eq!(
        app.sheet.as_ref().unwrap().action,
        Action::Done(crate::plan::Verb::Add)
    );
    assert!(!app.following());
    assert!(shows(&app, "Installation terminée."));
    // The catalog read again: installed now, « Retirer » in its place.
    let catalog = load_catalog(&system.locations, &Bounds::default(), "fr_FR.UTF-8");
    let _ = app.update(Message::Loaded(Box::new(Shelf::new(catalog))));
    let (entry, _) = app.sheet_app().unwrap();
    assert!(entry.installed());
    assert!(shows(&app, "Retirer"));
    drop(bus);
}

#[test]
fn offline_before_the_password_and_polkit_saying_no() {
    let mut system = fixture::system("offline");
    let (bus, asked) = serve(&system, 1);
    system.paths.bus = Some(bus.address.clone());
    update(
        &system,
        &[
            ("add-arch:inkscape", &inkscape_plan()),
            (
                "add-flathub:com.discordapp.Discord.err",
                "error: Flathub cannot be reached: Could not resolve host\n",
            ),
        ],
    );
    let mut app = loaded(&system);
    sheet_of(&mut app, &system, "org.inkscape.Inkscape");
    let _ = app.update(Message::Ask);
    let _ = app.update(Message::Online(crate::apply::online(&app.paths)));
    assert!(shows(
        &app,
        "Pas de connexion à Internet. Les installations reviennent avec elle."
    ));
    assert!(
        simulator(&app).find("Installer").is_err(),
        "no confirmation offline"
    );
    let _ = app.update(Message::Confirm);
    assert_eq!(app.sheet.as_ref().unwrap().action, Action::Asked);

    // Flathub out of reach: the plan itself says it.
    sheet_of(&mut app, &system, "com.discordapp.Discord");
    let _ = app.update(Message::Ask);
    settle_plan(&mut app);
    assert!(shows(
        &app,
        "Pas de connexion à Internet. Les installations reviennent avec elle."
    ));

    // Online again, the password not given.
    let mut system = fixture::system("denied");
    let (bus, asked2) = serve(&system, 4);
    system.paths.bus = Some(bus.address.clone());
    update(&system, &[("add-arch:inkscape", &inkscape_plan())]);
    let mut app = loaded(&system);
    sheet_of(&mut app, &system, "org.inkscape.Inkscape");
    let _ = app.update(Message::Ask);
    let _ = app.update(Message::Confirm);
    asked2.lock().unwrap().refuse = true;
    let started = crate::apply::start(
        &app.paths,
        &format!("sherlockos-app@add-arch:inkscape-{FINGERPRINT}.service"),
    );
    let _ = app.update(Message::Unit(started));
    assert!(shows(
        &app,
        "Le mot de passe n'a pas été donné\u{a0}: rien n'a changé."
    ));
    assert!(asked.lock().unwrap().units.is_empty());
}

#[test]
fn a_removal_keeps_the_data_unless_its_box_says_otherwise() {
    let system = fixture::system("remove");
    let data = system
        .locations
        .home
        .as_ref()
        .unwrap()
        .join(".var/app/com.spotify.Client");
    std::fs::create_dir_all(&data).unwrap();
    std::fs::write(data.join("cache"), vec![0u8; 3000]).unwrap();
    let plan = format!(
        "app=flathub:com.spotify.Client\naction=remove\n\
         remove-ref app/com.spotify.Client/x86_64/stable 5ee0 410000000\n\
         freed=410000000\nkeep ~/.var/app/com.spotify.Client\nnetwork=no\n\
         fingerprint={FINGERPRINT}\n\
         unit=sherlockos-app@remove-flathub:com.spotify.Client-{FINGERPRINT}.service\n"
    );
    update(&system, &[("remove-flathub:com.spotify.Client", &plan)]);
    let mut app = loaded(&system);
    sheet_of(&mut app, &system, "com.spotify.Client");
    assert!(matches!(clicked(&app, "Retirer")[..], [Message::Ask]));
    let _ = app.update(Message::Ask);
    assert!(shows(&app, "Ce qui est retiré"));
    assert!(shows(&app, "410 Mo libérés sur le disque."));
    assert!(shows(&app, "Ce qui reste"));
    assert!(shows(
        &app,
        "Ses données, dans ~/.var/app/com.spotify.Client."
    ));
    assert!(!app.sheet.as_ref().unwrap().delete_data, "unchecked");
    let label = "Supprimer aussi ses données (3 Ko)";
    assert!(
        matches!(clicked(&app, label)[..], [Message::DeleteData(true)]),
        "its size, weighed as the user"
    );
    let _ = app.update(Message::DeleteData(true));
    let _ = app.update(Message::Confirm);
    let _ = app.update(Message::Unit(Ok(())));
    let mut done = state("flathub:com.spotify.Client", "done", "");
    done = done.replace("action=add", "action=remove");
    std::fs::create_dir_all(system.paths.app_state.parent().unwrap()).unwrap();
    std::fs::write(&system.paths.app_state, done).unwrap();
    let _ = app.update(Message::Tick);
    assert!(shows(&app, "Suppression terminée."));
    // What the deleting task does.
    assert!(data.exists());
    assert!(std::fs::remove_dir_all(&data).is_ok());
    let _ = app.update(Message::DataDeleted(true));
    assert!(shows(&app, "Suppression terminée."));
    let _ = app.update(Message::DataDeleted(false));
    assert!(shows(&app, "Ses données n'ont pas pu être supprimées."));
}

#[test]
fn every_refusal_and_failure_in_words() {
    let system = fixture::system("refusals");
    update(
        &system,
        &[
            (
                "remove-arch:thunderbird",
                "app=arch:thunderbird\naction=remove\nrefused=required\n\
                 required-by=thunderbird-i18n-fr birdtray\n",
            ),
            (
                "remove-arch:gimp",
                "app=arch:gimp\naction=remove\nrefused=module\nmodule=creation\n",
            ),
            (
                "add-arch:org.kde.kate.err",
                "error: the package databases are not synced\n",
            ),
        ],
    );
    let mut app = loaded(&system);
    sheet_of(&mut app, &system, "org.mozilla.Thunderbird");
    let _ = app.update(Message::Ask);
    assert!(shows(
        &app,
        "D'autres paquets en ont besoin\u{a0}: thunderbird-i18n-fr, birdtray."
    ));
    assert!(
        simulator(&app)
            .find("Le mot de passe administrateur va être demandé.")
            .is_err()
    );
    sheet_of(&mut app, &system, "org.gimp.GIMP");
    let _ = app.update(Message::Ask);
    assert!(shows(
        &app,
        "Fait partie du module Création. Retire le module dans Control Room, page Modules."
    ));

    // The run's failures, as the state gives them.
    let words = |failure: Failure| crate::view::problem_words(&Problem::Run(failure));
    assert_eq!(
        words(Failure::Pacman(Some(41))),
        "pacman a échoué. Le système peut revenir à l'instantané 41, dans Control Room."
    );
    assert_eq!(
        words(Failure::Busy),
        "Une autre mise à jour est en cours. Réessaie quand elle sera finie."
    );
    assert!(words(Failure::Stopped).contains("journalctl -u 'sherlockos-app@*'"));
    for failure in [
        Failure::Refused,
        Failure::Snapshot,
        Failure::Flathub,
        Failure::Commit,
        Failure::Removal,
        Failure::Pacman(None),
    ] {
        assert!(!words(failure).is_empty());
    }
    // A run that never writes its state is said lost.
    let _ = app.update(Message::Cancel);
    sheet_of(&mut app, &system, "org.mozilla.Thunderbird");
    let sheet = app.sheet.as_mut().unwrap();
    sheet.action = Action::Running(crate::sheet::Running {
        verb: crate::plan::Verb::Remove,
        target: "arch:thunderbird".into(),
        fingerprint: FINGERPRINT.into(),
        unit: "u".into(),
        before: None,
        step: None,
        silent: 0,
    });
    for _ in 0..=PATIENCE {
        let _ = app.update(Message::Tick);
    }
    assert_eq!(
        app.sheet.as_ref().unwrap().action,
        Action::Failed(Problem::Lost)
    );
    let _ = Outcome::Done;
}

/// The plan of an installation shown before the password, and a removal's with its data box,
/// in both themes, on a 1920 × 1080 screen and in a small window.
#[test]
fn captures_of_the_plans() {
    use sherlock_ui::color::{self, Theme};
    sherlock_ui::motion::set_thread_still(Some(true));
    let system = fixture::system("plan-captures");
    let data = system
        .locations
        .home
        .as_ref()
        .unwrap()
        .join(".var/app/com.spotify.Client");
    std::fs::create_dir_all(&data).unwrap();
    std::fs::write(data.join("cache"), vec![0u8; 48_000_000]).unwrap();
    let removal = format!(
        "app=flathub:com.spotify.Client\naction=remove\n\
         remove-ref app/com.spotify.Client/x86_64/stable 5ee0 410000000\n\
         freed=410000000\nkeep ~/.var/app/com.spotify.Client\nnetwork=no\n\
         fingerprint={FINGERPRINT}\n\
         unit=sherlockos-app@remove-flathub:com.spotify.Client-{FINGERPRINT}.service\n"
    );
    update(
        &system,
        &[
            ("add-arch:inkscape", &inkscape_plan()),
            ("remove-flathub:com.spotify.Client", &removal),
        ],
    );
    let mut install = loaded(&system);
    sheet_of(&mut install, &system, "org.inkscape.Inkscape");
    let _ = install.update(Message::Ask);
    let mut remove = loaded(&system);
    sheet_of(&mut remove, &system, "com.spotify.Client");
    let _ = remove.update(Message::Ask);
    for which in Theme::ALL {
        color::set_active(which);
        let theme = match which {
            Theme::Dark => "dark",
            Theme::Light => "light",
        };
        for (name, app) in [("install", &install), ("remove", &remove)] {
            super::tests::capture(app, &format!("plan-{name}-{theme}-1080p"), (1920.0, 1080.0));
            super::tests::capture(app, &format!("plan-{name}-{theme}-small"), (760.0, 520.0));
        }
    }
    color::set_active(Theme::Dark);
}
