//! `sherlockos-sandbox`: the sandboxes from a terminal (ADR 0069, `docs/sandboxes.md`). The
//! Lab and Sherlock drive the same engine; a sandbox made here is in the Lab's list.

use std::io::{self, IsTerminal, Read, Write};
use std::path::PathBuf;
use std::process::ExitCode;
use std::thread;
use std::time::Duration;

use sandbox_engine::engine::{self, Readiness};
use sandbox_engine::spec::{self, Folder, Network, Owner, Spec};
use sandbox_engine::{Engine, Event, Failure, Request, Status, Step, text};
use sherlock_ui::t;

fn main() -> ExitCode {
    sherlock_ui::i18n::init();
    let args: Vec<String> = std::env::args().skip(1).collect();
    let engine = Engine::system();
    match command(&engine, &args) {
        Ok(code) => code,
        Err(Said::Failure(failure)) => {
            err(&text::failure(&failure, &engine.user));
            ExitCode::from(1)
        }
        Err(Said::Usage) => {
            err(&t!("sandbox-usage"));
            ExitCode::from(2)
        }
    }
}

enum Said {
    Failure(Failure),
    Usage,
}

impl From<Failure> for Said {
    fn from(failure: Failure) -> Self {
        Self::Failure(failure)
    }
}

fn out(line: &str) {
    let _ = writeln!(io::stdout().lock(), "{line}");
}

fn err(line: &str) {
    let _ = writeln!(io::stderr().lock(), "{line}");
}

fn command(engine: &Engine, args: &[String]) -> Result<ExitCode, Said> {
    let (verb, rest) = args.split_first().ok_or(Said::Usage)?;
    let name = || rest.first().map(String::as_str).ok_or(Said::Usage);
    match verb.as_str() {
        "status" => {
            // A probe VM proves krun (lot L-41), kept until an update; `--again` probes anew.
            let probed = matches!(
                engine.readiness(),
                Readiness::Ready(
                    sandbox_engine::Isolation::MicroVm
                        | sandbox_engine::Isolation::Container(
                            sandbox_engine::Fallback::KrunFailed
                        )
                )
            );
            if probed && engine.probe_vm && rest.iter().any(|a| a == "--again") {
                let _ = engine.probe(true);
            }
            let readiness = engine.checked_readiness();
            out(&text::readiness(readiness, &engine.user));
            if let Readiness::Ready(sandbox_engine::Isolation::Container(fallback)) = readiness
                && let Some(advice) = text::fallback_advice(fallback)
            {
                out(&advice);
            }
            return Ok(match readiness {
                Readiness::Ready(_) => ExitCode::SUCCESS,
                _ => ExitCode::from(1),
            });
        }
        "ls" | "list" => list(engine)?,
        "presets" => {
            for preset in &spec::PRESETS {
                let (title, line) = text::preset(preset.id);
                out(&format!("{:<10} {title}. {line}", preset.id));
            }
        }
        "create" => create(engine, rest)?,
        "prepare" => prepare(engine, rest)?,
        "run" => return run(engine, name()?, after_dashes(rest)?, false, None),
        "shell" => {
            let argv = after_dashes(rest).unwrap_or_default();
            return run(engine, name()?, argv, true, None);
        }
        "open" => {
            let file = PathBuf::from(rest.first().ok_or(Said::Usage)?);
            return quick(engine, "suspect", Some(&file));
        }
        "quick" => return quick(engine, name()?, None),
        "start" => {
            engine.start(name()?)?;
            out(&t!("sandbox-started", name = name()?));
        }
        "stop" => {
            let throwaway = engine.get(name()?)?.spec.throwaway;
            engine.stop(name()?)?;
            match throwaway {
                true => out(&t!("sandbox-thrown", name = name()?)),
                false => out(&t!("sandbox-stopped", name = name()?)),
            }
        }
        "freeze" => {
            engine.freeze(name()?)?;
            out(&t!("sandbox-frozen", name = name()?));
        }
        "thaw" => {
            engine.thaw(name()?)?;
            out(&t!("sandbox-thawed", name = name()?));
        }
        "rm" => {
            engine.get(name()?)?;
            engine.remove(name()?)?;
            out(&t!("sandbox-thrown", name = name()?));
        }
        "snapshot" => {
            let note = rest.get(1..).map(|n| n.join(" ")).unwrap_or_default();
            let snapshot = engine.snapshot(name()?, &note)?;
            out(&t!("sandbox-snapshot-taken", tag = snapshot.tag));
        }
        "snapshots" => {
            let snapshots = engine.snapshots(name()?)?;
            if snapshots.is_empty() {
                out(&t!("sandbox-no-snapshot"));
            }
            for s in snapshots {
                out(&format!("{:<14} {:>10}  {}", s.tag, size(s.size), s.note));
            }
        }
        "restore" => {
            let tag = rest.get(1).ok_or(Said::Usage)?;
            engine.restore(name()?, tag)?;
            out(&t!("sandbox-restored", name = name()?, tag = tag.as_str()));
        }
        "clone" => {
            let new_name = rest.get(1).ok_or(Said::Usage)?;
            let made = engine.clone_to(name()?, new_name, rest.get(2).map(String::as_str))?;
            made_said(&made);
        }
        "export" => {
            let file = rest.get(1).ok_or(Said::Usage)?;
            engine.export(name()?, &PathBuf::from(file))?;
            out(&t!(
                "sandbox-exported",
                name = name()?,
                file = file.as_str()
            ));
        }
        "import" => {
            let made = engine.import(&PathBuf::from(name()?))?;
            made_said(&made);
        }
        "copy" => {
            let file = rest.get(1).ok_or(Said::Usage)?;
            let inside = engine.copy_in(name()?, &PathBuf::from(file))?;
            out(&t!("sandbox-copied", path = inside));
        }
        "ports" => {
            let sandbox = engine.get(name()?)?;
            let ports: Vec<_> = sandbox
                .ports
                .iter()
                .filter(|(inside, _)| *inside != sandbox_engine::engine::GUEST_PORT)
                .collect();
            if ports.is_empty() {
                out(&t!("sandbox-no-port"));
            }
            for (inside, host) in ports {
                out(&format!("{inside} → http://127.0.0.1:{host}"));
            }
        }
        _ => return Err(Said::Usage),
    }
    Ok(ExitCode::SUCCESS)
}

