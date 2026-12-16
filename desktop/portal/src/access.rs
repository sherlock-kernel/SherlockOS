//! `org.freedesktop.impl.portal.Access` (lot UX-07a): the question `xdg-desktop-portal` asks
//! when an application wants the microphone, the camera, the speakers or the position. GTK's
//! backend drew it in a GTK dialog; it is now the access sheet, a process of its own
//! (`sherlock-portal --ask`, `asker.rs`) as the screen picker is.
//!
//! The portal writes the sheet the question on its standard input, one field a line, and
//! reads `allow` on its standard output; anything else, and nothing, is a refusal. A sheet
//! that cannot show (no compositor, no layer shell) hands the call to GTK's backend, which
//! stays installed: the question is then asked as before the lot, never dropped. So is a
//! question with choices to tick, which the sheet does not draw.

use std::{
    collections::HashMap,
    io::{BufRead as _, BufReader, Read as _, Write as _},
    process::{Child, Command, Stdio},
    sync::{Arc, Mutex, PoisonError},
};

use sherlock_ui::access::{Kind, MAX_CHOICES, MAX_TEXT};
use zbus::{
    Connection,
    zvariant::{ObjectPath, OwnedObjectPath, OwnedValue},
};

pub const INTERFACE: &str = "org.freedesktop.impl.portal.Access";
/// GTK's backend, which takes the questions the sheet cannot ask.
pub const GTK: &str = "org.freedesktop.impl.portal.desktop.gtk";

/// The portal's answers: granted, refused by the user, or failed.
pub const SUCCESS: u32 = 0;
pub const CANCELLED: u32 = 1;
pub const FAILED: u32 = 2;

pub type Options = HashMap<String, OwnedValue>;

/// The longest answer read from the sheet: `open`, then an application's id.
const MAX_ANSWER: u64 = 512;

/// An application the sheet lets the user choose (« Ouvrir avec », lot UX-07c).
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct Choice {
    /// Its id as the portal gives it: a desktop file's name without `.desktop`.
    pub id: String,
    /// Its name, in the user's language.
    pub name: String,
    /// Its icon's file, or nothing.
    pub icon: String,
}

/// What the sheet is asked.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct Request {
    pub app_id: String,
    /// What is asked, when the portal's icon says it.
    pub kind: Option<Kind>,
    /// The portal's own words, shown when the kind is not known.
    pub title: String,
    pub subtitle: String,
    pub body: String,
    /// The portal's labels for the buttons, when it gives some.
    pub allow: String,
    pub deny: String,
    /// The applications to choose from, for « Ouvrir avec »; none for a permission.
    pub choices: Vec<Choice>,
    /// The id of the one chosen when the sheet shows: the last choice.
    pub chosen: String,
}

/// A field on one line, without tabs, line ends nor hidden characters, bounded.
fn field(text: &str) -> String {
    let clean: String = text
        .chars()
        .map(|c| if c.is_whitespace() { ' ' } else { c })
        .filter(|c| !c.is_control() && !bidi(*c))
        .take(MAX_TEXT)
        .collect();
    clean.trim().to_owned()
}

/// A bidirectional formatting character: it could turn a sentence around.
fn bidi(c: char) -> bool {
    matches!(c, '\u{200E}' | '\u{200F}' | '\u{061C}' | '\u{202A}'..='\u{202E}' | '\u{2066}'..='\u{2069}')
}

impl Request {
    pub fn encode(&self) -> String {
        let kind = self.kind.map_or("", Kind::name);
        let fields = [
            ("app", self.app_id.as_str()),
            ("kind", kind),
            ("title", self.title.as_str()),
            ("subtitle", self.subtitle.as_str()),
            ("body", self.body.as_str()),
            ("allow", self.allow.as_str()),
            ("deny", self.deny.as_str()),
            ("chosen", self.chosen.as_str()),
        ];
        let mut out = String::new();
        for (name, value) in fields {
            out.push_str(&format!("{name}\t{}\n", field(value)));
        }
        // An application on three lines, its id first: it starts the next one.
        for choice in self.choices.iter().take(MAX_CHOICES) {
            for (name, value) in [
                ("choice", &choice.id),
                ("choice-name", &choice.name),
                ("choice-icon", &choice.icon),
            ] {
                out.push_str(&format!("{name}\t{}\n", field(value)));
            }
        }
        out
    }

