//! The picker: a process of its own (`sherlock-portal --pick`), a window of the shell where the
//! user chooses a screen or a window. The portal writes it the request on its standard input,
//! one line each: the application, what it may share, then each source; the picker answers on
//! its standard output with the numbers of the sources chosen, one a line, or nothing when the
//! user cancels. Fields are separated by tabs, which names never hold here (they are replaced).
//!
//! For a remote desktop (RemoteDesktop, AnyDesk) the request says which devices the
//! application would drive, whether it may be remembered, and whether it shares a screen at
//! all; the answer adds `control` when the user lets it drive them, `remember` when the choice
//! is kept, and `allow` when nothing is shared but the control is allowed.

use std::{
    io::{BufRead as _, BufReader, Read as _, Write as _},
    process::{Command, Stdio},
};

use crate::{
    capture::{Screen, Source, Window},
    screencast::{DEVICES, MONITOR, Selection, WINDOW},
};

/// The longest answer read from the picker.
const MAX_ANSWER: u64 = 4096;
/// The longest field kept from the request.
const MAX_FIELD: usize = 512;

/// What the picker is asked.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Request {
    pub app_id: String,
    pub selection: Selection,
    pub sources: Vec<Source>,
    /// The devices the application would drive (`KEYBOARD`, `POINTER`): 0, a screen share.
    pub devices: u32,
    /// Whether the application asked that the choice be remembered.
    pub persist: bool,
    /// Whether a screen or a window is shared: not for a remote control alone.
    pub cast: bool,
}

/// What the user answered.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Answer {
    pub sources: Vec<Source>,
    /// The application may drive the devices asked.
    pub control: bool,
    /// The choice is remembered: the application is not asked again.
    pub remember: bool,
}

/// A field on one line, without tabs nor line ends, bounded.
fn field(text: &str) -> String {
    let clean = text.replace(['\t', '\n', '\r'], " ");
    clean.chars().take(MAX_FIELD).collect()
}

impl Request {
    pub fn encode(&self) -> String {
        let s = &self.selection;
        let mut out = format!("app\t{}\n", field(&self.app_id));
        out.push_str(&format!(
            "select\t{}\t{}\t{}\n",
            s.types,
            u8::from(s.multiple),
            u8::from(s.cursor)
        ));
        out.push_str(&format!(
            "control\t{}\t{}\t{}\n",
            self.devices,
            u8::from(self.persist),
            u8::from(self.cast)
        ));
        for source in &self.sources {
            match source {
                Source::Screen(screen) => out.push_str(&format!(
                    "screen\t{}\t{}\n",
                    field(&screen.name),
                    field(&screen.description)
                )),
                Source::Window(window) => out.push_str(&format!(
                    "window\t{}\t{}\t{}\n",
                    field(&window.identifier),
                    field(&window.app_id),
                    field(&window.title)
                )),
            }
        }
        out
    }

    /// Reads a request; lines it does not know are left out.
    pub fn decode(text: &str) -> Self {
        let mut request = Request {
            app_id: String::new(),
            selection: Selection::default(),
            sources: Vec::new(),
            devices: 0,
            persist: false,
            cast: true,
        };
        for line in text.lines() {
            let parts: Vec<&str> = line.split('\t').collect();
            match parts.as_slice() {
                ["app", app_id] => request.app_id = field(app_id),
                ["select", types, multiple, cursor] => {
                    request.selection = Selection {
                        types: types.parse::<u32>().unwrap_or(MONITOR) & (MONITOR | WINDOW),
                        multiple: *multiple == "1",
                        cursor: *cursor == "1",
                    }
                }
                ["control", devices, persist, cast] => {
                    request.devices = devices.parse::<u32>().unwrap_or(0) & DEVICES;
                    request.persist = *persist == "1";
                    request.cast = *cast != "0";
                }
                ["screen", name, description] => request.sources.push(Source::Screen(Screen {
                    name: field(name),
                    description: field(description),
                })),
                ["window", identifier, app_id, title] => {
                    request.sources.push(Source::Window(Window {
                        identifier: field(identifier),
                        app_id: field(app_id),
                        title: field(title),
                    }))
                }
                _ => {}
            }
        }
        request
    }