fn list(engine: &Engine) -> Result<(), Said> {
    let sandboxes = engine.list(true)?;
    for name in engine.enforce_disks(&sandboxes) {
        err(&t!("sandbox-disk-full", name = name));
    }
    let _ = engine.collect(&sandboxes);
    if sandboxes.is_empty() {
        out(&t!("sandbox-none"));
        return Ok(());
    }
    out(&format!(
        "{:<20} {:<10} {:<11} {:<26} {}",
        t!("sandbox-column-name"),
        t!("sandbox-column-state"),
        t!("sandbox-column-isolation"),
        t!("sandbox-column-network"),
        t!("sandbox-column-image"),
    ));
    for s in &sandboxes {
        out(&format!(
            "{:<20} {:<10} {:<11} {:<26} {}",
            s.spec.name,
            text::state(s.state),
            text::isolation(s.isolation),
            text::network(&s.spec.network),
            s.spec.image,
        ));
    }
    Ok(())
}

fn create(engine: &Engine, rest: &[String]) -> Result<(), Said> {
    let (name, options) = rest.split_first().ok_or(Said::Usage)?;
    let mut spec = Spec::new(name, spec::PRESETS[0].image);
    let mut file = None;
    let mut options = options.iter();
    let value = |options: &mut std::slice::Iter<String>| options.next().cloned().ok_or(Said::Usage);
    while let Some(option) = options.next() {
        match option.as_str() {
            "--preset" => {
                let id = value(&mut options)?;
                let preset = spec::preset(&id).ok_or(Said::Usage)?;
                spec = preset.spec(name);
            }
            "--image" => spec.image = value(&mut options)?,
            "--cpus" => spec.cpus = number(&value(&mut options)?)?,
            "--memory" => spec.memory_mib = number(&value(&mut options)?)?,
            "--disk" => spec.disk_gib = number(&value(&mut options)?)?,
            "--network" => spec.network = network(&value(&mut options)?),
            "--folder" => {
                let given = value(&mut options)?;
                let (path, writable) = match given.strip_suffix(":rw") {
                    Some(path) => (path.to_owned(), true),
                    None => (given.trim_end_matches(":ro").to_owned(), false),
                };
                spec.folder = Some(Folder {
                    host: PathBuf::from(path),
                    writable,
                    git_read_only: false,
                });
            }
            "--port" => spec.ports.push(number(&value(&mut options)?)?),
            "--persistent" => spec.throwaway = false,
            "--throwaway" => spec.throwaway = true,
            "--image-command" => spec.run_image_command = true,
            "--file" => file = Some(PathBuf::from(value(&mut options)?)),
            _ => return Err(Said::Usage),
        }
    }
    spec.owner = Owner::Cli;
    let made = engine.create(&spec, &mut steps())?;
    if let Some(file) = file {
        let inside = engine.copy_in(&made.spec.name, &file)?;
        out(&t!("sandbox-copied", path = inside));
    }
    made_said(&made);
    Ok(())
}

