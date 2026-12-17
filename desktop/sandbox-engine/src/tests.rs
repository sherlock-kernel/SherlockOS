//! The engine against a fake Podman (a script of the test, which writes down each call and
//! answers from its folder) and a real guest on this machine's loopback: everything but the
//! VM. The VM itself is booted by `tests/microvm.rs` where the machine has KVM and Podman.

use std::net::TcpListener;
use std::path::{Path, PathBuf};
use std::thread;
use std::time::Duration;

use sandbox_guest::agent::{self, Waits};

use crate::engine::{self, Engine, Fallback, Isolation, Readiness, State, Step};
use crate::podman::{Failure, Podman};
use crate::probe::{ProbeFailure, Verdict};
use crate::spec::{Folder, Network, Spec};
use crate::{Invalid, Request, Status, places};

const FAKE: &str = r#"#!/bin/sh
# A fake Podman: each call on a line of `calls`, its arguments separated by `|`.
line="$1"; first=1
for a in "$@"; do if [ $first = 1 ]; then first=0; else line="$line|$a"; fi; done
printf '%s\n' "$line" >> "$FAKE/calls"
if [ -f "$FAKE/fail-$1" ]; then cat "$FAKE/fail-$1" >&2; exit 125; fi
case "$1" in
  ps) if [ -f "$FAKE/created" ] && [ -f "$FAKE/ps-made.json" ]; then cat "$FAKE/ps-made.json"
      else cat "$FAKE/ps.json" 2>/dev/null || echo '[]'; fi ;;
  images) cat "$FAKE/images.json" 2>/dev/null || echo '[]' ;;
  container) [ -f "$FAKE/exists-$3" ] || exit 1 ;;
  image)
    if [ "$2" = exists ]; then [ -f "$FAKE/image-present" ] || exit 1; fi
    if [ "$2" = inspect ] && [ -f "$FAKE/export-label" ] && [ "${4#*Labels}" != "$4" ]; then
      cat "$FAKE/export-label"
    elif [ "$2" = inspect ]; then echo 'null'; echo '["/init"]'; fi ;;
  save) : > "$4" ;;
  load) echo 'Getting image source signatures'; echo 'Loaded image: localhost/sherlockos-sandbox/site:export' ;;
  network) [ "$2" = inspect ] && echo '10.89.7.0/24 ' ;;
  inspect) echo '/user.slice/test.scope' ;;
  pull) printf 'Copying blob 15bd0a17d3ab [==>---] 1.0MiB / 4.0MiB | 9 MiB/s\r\n'
        printf '\033[1ACopying blob 15bd0a17d3ab done   |\r\n' ;;
  logs) [ "$2" = --timestamps ] || exit 0
        printf '2026-12-15T22:01:02.100000000+01:00 serveur prêt\n2026-12-15T22:01:04.000000000+01:00 GET /\n'
        printf '2026-12-15T22:01:03.000000000+01:00 avertissement\n' >&2 ;;
  build) printf 'STEP 1/2: FROM docker.io/library/debian:stable-slim\nSTEP 2/2: RUN make\nmake: rien à faire\n--> 5f1e2a\nCOMMIT localhost/sherlockos-model/site:1\n' ;;
  create) touch "$FAKE/created"
          for a in "$@"; do case "$a" in sbx-*) touch "$FAKE/exists-$a"; break;; esac; done ;;
esac
exit 0
"#;

const KEY: &str = "0123456789abcdef0123456789abcdef";

struct Fake {
    dir: PathBuf,
    engine: Engine,
}

impl Fake {
    fn new(test: &str) -> Self {
        let dir =
            std::env::temp_dir().join(format!("sandbox-engine-{test}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(dir.join("home/Projets/site")).unwrap();
        let podman = dir.join("podman");
        std::fs::write(&podman, FAKE).unwrap();
        std::fs::set_permissions(&podman, std::os::unix::fs::PermissionsExt::from_mode(0o755))
            .unwrap();
        for file in ["guest", "krun", "kvm"] {
            std::fs::write(dir.join(file), "").unwrap();
        }
        std::fs::write(dir.join("subuid"), "ana:100000:65536\n").unwrap();
        let engine = Engine {
            podman: Podman {
                program: podman,
                env: vec![("FAKE".into(), dir.to_string_lossy().into_owned())],
            },
            guest: dir.join("guest"),
            kvm: dir.join("kvm"),
            krun: dir.join("krun"),
            libs: dir.join("lib"),
            probe_vm: false,
            subuid: dir.join("subuid"),
            user: "ana".into(),
            uid: 1000,
            home: dir.join("home"),
            data: dir.join("data"),
            cgroups: dir.join("cgroups"),
            limits: true,
        };
        Self { dir, engine }
    }

    fn calls(&self) -> Vec<String> {
        std::fs::read_to_string(self.dir.join("calls"))
            .unwrap_or_default()
            .lines()
            .map(String::from)
            .collect()
    }

    fn clear(&self) {
        let _ = std::fs::remove_file(self.dir.join("calls"));
    }

    fn call(&self, starts: &str) -> String {
        self.calls()
            .into_iter()
            .find(|c| c.starts_with(starts))
            .unwrap_or_else(|| panic!("no call {starts}: {:?}", self.calls()))
    }

    /// Podman lists this sandbox, its guest's port the real guest's.
    fn lists(&self, spec: &Spec, state: &str, guest_port: u16) {
        let spec_label = serde_json::to_string(spec).unwrap();
        let ps = serde_json::json!([{
            "Id": "c0ffee",
            "Names": [engine::container(&spec.name)],
            "State": state,
            "Created": 1_797_323_245,
            "StartedAt": 1_797_323_246,
            "Labels": {
                engine::LABEL: "1",
                engine::LABEL_SPEC: spec_label,
                engine::LABEL_KEY: KEY,
                engine::LABEL_ISOLATION: "microvm",
            },
            "Ports": [
                {"host_ip": "127.0.0.1", "container_port": 7070, "host_port": guest_port, "range": 1, "protocol": "tcp"},
                {"host_ip": "127.0.0.1", "container_port": 3000, "host_port": 41000, "range": 1, "protocol": "tcp"},
            ],
            "Size": {"rootFsSize": 9_000_000, "rwSize": 12_000_000_000u64},
        }]);
        std::fs::write(self.dir.join("ps.json"), ps.to_string()).unwrap();
    }
}

impl Drop for Fake {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.dir);
    }
}