    /// Reads a request; lines it does not know are left out.
    pub fn decode(text: &str) -> Self {
        let mut request = Self::default();
        // Whether the last `choice` line was taken: its name and icon follow it.
        let mut taken = false;
        for line in text.lines() {
            let Some((name, value)) = line.split_once('\t') else {
                continue;
            };
            let value = field(value);
            match name {
                "app" => request.app_id = value,
                "kind" if !value.is_empty() => request.kind = Some(Kind::named(&value)),
                "title" => request.title = value,
                "subtitle" => request.subtitle = value,
                "body" => request.body = value,
                "allow" => request.allow = value,
                "deny" => request.deny = value,
                "chosen" => request.chosen = value,
                "choice" => {
                    taken = !value.is_empty() && request.choices.len() < MAX_CHOICES;
                    if taken {
                        request.choices.push(Choice {
                            id: value,
                            ..Choice::default()
                        });
                    }
                }
                "choice-name" if taken => {
                    if let Some(choice) = request.choices.last_mut() {
                        choice.name = value;
                    }
                }
                "choice-icon" if taken => {
                    if let Some(choice) = request.choices.last_mut() {
                        choice.icon = value;
                    }
                }
                _ => {}
            }
        }
        request
    }
}

/// Why the sheet gave no answer: the question then goes to GTK's backend rather than looking
/// refused.
#[derive(Debug, thiserror::Error)]
pub enum Error {
    #[error("the access sheet cannot start: {0}")]
    Spawn(#[from] std::io::Error),
    /// It could not show (no compositor, no layer shell) or it died: its own log says why.
    #[error("the access sheet failed ({0}), see its log above")]
    Failed(std::process::ExitStatus),
}

pub(crate) fn lock<T>(mutex: &Mutex<T>) -> std::sync::MutexGuard<'_, T> {
    mutex.lock().unwrap_or_else(PoisonError::into_inner)
}

/// Asks `request` through the sheet that `command` starts, kept in `slot` while it runs so
/// that the request's `Close` can stop it. `Ok(true)`: allowed.
pub fn ask_with(
    command: Command,
    request: &Request,
    slot: &Mutex<Option<Child>>,
) -> Result<bool, Error> {
    Ok(answer_with(command, request, slot)? == "allow")
}

/// The same for « Ouvrir avec »: the id of the application chosen, one of `request.choices`;
/// `Ok(None)`: cancelled, or an answer that names none of them.
pub fn choose_with(
    command: Command,
    request: &Request,
    slot: &Mutex<Option<Child>>,
) -> Result<Option<String>, Error> {
    let answer = answer_with(command, request, slot)?;
    Ok(answer
        .strip_prefix("open ")
        .filter(|id| request.choices.iter().any(|choice| choice.id == *id))
        .map(str::to_owned))
}

/// What the sheet wrote, trimmed; nothing when it was closed.
fn answer_with(
    mut command: Command,
    request: &Request,
    slot: &Mutex<Option<Child>>,
) -> Result<String, Error> {
    let mut child = command
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .spawn()?;
    if let Some(mut stdin) = child.stdin.take() {
        let _ = stdin.write_all(request.encode().as_bytes());
    }
    let stdout = child.stdout.take();
    *lock(slot) = Some(child);
    let mut answer = String::new();
    if let Some(stdout) = stdout {
        let _ = BufReader::new(stdout.take(MAX_ANSWER)).read_to_string(&mut answer);
    }
    let Some(mut child) = lock(slot).take() else {
        return Ok(String::new());
    };
    let status = child.wait()?;
    if !status.success() {
        return Err(Error::Failed(status));
    }
    Ok(answer.trim().to_owned())
}