    /// The sources the user may choose from: those of the kinds asked for.
    pub fn offered(&self) -> impl Iterator<Item = (usize, &Source)> {
        let types = self.selection.types;
        self.sources
            .iter()
            .enumerate()
            .filter(move |(_, s)| match s {
                Source::Screen(_) => types & MONITOR != 0,
                Source::Window(_) => types & WINDOW != 0,
            })
    }
}

/// What the answer `text` chose among what `request` offered: `None` if it chose nothing or
/// something not offered, more than one source unless several were allowed, or for a remote
/// control alone without `allow`. `control` counts only when devices were asked, `remember`
/// only when the application asked it.
pub fn chosen(request: &Request, text: &str) -> Option<Answer> {
    let mut answer = Answer {
        sources: Vec::new(),
        control: false,
        remember: false,
    };
    let mut allow = false;
    for line in text.lines().map(str::trim).filter(|l| !l.is_empty()) {
        match line {
            "control" => answer.control = request.devices != 0,
            "remember" => answer.remember = request.persist,
            "allow" => allow = true,
            _ => {
                let index: usize = line.parse().ok()?;
                let (_, source) = request.offered().find(|(i, _)| *i == index)?;
                if !answer.sources.contains(source) {
                    answer.sources.push(source.clone());
                }
            }
        }
    }
    if !request.cast {
        return (allow && answer.control && answer.sources.is_empty()).then_some(answer);
    }
    let allowed = if request.selection.multiple {
        usize::MAX
    } else {
        1
    };
    let sources = answer.sources.len();
    (sources > 0 && sources <= allowed).then_some(answer)
}

/// The lines the picker writes for `answer`: the numbers of the sources chosen, then what
/// else the user said. Nothing: cancelled.
pub fn answer_lines(chosen: &[usize], control: bool, remember: bool, cast: bool) -> Vec<String> {
    let mut lines: Vec<String> = chosen.iter().map(usize::to_string).collect();
    if !cast {
        lines.push(String::from("allow"));
    }
    if control {
        lines.push(String::from("control"));
    }
    if remember {
        lines.push(String::from("remember"));
    }
    lines
}

