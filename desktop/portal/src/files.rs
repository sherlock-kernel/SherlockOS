//! `org.freedesktop.impl.portal.FileChooser` (lot D-75): the open and save dialogs of the
//! applications that ask `xdg-desktop-portal` (Zen, Firefox, Chrome, GTK 4, Qt through its
//! platform theme). The dialog is Evidence's picker, `evidence --choose`: the backend writes it
//! the request (`file_chooser::Request`) and reads its answer.
//!
//! The URIs answered are `file://` paths of the host. For a sandboxed application (a Flatpak),
//! the frontend gives each one to the document portal itself before it answers the application
//! (`xdp_register_document_sync`, `writable` deciding whether it may write), as it does for
//! every backend: the application gets a path under `/run/user/<uid>/doc/`. The paths the
//! frontend hands us (`current_folder`, `current_file`) are already those of the host.
//!
//! The frontend's `Request` at the call's handle closes the picker (`Close`: the application
//! gave up). A picker that cannot start, or that fails before answering, hands the same call to
//! GTK's backend (`xdg-desktop-portal-gtk`), so that the application still gets a dialog.

use std::{
    collections::HashMap,
    ffi::OsString,
    io::{Read as _, Write as _},
    os::unix::ffi::OsStringExt as _,
    path::PathBuf,
    process::{Child, Command, Stdio},
    sync::{Arc, Mutex, PoisonError},
};

use file_chooser::{Answer, Choice, Filter, Mode, Request, Rule};

use crate::owner;
use zbus::{
    Connection,
    zvariant::{ObjectPath, OwnedObjectPath, OwnedValue, Value},
};

/// Answers of a request.
const SUCCESS: u32 = 0;
const CANCELLED: u32 = 1;
const FAILED: u32 = 2;

pub type Options = HashMap<String, OwnedValue>;
/// A filter as the portal writes it: its name, and `(0, glob)` or `(1, MIME type)` rules.
type WireFilter = (String, Vec<(u32, String)>);
/// A choice: id, label, options `(id, label)`, the option chosen at first.
type WireChoice = (String, String, Vec<(String, String)>, String);

/// GTK's backend, which takes the call when our picker cannot.
pub const GTK_BUS_NAME: &str = "org.freedesktop.impl.portal.desktop.gtk";
const INTERFACE: &str = "org.freedesktop.impl.portal.FileChooser";

/// The pickers open, by the handle of their request: `Close` stops them.
type Running = Arc<Mutex<HashMap<OwnedObjectPath, Arc<Mutex<Option<Child>>>>>>;

/// The backend's file chooser: the picker it starts, and those running.
pub struct FileChooser {
    /// The program of the picker, run with `--choose`: Evidence.
    pub picker: PathBuf,
    /// The backend that takes the call when the picker cannot (`GTK_BUS_NAME`); none in tests.
    pub fallback: Option<String>,
    pub running: Running,
}

impl FileChooser {
    pub fn new(picker: PathBuf) -> Self {
        Self {
            picker,
            fallback: Some(GTK_BUS_NAME.to_owned()),
            running: Running::default(),
        }
    }
}

/// Where Evidence is: beside this program (`/usr/lib/sherlockos/`), else in the `PATH`.
pub fn evidence() -> PathBuf {
    let beside = std::env::current_exe()
        .ok()
        .and_then(|exe| Some(exe.parent()?.join("evidence")))
        .filter(|p| p.is_file());
    beside.unwrap_or_else(|| PathBuf::from("evidence"))
}

fn lock<T>(m: &Mutex<T>) -> std::sync::MutexGuard<'_, T> {
    m.lock().unwrap_or_else(PoisonError::into_inner)
}

/// An option of type `T`, when it is there and of that type.
fn option<T>(options: &Options, key: &str) -> Option<T>
where
    T: TryFrom<OwnedValue>,
{
    let value = options.get(key)?.try_clone().ok()?;
    T::try_from(value).ok()
}

/// A path given as a byte string, its final null byte dropped.
fn bytes_path(bytes: Vec<u8>) -> Option<PathBuf> {
    let mut bytes = bytes;
    while bytes.last() == Some(&0) {
        bytes.pop();
    }
    (!bytes.is_empty()).then(|| PathBuf::from(OsString::from_vec(bytes)))
}