/// The request the sheet reads on its standard input, bounded.
pub fn read_request() -> Request {
    let mut text = String::new();
    let stdin = std::io::stdin().lock();
    for line in BufReader::new(stdin)
        .take(1 << 18)
        .lines()
        .map_while(Result::ok)
    {
        text.push_str(&line);
        text.push('\n');
    }
    Request::decode(&text)
}

pub(crate) fn text(options: &Options, key: &str) -> String {
    options
        .get(key)
        .and_then(|value| <&str>::try_from(value).ok())
        .unwrap_or_default()
        .to_owned()
}

/// Whether the question comes with choices to tick (`choices`, `a(ssa(ss)s)`), which the
/// sheet does not draw.
fn with_choices(options: &Options) -> bool {
    type Choices = Vec<(String, String, Vec<(String, String)>, String)>;
    options
        .get("choices")
        .and_then(|value| value.try_clone().ok())
        .and_then(|value| Choices::try_from(value).ok())
        .is_some_and(|choices| !choices.is_empty())
}

/// The backend: each question in a sheet of its own.
pub struct Access {
    /// The program that draws the sheet: this one, with `--ask`.
    sheet: std::path::PathBuf,
    /// The backend that takes what the sheet cannot ask.
    fallback: Option<String>,
}

impl Access {
    pub fn new(sheet: impl Into<std::path::PathBuf>, fallback: Option<&str>) -> Self {
        Self {
            sheet: sheet.into(),
            fallback: fallback.map(str::to_owned),
        }
    }

    /// The same call to GTK's backend, its request closed with ours.
    #[allow(clippy::too_many_arguments)]
    async fn hand_over(
        &self,
        path: &OwnedObjectPath,
        app_id: &str,
        parent_window: &str,
        title: &str,
        subtitle: &str,
        body: &str,
        options: Options,
        bus: &Connection,
    ) -> (u32, Options) {
        let Some(fallback) = &self.fallback else {
            return (FAILED, Options::new());
        };
        tracing::info!(fallback, "access question handed to GTK's backend");
        let object = RequestObject {
            slot: Arc::default(),
            closed: Arc::default(),
            fallback: Some(fallback.clone()),
        };
        let _ = bus.object_server().at(path, object).await;
        let reply = bus
            .call_method(
                Some(fallback.as_str()),
                "/org/freedesktop/portal/desktop",
                Some(INTERFACE),
                "AccessDialog",
                &(path, app_id, parent_window, title, subtitle, body, options),
            )
            .await;
        let _ = bus.object_server().remove::<RequestObject, _>(path).await;
        match reply.and_then(|r| r.body().deserialize::<(u32, Options)>()) {
            Ok(answer) => answer,
            Err(err) => {
                tracing::warn!("access: GTK's backend failed too: {err}");
                (FAILED, Options::new())
            }
        }
    }
}