/// `quick <preset>`, the « Bac à sable » entry of the launcher and its actions, and `open
/// <file>`, « Ouvrir dans un bac à sable » of Evidence (lot L-19): a throwaway sandbox of the
/// preset under a free name, the file copied to `/suspect` and the shell there, the browser's
/// page opened; once the shell ends, the sandbox is thrown away with all it held.
fn quick(engine: &Engine, id: &str, file: Option<&std::path::Path>) -> Result<ExitCode, Said> {
    let preset = spec::preset(id).ok_or(Said::Usage)?;
    let taken: Vec<String> = engine
        .list(false)?
        .iter()
        .map(|s| s.name().to_owned())
        .collect();
    let mut name = preset.id.to_owned();
    let mut n = 2;
    while taken.contains(&name) {
        name = format!("{}-{n}", preset.id);
        n += 1;
    }
    let mut spec = preset.spec(&name);
    spec.owner = Owner::Cli;
    spec.throwaway = true;
    // The terminal closed, the shell sees its input end and the sandbox is still thrown away
    // below: the hangup does not end this process first.
    // SAFETY: SIG_IGN for SIGHUP, set before any thread of this command starts.
    unsafe {
        libc::signal(libc::SIGHUP, libc::SIG_IGN);
    }
    let made = engine.create(&spec, &mut steps())?;
    made_said(&made);
    let mut cwd = None;
    let mut ready = Ok(());
    if let Some(file) = file {
        ready = engine.copy_in(&name, file).map(|inside| {
            out(&t!("sandbox-copied", path = inside));
            out(&t!("sandbox-open-hint"));
            cwd = Some(spec::SUSPECT_INSIDE);
        });
    }
    if preset.run_image_command {
        for (_, host) in made.ports.iter().filter(|(p, _)| *p != engine::GUEST_PORT) {
            browse(*host);
        }
    }
    let code = match ready {
        Ok(()) => {
            if file.is_none() {
                out(&t!("sandbox-quick-hint"));
            }
            run(engine, &name, Vec::new(), true, cwd)
        }
        Err(failure) => Err(failure.into()),
    };
    let _ = engine.stop(&name);
    out(&t!("sandbox-thrown", name = name.as_str()));
    code
}

/// A sandbox's page in the browser, on the host's loopback.
fn browse(port: u16) {
    let _ = std::process::Command::new("xdg-open")
        .arg(format!("http://127.0.0.1:{port}/"))
        .stdin(std::process::Stdio::null())
        .stdout(std::process::Stdio::null())
        .stderr(std::process::Stdio::null())
        .spawn()
        .map(|mut child| thread::spawn(move || child.wait()));
}

/// Says each step once, and a download's share every 10 %.
fn steps() -> impl FnMut(Step) {
    let mut last = String::new();
    move |step| {
        let shown = match step.percent() {
            Some(percent) => text::step(Step::Pulling {
                done: u64::from(percent / 10 * 10),
                total: 100,
            }),
            None => text::step(step),
        };
        if shown != last {
            out(&shown);
            last = shown;
        }
    }
}

/// `prepare [--all | <preset>…]`: the presets' images pulled ahead (lot L-21), the light ones
/// unless `--all` or presets are named.
fn prepare(engine: &Engine, rest: &[String]) -> Result<(), Said> {
    let images = engine.images()?;
    let chosen: Vec<&spec::Preset> = match rest {
        [] => engine.to_prepare(&images, false),
        [all] if all == "--all" => engine.to_prepare(&images, true),
        ids => ids
            .iter()
            .map(|id| spec::preset(id).ok_or(Said::Usage))
            .collect::<Result<_, _>>()?,
    };
    if chosen.is_empty() {
        out(&t!("sandbox-prepared-none"));
    }
    for preset in chosen {
        out(&t!("sandbox-preparing", preset = text::preset(preset.id).0));
        let mut said = steps();
        engine.prepare(preset, &mut |done, total| {
            said(Step::Pulling { done, total })
        })?;
    }
    Ok(())
}

fn made_said(made: &sandbox_engine::Sandbox) {
    out(&t!(
        "sandbox-made",
        name = made.spec.name.as_str(),
        isolation = text::isolation(made.isolation)
    ));
    if let sandbox_engine::Isolation::Container(fallback) = made.isolation {
        err(&text::fallback(fallback));
        if let Some(advice) = text::fallback_advice(fallback) {
            err(&advice);
        }
    }
    for (inside, host) in &made.ports {
        if *inside != engine::GUEST_PORT {
            out(&format!("{inside} → http://127.0.0.1:{host}"));
        }
    }
}

fn number<T: std::str::FromStr>(text: &str) -> Result<T, Said> {
    text.parse().map_err(|_| Said::Usage)
}

/// `cut` (or `none`), `open`, or the allow-list's domains.
fn network(text: &str) -> Network {
    match text {
        "cut" | "none" => Network::Cut,
        "open" => Network::Open,
        list => Network::Allow {
            domains: list
                .split(',')
                .map(str::trim)
                .filter(|d| !d.is_empty())
                .map(str::to_owned)
                .collect(),
        },
    }
}

