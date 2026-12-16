//! How long a sandbox takes to be usable (lot L-21, `docs/sandboxes.md`, « How long it
//! takes »), measured on a real microVM where the machine has one: the CI's job `sandbox-vm`
//! runs it with `SHERLOCKOS_SANDBOX_VM=1`, as `tests/microvm.rs`. Elsewhere it says it is
//! skipped.
//!
//! For each preset of `SHERLOCKOS_SANDBOX_BENCH` (ids separated by commas; `linux` by
//! default): its image removed first when `SHERLOCKOS_SANDBOX_BENCH_COLD=1`, then a sandbox
//! made from it (each step's time), a command run in it, stopped, started again (the warm
//! start), a command again, removed. A line per preset, then the budgets checked.

use std::time::{Duration, Instant};

use sandbox_engine::spec::{self, Spec};
use sandbox_engine::{Engine, Isolation, Readiness, Request, Status};

/// The budgets, from lot L-21's measures (`docs/sandboxes.md`, « How long it takes »): on the
/// workstation, a warm start took 0.45 to 0.65 s, a creation from a local image 0.55 to 0.8 s,
/// a stop 0.3 to 0.5 s. A shared runner is slower and noisier: about four times that. Each
/// budget still fails on what L-21 removed: a stop that waited 3 s for a `SIGTERM` the VM
/// ignores, a poll of Podman every 200 ms before the guest was tried.
///
/// A sandbox started again, from the click to its first command answered.
const WARM_BUDGET: Duration = Duration::from_millis(2500);
/// A sandbox made from an image already there, from the click to its first command answered.
const LOCAL_BUDGET: Duration = Duration::from_millis(4000);
/// A persistent sandbox stopped.
const STOP_BUDGET: Duration = Duration::from_millis(2000);

fn answered(engine: &Engine, name: &str) -> Duration {
    let since = Instant::now();
    let output = engine
        .run(
            name,
            &Request {
                argv: vec!["/bin/sh".into(), "-c".into(), "true".into()],
                ..Request::default()
            },
            b"",
            1024,
            Duration::from_secs(30),
        )
        .unwrap_or_else(|e| panic!("{name}: {e:?}"));
    assert_eq!(output.status.map(Status::code), Some(0));
    since.elapsed()
}

fn ms(duration: Duration) -> u128 {
    duration.as_millis()
}

#[test]
fn a_sandbox_starts_within_its_budget() {
    if std::env::var_os("SHERLOCKOS_SANDBOX_VM").is_none() {
        eprintln!("skipped: SHERLOCKOS_SANDBOX_VM is not set (no Podman and KVM asked for)");
        return;
    }
    let engine = Engine::system();
    assert_eq!(engine.readiness(), Readiness::Ready(Isolation::MicroVm));
    let cold = std::env::var_os("SHERLOCKOS_SANDBOX_BENCH_COLD").is_some_and(|v| v == "1");
    let presets = std::env::var("SHERLOCKOS_SANDBOX_BENCH").unwrap_or_else(|_| "linux".into());
    let mut over = Vec::new();
    for id in presets.split(',').map(str::trim).filter(|i| !i.is_empty()) {
        let preset = spec::preset(id).unwrap_or_else(|| panic!("no preset {id}"));
        let name = format!("bench-{id}");
        let _ = engine.remove(&name);
        if cold {
            let _ = engine
                .podman
                .run(&["rmi", "-f", preset.image], Duration::from_secs(120));
        }
        let mut spec: Spec = preset.spec(&name);
        spec.throwaway = false;
        let since = Instant::now();
        let mut steps = Vec::new();
        engine
            .create(&spec, &mut |step| {
                steps.push((format!("{step:?}"), since.elapsed()))
            })
            .unwrap_or_else(|e| panic!("{id}: {e:?}"));
        let made = since.elapsed();
        let first = answered(&engine, &name);

        let since = Instant::now();
        engine.stop(&name).unwrap();
        let stopped = since.elapsed();
        let since = Instant::now();
        engine.start(&name).unwrap();
        let started = since.elapsed();
        let warm = started + answered(&engine, &name);
        engine.remove(&name).unwrap();

        // A download's steps in one: when it began, when it ended.
        let mut shown: Vec<String> = Vec::new();
        for (step, at) in &steps {
            let word = step.split_whitespace().next().unwrap_or("");
            match shown.last_mut() {
                Some(last) if word == "Pulling" && last.starts_with("Pulling") => {
                    *last = format!("Pulling until {} ms", ms(*at));
                }
                _ => shown.push(format!("{word} at {} ms", ms(*at))),
            }
        }
        let steps = shown;
        eprintln!(
            "{id}: {} ({}), made in {} ms, first command {} ms; stopped in {} ms; \
             warm start {} ms",
            preset.image,
            steps.join(", "),
            ms(made),
            ms(first),
            ms(stopped),
            ms(warm),
        );
        if stopped > STOP_BUDGET {
            over.push(format!("{id}: stopped in {} ms", ms(stopped)));
        }
        if warm > WARM_BUDGET {
            over.push(format!("{id}: a warm start took {} ms", ms(warm)));
        }
        let pulled = steps.iter().any(|s| s.starts_with("Pulling"));
        if !pulled && made > LOCAL_BUDGET {
            over.push(format!("{id}: made from a local image in {} ms", ms(made)));
        }
    }
    assert!(over.is_empty(), "over budget: {over:?}");
}