#[zbus::interface(name = "org.freedesktop.impl.portal.Access")]
impl Access {
    #[allow(clippy::too_many_arguments)]
    async fn access_dialog(
        &self,
        handle: ObjectPath<'_>,
        app_id: String,
        parent_window: String,
        title: String,
        subtitle: String,
        body: String,
        options: Options,
        #[zbus(connection)] bus: &Connection,
    ) -> (u32, Options) {
        let path = OwnedObjectPath::from(handle.clone());
        let icon = text(&options, "icon");
        let kind = Kind::of(&icon);
        tracing::info!(app_id, icon, "access asked");
        if with_choices(&options) {
            return self
                .hand_over(
                    &path,
                    &app_id,
                    &parent_window,
                    &title,
                    &subtitle,
                    &body,
                    options,
                    bus,
                )
                .await;
        }
        let request = Request {
            app_id: app_id.clone(),
            kind: (kind != Kind::Other).then_some(kind),
            title: title.clone(),
            subtitle: subtitle.clone(),
            body: body.clone(),
            allow: text(&options, "grant_label"),
            deny: text(&options, "deny_label"),
            ..Request::default()
        };
        let slot: Arc<Mutex<Option<Child>>> = Arc::default();
        let object = RequestObject {
            slot: Arc::clone(&slot),
            closed: Arc::default(),
            fallback: None,
        };
        let closed = Arc::clone(&object.closed);
        if let Err(err) = bus.object_server().at(&path, object).await {
            tracing::warn!("access request {path}: {err}");
        }
        let mut command = Command::new(&self.sheet);
        command.arg("--ask");
        let outcome = blocking::unblock(move || ask_with(command, &request, &slot)).await;
        let _ = bus.object_server().remove::<RequestObject, _>(&path).await;
        if *lock(&closed) {
            return (CANCELLED, Options::new());
        }
        match outcome {
            Ok(true) => {
                tracing::info!(app_id, "access allowed");
                (SUCCESS, Options::new())
            }
            Ok(false) => {
                tracing::info!(app_id, "access refused");
                (CANCELLED, Options::new())
            }
            Err(err) => {
                tracing::warn!("access: {err}");
                self.hand_over(
                    &path,
                    &app_id,
                    &parent_window,
                    &title,
                    &subtitle,
                    &body,
                    options,
                    bus,
                )
                .await
            }
        }
    }
}

/// `org.freedesktop.impl.portal.Request` at the call's handle: the frontend closes it when the
/// application gives up.
pub(crate) struct RequestObject {
    pub(crate) slot: Arc<Mutex<Option<Child>>>,
    pub(crate) closed: Arc<Mutex<bool>>,
    /// The backend the call went to, closed in turn.
    pub(crate) fallback: Option<String>,
}