#[test]
fn a_sandbox_is_exported_to_a_file_and_made_again_from_it() {
    use crate::archive;
    let fake = Fake::new("export");
    let port = guest();
    let mut s = spec("site");
    s.throwaway = false;
    s.folder = Some(Folder {
        host: fake.dir.join("home/Projets/site"),
        writable: true,
        git_read_only: false,
    });
    fake.lists(&s, "running", port);
    let file = fake.dir.join("site.sandbox.tar");
    fake.engine.export("site", &file).unwrap();
    // Its disk committed, paused, with its spec in a label; saved; the image made removed.
    let commit = fake.call("commit|");
    assert!(commit.contains("|--pause=true|"), "{commit}");
    let label = commit
        .split('|')
        .find_map(|a| a.strip_prefix(&format!("LABEL {}=", archive::LABEL_EXPORT)))
        .unwrap()
        .to_owned();
    assert_eq!(archive::spec_of(&label).as_ref(), Some(&s));
    assert_eq!(
        fake.call("save|"),
        format!(
            "save|-q|-o|{}|localhost/sherlockos-sandbox/site:export",
            file.display()
        )
    );
    assert!(file.exists());
    assert!(
        fake.calls()
            .contains(&"rmi|localhost/sherlockos-sandbox/site:export".to_owned())
    );

    // Imported where « site » exists: « site-2 », from the image loaded, its folder kept.
    fake.clear();
    std::fs::write(fake.dir.join("export-label"), &label).unwrap();
    let mut made = s.clone();
    made.name = "site-2".into();
    made.base = Some("localhost/sherlockos-sandbox/site-2:origin".into());
    let ps = std::fs::read_to_string(fake.dir.join("ps.json")).unwrap();
    fake.lists(&made, "running", port);
    std::fs::rename(fake.dir.join("ps.json"), fake.dir.join("ps-made.json")).unwrap();
    std::fs::write(fake.dir.join("ps.json"), ps).unwrap();
    std::fs::write(fake.dir.join("image-present"), "").unwrap();
    let imported = fake.engine.import(&file).unwrap();
    assert_eq!(imported.spec.name, "site-2");
    assert_eq!(fake.call("load|"), format!("load|-i|{}", file.display()));
    assert!(fake.calls().contains(
        &"tag|localhost/sherlockos-sandbox/site:export|localhost/sherlockos-sandbox/site-2:origin"
            .to_owned()
    ));
    let create = fake.call("create|");
    assert!(
        create.contains("localhost/sherlockos-sandbox/site-2:origin|agent"),
        "{create}"
    );
    assert!(
        create.contains(":/projet:rw"),
        "the folder is this account's: kept"
    );

    // A file that is no export: said, nothing made.
    fake.clear();
    std::fs::write(fake.dir.join("export-label"), "<no value>").unwrap();
    assert_eq!(fake.engine.import(&file).err(), Some(Failure::NotExport));
    assert!(!fake.calls().iter().any(|c| c.starts_with("create|")));
    assert!(
        fake.calls()
            .contains(&"rmi|localhost/sherlockos-sandbox/site:export".to_owned())
    );
}

#[test]
fn a_sandbox_is_kept_as_a_model_and_a_sandbox_made_from_it() {
    use crate::models::IMAGES;
    let fake = Fake::new("models");
    let port = guest();
    let mut s = spec("api");
    s.env = vec!["DEBUG=1".into()];
    fake.lists(&s, "running", port);
    assert!(fake.engine.models().is_empty());
    let model = fake.engine.save_model("api", "  Mon API ").unwrap();
    assert_eq!(
        (model.id.as_str(), model.name.as_str()),
        ("mon-api", "Mon API")
    );
    assert_eq!(
        fake.call("commit|"),
        format!("commit|-q|--pause=true|sbx-api|{IMAGES}/mon-api:1")
    );
    assert_eq!(model.spec.image, format!("{IMAGES}/mon-api:1"));
    assert!(!model.spec.throwaway && model.spec.base.is_none());
    assert_eq!(model.spec.env, ["DEBUG=1"], "its settings kept");
    // Listed, and a second of the same name has its own id.
    let again = fake.engine.save_model("api", "Mon API").unwrap();
    assert_eq!(again.id, "mon-api-2");
    let ids: Vec<String> = fake.engine.models().into_iter().map(|m| m.id).collect();
    assert_eq!(ids.len(), 2);
    let made = fake.engine.model_spec("mon-api", "api-2").unwrap();
    assert_eq!(
        (made.name.as_str(), made.image.as_str()),
        ("api-2", model.spec.image.as_str())
    );
    assert!(matches!(
        fake.engine.model_spec("autre", "x"),
        Err(Failure::NotFound(_))
    ));
    // Removed with its image.
    fake.clear();
    fake.engine.remove_model("mon-api").unwrap();
    assert_eq!(fake.calls(), [format!("rmi|{IMAGES}/mon-api:1")]);
    assert_eq!(fake.engine.models().len(), 1);
    assert!(fake.engine.save_model("absent", "x").is_err());
}

/// A real guest on the loopback, as the sandbox's VM would run it.
fn guest() -> u16 {
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let port = listener.local_addr().unwrap().port();
    thread::spawn(move || agent::serve(listener, KEY.as_bytes().to_vec(), Waits::per_command()));
    port
}

fn spec(name: &str) -> Spec {
    Spec::new(name, "docker.io/library/debian:stable-slim")
}

#[test]
fn without_kvm_the_way_to_a_microvm_is_said() {
    use crate::engine::{KvmCause, kvm_cause};
    let intel = "processor\t: 0\nflags\t\t: fpu vme vmx sse2\n";
    let amd = "flags\t\t: fpu svm sse2\n";
    let none = "flags\t\t: fpu sse2 hypervisor\n";
    assert_eq!(kvm_cause(intel, true), KvmCause::Closed);
    assert_eq!(kvm_cause(intel, false), KvmCause::Firmware);
    assert_eq!(kvm_cause(amd, false), KvmCause::Firmware);
    assert_eq!(kvm_cause(none, false), KvmCause::NoCpu);
    sherlock_ui::i18n::set_thread_language(Some(sherlock_ui::i18n::Language::French));
    let said = crate::text::kvm_advice(KvmCause::Firmware);
    assert!(
        said.contains("Intel VT-x (ou AMD SVM)") && said.contains("redémarre"),
        "{said}"
    );
    assert!(crate::text::kvm_advice(KvmCause::NoCpu).contains("virtualisation imbriquée"));
    assert!(crate::text::kvm_advice(KvmCause::Closed).contains("groupe kvm"));
    assert_eq!(crate::text::fallback_advice(Fallback::NoKrun), None);
    sherlock_ui::i18n::set_thread_language(None);
}

#[test]
fn the_machine_says_how_sandboxes_are_isolated() {
    let fake = Fake::new("readiness");
    let mut engine = fake.engine.clone();
    assert_eq!(engine.readiness(), Readiness::Ready(Isolation::MicroVm));
    engine.kvm = fake.dir.join("no-kvm");
    assert_eq!(
        engine.readiness(),
        Readiness::Ready(Isolation::Container(Fallback::NoKvm))
    );
    engine.krun = fake.dir.join("no-krun");
    assert_eq!(engine.isolation(), Isolation::Container(Fallback::NoKrun));
    engine.user = "bob".into();
    assert_eq!(engine.readiness(), Readiness::NoSubuid);
    engine.uid = 0;
    assert!(
        matches!(engine.readiness(), Readiness::Ready(_)),
        "root needs no range"
    );
    engine.guest = fake.dir.join("no-guest");
    assert_eq!(engine.readiness(), Readiness::NoGuest);
    engine.podman.program = fake.dir.join("no-podman");
    assert_eq!(engine.readiness(), Readiness::NoPodman);
    for isolation in [
        Isolation::MicroVm,
        Isolation::Container(Fallback::NoKvm),
        Isolation::Container(Fallback::NoKrun),
    ] {
        assert_eq!(Isolation::from_label(isolation.label()), isolation);
    }
}

