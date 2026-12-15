//! The keyring's prompter on a private session bus (its own `dbus-daemon`, nothing of the
//! user's session), called as gcr's programs call it (lot UX-04): a fake keyring that begins,
//! asks and stops, with its own side of the secret exchange; and, where it is installed, the
//! real `pinentry-gnome3`, which speaks gcr's own side: the passphrase typed on the sheet must
//! come out of it as typed.

// In a test module: the helpers may unwrap like the tests (clippy.toml).
#[cfg(test)]
mod tests {
    use std::collections::HashMap;
    use std::io::{BufRead, BufReader, Write as _};
    use std::process::{Child, Command, Stdio};
    use std::sync::mpsc::{Receiver, Sender, channel};
    use std::time::Duration;

    use futures::StreamExt;
    use futures::channel::mpsc::UnboundedReceiver;
    use system_services::agent::{Asked, Event};
    use system_services::prompter;
    use system_services::secret::Secret;
    use system_services::secret_exchange::Exchange;
    use zbus::zvariant::{ObjectPath, OwnedValue, Value};

    const CALLBACK: &str = "/org/gnome/keyring/Prompt/p1";

    type Properties = HashMap<String, OwnedValue>;

    struct Bus {
        daemon: Child,
        dir: std::path::PathBuf,
        address: String,
    }

    impl Bus {
        fn start(name: &str) -> Self {
            let dir = std::env::temp_dir().join(format!("prompter-{name}-{}", std::process::id()));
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
                .expect("dbus-daemon (package dbus-daemon) is needed by these tests");
            let mut address = String::new();
            BufReader::new(daemon.stdout.take().unwrap())
                .read_line(&mut address)
                .unwrap();
            Self {
                daemon,
                dir,
                address: address.trim().to_owned(),
            }
        }

        /// The session's program: its connection, and the prompter's questions.
        fn prompter(&self) -> (zbus::Connection, UnboundedReceiver<Event>) {
            zbus::block_on(async {
                let bus = zbus::connection::Builder::address(self.address.as_str())
                    .unwrap()
                    .build()
                    .await
                    .unwrap();
                let events = prompter::serve(&bus).await.expect("the prompter is served");
                (bus, events)
            })
        }

        /// A program that prompts: its callback at `CALLBACK`, what the prompter tells it.
        fn keyring(&self) -> Keyring {
            let (said, hears) = channel();
            let connection = zbus::blocking::connection::Builder::address(self.address.as_str())
                .unwrap()
                .serve_at(CALLBACK, Callback(said))
                .unwrap()
                // A call that should be refused and waits instead fails here.
                .method_timeout(Duration::from_secs(10))
                .build()
                .unwrap();
            Keyring {
                connection,
                hears,
                exchange: Exchange::new().unwrap(),
            }
        }

        fn owner(&self) -> Option<String> {
            let probe = zbus::blocking::connection::Builder::address(self.address.as_str())
                .unwrap()
                .build()
                .unwrap();
            let dbus = zbus::blocking::fdo::DBusProxy::new(&probe).unwrap();
            let name = zbus::names::BusName::try_from(prompter::NAME).unwrap();
            dbus.get_name_owner(name)
                .ok()
                .map(|owner| owner.to_string())
        }
    }

    impl Drop for Bus {
        fn drop(&mut self) {
            let _ = self.daemon.kill();
            let _ = self.daemon.wait();
            let _ = std::fs::remove_dir_all(&self.dir);
        }
    }

    /// What the prompter told a callback.
    #[derive(Debug)]
    enum Told {
        Ready(String, Properties, String),
        Done,
    }

    struct Callback(Sender<Told>);

    #[zbus::interface(name = "org.gnome.keyring.internal.Prompter.Callback")]
    impl Callback {
        fn prompt_ready(&self, reply: String, properties: Properties, exchange: String) {
            let _ = self.0.send(Told::Ready(reply, properties, exchange));
        }

        fn prompt_done(&self) {
            let _ = self.0.send(Told::Done);
        }
    }

    struct Keyring {
        connection: zbus::blocking::Connection,
        hears: Receiver<Told>,
        exchange: Exchange,
    }

