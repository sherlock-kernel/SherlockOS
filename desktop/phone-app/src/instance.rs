//! One « Téléphone » at a time: the first one owns `org.sherlockos.PhoneApp` on the session bus;
//! a second one (the service's « Répondre », the launcher) hands it its arguments through
//! `Open(args)` and leaves. Only the arguments below are understood; anything else opens the
//! window as it is.

use std::sync::{Mutex, OnceLock, PoisonError};

use iced::futures::Stream;
use iced::futures::channel::mpsc;

/// The name, object and interface of the application on the session bus.
pub const NAME: &str = "org.sherlockos.PhoneApp";
pub const PATH: &str = "/org/sherlockos/PhoneApp";
pub const INTERFACE: &str = "org.sherlockos.PhoneApp1";
/// The most arguments read from another instance, and the longest one.
const MAX_ARGS: usize = 8;
const MAX_ARG: usize = 256;

/// What the command line asks.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Open {
    /// Nothing in particular: the window as it is.
    Window,
    /// `--conversation <key>`: that conversation.
    Conversation(String),
    /// `--messages`: the conversations.
    Messages,
    /// `--call`: the call under way.
    Call,
}

impl Open {
    /// The request of `args` (without the program's name).
    pub fn parse(args: impl IntoIterator<Item = String>) -> Self {
        let mut args = args.into_iter().take(MAX_ARGS);
        while let Some(arg) = args.next() {
            match arg.as_str() {
                "--conversation" => {
                    return match args.next() {
                        Some(key) if !key.is_empty() && key.len() <= MAX_ARG => {
                            Self::Conversation(key)
                        }
                        _ => Self::Messages,
                    };
                }
                "--messages" => return Self::Messages,
                "--call" => return Self::Call,
                _ => {}
            }
        }
        Self::Window
    }

    /// Back to arguments, for the first instance.
    pub fn args(&self) -> Vec<String> {
        match self {
            Self::Window => Vec::new(),
            Self::Conversation(key) => vec!["--conversation".into(), key.clone()],
            Self::Messages => vec!["--messages".into()],
            Self::Call => vec!["--call".into()],
        }
    }
}

/// The requests of other instances, until the application takes them.
static ASKED: OnceLock<Mutex<Option<mpsc::UnboundedReceiver<Open>>>> = OnceLock::new();
/// The connection that owns the name, kept for the life of the program.
static OWNER: OnceLock<zbus::blocking::Connection> = OnceLock::new();

struct Instance(mpsc::UnboundedSender<Open>);

#[zbus::interface(name = "org.sherlockos.PhoneApp1")]
impl Instance {
    /// Another « Téléphone » was started with `args`: this one shows what they ask.
    fn open(&self, args: Vec<String>) {
        let args = args.into_iter().map(|a| a.chars().take(MAX_ARG).collect());
        let _ = self.0.unbounded_send(Open::parse(args));
    }
}

/// What starting found.
#[derive(Debug, PartialEq, Eq)]
pub enum Start {
    /// This is the first one: it listens (or no bus could be reached).
    First,
    /// Another one runs, and was handed the request: this one leaves.
    Handed,
}

/// Hands `open` to a « Téléphone » already on `bus`, or becomes the one that owns the name.
pub fn start(bus: zbus::blocking::Connection, open: &Open) -> Start {
    let (sender, receiver) = mpsc::unbounded();
    let served = bus.object_server().at(PATH, Instance(sender));
    if let Err(error) = served {
        tracing::warn!(%error, "another instance cannot reach this one");
        return Start::First;
    }
    let flags = zbus::fdo::RequestNameFlags::DoNotQueue.into();
    match bus.request_name_with_flags(NAME, flags) {
        // zbus answers `Exists` with `NameTaken`.
        Err(zbus::Error::NameTaken) => {
            let handed =
                bus.call_method(Some(NAME), PATH, Some(INTERFACE), "Open", &(open.args(),));
            match handed {
                Ok(_) => return Start::Handed,
                Err(error) => tracing::warn!(%error, "the running instance did not answer"),
            }
        }
        Ok(_) => {
            let _ = ASKED.set(Mutex::new(Some(receiver)));
            let _ = OWNER.set(bus);
        }
        Err(error) => tracing::warn!(%error, "the instance's name cannot be owned"),
    }
    Start::First
}

/// The requests of other instances; nothing when this one does not listen.
pub fn asked() -> impl Stream<Item = Open> {
    let taken = ASKED
        .get()
        .and_then(|m| m.lock().unwrap_or_else(PoisonError::into_inner).take());
    match taken {
        Some(receiver) => iced::futures::stream::StreamExt::boxed(receiver),
        None => iced::futures::stream::StreamExt::boxed(iced::futures::stream::pending()),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn args(words: &[&str]) -> Vec<String> {
        words.iter().map(|w| (*w).to_owned()).collect()
    }

    #[test]
    fn the_arguments_say_what_to_open() {
        assert_eq!(Open::parse(args(&[])), Open::Window);
        assert_eq!(
            Open::parse(args(&["--conversation", "612345678"])),
            Open::Conversation("612345678".into())
        );
        assert_eq!(Open::parse(args(&["--conversation"])), Open::Messages);
        assert_eq!(Open::parse(args(&["--conversation", ""])), Open::Messages);
        assert_eq!(Open::parse(args(&["--messages"])), Open::Messages);
        assert_eq!(Open::parse(args(&["--call"])), Open::Call);
        assert_eq!(Open::parse(args(&["--other", "--call"])), Open::Call);
        let long = "1".repeat(MAX_ARG + 1);
        assert_eq!(
            Open::parse(vec!["--conversation".into(), long]),
            Open::Messages
        );
        for open in [
            Open::Window,
            Open::Messages,
            Open::Call,
            Open::Conversation("k".into()),
        ] {
            assert_eq!(Open::parse(open.args()), open);
        }
    }
}