/// Why the picker gave no answer: the request then fails rather than looking cancelled.
#[derive(Debug, thiserror::Error)]
pub enum Error {
    #[error("the picker cannot start: {0}")]
    Spawn(#[from] std::io::Error),
    /// It could not show (no compositor, no layer shell) or it died: its own log says why.
    #[error("the picker failed ({0}), see its log above")]
    Failed(std::process::ExitStatus),
}

/// Asks through the picker that `command` starts: the request on its standard input, the
/// answer on its standard output. A picker that ends in failure, a panic included, fails the
/// request.
pub fn pick_with(mut command: Command, request: &Request) -> Result<Option<Answer>, Error> {
    let mut child = command
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .spawn()?;
    if let Some(mut stdin) = child.stdin.take() {
        let _ = stdin.write_all(request.encode().as_bytes());
    }
    let mut answer = String::new();
    if let Some(stdout) = child.stdout.take() {
        let _ = BufReader::new(stdout.take(MAX_ANSWER)).read_to_string(&mut answer);
    }
    let status = child.wait()?;
    if !status.success() {
        return Err(Error::Failed(status));
    }
    Ok(chosen(request, &answer))
}

/// The request the picker reads on its standard input, bounded.
pub fn read_request() -> Request {
    let mut text = String::new();
    let stdin = std::io::stdin().lock();
    for line in BufReader::new(stdin)
        .take(1 << 20)
        .lines()
        .map_while(Result::ok)
    {
        text.push_str(&line);
        text.push('\n');
    }
    Request::decode(&text)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn request() -> Request {
        Request {
            app_id: String::from("com.discordapp.Discord"),
            selection: Selection {
                types: MONITOR | WINDOW,
                multiple: false,
                cursor: true,
            },
            sources: vec![
                Source::Screen(Screen {
                    name: String::from("eDP-1"),
                    description: String::from("Built-in\tscreen"),
                }),
                Source::Window(Window {
                    identifier: String::from("a1b2"),
                    app_id: String::from("firefox"),
                    title: String::from("Notes\nand more"),
                }),
            ],
            devices: 0,
            persist: false,
            cast: true,
        }
    }

    fn sources(answer: Option<Answer>) -> Option<Vec<Source>> {
        answer.map(|a| a.sources)
    }

    #[test]
    fn a_request_reads_back_without_tabs_nor_line_ends() {
        let decoded = Request::decode(&request().encode());
        assert_eq!(decoded.app_id, "com.discordapp.Discord");
        assert_eq!(decoded.selection, request().selection);
        let Source::Window(window) = &decoded.sources[1] else {
            panic!("a window");
        };
        assert_eq!(window.title, "Notes and more");
        let Source::Screen(screen) = &decoded.sources[0] else {
            panic!("a screen");
        };
        assert_eq!(screen.description, "Built-in screen");
    }

    #[test]
    fn the_answer_chooses_among_what_is_offered() {
        let mut request = request();
        assert_eq!(
            sources(chosen(&request, "1\n")),
            Some(vec![request.sources[1].clone()])
        );
        // Nothing, garbage, a number out of range, or two when one is allowed: cancelled.
        for answer in ["", "x", "7", "0\n1\n", "control", "allow"] {
            assert_eq!(chosen(&request, answer), None, "{answer:?}");
        }
        // A screen share: neither control nor remember counts.
        let answer = chosen(&request, "0\ncontrol\nremember").unwrap();
        assert!(!answer.control && !answer.remember);
        // Screens only: the window is not offered.
        request.selection.types = MONITOR;
        assert_eq!(chosen(&request, "1"), None);
        request.selection.multiple = true;
        assert_eq!(chosen(&request, "0\n0\n").map(|c| c.sources.len()), Some(1));
    }

    #[test]
    fn a_picker_that_fails_fails_the_request_and_one_that_answers_nothing_cancels() {
        let request = request();
        // Ended in failure (a panic ends with 101): an error, not a cancel.
        let failed = pick_with(Command::new("false"), &request);
        assert!(matches!(failed, Err(Error::Failed(_))), "{failed:?}");
        let missing = pick_with(Command::new("/nonexistent/picker"), &request);
        assert!(matches!(missing, Err(Error::Spawn(_))), "{missing:?}");
        // Ended well without an answer: the user cancelled.
        assert!(matches!(
            pick_with(Command::new("true"), &request),
            Ok(None)
        ));
        // The answer on its standard output.
        let mut answers = Command::new("sh");
        answers.args(["-c", "cat >/dev/null; echo 1"]);
        let chosen = pick_with(answers, &request).unwrap();
        assert_eq!(sources(chosen), Some(vec![request.sources[1].clone()]));
    }

    #[test]
    fn a_remote_desktop_says_its_devices_and_the_answer_its_control() {
        let mut request = request();
        request.devices = 3;
        request.persist = true;
        let decoded = Request::decode(&request.encode());
        assert_eq!(
            (decoded.devices, decoded.persist, decoded.cast),
            (3, true, true)
        );
        // A screen, the control and the choice remembered.
        let lines = answer_lines(&[0], true, true, true).join("\n");
        let answer = chosen(&request, &lines).unwrap();
        assert_eq!(answer.sources, vec![request.sources[0].clone()]);
        assert!(answer.control && answer.remember);
        // The control refused: the screen alone.
        let answer = chosen(&request, "0").unwrap();
        assert!(!answer.control && !answer.remember);
        // A remote control alone: allowed with `allow` and `control`, never with a source.
        request.cast = false;
        let decoded = Request::decode(&request.encode());
        assert!(!decoded.cast);
        let lines = answer_lines(&[], true, false, false).join("\n");
        let answer = chosen(&request, &lines).unwrap();
        assert!(answer.control && answer.sources.is_empty());
        for refused in ["", "allow", "control", "0\nallow\ncontrol"] {
            assert_eq!(chosen(&request, refused), None, "{refused:?}");
        }
        // Unknown devices are dropped.
        let odd = Request::decode("control\t12\t0\t1\n");
        assert_eq!(odd.devices, 0);
    }
}