    impl Keyring {
        fn call<B>(&self, method: &str, body: &B) -> zbus::Result<()>
        where
            B: zbus::export::serde::Serialize + zbus::zvariant::DynamicType,
        {
            self.connection
                .call_method(
                    Some(prompter::NAME),
                    prompter::PATH,
                    Some(prompter::INTERFACE),
                    method,
                    body,
                )
                .map(|_| ())
        }

        fn begin(&self) -> zbus::Result<()> {
            self.call(
                "BeginPrompting",
                &(ObjectPath::try_from(CALLBACK).unwrap(),),
            )
        }

        fn perform(&self, kind: &str, properties: &[(&str, Value<'_>)]) -> zbus::Result<()> {
            let properties: HashMap<&str, &Value<'_>> = properties
                .iter()
                .map(|(key, value)| (*key, value))
                .collect();
            let exchange = self.exchange.send(None).unwrap();
            self.perform_with(kind, &properties, &exchange)
        }

        fn perform_with(
            &self,
            kind: &str,
            properties: &HashMap<&str, &Value<'_>>,
            exchange: &str,
        ) -> zbus::Result<()> {
            let callback = ObjectPath::try_from(CALLBACK).unwrap();
            self.call("PerformPrompt", &(callback, kind, properties, exchange))
        }

        fn stop(&self) -> zbus::Result<()> {
            self.call("StopPrompting", &(ObjectPath::try_from(CALLBACK).unwrap(),))
        }

        fn told(&self) -> Told {
            self.hears
                .recv_timeout(Duration::from_secs(10))
                .expect("the prompter told the callback nothing")
        }

        /// The next `PromptReady`: its reply, its properties, and the secret it carries.
        fn ready(&mut self) -> (String, Properties, Option<Secret>, String) {
            match self.told() {
                Told::Ready(reply, properties, exchange) => {
                    let secret = self.exchange.receive(&exchange).unwrap();
                    (reply, properties, secret, exchange)
                }
                Told::Done => panic!("done, not ready"),
            }
        }

        fn untold(&self) -> bool {
            self.hears.recv_timeout(Duration::from_millis(200)).is_err()
        }
    }

    fn next(events: &mut UnboundedReceiver<Event>) -> Event {
        let wait = async_io::Timer::after(Duration::from_secs(10));
        zbus::block_on(async {
            futures::select! {
                event = events.next() => event.expect("the prompter's events ended"),
                _ = futures::FutureExt::fuse(wait) => panic!("no event from the prompter"),
            }
        })
    }

    fn asked(events: &mut UnboundedReceiver<Event>) -> Asked {
        match next(events) {
            Event::Asked(asked) => asked,
            other => panic!("not a question: {other:?}"),
        }
    }

    fn secret(text: &str) -> Secret {
        Secret::new(text.to_owned())
    }

    /// A program stops listening once its `StopPrompting` is answered (gcr lets go of its
    /// connection): it is told `PromptDone` before, as gcr's own prompter tells it. Told
    /// after, the real client's next prompt never began, one time in some thousands.
    #[test]
    fn a_prompt_is_told_it_is_done_before_its_stop_is_answered() {
        let bus = Bus::start("order");
        let (_session, _events) = bus.prompter();
        let (said, _hears) = channel();
        zbus::block_on(async {
            let program = zbus::connection::Builder::address(bus.address.as_str())
                .unwrap()
                .serve_at(CALLBACK, Callback(said))
                .unwrap()
                .build()
                .await
                .unwrap();
            let mut heard = zbus::MessageStream::from(&program);
            let mut hear = async || {
                let wait = async_io::Timer::after(Duration::from_secs(10));
                futures::select! {
                    message = heard.next() => message.expect("the bus ended").unwrap(),
                    _ = futures::FutureExt::fuse(wait) => panic!("nothing heard"),
                }
            };
            let call = |method: &str| {
                zbus::Message::method_call(prompter::PATH, method)
                    .unwrap()
                    .destination(prompter::NAME)
                    .unwrap()
                    .interface(prompter::INTERFACE)
                    .unwrap()
                    .build(&(ObjectPath::try_from(CALLBACK).unwrap(),))
                    .unwrap()
            };
            program.send(&call("BeginPrompting")).await.unwrap();
            // Its turn: the prompter is waiting for this program's `PerformPrompt`.
            loop {
                let message = hear().await;
                if message
                    .header()
                    .member()
                    .is_some_and(|m| m == "PromptReady")
                {
                    break;
                }
            }
            let stop = call("StopPrompting");
            program.send(&stop).await.unwrap();
            let mut order = Vec::new();
            while order.len() < 2 {
                let message = hear().await;
                let header = message.header();
                if header.member().is_some_and(|m| m == "PromptDone") {
                    order.push("done");
                } else if header.reply_serial() == Some(stop.primary_header().serial_num()) {
                    order.push("answered");
                }
            }
            assert_eq!(order, ["done", "answered"]);
        });
    }

    #[test]
    fn a_password_goes_back_sealed_with_the_box_as_ticked() {
        let bus = Bus::start("password");
        let (_session, mut events) = bus.prompter();
        let mut keyring = bus.keyring();
        keyring.begin().unwrap();
        // Its turn at once: the exchange opens, nothing is answered yet.
        let (reply, _, sealed, _) = keyring.ready();
        assert_eq!((reply.as_str(), sealed), ("", None));
        keyring
            .perform(
                "password",
                &[
                    ("title", Value::from("Déverrouiller le trousseau")),
                    ("message", Value::from("Authentification requise")),
                    (
                        "description",
                        Value::from("Le trousseau « Connexion » est verrouillé."),
                    ),
                    (
                        "choice-label",
                        Value::from("_Déverrouiller à chaque connexion"),
                    ),
                    ("continue-label", Value::from("_Déverrouiller")),
                ],
            )
            .unwrap();
        let question = asked(&mut events);
        assert_eq!(question.action, prompter::ACTION_PASSWORD);
        assert_eq!(question.message, "Authentification requise");
        assert!(!question.again);
        let detail = |asked: &Asked, key: &str| asked.details.get(key).cloned();
        assert_eq!(
            detail(&question, prompter::DETAIL_DESCRIPTION).as_deref(),
            Some("Le trousseau « Connexion » est verrouillé.")
        );
        assert_eq!(
            detail(&question, prompter::DETAIL_CONTINUE).as_deref(),
            Some("Déverrouiller")
        );
        // The program that asks is named: this test's own executable.
        let own = std::env::current_exe().unwrap();
        let own = own.file_name().unwrap().to_str().unwrap().to_owned();
        let caller = detail(&question, prompter::DETAIL_CALLER).unwrap();
        assert!(own.starts_with(caller.trim_end_matches('…')), "{caller}");
        let choice = question.choice.clone().expect("a box to tick");
        assert_eq!(choice.label, "Déverrouiller à chaque connexion");
        assert!(!choice.chosen());
        // The box ticked, a password typed.
        choice.set(true);
        question.answer(Some(secret("s3cret é")));
        let (reply, properties, sealed, raw) = keyring.ready();
        assert_eq!(reply, "yes");
        assert_eq!(sealed, Some(secret("s3cret é")));
        assert!(!raw.contains("s3cret"), "the password crossed in clear");
        let chosen = properties.get("choice-chosen").unwrap();
        assert_eq!(bool::try_from(chosen).ok(), Some(true));

        // Refused by the keyring: asked again, the same question on the sheet, said wrong.
        keyring
            .perform(
                "password",
                &[("warning", Value::from("Le mot de passe est incorrect"))],
            )
            .unwrap();
        let again = asked(&mut events);
        assert_eq!(again.cookie, question.cookie);
        assert!(again.again);
        assert!(again.choice.is_none());
        // Given up: « no », and no secret.
        again.answer(None);
        let (reply, properties, sealed, raw) = keyring.ready();
        assert_eq!((reply.as_str(), sealed), ("no", None));
        assert!(properties.is_empty() && !raw.contains("secret="), "{raw}");
        // Stopped: the callback is told, the sheet lets the question go.
        keyring.stop().unwrap();
        assert!(matches!(keyring.told(), Told::Done));
        assert_eq!(next(&mut events), Event::Done(question.cookie, false));
    }

    #[test]
    fn a_new_password_and_a_yes_are_their_own_questions() {
        let bus = Bus::start("kinds");
        let (_session, mut events) = bus.prompter();
        let mut keyring = bus.keyring();
        keyring.begin().unwrap();
        let _ = keyring.ready();
        keyring
            .perform("password", &[("password-new", Value::from(true))])
            .unwrap();
        let new = asked(&mut events);
        assert_eq!(new.action, prompter::ACTION_NEW);
        // An empty password is an answer: the keyring is asked not to encrypt.
        new.answer(Some(secret("")));
        let (reply, _, sealed, _) = keyring.ready();
        assert_eq!((reply.as_str(), sealed), ("yes", Some(secret(""))));
        // The keyring makes sure: a yes or a no, which carries no secret.
        keyring
            .perform("confirm", &[("message", Value::from("Stocker en clair ?"))])
            .unwrap();
        let sure = asked(&mut events);
        assert_eq!(sure.action, prompter::ACTION_CONFIRM);
        sure.answer(Some(secret("")));
        let (reply, _, sealed, raw) = keyring.ready();
        assert_eq!((reply.as_str(), sealed), ("yes", None));
        assert!(!raw.contains("secret="), "{raw}");
        // A question whose sheet went away is a no.
        keyring.perform("confirm", &[]).unwrap();
        drop(asked(&mut events));
        // (The sheet keeps its copy: dropped here with every other one.)
        drop(sure);
        drop(new);
        let (reply, _, _, _) = keyring.ready();
        assert_eq!(reply, "no");
    }

    #[test]
    fn one_prompt_at_a_time_and_a_program_that_leaves_frees_the_turn() {
        let bus = Bus::start("turns");
        let (_session, mut events) = bus.prompter();
        let (mut first, mut second) = (bus.keyring(), bus.keyring());
        first.begin().unwrap();
        let _ = first.ready();
        second.begin().unwrap();
        assert!(second.untold(), "the second prompt waits for its turn");
        first.perform("password", &[]).unwrap();
        let shown = asked(&mut events);
        // The first program leaves with its question on the sheet: taken off, and the turn
        // goes to the second.
        drop(first);
        assert_eq!(next(&mut events), Event::Cancelled(shown.cookie.clone()));
        let (reply, _, _, _) = second.ready();
        assert_eq!(reply, "");
        second.perform("password", &[]).unwrap();
        let other = asked(&mut events);
        assert_ne!(other.cookie, shown.cookie);
        // Stopped while its question shows: taken off as well.
        second.stop().unwrap();
        assert_eq!(next(&mut events), Event::Cancelled(other.cookie));
        assert!(matches!(second.told(), Told::Done));
        // And a prompt that begins after gets its turn.
        second.begin().unwrap();
        let _ = second.ready();
    }

    #[test]
    fn what_is_not_a_prompt_s_turn_is_refused() {
        let bus = Bus::start("refused");
        let (_session, mut events) = bus.prompter();
        let (mut first, second) = (bus.keyring(), bus.keyring());
        let refused = |result: zbus::Result<()>| match result {
            Err(zbus::Error::MethodError(name, _, _)) => name.to_string(),
            other => panic!("not refused: {other:?}"),
        };
        // Asked before beginning.
        assert_eq!(
            refused(first.perform("password", &[])),
            "org.gnome.keyring.Prompter.Failed"
        );
        first.begin().unwrap();
        let _ = first.ready();
        assert_eq!(
            refused(first.begin()),
            "org.gnome.keyring.Prompter.InProgress"
        );
        // Another program cannot ask in the first one's turn, nor stop it.
        second.begin().unwrap();
        assert_eq!(
            refused(second.perform("password", &[])),
            "org.gnome.keyring.Prompter.Failed"
        );
        // A type the sheet has no question for; an exchange that gives the key away.
        assert_eq!(
            refused(first.perform("fingerprint", &[])),
            "org.gnome.keyring.Prompter.Failed"
        );
        let weak = "[sx-aes-1]\npublic=AQ==\n";
        assert_eq!(
            refused(first.perform_with("password", &HashMap::new(), weak)),
            "org.gnome.keyring.Prompter.Failed"
        );
        assert!(events.try_recv().is_err(), "nothing was asked");
        // One question at a time for a prompt.
        first.perform("password", &[]).unwrap();
        let shown = asked(&mut events);
        assert_eq!(
            refused(first.perform("password", &[])),
            "org.gnome.keyring.Prompter.InProgress"
        );
        shown.answer(Some(secret("s3cret")));
        let (reply, _, sealed, _) = first.ready();
        assert_eq!((reply.as_str(), sealed), ("yes", Some(secret("s3cret"))));
        // Too many prompts waiting: one more is refused.
        let crowd: Vec<Keyring> = (0..prompter::MAX_WAITING).map(|_| bus.keyring()).collect();
        let begun: Vec<bool> = crowd.iter().map(|k| k.begin().is_ok()).collect();
        assert_eq!(
            begun.iter().filter(|ok| **ok).count(),
            prompter::MAX_WAITING - 1
        );
        assert!(!begun[prompter::MAX_WAITING - 1]);
    }

    /// The name is never taken from a prompter already there (gcr's, started by the bus
    /// before the session's program): the session's has it once that one leaves.
    #[test]
    fn a_prompter_already_there_keeps_the_name_until_it_leaves() {
        let bus = Bus::start("name");
        let gcr = zbus::blocking::connection::Builder::address(bus.address.as_str())
            .unwrap()
            .build()
            .unwrap();
        // As gcr-prompter asks for it: it may be replaced, and is not.
        let flags = zbus::fdo::RequestNameFlags::AllowReplacement
            | zbus::fdo::RequestNameFlags::ReplaceExisting;
        gcr.request_name_with_flags(prompter::NAME, flags).unwrap();
        let theirs = gcr.unique_name().unwrap().to_string();
        let (session, _events) = bus.prompter();
        assert_eq!(bus.owner(), Some(theirs));
        drop(gcr);
        let ours = session.unique_name().unwrap().to_string();
        let start = std::time::Instant::now();
        while bus.owner().as_deref() != Some(ours.as_str()) {
            assert!(
                start.elapsed() < Duration::from_secs(5),
                "{:?}",
                bus.owner()
            );
            std::thread::sleep(Duration::from_millis(20));
        }
    }

    /// `pinentry-gnome3` asked for a passphrase as gpg-agent asks it, on the private bus:
    /// what it prints after `GETPIN`.
    fn pinentry(bus: &Bus, events: &mut UnboundedReceiver<Event>, typed: Option<&str>) -> String {
        let mut child = Command::new("/usr/bin/pinentry-gnome3")
            .env_clear()
            .env("DBUS_SESSION_BUS_ADDRESS", &bus.address)
            .env("PATH", "/usr/bin:/bin")
            .env("LANG", "C")
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::null())
            .spawn()
            .unwrap();
        let mut input = child.stdin.take().unwrap();
        input
            .write_all(b"SETTITLE Cle de test\nSETDESC Phrase secrete de la cle de test\nSETPROMPT Phrase secrete\nGETPIN\n")
            .unwrap();
        // The passphrase's question; before it, pinentry may open and close a prompt to see
        // that the prompter is there.
        let question = loop {
            match next(events) {
                Event::Asked(asked) => break asked,
                Event::Done(..) | Event::Cancelled(_) => {}
                other => panic!("{other:?}"),
            }
        };
        assert_eq!(question.action, prompter::ACTION_PASSWORD);
        assert_eq!(
            question
                .details
                .get(prompter::DETAIL_CALLER)
                .map(String::as_str),
            Some("pinentry-gnome3")
        );
        question.answer(typed.map(secret));
        let mut lines = BufReader::new(child.stdout.take().unwrap()).lines();
        let mut said = String::new();
        for line in lines.by_ref() {
            let line = line.unwrap();
            if line.starts_with("D ") || line.starts_with("ERR ") {
                said = line;
                break;
            }
        }
        input.write_all(b"BYE\n").unwrap();
        drop(input);
        let _ = child.wait();
        said
    }