#[test]
fn a_sandbox_is_made_as_a_microvm_sealed_by_default() {
    let mut s = spec("essai");
    s.ports = vec![3000];
    let args = engine::create_args(
        &s,
        Isolation::MicroVm,
        KEY,
        Path::new("/usr/lib/sherlockos/sherlockos-sandbox-guest"),
        None,
        &[],
        true,
    );
    let line = args.join(" ");
    for part in [
        "create --name sbx-essai --hostname essai",
        "--runtime krun",
        "--annotation krun.cpus=2 --annotation krun.ram_mib=2048",
        "--cpus 2 --memory 2048m --memory-swap 2048m --pids-limit 1024",
        "--security-opt no-new-privileges --http-proxy=false",
        "--network sbx-essai",
        "-p 127.0.0.1::7070",
        "-p 127.0.0.1::3000",
        "-v /usr/lib/sherlockos/sherlockos-sandbox-guest:/.sherlockos/guest:ro",
        "--env SHERLOCKOS_SANDBOX_KEY=0123456789abcdef0123456789abcdef",
        "--entrypoint /.sherlockos/guest",
        "--unsetenv HTTPS_PROXY",
        "--unsetenv no_proxy docker.io/library/debian:stable-slim agent",
    ] {
        assert!(line.contains(part), "{part} in {line}");
    }
    // A throwaway is deleted by `stop`, not by Podman as its VM ends (lot L-42).
    assert!(!line.contains("--rm"), "{line}");
    assert!(args.ends_with(&["agent".to_owned()]));
    assert!(!line.contains("/projet"), "no folder by default");
    let label = args
        .iter()
        .find_map(|a| a.strip_prefix("org.sherlockos.sandbox.spec="))
        .unwrap();
    assert_eq!(serde_json::from_str::<Spec>(label).unwrap(), s);

    // A persistent sandbox with a folder, an allow-list, the image's command; a container.
    let mut s = spec("projet");
    s.throwaway = false;
    s.folder = Some(Folder {
        host: "/home/ana/Projets/site".into(),
        writable: false,
        git_read_only: false,
    });
    s.base = Some("localhost/sherlockos-sandbox/projet:s1".into());
    let args = engine::create_args(
        &s,
        Isolation::Container(Fallback::NoKvm),
        KEY,
        Path::new("/g"),
        Some("10.89.7.254".parse().unwrap()),
        &["/init".to_owned()],
        false,
    );
    let line = args.join(" ");
    assert!(line.contains("--runtime crun"));
    assert!(!line.contains("krun.cpus"), "no VM to size");
    assert!(line.contains("--cgroups disabled") && !line.contains("--memory"));
    assert!(line.contains("-v /home/ana/Projets/site:/projet:ro --workdir /projet"));
    assert!(line.contains("--env HTTPS_PROXY=http://10.89.7.254:3128"));
    assert!(line.contains("--env NO_PROXY=localhost,127.0.0.1"));
    assert!(!line.contains("--rm") && !line.contains("--unsetenv"));
    assert!(line.ends_with("localhost/sherlockos-sandbox/projet:s1 agent -- /init"));
    s.folder = Some(Folder {
        host: "/p".into(),
        writable: true,
        git_read_only: false,
    });
    let line = engine::create_args(
        &s,
        Isolation::MicroVm,
        KEY,
        Path::new("/g"),
        None,
        &[],
        true,
    )
    .join(" ");
    assert!(line.contains("-v /p:/projet:rw"));

    // Its variables and its start command of one's own (lot L-28), after the engine's own.
    s.env = vec!["DATABASE_URL=postgres://db/app".into(), "DEBUG=1".into()];
    s.command = Some("npm run dev".into());
    let args = engine::create_args(
        &s,
        Isolation::MicroVm,
        KEY,
        Path::new("/g"),
        None,
        &engine::start_command("npm run dev"),
        true,
    );
    let at = |item: &str| args.iter().position(|a| a == item).unwrap();
    assert!(at("DATABASE_URL=postgres://db/app") > at("--unsetenv"));
    assert_eq!(args[at("DEBUG=1") - 1], "--env");
    assert!(args.ends_with(&["agent", "--", "/bin/sh", "-c", "npm run dev"].map(String::from)));
}

#[test]
fn a_sandbox_is_pulled_made_started_and_answers() {
    let fake = Fake::new("create");
    let port = guest();
    let mut s = spec("essai");
    s.folder = Some(Folder {
        host: fake.dir.join("home/Projets/site"),
        writable: true,
        git_read_only: false,
    });
    fake.lists(&s, "running", port);
    let mut steps = Vec::new();
    let made = fake
        .engine
        .create(&s, &mut |step| steps.push(step))
        .unwrap();
    assert_eq!(
        steps,
        [
            Step::Pulling { done: 0, total: 0 },
            Step::Pulling {
                done: 1 << 20,
                total: 4 << 20
            },
            Step::Pulling {
                done: 4 << 20,
                total: 4 << 20
            },
            Step::Network,
            Step::Creating,
            Step::Starting
        ]
    );
    assert_eq!(made.state, State::Running);
    assert_eq!(made.host_port(3000), Some(41000));
    assert_eq!(made.isolation, Isolation::MicroVm);
    let calls = fake.calls();
    let order: Vec<&str> = calls.iter().map(|c| c.split('|').next().unwrap()).collect();
    assert_eq!(
        order[..7],
        [
            "container",
            "image",
            "image",
            "pull",
            "network",
            "create",
            "start"
        ]
    );
    // Asked again once the pull's lock is held: pulled meanwhile by another.
    assert_eq!(
        fake.call("pull"),
        "pull|docker.io/library/debian:stable-slim"
    );
    assert_eq!(
        fake.call("network"),
        "network|create|--label|org.sherlockos.sandbox.network=essai|--internal|--disable-dns|sbx-essai"
    );
    assert!(fake.call("create").contains("|--runtime|krun|"));
    assert!(fake.call("create").contains(&format!(
        "|-v|{}:/projet:rw|",
        fake.dir.join("home/Projets/site").canonicalize().unwrap().display()
    )));
    assert!(fake.call("start").starts_with("start|sbx-essai"));

    // Its guest runs commands: output, code, the bound.
    let output = fake
        .engine
        .run(
            "essai",
            &Request {
                argv: vec![
                    "/bin/sh".into(),
                    "-c".into(),
                    "echo dans le bac; exit 4".into(),
                ],
                ..Request::default()
            },
            b"",
            1024,
            Duration::from_secs(10),
        )
        .unwrap();
    assert_eq!(output.stdout, "dans le bac\n".as_bytes());
    assert_eq!(output.status, Some(Status::Code(4)));
}