fn filter_of((name, rules): WireFilter) -> Filter {
    let rules = rules
        .into_iter()
        .filter_map(|(kind, text)| match kind {
            0 => Some(Rule::Glob(text)),
            1 => Some(Rule::Mime(text)),
            _ => None,
        })
        .collect();
    Filter { name, rules }
}

fn wire_filter(filter: &Filter) -> WireFilter {
    let rules = filter
        .rules
        .iter()
        .map(|r| match r {
            Rule::Glob(g) => (0, g.clone()),
            Rule::Mime(m) => (1, m.clone()),
        })
        .collect();
    (filter.name.clone(), rules)
}

/// The picker's request for a call of the portal.
pub fn request(
    mode: Mode,
    app_id: &str,
    parent_window: &str,
    title: &str,
    options: &Options,
) -> Request {
    let flag = |key: &str| option::<bool>(options, key);
    let mut filters: Vec<Filter> = option::<Vec<WireFilter>>(options, "filters")
        .unwrap_or_default()
        .into_iter()
        .map(filter_of)
        .collect();
    // The filter shown at first; one that is not in the list is added to it.
    let current_filter = option::<WireFilter>(options, "current_filter")
        .map(filter_of)
        .map(|current| match filters.iter().position(|f| *f == current) {
            Some(index) => index,
            None => {
                filters.push(current);
                filters.len() - 1
            }
        });
    let choices = option::<Vec<WireChoice>>(options, "choices")
        .unwrap_or_default()
        .into_iter()
        .map(|(id, label, options, default)| Choice {
            id,
            label,
            options,
            default,
        })
        .collect();
    let files = match mode {
        Mode::SaveFiles => option::<Vec<Vec<u8>>>(options, "files")
            .unwrap_or_default()
            .into_iter()
            .filter_map(|mut name| {
                while name.last() == Some(&0) {
                    name.pop();
                }
                file_chooser::file_name_of(&name)
            })
            .collect(),
        _ => Vec::new(),
    };
    Request {
        mode,
        app_id: app_id.to_owned(),
        title: title.to_owned(),
        accept_label: option::<String>(options, "accept_label"),
        multiple: mode == Mode::Open && flag("multiple").unwrap_or(false),
        directory: mode == Mode::Open && flag("directory").unwrap_or(false),
        modal: flag("modal").unwrap_or(true),
        parent: (!parent_window.is_empty()).then(|| parent_window.to_owned()),
        filters,
        current_filter,
        choices,
        current_folder: option::<Vec<u8>>(options, "current_folder").and_then(bytes_path),
        current_name: match mode {
            Mode::Open => None,
            _ => option::<String>(options, "current_name"),
        },
        current_file: match mode {
            Mode::Save => option::<Vec<u8>>(options, "current_file").and_then(bytes_path),
            _ => None,
        },
        files,
    }
}

/// The results the frontend reads from the picker's answer: the URIs, the choices, the filter
/// shown, and `writable` always said (the frontend takes its absence as writable).
pub fn results(request: &Request, answer: &Answer) -> Options {
    let mut out: HashMap<&str, Value<'_>> = HashMap::new();
    let uris: Vec<&str> = match request.mode {
        // One file is saved, and SaveFiles gives one URI per file.
        Mode::Save => answer.uris.iter().take(1).map(String::as_str).collect(),
        Mode::SaveFiles => answer
            .uris
            .iter()
            .take(request.files.len())
            .map(String::as_str)
            .collect(),
        Mode::Open if request.multiple => answer.uris.iter().map(String::as_str).collect(),
        Mode::Open => answer.uris.iter().take(1).map(String::as_str).collect(),
    };
    out.insert("uris", Value::from(uris));
    // Only the choices asked, with a value they offer.
    let choices: Vec<(String, String)> = answer
        .choices
        .iter()
        .filter(|(id, value)| {
            request.choices.iter().any(|c| {
                c.id == *id
                    && match c.is_check() {
                        true => value == "true" || value == "false",
                        false => c.options.iter().any(|(o, _)| o == value),
                    }
            })
        })
        .cloned()
        .collect();
    if !choices.is_empty() {
        out.insert("choices", Value::from(choices));
    }
    if request.mode != Mode::SaveFiles
        && let Some(filter) = answer.filter.and_then(|i| request.filters.get(i))
    {
        out.insert("current_filter", Value::from(wire_filter(filter)));
    }
    let writable = request.mode != Mode::Open || answer.writable;
    out.insert("writable", Value::from(writable));
    out.into_iter()
        .filter_map(|(k, v)| Some((k.to_owned(), OwnedValue::try_from(v).ok()?)))
        .collect()
}

