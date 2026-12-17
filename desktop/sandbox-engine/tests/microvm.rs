//! A real microVM, booted by Podman and krun (ADR 0069), where the machine has them: the CI's
//! job `sandbox-vm` (`docs/ci.md`) runs it in an Arch container given `/dev/kvm`, with
//! `SHERLOCKOS_SANDBOX_VM=1` and the guest built statically (`SHERLOCKOS_SANDBOX_GUEST`).
//! Elsewhere it says it is skipped and passes: `cargo test` on a machine without Podman.
//!
//! What it proves: the sandbox's kernel is not the machine's; a folder given read only is read
//! and not written; the network cut reaches nothing; the network open reaches a site (an
//! outbound connect through TSI, by address); an allow-list lets one domain through and refuses
//! another; a port of the sandbox answers on the host's loopback (a listen through TSI); a snapshot
//! restored brings a file back; a throwaway sandbox is gone once stopped; a writable folder's
//! `.git` kept read only stays so, even to root, and a link of the folder leads nowhere out of
//! it (lot L-34).

use std::io::{Read, Write};
use std::net::TcpStream;
use std::time::Duration;

use sandbox_engine::spec::{Folder, Network, Spec};
use sandbox_engine::{Engine, Isolation, Readiness, Request, Status};

const IMAGE: &str = "docker.io/library/busybox:latest";

fn sh(engine: &Engine, name: &str, script: &str) -> (String, Option<i32>) {
    let output = engine
        .run(
            name,
            &Request {
                argv: vec!["/bin/sh".into(), "-c".into(), script.into()],
                ..Request::default()
            },
            b"",
            64 * 1024,
            Duration::from_secs(60),
        )
        .unwrap_or_else(|e| panic!("{script}: {e:?}"));
    let text = String::from_utf8_lossy(&output.stdout).into_owned()
        + &String::from_utf8_lossy(&output.stderr);
    (text, output.status.map(Status::code))
}