#[test]
fn an_allow_list_gets_its_proxy_and_its_variables() {
    let fake = Fake::new("allow");
    std::fs::write(fake.dir.join("image-present"), "").unwrap();
    let port = guest();
    let mut s = spec("agent");
    s.network = Network::Allow {
        domains: vec!["api.anthropic.com".into(), "registry.npmjs.org".into()],
    };
    s.run_image_command = true;
    fake.lists(&s, "running", port);
    fake.engine.create(&s, &mut |_| {}).unwrap();
    assert!(
        !fake.calls().iter().any(|c| c.starts_with("pull")),
        "image present"
    );
    let proxy = fake
        .calls()
        .into_iter()
        .find(|c| c.starts_with("create|--name|sbx-agent-proxy"))
        .unwrap();
    for part in [
        "|--network|sbx-agent:ip=10.89.7.254|--network|podman|",
        "|--read-only|--cap-drop|all|",
        &format!("|-v|{}:/guest:ro|", fake.engine.guest.display()),
        &format!(
            "|--rootfs|{}|/guest|proxy|api.anthropic.com|registry.npmjs.org",
            fake.dir.join("data/proxy-root").display()
        ),
    ] {
        assert!(proxy.contains(part), "{part} in {proxy}");
    }
    let sandbox = fake
        .calls()
        .into_iter()
        .find(|c| c.starts_with("create|--name|sbx-agent|"))
        .unwrap();
    assert!(sandbox.contains("|--env|HTTPS_PROXY=http://10.89.7.254:3128|"));
    assert!(sandbox.ends_with("|docker.io/library/debian:stable-slim|agent|--|/init"));
    // The proxy starts before the sandbox, in the same command.
    let calls = fake.calls();
    let starts: Vec<&String> = calls.iter().filter(|c| c.starts_with("start|")).collect();
    assert_eq!(starts, ["start|sbx-agent-proxy|sbx-agent"]);
}

#[test]
fn a_bad_spec_a_bad_folder_or_a_taken_name_asks_nothing_of_podman() {
    let fake = Fake::new("refused");
    let mut s = spec("Essai");
    assert_eq!(
        fake.engine.create(&s, &mut |_| {}),
        Err(Failure::Invalid(Invalid::Name))
    );
    s.name = "essai".into();
    s.folder = Some(Folder {
        host: fake.dir.join("home"),
        writable: false,
        git_read_only: false,
    });
    assert_eq!(
        fake.engine.create(&s, &mut |_| {}),
        Err(Failure::Folder(places::Refusal::Home))
    );
    assert!(fake.calls().is_empty(), "{:?}", fake.calls());
    s.folder = None;
    std::fs::write(fake.dir.join("exists-sbx-essai"), "").unwrap();
    assert_eq!(
        fake.engine.create(&s, &mut |_| {}),
        Err(Failure::Exists("essai".into()))
    );
    assert_eq!(fake.calls().len(), 1);

    // Podman's refusal of the container takes its network away again.
    std::fs::remove_file(fake.dir.join("exists-sbx-essai")).unwrap();
    std::fs::write(fake.dir.join("image-present"), "").unwrap();
    std::fs::write(
        fake.dir.join("fail-create"),
        "Error: short-name resolution failed\n",
    )
    .unwrap();
    fake.clear();
    assert_eq!(
        fake.engine.create(&s, &mut |_| {}),
        Err(Failure::Refused("short-name resolution failed".into()))
    );
    assert!(
        fake.calls()
            .contains(&"rm|-f|-t|0|sbx-essai-proxy".to_owned())
    );
    assert!(fake.calls().contains(&"network|rm|-f|sbx-essai".to_owned()));

    let mut engine = fake.engine.clone();
    engine.user = "bob".into();
    assert_eq!(engine.create(&s, &mut |_| {}), Err(Failure::NoSubuid));
}

#[test]
fn a_throwaway_sandbox_goes_whole_when_stopped() {
    let fake = Fake::new("stop");
    let s = spec("jetable");
    fake.lists(&s, "paused", 1);
    std::fs::write(
        fake.dir.join("images.json"),
        r#"[{"Names":["localhost/sherlockos-sandbox/jetable:s1","localhost/sherlockos-sandbox/jetable:disk-2"],"Created":1,"Size":5}]"#,
    )
    .unwrap();
    fake.engine.stop("jetable").unwrap();
    let calls = fake.calls();
    // Removed at once, frozen or not: its VM powered off by the removal itself.
    let wanted = [
        "rm|-f|--ignore|-t|0|sbx-jetable|sbx-jetable-proxy",
        "network|rm|-f|sbx-jetable",
        "rmi|-f|localhost/sherlockos-sandbox/jetable:s1|localhost/sherlockos-sandbox/jetable:disk-2",
    ];
    for call in wanted {
        assert!(calls.contains(&call.to_owned()), "{call} in {calls:?}");
    }
    assert!(!calls.iter().any(|c| c.starts_with("stop|")), "{calls:?}");

    // A persistent one stays: thawed, then its VM powered off at once (no `SIGTERM` that a
    // VM ignores for the whole delay), its proxy with it.
    let mut kept = spec("garde");
    kept.throwaway = false;
    kept.network = Network::Allow {
        domains: vec!["pypi.org".into()],
    };
    fake.lists(&kept, "paused", 1);
    fake.clear();
    fake.engine.stop("garde").unwrap();
    let calls = fake.calls();
    let order: Vec<&str> = calls.iter().map(|c| c.split('|').next().unwrap()).collect();
    assert_eq!(order, ["ps", "unpause", "ps", "stop"], "{calls:?}");
    assert_eq!(
        fake.call("stop"),
        "stop|--ignore|-t|0|sbx-garde|sbx-garde-proxy"
    );
    assert_eq!(
        fake.engine.stop("autre"),
        Err(Failure::NotFound("autre".into()))
    );
}