/// Why the picker gave no answer.
#[derive(Debug, thiserror::Error)]
pub enum Error {
    #[error("the file picker cannot start: {0}")]
    Spawn(#[from] std::io::Error),
    #[error("the file picker failed ({0}), see its log above")]
    Failed(std::process::ExitStatus),
}

/// Runs the picker on `request`: `Ok(None)` cancelled. The child is kept in `slot`, where
/// `Close` finds it to stop it. `claim` is given the child's process once started: what it
/// returns (the claim of its windows for the application, lot Q-316) is kept while it runs.
pub fn pick<H>(
    mut command: Command,
    request: &Request,
    slot: &Mutex<Option<Child>>,
    claim: impl FnOnce(u32) -> H,
) -> Result<Option<Answer>, Error> {
    let mut child = command
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .spawn()?;
    let _claimed = claim(child.id());
    let stdin = child.stdin.take();
    let stdout = child.stdout.take();
    *lock(slot) = Some(child);
    if let Some(mut stdin) = stdin {
        let _ = stdin.write_all(request.encode().as_bytes());
    }
    let mut text = String::new();
    if let Some(stdout) = stdout {
        let _ = stdout
            .take(file_chooser::MAX_ANSWER)
            .read_to_string(&mut text);
    }
    let child = lock(slot).take();
    let Some(mut child) = child else {
        return Ok(None);
    };
    let status = child.wait()?;
    match (status.success(), Answer::decode(&text)) {
        (_, Some(answer)) => Ok(Some(answer)),
        (true, None) => Ok(None),
        // Seen by the user, who most likely closed it: another dialog would come out of
        // nowhere.
        (false, None) if file_chooser::was_shown(&text) => {
            tracing::warn!(%status, "the file picker failed once shown: cancelled");
            Ok(None)
        }
        (false, None) => Err(Error::Failed(status)),
    }
}

impl FileChooser {
    #[allow(clippy::too_many_arguments)]
    async fn call(
        &self,
        method: &str,
        mode: Mode,
        handle: ObjectPath<'_>,
        app_id: String,
        parent_window: String,
        title: String,
        options: Options,
        bus: &Connection,
    ) -> (u32, Options) {
        let request = request(mode, &app_id, &parent_window, &title, &options);
        // Said in the log: whether an application's dialog reaches the backend at all.
        tracing::info!(
            app_id,
            ?mode,
            parent_window,
            filters = request.filters.len(),
            choices = request.choices.len(),
            "file chooser asked"
        );
        let path = OwnedObjectPath::from(handle.clone());
        let slot: Arc<Mutex<Option<Child>>> = Arc::default();
        lock(&self.running).insert(path.clone(), Arc::clone(&slot));
        let object = RequestObject {
            slot: Arc::clone(&slot),
            closed: Arc::default(),
            fallback: None,
        };
        let closed = Arc::clone(&object.closed);
        let exported = bus.object_server().at(&path, object).await;
        if let Err(err) = &exported {
            tracing::warn!("file chooser request {path}: {err}");
        }
        let mut command = Command::new(&self.picker);
        command.arg("--choose");
        let asked = request.clone();
        // The picker's window belongs to the application that asked (lot Q-316).
        let claim = owner::Claim {
            parent: parent_window.clone(),
            caller: owner::caller_pid(bus, handle.as_str()).await,
            app_id: app_id.clone(),
            modal: request.modal,
        };
        let outcome = blocking::unblock(move || {
            pick(command, &asked, &slot, |pid| owner::claim(pid, &claim))
        })
        .await;
        lock(&self.running).remove(&path);
        let gave_up = *lock(&closed);
        let answer = match outcome {
            _ if gave_up => {
                let _ = bus.object_server().remove::<RequestObject, _>(&path).await;
                return (CANCELLED, Options::new());
            }
            Ok(Some(answer)) => answer,
            Ok(None) => {
                let _ = bus.object_server().remove::<RequestObject, _>(&path).await;
                return (CANCELLED, Options::new());
            }
            Err(err) => {
                tracing::warn!("file chooser: {err}");
                let _ = bus.object_server().remove::<RequestObject, _>(&path).await;
                return match &self.fallback {
                    Some(fallback) => {
                        self.hand_over(
                            fallback,
                            method,
                            &path,
                            &app_id,
                            &parent_window,
                            &title,
                            options,
                            bus,
                        )
                        .await
                    }
                    None => (FAILED, Options::new()),
                };
            }
        };
        let _ = bus.object_server().remove::<RequestObject, _>(&path).await;
        tracing::info!(app_id, files = answer.uris.len(), "file chooser answered");
        (SUCCESS, results(&request, &answer))
    }