fn after_dashes(rest: &[String]) -> Result<Vec<String>, Said> {
    match rest.iter().position(|a| a == "--") {
        Some(at) => Ok(rest[at + 1..].to_vec()),
        None if rest.len() > 1 => Ok(rest[1..].to_vec()),
        None => Err(Said::Usage),
    }
}

fn size(bytes: u64) -> String {
    let mib = bytes as f64 / (1024.0 * 1024.0);
    match mib >= 1024.0 {
        true => format!("{:.1} Gio", mib / 1024.0),
        false => format!("{mib:.0} Mio"),
    }
}

/// Runs a command in the sandbox, in a terminal when `tty` and this one is a terminal, and
/// gives back its code.
fn run(
    engine: &Engine,
    name: &str,
    argv: Vec<String>,
    tty: bool,
    cwd: Option<&str>,
) -> Result<ExitCode, Said> {
    let terminal = tty && io::stdin().is_terminal() && io::stdout().is_terminal();
    let request = Request {
        argv,
        cwd: cwd.map(str::to_owned),
        tty: terminal.then(window_size),
        ..Request::default()
    };
    let mut session = engine.session(name, &request)?;
    let raw = terminal.then(RawMode::enter).flatten();
    let mut input = session.input().map_err(|e| Failure::Guest(e.to_string()))?;
    thread::spawn(move || {
        let mut stdin = io::stdin().lock();
        let mut buffer = [0u8; 8192];
        loop {
            match stdin.read(&mut buffer) {
                Ok(0) => {
                    let _ = input.end();
                    break;
                }
                // The terminal is gone: its shell is hung up, as a closed window does.
                Err(_) => {
                    let _ = input.signal(libc::SIGHUP);
                    let _ = input.end();
                    break;
                }
                Ok(n) => {
                    if input.write(&buffer[..n]).is_err() {
                        break;
                    }
                }
            }
        }
    });
    if terminal {
        let mut resize = session.input().map_err(|e| Failure::Guest(e.to_string()))?;
        thread::spawn(move || {
            let mut last = window_size();
            loop {
                thread::sleep(Duration::from_millis(250));
                let now = window_size();
                if now != last {
                    last = now;
                    if resize.resize(now.0, now.1).is_err() {
                        break;
                    }
                }
            }
        });
    }
    let code = loop {
        match session.next_event() {
            Ok(Event::Stdout(data)) => {
                let mut stdout = io::stdout().lock();
                let _ = stdout.write_all(&data);
                let _ = stdout.flush();
            }
            Ok(Event::Stderr(data)) => {
                let _ = io::stderr().lock().write_all(&data);
            }
            Ok(Event::Exit(status)) => break status.code(),
            Ok(Event::Error(message)) => {
                drop(raw);
                return Err(Failure::Guest(message).into());
            }
            Ok(Event::Closed) | Err(_) => break Status::Signal(libc::SIGKILL).code(),
        }
    };
    drop(raw);
    Ok(ExitCode::from(
        u8::try_from(code.clamp(0, 255)).unwrap_or(255),
    ))
}

/// This terminal's columns and rows.
fn window_size() -> (u16, u16) {
    let mut size = libc::winsize {
        ws_row: 0,
        ws_col: 0,
        ws_xpixel: 0,
        ws_ypixel: 0,
    };
    // SAFETY: TIOCGWINSZ writes a winsize into the pointer given.
    let done = unsafe { libc::ioctl(libc::STDOUT_FILENO, libc::TIOCGWINSZ, &mut size) };
    match done == 0 && size.ws_col > 0 {
        true => (size.ws_col, size.ws_row.max(1)),
        false => (80, 24),
    }
}

/// The terminal in raw mode while the sandbox's shell has it, as it was after.
struct RawMode(libc::termios);

impl RawMode {
    fn enter() -> Option<Self> {
        // SAFETY: a termios is plain data; tcgetattr fills it.
        let mut saved: libc::termios = unsafe { std::mem::zeroed() };
        // SAFETY: tcgetattr writes into the termios given, for the standard input.
        if unsafe { libc::tcgetattr(libc::STDIN_FILENO, &mut saved) } != 0 {
            return None;
        }
        let mut raw = saved;
        // SAFETY: cfmakeraw changes the termios given; tcsetattr reads it.
        unsafe {
            libc::cfmakeraw(&mut raw);
            libc::tcsetattr(libc::STDIN_FILENO, libc::TCSANOW, &raw);
        }
        Some(Self(saved))
    }
}

impl Drop for RawMode {
    fn drop(&mut self) {
        // SAFETY: tcsetattr reads the termios saved at the start.
        unsafe {
            libc::tcsetattr(libc::STDIN_FILENO, libc::TCSANOW, &self.0);
        }
    }
}