#[test]
fn snapshots_are_taken_listed_restored_and_cloned() {
    let fake = Fake::new("snapshots");
    let port = guest();
    let mut s = spec("labo");
    s.throwaway = false;
    s.network = Network::Open;
    fake.lists(&s, "running", port);
    std::fs::write(fake.dir.join("image-present"), "").unwrap();
    let images = |tags: &[(&str, i64, &str)]| {
        let items: Vec<_> = tags
            .iter()
            .map(|(tag, created, note)| {
                serde_json::json!({
                    "Names": [format!("localhost/sherlockos-sandbox/labo:{tag}")],
                    "Created": created,
                    "Size": 1234,
                    "Labels": {"org.sherlockos.snapshot.note": note},
                })
            })
            .collect();
        std::fs::write(
            fake.dir.join("images.json"),
            serde_json::Value::Array(items).to_string(),
        )
        .unwrap();
    };
    images(&[
        ("s100", 100, "avant"),
        ("disk-5", 5, ""),
        ("s200", 200, "après \"npm\""),
    ]);
    let listed = fake.engine.snapshots("labo").unwrap();
    assert_eq!(
        listed.iter().map(|s| s.tag.as_str()).collect::<Vec<_>>(),
        ["s200", "s100"],
        "the latest first, the inner disks hidden"
    );
    assert_eq!(listed[0].note, "après \"npm\"");

    // A snapshot pauses the VM and writes its note, cleaned.
    fake.clear();
    let taken = fake.engine.snapshot("labo", "après \"npm\"\ninstall");
    // The fake lists no new image: the snapshot is not found once taken.
    assert!(taken.is_err());
    let commit = fake.call("commit");
    assert!(commit.starts_with("commit|-q|--pause=true|--change|LABEL org.sherlockos.snapshot.note=\"après 'npm' install\"|sbx-labo|localhost/sherlockos-sandbox/labo:s"), "{commit}");

    // A restore makes the container again from it, its network too.
    fake.clear();
    fake.engine.restore("labo", "s100").unwrap();
    let calls = fake.calls();
    assert!(calls.contains(&"rm|-f|-t|0|sbx-labo".to_owned()));
    assert!(
        calls.contains(
            &"network|create|--label|org.sherlockos.sandbox.network=labo|sbx-labo".to_owned()
        ),
        "an open network: {calls:?}"
    );
    let create = fake.call("create");
    assert!(
        create.ends_with("|localhost/sherlockos-sandbox/labo:s100|agent"),
        "{create}"
    );
    assert!(create.contains("\"base\":\"localhost/sherlockos-sandbox/labo:s100\""));
    assert!(
        calls.iter().any(|c| c == "start|sbx-labo"),
        "it ran, it runs again"
    );
    assert_eq!(
        fake.engine.restore("labo", "s999"),
        Err(Failure::NotFound("s999".into()))
    );

    // A clone takes the snapshot under its own name.
    fake.clear();
    let _ = fake.engine.clone_to("labo", "labo-2", Some("s200"));
    assert!(fake.calls().contains(
        &"tag|localhost/sherlockos-sandbox/labo:s200|localhost/sherlockos-sandbox/labo-2:origin".to_owned()
    ));
    assert!(
        fake.call("create")
            .contains("|localhost/sherlockos-sandbox/labo-2:origin|agent")
    );
}

#[test]
fn a_suspect_file_is_copied_in_never_shared() {
    let fake = Fake::new("copy");
    let port = guest();
    fake.lists(&spec("suspect"), "running", port);
    let file = fake.dir.join("facture.pdf.exe");
    std::fs::write(&file, "MZ").unwrap();
    // The guest runs here: its `mkdir -p /suspect` is this machine's, refused for a user.
    let copied = fake.engine.copy_in("suspect", &file);
    match copied {
        Ok(inside) => {
            assert_eq!(inside, "/suspect/facture.pdf.exe");
            assert_eq!(
                fake.call("cp"),
                format!(
                    "cp|--|{}|sbx-suspect:/suspect/facture.pdf.exe",
                    file.display()
                )
            );
        }
        Err(Failure::Guest(_)) => assert!(!fake.calls().iter().any(|c| c.starts_with("cp|"))),
        Err(other) => panic!("{other:?}"),
    }
    assert!(matches!(
        fake.engine.copy_in("suspect", &fake.dir.join("nope")),
        Err(Failure::Io(_))
    ));
}

#[test]
fn a_sandbox_s_files_are_listed_put_and_taken() {
    use crate::files::{self, Entry, Kind};
    let out = "directory\t4096\t1765790000\tsrc\n\
               regular file\t12\t1765790100\tREADME.md\n\
               regular empty file\t0\t1765790200\t.env\n\
               symbolic link\t7\t1765790300\tlien\n\
               garbage\n\
               directory\t4096\t1765790000\tDocs\n";
    let listed = files::parse(out);
    let names: Vec<&str> = listed.iter().map(|e| e.name.as_str()).collect();
    assert_eq!(names, ["Docs", "src", ".env", "lien", "README.md"]);
    assert_eq!(
        listed[4],
        Entry {
            name: "README.md".into(),
            kind: Kind::File,
            size: 12,
            modified: 1_765_790_100,
        }
    );
    assert_eq!(listed[2].kind, Kind::File, "an empty file is a file");
    assert_eq!(
        files::inside("/projet/", "a.txt").as_deref(),
        Some("/projet/a.txt")
    );
    for (dir, name) in [("projet", "a"), ("/p", ".."), ("/p", "a/b"), ("/p", "")] {
        assert_eq!(files::inside(dir, name), None, "{dir} {name}");
    }
    assert_eq!(files::parent("/projet/src"), "/projet");
    assert_eq!(files::parent("/projet"), "/");
    assert_eq!(files::parent("/"), "/");

    let fake = Fake::new("files");
    let port = guest();
    fake.lists(&spec("labo"), "running", port);
    // The guest runs here: it lists a folder of this machine with this machine's `stat`.
    let shown = fake.dir.join("shown");
    std::fs::create_dir_all(shown.join("src")).unwrap();
    std::fs::write(shown.join("notes.txt"), "bonjour").unwrap();
    std::fs::write(shown.join(".cache"), "").unwrap();
    let listed = fake.engine.files("labo", shown.to_str().unwrap()).unwrap();
    let names: Vec<(&str, Kind, u64)> = listed
        .iter()
        .map(|e| (e.name.as_str(), e.kind, e.size))
        .collect();
    assert_eq!(names[0].0, "src");
    assert!(names.contains(&("notes.txt", Kind::File, 7)), "{names:?}");
    assert!(names.contains(&(".cache", Kind::File, 0)), "{names:?}");
    assert!(matches!(
        fake.engine
            .files("labo", shown.join("notes.txt").to_str().unwrap()),
        Err(Failure::Io(_))
    ));
    assert!(matches!(
        fake.engine.files("labo", "relatif"),
        Err(Failure::Io(_))
    ));

    fake.clear();
    let put = fake
        .engine
        .put("labo", &shown.join("notes.txt"), "/projet")
        .unwrap();
    assert_eq!(put, "/projet/notes.txt");
    assert_eq!(
        fake.call("cp"),
        format!(
            "cp|--|{}|sbx-labo:/projet/notes.txt",
            shown.join("notes.txt").display()
        )
    );
    // Taken out under a name free in the folder.
    fake.clear();
    let taken = fake
        .engine
        .take("labo", "/projet/notes.txt", &shown)
        .unwrap();
    assert_eq!(taken, shown.join("notes (2).txt"));
    assert_eq!(
        fake.call("cp"),
        format!("cp|--|sbx-labo:/projet/notes.txt|{}", taken.display())
    );
    assert!(fake.engine.take("labo", "/projet/..", &shown).is_err());
}