#[zbus::interface(name = "org.freedesktop.impl.portal.Request")]
impl RequestObject {
    async fn close(
        &self,
        #[zbus(header)] header: zbus::message::Header<'_>,
        #[zbus(connection)] bus: &Connection,
    ) {
        *lock(&self.closed) = true;
        if let Some(mut child) = lock(&self.slot).take() {
            tracing::info!("access sheet closed by the application");
            let _ = child.kill();
            let _ = child.wait();
        }
        if let (Some(fallback), Some(path)) = (&self.fallback, header.path()) {
            let _ = bus
                .call_method(
                    Some(fallback.as_str()),
                    path,
                    Some("org.freedesktop.impl.portal.Request"),
                    "Close",
                    &(),
                )
                .await;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn request() -> Request {
        Request {
            app_id: String::from("org.example.Appels"),
            kind: Some(Kind::Microphone),
            title: String::from("Turn On\tMicrophone?"),
            subtitle: String::from("An application wants\nyour microphone."),
            body: String::from("Access can be\u{202e} changed later."),
            allow: String::from("Allow"),
            deny: String::new(),
            ..Request::default()
        }
    }

    #[test]
    fn a_request_reads_back_on_one_line_each_without_what_hides() {
        let decoded = Request::decode(&request().encode());
        assert_eq!(decoded.app_id, "org.example.Appels");
        assert_eq!(decoded.kind, Some(Kind::Microphone));
        assert_eq!(decoded.title, "Turn On Microphone?");
        assert_eq!(decoded.subtitle, "An application wants your microphone.");
        assert_eq!(decoded.body, "Access can be changed later.");
        assert_eq!(
            (decoded.allow.as_str(), decoded.deny.as_str()),
            ("Allow", "")
        );
        // A question we have no words for; a text without end is cut.
        let other = Request {
            kind: None,
            body: "x".repeat(5000),
            ..request()
        };
        let decoded = Request::decode(&other.encode());
        assert_eq!(decoded.kind, None);
        assert_eq!(decoded.body.chars().count(), MAX_TEXT);
        // Lines that are not fields are left out.
        assert_eq!(Request::decode("nothing\nelse\tx\n"), Request::default());
    }

    #[test]
    fn only_the_sheet_s_own_word_allows() {
        let request = request();
        let slot = Mutex::new(None);
        let answer = |script: &str| {
            let mut command = Command::new("sh");
            command.args(["-c", script]);
            ask_with(command, &request, &slot)
        };
        assert!(matches!(answer("cat >/dev/null; echo allow"), Ok(true)));
        // Nothing, another word, or more than the word: refused.
        for script in [
            "cat >/dev/null",
            "cat >/dev/null; echo yes",
            "cat >/dev/null; echo allow; echo allow",
            "cat >/dev/null; echo ALLOW",
        ] {
            assert!(matches!(answer(script), Ok(false)), "{script}");
        }
        // A sheet that fails, a panic included, or that cannot start: an error, so that the
        // question goes to the other backend; never an allowance.
        assert!(matches!(
            answer("cat >/dev/null; echo allow; exit 101"),
            Err(Error::Failed(_))
        ));
        let missing = ask_with(Command::new("/nonexistent/sheet"), &request, &slot);
        assert!(matches!(missing, Err(Error::Spawn(_))), "{missing:?}");
    }

    fn choice(id: &str, name: &str, icon: &str) -> Choice {
        Choice {
            id: id.to_owned(),
            name: name.to_owned(),
            icon: icon.to_owned(),
        }
    }

    fn open_with() -> Request {
        Request {
            app_id: String::from("org.example.Appels"),
            kind: Some(Kind::Open),
            subtitle: String::from("rapport.pdf"),
            choices: vec![
                choice(
                    "org.gnome.Evince",
                    "Visionneur de documents",
                    "/icons/evince.svg",
                ),
                choice("firefox", "Firefox", ""),
            ],
            chosen: String::from("firefox"),
            ..Request::default()
        }
    }

    #[test]
    fn the_applications_to_choose_from_read_back_in_their_order() {
        let request = open_with();
        let decoded = Request::decode(&request.encode());
        assert_eq!(decoded, request);
        // A name on two lines stays one application; a line of an application without an id
        // before it is left out; the list is bounded.
        let odd = Request {
            choices: vec![choice("a", "Deux\nlignes", "")],
            ..Request::default()
        };
        assert_eq!(
            Request::decode(&odd.encode()).choices[0].name,
            "Deux lignes"
        );
        assert!(Request::decode("choice-name\tSeul\n").choices.is_empty());
        assert!(
            Request::decode("choice\t\nchoice-name\tSans id\n")
                .choices
                .is_empty()
        );
        let many = Request {
            choices: (0..200)
                .map(|n| choice(&format!("app{n}"), "x", ""))
                .collect(),
            ..Request::default()
        };
        assert_eq!(Request::decode(&many.encode()).choices.len(), MAX_CHOICES);
        // An application beyond the bound does not give its name to the last one kept.
        let mut text = many.encode();
        text.push_str("choice\tde-trop\nchoice-name\tDe trop\n");
        assert_eq!(Request::decode(&text).choices[MAX_CHOICES - 1].name, "x");
    }

    #[test]
    fn only_an_application_of_the_list_is_chosen() {
        let request = open_with();
        let slot = Mutex::new(None);
        let answer = |script: &str| {
            let mut command = Command::new("sh");
            command.args(["-c", script]);
            choose_with(command, &request, &slot)
        };
        let chosen = answer("cat >/dev/null; echo 'open org.gnome.Evince'");
        assert!(
            matches!(&chosen, Ok(Some(id)) if id == "org.gnome.Evince"),
            "{chosen:?}"
        );
        // Nothing, the word of a permission, an application that was not offered: no choice.
        for script in [
            "cat >/dev/null",
            "cat >/dev/null; echo allow",
            "cat >/dev/null; echo open",
            "cat >/dev/null; echo 'open org.example.Autre'",
            "cat >/dev/null; echo 'open firefox'; echo 'open firefox'",
        ] {
            assert!(matches!(answer(script), Ok(None)), "{script}");
        }
        // A sheet that fails is an error, so that the question goes to the other backend.
        assert!(matches!(
            answer("cat >/dev/null; echo 'open firefox'; exit 1"),
            Err(Error::Failed(_))
        ));
    }
}