    /// gcr's own side of the protocol and of the secret exchange: the passphrase typed on the
    /// sheet comes out of the real `pinentry-gnome3` as typed, time after time (a key pair
    /// each time). Where it is not installed, the test says so and passes.
    #[test]
    fn the_real_pinentry_gives_gpg_what_was_typed() {
        if !std::path::Path::new("/usr/bin/pinentry-gnome3").exists() {
            eprintln!("pinentry-gnome3 is not installed: gcr's own side is not tried");
            return;
        }
        let bus = Bus::start("pinentry");
        let (_session, mut events) = bus.prompter();
        let times = std::env::var("PROMPTER_PINENTRY_TIMES")
            .ok()
            .and_then(|times| times.parse().ok())
            .unwrap_or(12);
        for round in 0..times {
            let typed = format!("phrase secrete {round} +/=");
            // Assuan escapes nothing of these characters but `%`: none here.
            assert_eq!(
                pinentry(&bus, &mut events, Some(&typed)),
                format!("D {typed}"),
                "round {round}"
            );
        }
        // Given up on the sheet: gpg is told so, and gets nothing.
        let said = pinentry(&bus, &mut events, None);
        assert!(
            said.starts_with("ERR ") && said.contains("cancel"),
            "{said}"
        );
    }

    /// gcr 4's own side, a `Gcr.SystemPrompt` opened from Python (PyGObject): each line is
    /// a password it was given, an empty line a prompt given up.
    const GCR_4: &str = r#"
import sys, gi
gi.require_version("Gcr", "4")
from gi.repository import Gcr
if len(sys.argv) < 2:
    sys.exit(0)
for _ in range(int(sys.argv[1])):
    prompt = Gcr.SystemPrompt.open(10, None)
    prompt.set_title("Cle de test")
    prompt.set_message("Phrase secrete de la cle de test")
    password = prompt.password_run(None)
    print("" if password is None else "D " + password, flush=True)
    prompt.close(None)
"#;