#[test]
fn a_sandbox_s_journal_is_its_output_and_errors_in_order() {
    let fake = Fake::new("logs");
    fake.lists(&spec("web"), "running", 4242);
    let lines = fake.engine.logs("web", 2).unwrap();
    let shown: Vec<(&str, &str, bool)> = lines
        .iter()
        .map(|l| (l.at.as_str(), l.text.as_str(), l.error))
        .collect();
    assert_eq!(
        shown,
        [
            ("22:01:03", "avertissement", true),
            ("22:01:04", "GET /", false)
        ],
        "the last two, errors among them"
    );
    assert_eq!(fake.call("logs"), "logs|--timestamps|--tail|2|sbx-web");
    assert!(matches!(
        fake.engine.logs("absent", 2),
        Err(Failure::NotFound(_))
    ));
}

#[test]
fn the_list_and_the_images_are_read_from_podman() {
    let fake = Fake::new("list");
    let mut s = spec("plein");
    s.disk_gib = 10;
    fake.lists(&s, "running", 4242);
    let listed = fake.engine.list(true).unwrap();
    assert_eq!(listed.len(), 1);
    let sandbox = &listed[0];
    assert_eq!(sandbox.name(), "plein");
    assert_eq!(sandbox.ports, [(7070, 4242), (3000, 41000)]);
    assert_eq!(
        (sandbox.created, sandbox.started),
        (1_797_323_245, 1_797_323_246)
    );
    assert_eq!(sandbox.disk, Some(12_000_000_000));
    assert!(sandbox.disk_full(), "12 GB over 10 GiB");
    assert!(fake.call("ps").ends_with("|--size"));
    // Over its disk, it is stopped.
    fake.clear();
    assert_eq!(fake.engine.enforce_disks(&listed), ["plein"]);
    assert_eq!(fake.calls(), ["stop|-t|0|sbx-plein"]);
    // A container that is not a sandbox, or a label that does not read, is left out.
    assert!(
        engine::parse_list(
            r#"[{"Id":"x","Labels":null},{"Id":"y","Labels":{"org.sherlockos.sandbox.spec":"{"}}]"#
        )
        .is_empty()
    );
    assert!(engine::parse_list("not json").is_empty());
    assert_eq!(
        engine::proxy_address("10.89.4.0/24 fd00::/64"),
        Some("10.89.4.254".parse().unwrap())
    );
    assert_eq!(engine::proxy_address("10.89.0.0/16"), None);
}

#[test]
fn a_sandbox_s_usage_is_read_from_its_cgroup() {
    let fake = Fake::new("usage");
    let dir = fake.dir.join("cgroups/user.slice/test.scope");
    std::fs::create_dir_all(&dir).unwrap();
    std::fs::write(dir.join("cpu.stat"), "usage_usec 2000000\nuser_usec 1\n").unwrap();
    std::fs::write(dir.join("memory.current"), "536870912\n").unwrap();
    let first = fake.engine.usage("x").unwrap();
    assert_eq!((first.cpu_usec, first.memory), (2_000_000, 536_870_912));
    let later = crate::Usage {
        cpu_usec: 2_500_000,
        at: first.at + Duration::from_secs(1),
        ..first
    };
    assert!((later.cpu_percent(&first) - 50.0).abs() < 0.01);
    assert_eq!(
        engine::read_usage(&fake.dir.join("cgroups"), "/../etc"),
        None
    );
    assert_eq!(engine::read_usage(&fake.dir.join("cgroups"), ""), None);
}

#[test]
fn small_things_hold() {
    let key = engine::new_key().unwrap();
    assert_eq!(key.len(), 32);
    assert!(key.bytes().all(|b| b.is_ascii_hexdigit()));
    assert_ne!(key, engine::new_key().unwrap());
    assert_eq!(engine::clean_note("a\"b\\c\nd"), "a'b'c d");
    let dir = std::env::temp_dir().join(format!("sandbox-subuid-{}", std::process::id()));
    std::fs::write(&dir, "ana:100000:65536\n1001:200000:65536\n").unwrap();
    assert!(engine::has_subuid(&dir, "ana", 1000));
    assert!(engine::has_subuid(&dir, "bob", 1001));
    assert!(!engine::has_subuid(&dir, "bob", 1002));
    assert!(!engine::has_subuid(Path::new("/nonexistent"), "ana", 1000));
    std::fs::remove_file(&dir).unwrap();
}

#[test]
fn the_presets_images_are_prepared_ahead_once_per_version() {
    let fake = Fake::new("prepare");
    let engine = &fake.engine;
    // Nothing there: the light presets, one per image (« Tester un fichier suspect » runs
    // Linux's image), in their order; all of them when asked.
    let ids = |presets: Vec<&crate::Preset>| presets.iter().map(|p| p.id).collect::<Vec<_>>();
    assert_eq!(
        ids(engine.to_prepare(&[], false)),
        ["linux", "python", "node"]
    );
    assert_eq!(
        ids(engine.to_prepare(&[], true)),
        ["linux", "python", "node", "rust", "go", "agent", "browser"]
    );
    // Prepared: the pull's progress read from Podman's bars, its version kept for the presets
    // of its image.
    let linux = crate::spec::preset("linux").unwrap();
    let mut seen = Vec::new();
    engine
        .prepare(linux, &mut |done, total| seen.push((done, total)))
        .unwrap();
    assert_eq!(seen, [(0, 0), (1 << 20, 4 << 20), (4 << 20, 4 << 20)]);
    assert_eq!(
        fake.call("pull"),
        "pull|docker.io/library/debian:stable-slim"
    );
    assert_eq!(
        std::fs::read_to_string(fake.dir.join("data/prepared")).unwrap(),
        "linux 1\nsuspect 1\n"
    );
    let there = vec![linux.image.to_owned()];
    assert_eq!(ids(engine.to_prepare(&there, false)), ["python", "node"]);
    // Prepared, then removed by a prune: prepared again.
    assert_eq!(
        ids(engine.to_prepare(&[], false)),
        ["linux", "python", "node"]
    );
    // Podman's refusal of a pull is its own line.
    std::fs::write(fake.dir.join("fail-pull"), "Error: manifest unknown\n").unwrap();
    let python = crate::spec::preset("python").unwrap();
    assert_eq!(
        engine.prepare(python, &mut |_, _| {}),
        Err(Failure::Refused("manifest unknown".into()))
    );
}

#[test]
fn a_vm_gone_as_it_starts_is_said_with_its_last_words() {
    let fake = Fake::new("exited");
    let s = spec("casse");
    fake.lists(&s, "exited", 1);
    assert_eq!(
        fake.engine.wait_guest("casse"),
        Err(Failure::Exited(String::new()))
    );
}

