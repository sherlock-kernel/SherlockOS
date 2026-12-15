//! polkit's helper heard line by line (lot UX-01): what the desktop's agent needs to show a
//! fingerprint reader waiting, or a message of PAM, before the password is typed.
//!
//! `admin::answer` gives the helper a password it already has. Here the helper starts as soon
//! as the question shows, as polkit's own library does: each of its lines comes as a `Heard`,
//! and the password is handed over when PAM asks for it, or never when a fingerprint was
//! enough. Nothing is checked here: PAM, through the helper, says whether it is right.
//!
//! The helper writes its texts through GLib's `g_strescape` (a « é » comes as `\303\251`):
//! `unescape` reads them back.

use std::io::{BufRead, BufReader, Read, Write};
use std::os::unix::net::UnixStream;
use std::process::{Child, Command, Stdio};
use std::sync::mpsc::{Receiver, Sender, channel};
use std::sync::{Arc, Mutex};

use futures::channel::mpsc::{UnboundedReceiver, UnboundedSender, unbounded};

use crate::admin::Helper;
use crate::secret::Secret;

/// The longest line read from the helper, in bytes: a PAM message is a sentence.
const MAX_LINE: u64 = 4096;
/// The longest text kept of one line, in characters.
const MAX_TEXT: usize = 300;

/// What the helper said.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Heard {
    /// PAM tells something (`PAM_TEXT_INFO`): « Place your finger on the fingerprint reader ».
    Info(String),
    /// PAM reports a problem (`PAM_ERROR_MSG`).
    Error(String),
    /// PAM asks for the password: the conversation waits for `Conversation::answer`.
    Prompt,
    /// The helper ended: `true` when it said `SUCCESS`.
    Done(bool),
}

/// How a running helper is ended early.
enum Stop {
    Program(Arc<Mutex<Child>>),
    Socket(UnixStream),
}

/// A helper running for one question. Dropped, it ends the helper.
pub struct Conversation {
    answers: Sender<Secret>,
    stop: Stop,
}

impl std::fmt::Debug for Conversation {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("Conversation")
    }
}

impl Conversation {
    /// The password for the prompt the helper made, or will make.
    pub fn answer(&self, password: Secret) {
        let _ = self.answers.send(password);
    }

    /// Ends the helper: the question was cancelled.
    pub fn stop(&self) {
        match &self.stop {
            Stop::Program(child) => {
                if let Ok(mut child) = child.lock() {
                    let _ = child.kill();
                }
            }
            Stop::Socket(stream) => {
                let _ = stream.shutdown(std::net::Shutdown::Both);
            }
        }
    }
}

impl Drop for Conversation {
    fn drop(&mut self) {
        self.stop();
    }
}

/// Starts the helper for `user` and polkit's `cookie`: what it says comes on the receiver, which
/// ends after `Heard::Done`.
pub fn start(
    helper: &Helper,
    user: &str,
    cookie: &str,
) -> std::io::Result<(Conversation, UnboundedReceiver<Heard>)> {
    let (heard, receiver) = unbounded();
    let (answers, asked) = channel();
    let stop = match helper {
        Helper::Socket(path) => {
            let stream = UnixStream::connect(path)?;
            let mut writer = stream.try_clone()?;
            writer.write_all(format!("{user}\n{cookie}\n").as_bytes())?;
            let reader = stream.try_clone()?;
            spawn(move || converse(BufReader::new(reader), writer, &asked, &heard))?;
            Stop::Socket(stream)
        }
        Helper::Program(path) => {
            let mut child = Command::new(path)
                .arg(user)
                .stdin(Stdio::piped())
                .stdout(Stdio::piped())
                .stderr(Stdio::null())
                .spawn()?;
            let (Some(mut stdin), Some(stdout)) = (child.stdin.take(), child.stdout.take()) else {
                let _ = child.kill();
                let _ = child.wait();
                return Err(std::io::Error::other("the helper has no pipes"));
            };
            stdin.write_all(format!("{cookie}\n").as_bytes())?;
            let child = Arc::new(Mutex::new(child));
            let reaped = child.clone();
            spawn(move || {
                converse(BufReader::new(stdout), stdin, &asked, &heard);
                // Ended, or stopped: no zombie is left.
                if let Ok(mut child) = reaped.lock() {
                    let _ = child.kill();
                    let _ = child.wait();
                }
            })?;
            Stop::Program(child)
        }
    };
    Ok((Conversation { answers, stop }, receiver))
}