    /// The same with gcr 4's own side (the library `gcr-ssh-agent` asks the passphrase of an
    /// SSH key with). Where Python cannot load it, the test says so and passes.
    #[test]
    fn the_real_prompt_of_gcr_4_gets_what_was_typed() {
        let python = || {
            let mut python = Command::new("python3");
            python.args(["-I", "-c", GCR_4]).env_clear();
            python.env("PATH", "/usr/bin:/bin").env("LANG", "C");
            python
        };
        let there = python().stderr(Stdio::null()).status();
        if !there.is_ok_and(|status| status.success()) {
            eprintln!("no Python with gcr 4: gcr 4's own side is not tried");
            return;
        }
        let bus = Bus::start("gcr4");
        let (_session, mut events) = bus.prompter();
        let times = std::env::var("PROMPTER_PINENTRY_TIMES")
            .ok()
            .and_then(|times| times.parse().ok())
            .unwrap_or(12);
        let mut child = python()
            .arg((times + 1).to_string())
            .env("DBUS_SESSION_BUS_ADDRESS", &bus.address)
            .stdout(Stdio::piped())
            .stderr(Stdio::null())
            .spawn()
            .unwrap();
        let mut lines = BufReader::new(child.stdout.take().unwrap()).lines();
        let mut ask = |typed: Option<&str>| {
            let question = loop {
                match next(&mut events) {
                    Event::Asked(asked) => break asked,
                    Event::Done(..) | Event::Cancelled(_) => {}
                    other => panic!("{other:?}"),
                }
            };
            assert_eq!(question.action, prompter::ACTION_PASSWORD);
            assert_eq!(question.message, "Phrase secrete de la cle de test");
            question.answer(typed.map(secret));
            lines.next().expect("the prompt ended").unwrap()
        };
        for round in 0..times {
            let typed = format!("phrase secrete {round} +/=");
            assert_eq!(ask(Some(&typed)), format!("D {typed}"), "round {round}");
        }
        assert_eq!(ask(None), "");
        let _ = child.wait();
    }
}