#[test]
fn a_model_is_built_from_a_dockerfile_each_step_said_a_failure_in_plain_words() {
    use crate::build::{BuildError, BuildStep};
    let fake = Fake::new("build");
    let site = fake.dir.join("home/Projets/site");
    std::fs::write(
        site.join("Dockerfile"),
        "FROM debian:stable-slim\nRUN make\n",
    )
    .unwrap();
    let mut steps = Vec::new();
    let model = fake
        .engine
        .build_model(&site.join("Dockerfile"), "site", &mut |s| steps.push(s))
        .unwrap();
    assert_eq!(
        steps,
        [
            BuildStep {
                step: 1,
                total: 2,
                instruction: "FROM docker.io/library/debian:stable-slim".into()
            },
            BuildStep {
                step: 2,
                total: 2,
                instruction: "RUN make".into()
            },
        ]
    );
    assert_eq!(model.id, "site");
    assert_eq!(model.spec.image, "localhost/sherlockos-model/site:1");
    assert!(model.spec.run_image_command && !model.spec.throwaway);
    assert_eq!(fake.engine.models(), [model]);
    // Its steps run in microVMs where the engine makes them; the folder is the context.
    let call = fake.call("build|");
    assert!(call.contains("|--runtime=krun|"), "{call}");
    assert!(
        call.ends_with(&format!(
            "|-t|localhost/sherlockos-model/site:1|--|{}",
            site.display()
        )),
        "{call}"
    );

    // A step that fails: said with its instruction, code and last lines.
    std::fs::write(
        fake.dir.join("fail-build"),
        "STEP 1/2: FROM docker.io/library/debian:stable-slim\nSTEP 2/2: RUN make\nmake: *** Pas de règle\nError: building at STEP \"RUN make\": while running runtime: exit status 2\n",
    )
    .unwrap();
    let failed = fake
        .engine
        .build_model(&site.join("Dockerfile"), "site", &mut |_| {});
    assert_eq!(
        failed,
        Err(Failure::Build(BuildError::Step {
            step: 2,
            instruction: "RUN make".into(),
            code: Some(2),
            last: vec!["make: *** Pas de règle".into()],
        }))
    );
    // No file, or a Dockerfile in the home folder itself: nothing asked of Podman.
    fake.clear();
    assert_eq!(
        fake.engine
            .build_model(&site.join("absent"), "x", &mut |_| {}),
        Err(Failure::Build(BuildError::NoDockerfile))
    );
    std::fs::write(fake.dir.join("home/Dockerfile"), "FROM x\n").unwrap();
    assert_eq!(
        fake.engine
            .build_model(&fake.dir.join("home/Dockerfile"), "x", &mut |_| {}),
        Err(Failure::Folder(places::Refusal::Home))
    );
    assert!(fake.calls().is_empty(), "{:?}", fake.calls());
}

#[test]
fn a_folder_s_git_stays_read_only_and_no_link_is_followed_at_a_start() {
    let fake = Fake::new("git-links");
    let site = fake.dir.join("home/Projets/site");
    std::fs::create_dir_all(site.join(".git/hooks")).unwrap();
    let mut s = spec("bac-1");
    s.folder = Some(Folder {
        host: site.clone(),
        writable: true,
        git_read_only: true,
    });
    // Its `.git` mounted read only over the writable folder, the VM's mounts kept as made.
    let args = engine::create_args(
        &s,
        Isolation::MicroVm,
        KEY,
        Path::new("/g"),
        None,
        &[],
        true,
    );
    let line = args.join(" ");
    let folder = format!("-v {}:/projet:rw", site.display());
    let git = format!("-v {}/.git:/projet/.git:ro", site.display());
    assert!(line.contains(&folder) && line.contains(&git), "{line}");
    assert!(
        line.find(&folder) < line.find(&git),
        "the folder, then its .git over it"
    );
    assert!(line.contains("--env SHERLOCKOS_SANDBOX_FIXED_MOUNTS=1"));
    // The Lab's own folders are left as they are: `.git` writable, mounts free.
    let mut lab = s.clone();
    lab.folder.as_mut().unwrap().git_read_only = false;
    let line = engine::create_args(
        &lab,
        Isolation::MicroVm,
        KEY,
        Path::new("/g"),
        None,
        &[],
        true,
    )
    .join(" ");
    assert!(!line.contains("/projet/.git") && !line.contains("FIXED_MOUNTS"));
    // The spec as Podman keeps it in its label says it too; an older label reads as before.
    let label: Spec = serde_json::from_str(&serde_json::to_string(&s).unwrap()).unwrap();
    assert_eq!(label, s);
    assert!(
        !serde_json::to_string(&lab)
            .unwrap()
            .contains("git_read_only")
    );

    // The folder swapped for a link since it was given: the start is refused, never asked of
    // Podman.
    let port = guest();
    fake.lists(&s, "exited", port);
    std::fs::rename(&site, fake.dir.join("home/Projets/ailleurs")).unwrap();
    std::fs::create_dir_all(fake.dir.join("home/.ssh")).unwrap();
    std::os::unix::fs::symlink(fake.dir.join("home/.ssh"), &site).unwrap();
    assert_eq!(
        fake.engine.start("bac-1"),
        Err(Failure::Folder(places::Refusal::Link(site.clone())))
    );
    assert!(
        fake.calls().iter().all(|c| !c.starts_with("start")),
        "{:?}",
        fake.calls()
    );
    // A `.git` turned into a link: refused as well.
    std::fs::remove_file(&site).unwrap();
    std::fs::rename(fake.dir.join("home/Projets/ailleurs"), &site).unwrap();
    std::fs::remove_dir_all(site.join(".git")).unwrap();
    std::os::unix::fs::symlink(fake.dir.join("home/.ssh"), site.join(".git")).unwrap();
    assert_eq!(
        fake.engine.start("bac-1"),
        Err(Failure::Folder(places::Refusal::Link(site.join(".git"))))
    );
    assert!(
        fake.calls().iter().all(|c| !c.starts_with("start")),
        "{:?}",
        fake.calls()
    );
}