/// On a thread of its own: PAM may take seconds, a fingerprint reader half a minute.
fn spawn(run: impl FnOnce() + Send + 'static) -> std::io::Result<()> {
    std::thread::Builder::new()
        .name("polkit-helper".into())
        .spawn(run)
        .map(drop)
}

/// The helper's lines (`polkitagenthelper-pam.c`), until it ends or nobody listens any more.
/// `Heard::Done` is always the last word.
fn converse(
    mut lines: impl BufRead,
    mut writer: impl Write,
    answers: &Receiver<Secret>,
    heard: &UnboundedSender<Heard>,
) {
    let mut done = false;
    loop {
        let mut line = Vec::new();
        match lines.by_ref().take(MAX_LINE).read_until(b'\n', &mut line) {
            Ok(0) | Err(_) => break,
            Ok(_) => {}
        }
        let line = String::from_utf8_lossy(&line);
        let line = line.trim_end_matches(['\n', '\r']);
        let said = if line.starts_with("PAM_PROMPT_ECHO_OFF")
            || line.starts_with("PAM_PROMPT_ECHO_ON")
        {
            if heard.unbounded_send(Heard::Prompt).is_err() {
                break;
            }
            // Until the password is typed; the question cancelled, nobody sends any more.
            let Ok(password) = answers.recv() else {
                break;
            };
            // One buffer of its exact size, wiped once sent.
            let answer = Secret::new(format!("{}\n", password.as_str()));
            if writer.write_all(answer.as_str().as_bytes()).is_err() || writer.flush().is_err() {
                break;
            }
            continue;
        } else if let Some(text) = line.strip_prefix("PAM_ERROR_MSG") {
            Heard::Error(shown(text))
        } else if let Some(text) = line.strip_prefix("PAM_TEXT_INFO") {
            Heard::Info(shown(text))
        } else {
            // SUCCESS, FAILURE, or anything unknown, which is a failure.
            done = true;
            Heard::Done(line.starts_with("SUCCESS"))
        };
        if heard.unbounded_send(said).is_err() || done {
            break;
        }
    }
    if !done {
        let _ = heard.unbounded_send(Heard::Done(false));
    }
}

/// A text of the helper as shown: unescaped, on one line, bounded.
fn shown(text: &str) -> String {
    let text = unescape(text.trim());
    let clean: String = text
        .chars()
        .filter(|c| !crate::names::hidden(*c))
        .take(MAX_TEXT)
        .collect();
    clean.trim().to_owned()
}

/// Reads back a text written by GLib's `g_strescape`: `\n`, `\t`, `\"`, `\\` and the bytes
/// above ASCII as three octal digits. What is not valid UTF-8 afterwards is replaced.
pub fn unescape(text: &str) -> String {
    let bytes = text.as_bytes();
    let mut out = Vec::with_capacity(bytes.len());
    let mut i = 0;
    while i < bytes.len() {
        if bytes[i] != b'\\' || i + 1 >= bytes.len() {
            out.push(bytes[i]);
            i += 1;
            continue;
        }
        let next = bytes[i + 1];
        let octal = |b: u8| (b'0'..=b'7').contains(&b);
        if octal(next) {
            let mut value = 0u32;
            let mut read = 0;
            while read < 3 && i + 1 + read < bytes.len() && octal(bytes[i + 1 + read]) {
                value = value * 8 + u32::from(bytes[i + 1 + read] - b'0');
                read += 1;
            }
            out.push((value & 0xFF) as u8);
            i += 1 + read;
            continue;
        }
        out.push(match next {
            b'n' => b'\n',
            b't' => b'\t',
            b'r' => b'\r',
            b'b' => 0x08,
            b'f' => 0x0C,
            b'v' => 0x0B,
            other => other,
        });
        i += 2;
    }
    String::from_utf8_lossy(&out).into_owned()
}

/// Whether a message of PAM speaks of a fingerprint reader (`pam_fprintd`'s lines, in English
/// or in French): the agent then says it in its own words, with the reader's glyph.
pub fn about_fingerprint(text: &str) -> bool {
    let text = text.to_lowercase();
    ["finger", "doigt", "empreinte", "swipe"]
        .iter()
        .any(|word| text.contains(word))
}

#[cfg(test)]
mod tests {
    use futures::StreamExt as _;

    use super::*;