    /// The same call to GTK's backend, its request closed with ours.
    #[allow(clippy::too_many_arguments)]
    async fn hand_over(
        &self,
        fallback: &str,
        method: &str,
        path: &OwnedObjectPath,
        app_id: &str,
        parent_window: &str,
        title: &str,
        options: Options,
        bus: &Connection,
    ) -> (u32, Options) {
        tracing::info!(fallback, "file chooser handed to GTK's backend");
        // GTK's dialog belongs to the application too, when GTK cannot name its parent (lot
        // Q-316): the backend started, its windows claimed for the call.
        let _ = bus
            .call_method(
                Some("org.freedesktop.DBus"),
                "/org/freedesktop/DBus",
                Some("org.freedesktop.DBus"),
                "StartServiceByName",
                &(fallback, 0u32),
            )
            .await;
        let gtk = owner::pid_of(bus, fallback).await;
        let claim = owner::Claim {
            parent: parent_window.to_owned(),
            caller: owner::caller_pid(bus, path.as_str()).await,
            app_id: app_id.to_owned(),
            modal: option::<bool>(&options, "modal").unwrap_or(true),
        };
        let _claimed = match gtk {
            0 => None,
            pid => blocking::unblock(move || owner::claim(pid, &claim)).await,
        };
        let object = RequestObject {
            slot: Arc::default(),
            closed: Arc::default(),
            fallback: Some(fallback.to_owned()),
        };
        let _ = bus.object_server().at(path, object).await;
        let reply = bus
            .call_method(
                Some(fallback),
                "/org/freedesktop/portal/desktop",
                Some(INTERFACE),
                method,
                &(path, app_id, parent_window, title, options),
            )
            .await;
        let _ = bus.object_server().remove::<RequestObject, _>(path).await;
        match reply.and_then(|r| r.body().deserialize::<(u32, Options)>()) {
            Ok(answer) => answer,
            Err(err) => {
                tracing::warn!("file chooser: GTK's backend failed too: {err}");
                (FAILED, Options::new())
            }
        }
    }
}

#[zbus::interface(name = "org.freedesktop.impl.portal.FileChooser")]
impl FileChooser {
    async fn open_file(
        &self,
        handle: ObjectPath<'_>,
        app_id: String,
        parent_window: String,
        title: String,
        options: Options,
        #[zbus(connection)] bus: &Connection,
    ) -> (u32, Options) {
        self.call(
            "OpenFile",
            Mode::Open,
            handle,
            app_id,
            parent_window,
            title,
            options,
            bus,
        )
        .await
    }

    async fn save_file(
        &self,
        handle: ObjectPath<'_>,
        app_id: String,
        parent_window: String,
        title: String,
        options: Options,
        #[zbus(connection)] bus: &Connection,
    ) -> (u32, Options) {
        self.call(
            "SaveFile",
            Mode::Save,
            handle,
            app_id,
            parent_window,
            title,
            options,
            bus,
        )
        .await
    }