#[test]
fn a_probe_vm_proves_krun_before_it_is_trusted() {
    let fake = Fake::new("probe");
    let mut engine = fake.engine.clone();
    engine.probe_vm = true;
    std::fs::create_dir_all(fake.dir.join("lib")).unwrap();
    std::fs::write(fake.dir.join("lib/libkrun.so.1.19.8"), "1.19.8").unwrap();
    std::fs::write(fake.dir.join("lib/libkrunfw.so.6.0.0"), "6.0.0").unwrap();
    // libkrun beside libkrunfw 6 (lot L-40): the VM never finds its kernel.
    std::fs::write(
        fake.dir.join("fail-run"),
        "Error: krun: failed to load libkrunfw.so.5: cannot open shared object file\n",
    )
    .unwrap();
    assert_eq!(
        engine.readiness(),
        Readiness::Ready(Isolation::MicroVm),
        "not probed yet"
    );
    assert_eq!(
        engine.checked_readiness(),
        Readiness::Ready(Isolation::Container(Fallback::KrunFailed))
    );
    let runs = |fake: &Fake| {
        fake.calls()
            .iter()
            .filter(|c| c.starts_with("run|"))
            .count()
    };
    assert_eq!(runs(&fake), 1);
    let line = fake
        .calls()
        .into_iter()
        .find(|c| c.starts_with("run|"))
        .unwrap();
    assert!(line.contains("|--runtime|krun|"), "{line}");
    assert!(
        line.contains(&format!(
            "|--rootfs|{}|agent",
            fake.dir.join("data/probe-root").display()
        )),
        "{line}"
    );
    assert!(
        fake.calls()
            .iter()
            .any(|c| c.starts_with("rm|--force|-t|0|sbx-probe-")),
        "the probe is removed"
    );
    assert!(matches!(
        crate::probe::last_failure(),
        Some(ProbeFailure::Kernel(_))
    ));
    sherlock_ui::i18n::set_thread_language(Some(sherlock_ui::i18n::Language::French));
    let advice = crate::text::fallback_advice(Fallback::KrunFailed).unwrap();
    assert!(
        advice.contains("libkrunfw ne va pas avec libkrun"),
        "{advice}"
    );
    assert!(crate::text::fallback(Fallback::KrunFailed).starts_with("Isolation réduite."));
    sherlock_ui::i18n::set_thread_language(None);

    // Kept: no second VM while nothing changed, and a creation is a container of crun.
    assert_eq!(
        engine.checked_readiness(),
        Readiness::Ready(Isolation::Container(Fallback::KrunFailed))
    );
    assert_eq!(runs(&fake), 1);
    assert_eq!(
        engine.isolation(),
        Isolation::Container(Fallback::KrunFailed)
    );

    // An update brings the pair that goes together: probed again, and it answers.
    std::fs::remove_file(fake.dir.join("lib/libkrunfw.so.6.0.0")).unwrap();
    std::fs::write(fake.dir.join("lib/libkrunfw.so.5.6.4"), "5.6.4").unwrap();
    std::fs::remove_file(fake.dir.join("fail-run")).unwrap();
    let verdict = Verdict {
        fingerprint: engine.fingerprint(),
        failure: None,
    };
    assert_eq!(
        engine.verdict(),
        None,
        "the old verdict is not about this pair"
    );
    std::fs::write(fake.dir.join("data/probe"), verdict.write()).unwrap();
    assert_eq!(
        engine.checked_readiness(),
        Readiness::Ready(Isolation::MicroVm)
    );
    assert_eq!(runs(&fake), 1, "the verdict kept is trusted");
    assert_eq!(crate::probe::last_failure(), None);

    // Asked again: a VM that stops without a word.
    assert_eq!(engine.probe(true), Err(ProbeFailure::Exited(String::new())));
    assert_eq!(runs(&fake), 2);
    assert_eq!(
        Isolation::from_label("container-krunfailed"),
        Isolation::Container(Fallback::KrunFailed)
    );
}

#[test]
fn a_probe_s_verdict_is_read_back() {
    for failure in [
        None,
        Some(ProbeFailure::Kernel("libkrunfw.so.5 manquant".into())),
        Some(ProbeFailure::Silent),
        Some(ProbeFailure::Exited("panic\tà l'init".into())),
        Some(ProbeFailure::Refused(String::new())),
    ] {
        let verdict = Verdict {
            fingerprint: "/usr/bin/krun=/usr/bin/krun:1:2 kernel=7.3.6".into(),
            failure,
        };
        let read = Verdict::parse(&verdict.write()).unwrap();
        assert_eq!(read.fingerprint, verdict.fingerprint);
        // A tab inside is a space once kept.
        assert_eq!(
            read.failure.as_ref().map(ProbeFailure::detail),
            verdict
                .failure
                .as_ref()
                .map(|f| f.detail().replace('\t', " "))
                .as_deref()
        );
    }
    assert_eq!(Verdict::parse("fingerprint x\nfailed bogus\tx\n"), None);
    assert!(matches!(
        ProbeFailure::from_message("Error: could not load libkrunfw"),
        ProbeFailure::Kernel(_)
    ));
    assert!(matches!(
        ProbeFailure::from_message("Error: OCI runtime error"),
        ProbeFailure::Refused(_)
    ));
}

#[test]
fn a_failed_start_is_said_from_the_vm_s_own_words_and_kept() {
    let fake = Fake::new("failed-start");
    let engine = &fake.engine;
    sherlock_ui::i18n::set_thread_language(Some(sherlock_ui::i18n::Language::French));
    // The VM's words are on Podman's standard error: libkrun without its kernel.
    let line = engine::telling_line(
        "\nstarting\nError: krun: could not load libkrunfw.so.5: No such file\nbye\n",
    );
    assert_eq!(
        line,
        "Error: krun: could not load libkrunfw.so.5: No such file"
    );
    let said = crate::text::failure(&Failure::Exited(line), "ana");
    assert!(said.contains("Le noyau des microVM (libkrunfw)"), "{said}");
    assert!(said.contains("libkrunfw.so.5: No such file"), "{said}");
    assert!(!said.contains("/bin/sh"), "{said}");
    let said = crate::text::failure(&Failure::Exited(String::new()), "ana");
    assert!(
        said.contains("status --again") && !said.contains("/bin/sh"),
        "{said}"
    );
    let said = crate::text::failure(
        &Failure::Guest("the image's command: No such file or directory".into()),
        "ana",
    );
    assert!(said.contains("commande de démarrage"), "{said}");
    assert_eq!(
        engine::telling_line("bonjour\n  \nau revoir\n"),
        "au revoir"
    );
    assert_eq!(engine::telling_line(""), "");

    // Kept for the card until a start succeeds or the sandbox goes.
    fake.lists(&spec("essai"), "exited", 7070);
    std::fs::write(
        fake.dir.join("fail-start"),
        "Error: unable to start container\n",
    )
    .unwrap();
    assert!(engine.start("essai").is_err());
    let listed = engine.get("essai").unwrap();
    let failed = listed.failed.unwrap();
    assert!(failed.starts_with("Podman a refusé."), "{failed}");
    engine.remove("essai").unwrap();
    assert_eq!(engine.get("essai").unwrap().failed, None);

    // « Figer » and « Reprendre » on a stopped sandbox: said in French, Podman not asked.
    fake.clear();
    let said = crate::text::failure(&engine.freeze("essai").unwrap_err(), "ana");
    assert_eq!(
        said,
        "Ce bac à sable n'est pas en marche. Démarre-le d'abord."
    );
    let said = crate::text::failure(&engine.thaw("essai").unwrap_err(), "ana");
    assert!(said.starts_with("Ce bac à sable n'est pas figé"), "{said}");
    assert!(
        !fake
            .calls()
            .iter()
            .any(|c| c.starts_with("pause") || c.starts_with("unpause"))
    );
    sherlock_ui::i18n::set_thread_language(None);
}