    fn all(lines: &str, passwords: &[&str]) -> (Vec<Heard>, Vec<u8>) {
        let (heard, mut receiver) = unbounded();
        let (answers, asked) = channel();
        for password in passwords {
            answers.send(Secret::new((*password).into())).unwrap();
        }
        drop(answers);
        let mut sent = Vec::new();
        converse(lines.as_bytes(), &mut sent, &asked, &heard);
        drop(heard);
        let said = zbus::block_on(async {
            let mut said = Vec::new();
            while let Some(one) = receiver.next().await {
                said.push(one);
            }
            said
        });
        (said, sent)
    }

    #[test]
    fn a_fingerprint_is_enough_and_the_password_is_never_asked() {
        let lines = "PAM_TEXT_INFO Place your finger on the fingerprint reader\nSUCCESS\n";
        let (said, sent) = all(lines, &[]);
        assert_eq!(
            said,
            [
                Heard::Info("Place your finger on the fingerprint reader".into()),
                Heard::Done(true)
            ]
        );
        assert!(sent.is_empty());
        let Heard::Info(text) = &said[0] else {
            panic!("an info");
        };
        assert!(about_fingerprint(text));
        assert!(about_fingerprint("Posez votre doigt sur le lecteur"));
        assert!(!about_fingerprint("Password: "));
    }

    #[test]
    fn the_password_goes_when_pam_asks_and_the_end_is_heard() {
        let lines = "PAM_PROMPT_ECHO_OFF Password: \nPAM_ERROR_MSG nope\nFAILURE\n";
        let (said, sent) = all(lines, &["motdepasse"]);
        assert_eq!(
            said,
            [
                Heard::Prompt,
                Heard::Error("nope".into()),
                Heard::Done(false)
            ]
        );
        assert_eq!(sent, b"motdepasse\n");
        // Cancelled while PAM waits: nothing is sent, and the end is a failure.
        let (said, sent) = all("PAM_PROMPT_ECHO_OFF Password: \nSUCCESS\n", &[]);
        assert_eq!(said, [Heard::Prompt, Heard::Done(false)]);
        assert!(sent.is_empty());
        // A helper that leaves without a word, or says anything else, failed.
        assert_eq!(all("", &[]).0, [Heard::Done(false)]);
        assert_eq!(all("WHAT\n", &[]).0, [Heard::Done(false)]);
    }

    #[test]
    fn the_helpers_texts_are_read_back_and_cleaned() {
        assert_eq!(unescape(r"Mot de passe\302\240:"), "Mot de passe\u{a0}:");
        assert_eq!(unescape(r"\303\251chec"), "échec");
        assert_eq!(unescape(r#"a\"b\\c\td"#), "a\"b\\c\td");
        assert_eq!(unescape("plain"), "plain");
        assert_eq!(unescape("ends\\"), "ends\\");
        // Shown on one line, without what would draw a second one or turn the text around.
        assert_eq!(shown(r" Hello\nworld\342\200\256 "), "Helloworld");
        assert_eq!(shown(&"x".repeat(900)).chars().count(), MAX_TEXT);
    }

    #[test]
    fn a_program_helper_is_heard_and_stopped() {
        use std::os::unix::fs::PermissionsExt as _;
        let dir = std::env::temp_dir().join(format!("conversation-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let script = dir.join("helper");
        std::fs::write(
            &script,
            "#!/bin/sh\nread cookie\necho 'PAM_TEXT_INFO hello'\n\
             echo 'PAM_PROMPT_ECHO_OFF Password: '\nread password\n\
             if [ \"$password\" = juste ]; then echo SUCCESS; else echo FAILURE; fi\n",
        )
        .unwrap();
        std::fs::set_permissions(&script, std::fs::Permissions::from_mode(0o755)).unwrap();
        let helper = Helper::Program(script);
        let (conversation, mut heard) = start(&helper, "camille", "cookie").unwrap();
        let next = |heard: &mut UnboundedReceiver<Heard>| zbus::block_on(heard.next());
        assert_eq!(next(&mut heard), Some(Heard::Info("hello".into())));
        assert_eq!(next(&mut heard), Some(Heard::Prompt));
        conversation.answer(Secret::new("juste".into()));
        assert_eq!(next(&mut heard), Some(Heard::Done(true)));
        assert_eq!(next(&mut heard), None);
        // Stopped while PAM waits: it ends as a failure, at once.
        let (conversation, mut heard) = start(&helper, "camille", "cookie").unwrap();
        assert_eq!(next(&mut heard), Some(Heard::Info("hello".into())));
        assert_eq!(next(&mut heard), Some(Heard::Prompt));
        drop(conversation);
        assert_eq!(next(&mut heard), Some(Heard::Done(false)));
        let _ = std::fs::remove_dir_all(&dir);
    }
}