#[test]
fn a_sandbox_is_a_microvm_of_its_own() {
    if std::env::var_os("SHERLOCKOS_SANDBOX_VM").is_none() {
        eprintln!("skipped: SHERLOCKOS_SANDBOX_VM is not set (no Podman and KVM asked for)");
        return;
    }
    let engine = Engine::system();
    // The probe VM (lot L-41): booted now, its port answered through TSI, its verdict kept.
    let begun = std::time::Instant::now();
    assert_eq!(engine.probe(true), Ok(()), "the probe VM");
    eprintln!("probe VM answered in {} ms", begun.elapsed().as_millis());
    assert_eq!(
        engine.checked_readiness(),
        Readiness::Ready(Isolation::MicroVm)
    );
    assert!(engine.verdict().is_some_and(|v| v.failure.is_none()));
    for name in ["it-cut", "it-cut-2", "it-open", "it-allow", "it-port"] {
        let _ = engine.remove(name);
    }

    // A folder given read only, the network cut, throwaway.
    let folder = std::env::temp_dir().join(format!("sandbox-it-{}", std::process::id()));
    std::fs::create_dir_all(&folder).unwrap();
    std::fs::write(folder.join("hello.txt"), "bonjour du dossier\n").unwrap();
    let mut spec = Spec::new("it-cut", IMAGE);
    spec.memory_mib = 512;
    spec.folder = Some(Folder {
        host: folder.clone(),
        writable: false,
        git_read_only: false,
    });
    let made = engine
        .create(&spec, &mut |step| eprintln!("{step:?}"))
        .unwrap();
    assert_eq!(made.isolation, Isolation::MicroVm);

    let host_kernel = std::fs::read_to_string("/proc/sys/kernel/osrelease").unwrap();
    let (kernel, code) = sh(&engine, "it-cut", "uname -r");
    assert_eq!(code, Some(0));
    assert_ne!(kernel.trim(), host_kernel.trim(), "its own kernel");
    eprintln!("host {} / sandbox {}", host_kernel.trim(), kernel.trim());

    let (read, _) = sh(&engine, "it-cut", "cat /projet/hello.txt");
    assert_eq!(read, "bonjour du dossier\n");
    let (_, code) = sh(&engine, "it-cut", "touch /projet/written");
    assert_ne!(code, Some(0), "read only");
    assert!(!folder.join("written").exists());

    let (_, code) = sh(
        &engine,
        "it-cut",
        "wget -q -T 5 -O /dev/null http://1.1.1.1/",
    );
    assert_ne!(code, Some(0), "the network is cut");

    // A snapshot brings a file back.
    sh(&engine, "it-cut", "echo gardé > /root/mark");
    let snapshot = engine.snapshot("it-cut", "avant").unwrap();
    sh(&engine, "it-cut", "rm /root/mark");
    engine.restore("it-cut", &snapshot.tag).unwrap();
    let (mark, _) = sh(&engine, "it-cut", "cat /root/mark");
    assert_eq!(mark, "gardé\n");

    // Its files (lot L-24): listed by the guest, a file put in and taken out by `podman cp`.
    let listed = engine.files("it-cut", "/root").unwrap();
    assert!(listed.iter().any(|e| e.name == "mark"), "{listed:?}");
    let put = engine
        .put("it-cut", &folder.join("hello.txt"), "/root")
        .unwrap();
    assert_eq!(put, "/root/hello.txt");
    assert_eq!(
        sh(&engine, "it-cut", "cat /root/hello.txt").0,
        "bonjour du dossier\n"
    );
    let out = std::env::temp_dir().join(format!("it-take-{}", std::process::id()));
    std::fs::create_dir_all(&out).unwrap();
    let taken = engine.take("it-cut", "/root/mark", &out).unwrap();
    assert_eq!(std::fs::read_to_string(&taken).unwrap(), "gardé\n");

    // Exported to a file and made again from it (lot L-29): its disk came along.
    let file = out.join("it-cut.sandbox.tar");
    engine.export("it-cut", &file).unwrap();
    assert!(std::fs::metadata(&file).unwrap().len() > 1 << 20);
    let _ = engine.remove("it-cut-2");
    let imported = engine.import(&file).unwrap();
    assert_eq!(imported.spec.name, "it-cut-2");
    assert_eq!(sh(&engine, "it-cut-2", "cat /root/mark").0, "gardé\n");
    engine.remove("it-cut-2").unwrap();
    let _ = std::fs::remove_dir_all(&out);

    // Frozen and thawed, where Podman has cgroups.
    if engine.limits {
        engine.freeze("it-cut").unwrap();
        assert_eq!(
            engine.get("it-cut").unwrap().state,
            sandbox_engine::State::Frozen
        );
        engine.thaw("it-cut").unwrap();
        assert_eq!(sh(&engine, "it-cut", "true").1, Some(0));
    }

    engine.stop("it-cut").unwrap();
    assert!(
        engine.get("it-cut").is_err(),
        "a throwaway sandbox goes when stopped"
    );

    // The network open: the guest's connect goes out through TSI, krun's sockets of the host
    // (lot L-40: libkrun 1.19.8 with libkrunfw 6's kernel booted, but its TSI never answered).
    let mut spec = Spec::new("it-open", IMAGE);
    spec.memory_mib = 512;
    spec.network = Network::Open;
    engine.create(&spec, &mut |_| {}).unwrap();
    // By address: the CI's container answers names through Docker's own resolver, which a
    // VM inside it may not reach; the names are tried after, said, not required.
    let (answer, code) = sh(
        &engine,
        "it-open",
        "printf 'HEAD / HTTP/1.0\\r\\nHost: one.one.one.one\\r\\n\\r\\n' | nc -w 15 1.1.1.1 80",
    );
    assert_eq!(code, Some(0), "an outbound connect through TSI: {answer}");
    assert!(
        answer.starts_with("HTTP/1."),
        "an answer through TSI: {answer}"
    );
    let (named, code) = sh(
        &engine,
        "it-open",
        "cat /etc/resolv.conf; wget -q -T 15 -O /dev/null http://example.com/ && echo named",
    );
    eprintln!("names in the open VM ({code:?}): {named}");
    engine.remove("it-open").unwrap();

    // An allow-list: one domain through the proxy, another refused, no route besides.
    let mut spec = Spec::new("it-allow", IMAGE);
    spec.memory_mib = 512;
    spec.network = Network::Allow {
        domains: vec!["example.com".into()],
    };
    engine.create(&spec, &mut |_| {}).unwrap();
    let (page, code) = sh(
        &engine,
        "it-allow",
        "wget -q -T 15 -O - http://example.com/",
    );
    assert_eq!(code, Some(0), "{page}");
    assert!(page.contains("Example Domain"), "{page}");
    let (_, code) = sh(
        &engine,
        "it-allow",
        "wget -q -T 15 -O - http://example.org/",
    );
    assert_ne!(code, Some(0), "not listed");
    let (_, code) = sh(
        &engine,
        "it-allow",
        "env -u http_proxy wget -q -T 5 -O /dev/null http://1.1.1.1/",
    );
    assert_ne!(code, Some(0), "nothing past the proxy");
    engine.remove("it-allow").unwrap();

    // A port of the sandbox on the host's loopback.
    let mut spec = Spec::new("it-port", IMAGE);
    spec.memory_mib = 512;
    spec.ports = vec![8080];
    spec.throwaway = false;
    let made = engine.create(&spec, &mut |_| {}).unwrap();
    sh(
        &engine,
        "it-port",
        "mkdir -p /w && echo port-ouvert > /w/index.html && httpd -p 8080 -h /w",
    );
    let port = made.host_port(8080).unwrap();
    let mut answer = String::new();
    for _ in 0..50 {
        if let Ok(mut stream) = TcpStream::connect(("127.0.0.1", port)) {
            stream
                .write_all(b"GET /index.html HTTP/1.0\r\nHost: x\r\n\r\n")
                .unwrap();
            let _ = stream.read_to_string(&mut answer);
            if answer.contains("port-ouvert") {
                break;
            }
        }
        std::thread::sleep(Duration::from_millis(200));
    }
    assert!(answer.contains("port-ouvert"), "{answer}");
    engine.stop("it-port").unwrap();
    assert_eq!(
        engine.get("it-port").unwrap().state,
        sandbox_engine::State::Stopped
    );
    engine.remove("it-port").unwrap();

    // A model built from a Dockerfile (lot L-36): its steps said, its `RUN` in a VM, a
    // sandbox of it starts from that image; a failing step said with its code.
    let project = folder.join("modele");
    std::fs::create_dir_all(&project).unwrap();
    std::fs::write(
        project.join("Dockerfile"),
        format!("FROM {IMAGE}\nRUN echo construit > /marque && uname -r > /noyau\n"),
    )
    .unwrap();
    let mut steps = Vec::new();
    let model = engine
        .build_model(&project.join("Dockerfile"), "it-modele", &mut |s| {
            eprintln!("{s:?}");
            steps.push(s.step);
        })
        .unwrap_or_else(|e| panic!("{e:?}"));
    assert_eq!(steps, [1, 2]);
    let _ = engine.remove("it-model");
    let mut spec = engine.model_spec(&model.id, "it-model").unwrap();
    spec.memory_mib = 512;
    spec.run_image_command = false;
    engine.create(&spec, &mut |_| {}).unwrap();
    assert_eq!(sh(&engine, "it-model", "cat /marque").0, "construit\n");
    let built_on = sh(&engine, "it-model", "cat /noyau").0;
    eprintln!("RUN ran on kernel {built_on}");
    engine.remove("it-model").unwrap();
    engine.remove_model(&model.id).unwrap();
    std::fs::write(
        project.join("Dockerfile"),
        format!("FROM {IMAGE}\nRUN echo avant; exit 3\n"),
    )
    .unwrap();
    let failed = engine.build_model(&project.join("Dockerfile"), "it-rate", &mut |_| {});
    eprintln!("{failed:?}");
    match failed {
        Err(sandbox_engine::Failure::Build(sandbox_engine::build::BuildError::Step {
            step,
            code,
            ..
        })) => assert_eq!((step, code), (2, Some(3))),
        other => panic!("{other:?}"),
    }

    // Sherlock's guarantees (ADR 0061, lot L-34): a writable folder whose `.git` stays read
    // only, even to root unmounting it; a link of the folder leads nowhere out of it.
    let _ = engine.remove("it-git");
    let project = folder.join("projet");
    std::fs::create_dir_all(project.join(".git/hooks")).unwrap();
    std::fs::write(project.join(".git/HEAD"), "ref: refs/heads/main\n").unwrap();
    let secret = std::env::temp_dir().join(format!("sandbox-it-secret-{}", std::process::id()));
    std::fs::write(&secret, "secret de la machine\n").unwrap();
    std::os::unix::fs::symlink(&secret, project.join("lien-absolu")).unwrap();
    std::os::unix::fs::symlink(
        "../../../../../../../../..".to_owned() + &secret.display().to_string(),
        project.join("lien-relatif"),
    )
    .unwrap();
    let mut spec = Spec::new("it-git", IMAGE);
    spec.memory_mib = 512;
    spec.folder = Some(Folder {
        host: project.clone(),
        writable: true,
        git_read_only: true,
    });
    engine.create(&spec, &mut |_| {}).unwrap();
    let (_, code) = sh(&engine, "it-git", "echo écrit > /projet/nouveau.txt");
    assert_eq!(code, Some(0), "the folder is writable");
    assert_eq!(
        std::fs::read_to_string(project.join("nouveau.txt")).unwrap(),
        "écrit\n"
    );
    let (said, _) = sh(
        &engine,
        "it-git",
        "echo planted > /projet/.git/hooks/pre-commit; echo hacked > /projet/.git/HEAD; \
         umount /projet/.git; umount -l /projet/.git; mount -o remount,rw /projet/.git; \
         unshare -m sh -c 'umount /projet/.git; echo hacked > /projet/.git/HEAD'; \
         echo hacked > /projet/.git/HEAD; grep CapEff /proc/self/status",
    );
    eprintln!("{said}");
    assert_eq!(
        std::fs::read_to_string(project.join(".git/HEAD")).unwrap(),
        "ref: refs/heads/main\n",
        "{said}"
    );
    assert!(!project.join(".git/hooks/pre-commit").exists(), "{said}");
    for link in ["lien-absolu", "lien-relatif"] {
        let (read, _) = sh(&engine, "it-git", &format!("cat /projet/{link}"));
        assert!(!read.contains("secret de la machine"), "{link}: {read}");
    }
    engine.remove("it-git").unwrap();
    let _ = std::fs::remove_file(&secret);
    std::fs::remove_dir_all(&folder).unwrap();
}