    async fn save_files(
        &self,
        handle: ObjectPath<'_>,
        app_id: String,
        parent_window: String,
        title: String,
        options: Options,
        #[zbus(connection)] bus: &Connection,
    ) -> (u32, Options) {
        self.call(
            "SaveFiles",
            Mode::SaveFiles,
            handle,
            app_id,
            parent_window,
            title,
            options,
            bus,
        )
        .await
    }
}

/// `org.freedesktop.impl.portal.Request` at the call's handle: the frontend closes it when the
/// application gives up.
struct RequestObject {
    slot: Arc<Mutex<Option<Child>>>,
    closed: Arc<Mutex<bool>>,
    /// The backend the call went to, closed in turn.
    fallback: Option<String>,
}

#[zbus::interface(name = "org.freedesktop.impl.portal.Request")]
impl RequestObject {
    async fn close(
        &self,
        #[zbus(header)] header: zbus::message::Header<'_>,
        #[zbus(connection)] bus: &Connection,
    ) {
        *lock(&self.closed) = true;
        if let Some(child) = lock(&self.slot).as_mut() {
            tracing::info!("file chooser closed by the application");
            let _ = child.kill();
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

    fn options(pairs: Vec<(&str, Value<'_>)>) -> Options {
        pairs
            .into_iter()
            .map(|(k, v)| (k.to_owned(), OwnedValue::try_from(v).unwrap()))
            .collect()
    }

    fn images() -> WireFilter {
        (
            "Images".into(),
            vec![(0, "*.png".into()), (1, "image/jpeg".into())],
        )
    }

    #[test]
    fn the_options_of_open_file_become_the_pickers_request() {
        let all: WireFilter = ("Tout".into(), vec![(0, "*".into())]);
        let choice: WireChoice = (
            "encoding".into(),
            "Encodage".into(),
            vec![("utf8".into(), "UTF-8".into())],
            "utf8".into(),
        );
        let asked = options(vec![
            ("accept_label", Value::from("_Upload")),
            ("multiple", Value::from(true)),
            ("modal", Value::from(false)),
            ("filters", Value::from(vec![images(), all.clone()])),
            ("current_filter", Value::from(all)),
            ("choices", Value::from(vec![choice])),
            ("current_folder", Value::from(b"/home/e/Images\0".to_vec())),
            // Not for OpenFile: left out.
            ("current_name", Value::from("x.txt")),
            // Unknown, or of another type: left out.
            ("unknown", Value::from(1u32)),
            ("directory", Value::from("yes")),
        ]);
        let request = request(
            Mode::Open,
            "app.zen_browser.zen",
            "wayland:abc",
            "File Upload",
            &asked,
        );
        assert_eq!(request.mode, Mode::Open);
        assert_eq!(request.app_id, "app.zen_browser.zen");
        assert_eq!(request.parent.as_deref(), Some("wayland:abc"));
        assert_eq!(request.accept_label.as_deref(), Some("_Upload"));
        assert!(request.multiple && !request.directory && !request.modal);
        assert_eq!(request.filters.len(), 2);
        assert_eq!(
            request.filters[0].rules,
            vec![Rule::Glob("*.png".into()), Rule::Mime("image/jpeg".into())]
        );
        assert_eq!(request.current_filter, Some(1), "found among the filters");
        assert_eq!(request.choices[0].options[0].1, "UTF-8");
        assert_eq!(
            request.current_folder.as_deref(),
            Some(std::path::Path::new("/home/e/Images")),
            "without its null byte"
        );
        assert_eq!(request.current_name, None);
        // Nothing given: one file, modal, no parent.
        let bare = super::request(Mode::Open, "", "", "", &Options::new());
        assert!(!bare.multiple && bare.modal && bare.parent.is_none());
    }

    #[test]
    fn a_current_filter_not_in_the_list_is_added_and_save_files_keeps_proper_names() {
        let asked = options(vec![("current_filter", Value::from(images()))]);
        let request = request(Mode::Save, "", "", "", &asked);
        assert_eq!(request.filters.len(), 1);
        assert_eq!(request.current_filter, Some(0));
        let asked = options(vec![
            (
                "files",
                Value::from(vec![
                    b"a.txt\0".to_vec(),
                    b"../b.txt\0".to_vec(),
                    b"\0".to_vec(),
                    b"c\xff.txt".to_vec(),
                ]),
            ),
            (
                "current_name",
                Value::from("ignored by SaveFiles? no: kept"),
            ),
        ]);
        let request = super::request(Mode::SaveFiles, "", "", "", &asked);
        assert_eq!(
            request.files,
            vec![
                OsString::from("a.txt"),
                OsString::from_vec(b"c\xff.txt".to_vec())
            ]
        );
        let asked = options(vec![
            ("current_name", Value::from("rapport.pdf")),
            (
                "current_file",
                Value::from(b"/home/e/rapport.pdf\0".to_vec()),
            ),
            ("multiple", Value::from(true)),
        ]);
        let request = super::request(Mode::Save, "", "", "", &asked);
        assert_eq!(request.current_name.as_deref(), Some("rapport.pdf"));
        assert!(request.current_file.is_some());
        assert!(!request.multiple, "a save is one file");
    }

    fn uris(results: &Options) -> Vec<String> {
        option::<Vec<String>>(results, "uris").unwrap()
    }

    #[test]
    fn the_answer_becomes_the_results_the_frontend_reads() {
        let mut request = request(
            Mode::Open,
            "",
            "",
            "",
            &options(vec![
                ("filters", Value::from(vec![images()])),
                (
                    "choices",
                    Value::from(vec![(
                        "bom".to_owned(),
                        "BOM".to_owned(),
                        Vec::<(String, String)>::new(),
                        "false".to_owned(),
                    )]),
                ),
            ]),
        );
        let answer = Answer {
            uris: vec!["file:///a".into(), "file:///b".into()],
            choices: vec![
                ("bom".into(), "true".into()),
                ("unasked".into(), "x".into()),
            ],
            filter: Some(0),
            writable: false,
        };
        let results = results(&request, &answer);
        assert_eq!(
            uris(&results),
            ["file:///a"],
            "one file unless several asked"
        );
        assert_eq!(
            option::<Vec<(String, String)>>(&results, "choices"),
            Some(vec![("bom".into(), "true".into())])
        );
        assert_eq!(
            option::<WireFilter>(&results, "current_filter"),
            Some(images())
        );
        assert_eq!(
            option::<bool>(&results, "writable"),
            Some(false),
            "read-only"
        );
        request.multiple = true;
        assert_eq!(uris(&super::results(&request, &answer)).len(), 2);
        // A save may always be written.
        request.mode = Mode::Save;
        assert_eq!(
            option::<bool>(&super::results(&request, &answer), "writable"),
            Some(true)
        );
    }

    #[test]
    fn a_picker_that_fails_fails_one_that_answers_nothing_cancels() {
        let request = Request::default();
        let slot = Mutex::new(None);
        let failed = pick(Command::new("false"), &request, &slot, |_| ());
        assert!(matches!(failed, Err(Error::Failed(_))), "{failed:?}");
        let missing = pick(
            Command::new("/nonexistent/evidence"),
            &request,
            &slot,
            |_| (),
        );
        assert!(matches!(missing, Err(Error::Spawn(_))), "{missing:?}");
        assert!(matches!(
            pick(Command::new("true"), &request, &slot, |_| ()),
            Ok(None)
        ));
        let mut answers = Command::new("sh");
        answers.args([
            "-c",
            "cat >/dev/null; printf 'uri\\tfile:///tmp/x\\nwritable\\t1\\n'",
        ]);
        let answer = pick(answers, &request, &slot, |_| ()).unwrap().unwrap();
        assert_eq!(answer.uris, ["file:///tmp/x"]);
        assert!(answer.writable);
        // Shown, then gone wrong: the user saw it, nothing else opens.
        let mut crashes = Command::new("sh");
        crashes.args(["-c", "cat >/dev/null; printf 'shown\\n'; kill -ABRT $$"]);
        assert!(matches!(pick(crashes, &request, &slot, |_| ()), Ok(None)));
    }
}
