//! « Serveurs MCP » on the Sherlock page (lot A-44, ADR 0070): the user's own MCP servers, in
//! `$XDG_CONFIG_HOME/sherlock/mcp.json` (Claude Desktop's shape), read and written by
//! `sherlock_mcp`'s functions off the interface thread. Each server is switched on or off,
//! checked (`sherlockd --mcp-check`, its tools and the time it took), its tools switched one by
//! one, its log read, removed with a second press; a server is added by its command line, and
//! Claude Desktop's servers are imported. Each change is made on the file as it is when it is
//! written, as the memory's are (lot A-23c): what changed meanwhile, by hand, stays.

use std::collections::BTreeMap;
use std::path::PathBuf;
use std::time::{Duration, Instant};

use iced::Task;
use sherlock_mcp::{Config, Problem, Server, Transport};
use sherlock_ui::control_room::texts as t;

use crate::app::Message;

/// The end of a server's log shown, in bytes.
pub const LOG_SHOWN: u64 = 4 * 1024;

/// What the card shows and does.
#[derive(Debug, Clone, Default)]
pub struct Mcp {
    /// The file; `None` without a configuration folder.
    pub path: Option<PathBuf>,
    /// The file once read, or why it cannot be.
    pub file: Option<Result<Config, String>>,
    /// Claude Desktop's file, when it is there: « Importer de Claude Desktop ».
    pub claude_desktop: Option<PathBuf>,
    /// The last check of each server, by name.
    pub checks: BTreeMap<String, Check>,
    /// The server whose tools and log show, and its log once read.
    pub open: Option<String>,
    pub log: Option<String>,
    /// The server to remove at the next press of « Retirer ? ».
    pub removing: Option<String>,
    /// The form « Ajouter un serveur », while it shows.
    pub form: Option<Form>,
    /// What the last import or write said.
    pub notice: Option<String>,
    /// `sherlockd`, which checks a server.
    pub sherlockd: PathBuf,
    /// Whether the tokens of the servers at an address go to the session's keyring (lot
    /// A-57): never in the tests, which must not touch the owner's.
    pub keyring: bool,
}

/// The check of a server.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Check {
    Running,
    /// Its tools, by its own names, with their descriptions, and how long it took.
    Done(Vec<(String, String)>, Duration),
    Failed(String),
}

/// The form of a new server.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Form {
    pub name: String,
    /// A command line, or the address of a server (lot A-57).
    pub command: String,
    pub env: String,
    /// A server at an address: its access token, kept in the keyring, never in the file.
    pub token: String,
    pub problem: Option<&'static str>,
}

impl Form {
    /// Whether it names a server at an address rather than a command.
    pub fn address(&self) -> bool {
        let command = self.command.trim_start();
        ["https://", "http://"].iter().any(|scheme| {
            command
                .get(..scheme.len())
                .is_some_and(|s| s.eq_ignore_ascii_case(scheme))
        })
    }
}

/// A change of the card.
#[derive(Debug, Clone)]
pub enum Change {
    Read(Result<Config, String>, Option<PathBuf>),
    Switch(String, bool),
    Tool(String, String, bool),
    Check(String),
    Checked(String, Check),
    Open(String),
    Log(String, String),
    Remove(String),
    Add,
    Name(String),
    Command(String),
    Env(String),
    Token(String),
    Save,
    Cancel,
    Import,
    OpenFile,
    Written(Result<(Config, Option<String>), String>),
    /// Whether the keyring kept the token of a server (lot A-57).
    TokenKept(bool),
}

/// A change of the file, made on the file as it is when written.
#[derive(Debug, Clone)]
pub enum Edit {
    Put(Server),
    Remove(String),
    Switch(String, bool),
    Tool(String, String, bool),
    /// Claude Desktop's servers not here yet.
    Import(PathBuf),
}

impl Edit {
    /// Applies it to `file`; what to say, for an import.
    pub fn apply(self, file: &mut Config) -> Result<Option<String>, String> {
        match self {
            Self::Put(server) => file.put(&server).map_err(|p| problem(p).to_owned())?,
            Self::Remove(name) => {
                file.remove(&name);
            }
            Self::Switch(name, on) => {
                file.set_disabled(&name, !on);
            }
            Self::Tool(name, tool, on) => {
                file.set_tool(&name, &tool, on);
            }
            Self::Import(path) => {
                let theirs = Config::read(&path).map_err(|e| e.to_string())?;
                let taken = file.import(&theirs);
                return Ok(Some(t::mcp_imported(taken.len())));
            }
        }
        Ok(None)
    }
}

fn mcp(change: Change) -> Message {
    Message::Mcp(change)
}

/// Why an entry is left out, in words.
pub fn problem(problem: Problem) -> &'static str {
    match problem {
        Problem::Name => t::MCP_INVALID_NAME.get(),
        Problem::Reserved => t::MCP_RESERVED.get(),
        Problem::Invalid => t::MCP_INVALID.get(),
        Problem::TooMany => t::MCP_TOO_MANY.get(),
        Problem::Address => t::MCP_BAD_ADDRESS.get(),
    }
}

/// `sherlockd`: beside the session's programs (`SHERLOCKOS_BIN`), or in the `PATH`.
pub fn sherlockd() -> PathBuf {
    std::env::var_os("SHERLOCKOS_BIN")
        .map(|dir| PathBuf::from(dir).join("sherlockd"))
        .filter(|path| path.is_file())
        .unwrap_or_else(|| PathBuf::from("sherlockd"))
}

/// The words of a command line, as a shell splits them without expanding anything: spaces part
/// them, `'…'` and `"…"` keep spaces, `\` takes the next character. `None` for a quote left
/// open, or nothing at all.
pub fn words(line: &str) -> Option<Vec<String>> {
    let mut words = Vec::new();
    let mut word: Option<String> = None;
    let mut chars = line.chars();
    while let Some(c) = chars.next() {
        match c {
            ' ' | '\t' => {
                if let Some(done) = word.take() {
                    words.push(done);
                }
            }
            '\'' | '"' => {
                let current = word.get_or_insert_with(String::new);
                loop {
                    match chars.next()? {
                        end if end == c => break,
                        '\\' if c == '"' => current.push(chars.next()?),
                        other => current.push(other),
                    }
                }
            }
            '\\' => word.get_or_insert_with(String::new).push(chars.next()?),
            other => word.get_or_insert_with(String::new).push(other),
        }
    }
    words.extend(word);
    (!words.is_empty()).then_some(words)
}

/// The variables of the form: `NAME=value` words.
pub fn variables(line: &str) -> Option<Vec<(String, String)>> {
    if line.trim().is_empty() {
        return Some(Vec::new());
    }
    words(line)?
        .into_iter()
        .map(|word| {
            let (name, value) = word.split_once('=')?;
            let valid = name
                .chars()
                .next()
                .is_some_and(|c| c.is_ascii_alphabetic() || c == '_')
                && name.chars().all(|c| c.is_ascii_alphanumeric() || c == '_');
            valid.then(|| (name.to_owned(), value.to_owned()))
        })
        .collect()
}

/// A command line as shown: its words, quoted when they hold a space.
pub fn command_line(command: &str, args: &[String]) -> String {
    std::iter::once(command)
        .chain(args.iter().map(String::as_str))
        .map(|word| {
            if word.is_empty() || word.contains([' ', '\t', '"', '\'']) {
                format!("\"{}\"", word.replace('\\', "\\\\").replace('"', "\\\""))
            } else {
                word.to_owned()
            }
        })
        .collect::<Vec<_>>()
        .join(" ")
}

/// Seconds with one decimal, as the session writes numbers.
fn seconds(took: Duration) -> String {
    sherlock_ui::i18n::Region::current().number(took.as_secs_f64(), 1)
}

impl Mcp {
    /// The user's file, and Claude Desktop's.
    pub fn of_session() -> Self {
        Self {
            keyring: true,
            ..Self::at(Config::path(), Config::claude_desktop())
        }
    }

    pub fn at(path: Option<PathBuf>, claude_desktop: Option<PathBuf>) -> Self {
        Self {
            path,
            claude_desktop,
            sherlockd: sherlockd(),
            ..Self::default()
        }
    }

    /// Reads the file again, and whether Claude Desktop's is there, off the interface thread.
    pub fn read(&self) -> Task<Message> {
        let Some(path) = self.path.clone() else {
            return Task::none();
        };
        let claude = self.claude_desktop.clone();
        Task::perform(
            async move {
                let file = Config::read(&path).map_err(|e| e.to_string());
                (file, claude.filter(|c| c.is_file()))
            },
            |(file, claude)| mcp(Change::Read(file, claude)),
        )
    }

    /// `edit` made on the file as it is now, off the interface thread.
    fn write(&self, edit: Edit) -> Task<Message> {
        let Some(path) = self.path.clone() else {
            return Task::none();
        };
        Task::perform(
            async move {
                let mut file = Config::read(&path).map_err(|e| e.to_string())?;
                let said = edit.apply(&mut file)?;
                file.write(&path).map_err(|e| e.to_string())?;
                Ok((file, said))
            },
            |written| mcp(Change::Written(written)),
        )
    }

    /// `sherlockd --mcp-check <name>` on a thread of its own: a server may take a minute to
    /// start (`npx` downloads it first).
    fn check(&self, name: String) -> Task<Message> {
        let program = self.sherlockd.clone();
        let (sender, receiver) = iced::futures::channel::oneshot::channel();
        let asked = name.clone();
        let spawned = std::thread::Builder::new()
            .name("mcp-check".into())
            .spawn(move || {
                let _ = sender.send(run_check(&program, &asked));
            });
        if let Err(error) = spawned {
            let check = Check::Failed(error.to_string());
            return Task::done(mcp(Change::Checked(name, check)));
        }
        Task::perform(receiver, move |check| {
            let check = check.unwrap_or_else(|_| Check::Failed(String::from("stopped")));
            mcp(Change::Checked(name.clone(), check))
        })
    }

    /// The end of the log of `name`, off the interface thread.
    fn read_log(name: String) -> Task<Message> {
        Task::perform(
            async move {
                let tail = sherlock_mcp::log_path(&name)
                    .and_then(|path| sherlock_mcp::log_tail(&path, LOG_SHOWN).ok())
                    .unwrap_or_default();
                (name, tail)
            },
            |(name, tail)| mcp(Change::Log(name, tail)),
        )
    }

    /// The file as last read, when it could be.
    pub fn config(&self) -> Option<&Config> {
        self.file.as_ref().and_then(|f| f.as_ref().ok())
    }

    pub fn update(&mut self, change: Change) -> Task<Message> {
        if !matches!(change, Change::Remove(_)) {
            self.removing = None;
        }
        match change {
            Change::Read(file, claude) => {
                self.file = Some(file);
                self.claude_desktop = claude.or_else(|| self.claude_desktop.take());
            }
            Change::Switch(name, on) => return self.write(Edit::Switch(name, on)),
            Change::Tool(name, tool, on) => return self.write(Edit::Tool(name, tool, on)),
            Change::Check(name) => {
                self.checks.insert(name.clone(), Check::Running);
                self.notice = None;
                return self.check(name);
            }
            Change::Checked(name, check) => {
                let open = self.open.as_deref() == Some(name.as_str());
                if !open && matches!(check, Check::Done(..)) {
                    self.open = Some(name.clone());
                }
                self.checks.insert(name.clone(), check);
                return Self::read_log(name);
            }
            Change::Open(name) => {
                if self.open.as_deref() == Some(name.as_str()) {
                    self.open = None;
                    self.log = None;
                    return Task::none();
                }
                self.open = Some(name.clone());
                self.log = None;
                if !self.checks.contains_key(&name) {
                    return self.update(Change::Check(name));
                }
                return Self::read_log(name);
            }
            Change::Log(name, tail) => {
                if self.open.as_deref() == Some(name.as_str()) {
                    self.log = Some(tail);
                }
            }
            Change::Remove(name) => {
                if self.removing.as_deref() != Some(name.as_str()) {
                    self.removing = Some(name);
                    return Task::none();
                }
                self.removing = None;
                self.checks.remove(&name);
                if self.open.as_deref() == Some(name.as_str()) {
                    self.open = None;
                }
                let at_address = self
                    .config()
                    .and_then(|file| file.get(&name))
                    .is_some_and(|server| matches!(server.transport, Transport::Url(_)));
                let written = self.write(Edit::Remove(name.clone()));
                if !(at_address && self.keyring) {
                    return written;
                }
                // Its token goes with it.
                let forget = Task::future(async move { sherlock_mcp::token::forget(&name) });
                return written.chain(forget.discard());
            }
            Change::Add => {
                self.form = Some(Form::default());
                self.notice = None;
            }
            Change::Name(text) => {
                if let Some(form) = &mut self.form {
                    form.name = text;
                }
            }
            Change::Command(text) => {
                if let Some(form) = &mut self.form {
                    form.command = text;
                }
            }
            Change::Env(text) => {
                if let Some(form) = &mut self.form {
                    form.env = text;
                }
            }
            Change::Token(text) => {
                if let Some(form) = &mut self.form {
                    form.token = text;
                }
            }
            Change::TokenKept(kept) => {
                if !kept {
                    self.notice = Some(t::MCP_TOKEN_NOT_KEPT.get().to_owned());
                }
            }
            Change::Cancel => self.form = None,
            Change::Save => {
                let Some(form) = &mut self.form else {
                    return Task::none();
                };
                let name = form.name.trim().to_owned();
                if let Err(refused) = sherlock_mcp::check_name(&name) {
                    form.problem = Some(problem(refused));
                    return Task::none();
                }
                if form.address() {
                    return self.save_address(name);
                }
                let Some(mut words) = words(&form.command) else {
                    form.problem = Some(t::MCP_BAD_COMMAND.get());
                    return Task::none();
                };
                let Some(env) = variables(&form.env) else {
                    form.problem = Some(t::MCP_BAD_ENV.get());
                    return Task::none();
                };
                let command = words.remove(0);
                let server = Server {
                    name: name.clone(),
                    transport: Transport::Command {
                        command,
                        args: words,
                        env,
                    },
                    disabled: false,
                    disabled_tools: Vec::new(),
                };
                self.form = None;
                // Checked at once: its tools show, or why it does not start.
                return self
                    .write(Edit::Put(server))
                    .chain(Task::done(mcp(Change::Check(name))));
            }
            Change::Import => {
                if let Some(path) = self.claude_desktop.clone() {
                    return self.write(Edit::Import(path));
                }
            }
            Change::OpenFile => {
                let Some(path) = self.path.clone() else {
                    return Task::none();
                };
                // Made first, empty, so that the editor opens it.
                if !path.exists() {
                    let _ = Config::default().write(&path);
                }
                crate::about::launch("xdg-open".into(), vec![path.into_os_string()]);
            }
            Change::Written(Ok((file, said))) => {
                self.file = Some(Ok(file));
                self.notice = said;
            }
            Change::Written(Err(error)) => {
                tracing::warn!(%error, "the MCP servers not written");
                self.notice = Some(if error.is_empty() {
                    t::MCP_NOT_WRITTEN.get().to_owned()
                } else {
                    format!("{} {error}", t::MCP_NOT_WRITTEN.get())
                });
                return self.read();
            }
        }
        Task::none()
    }

    /// Saves the form's server at an address (lot A-57): its token, if one is given, to the
    /// keyring before the check, which reads it there.
    fn save_address(&mut self, name: String) -> Task<Message> {
        let Some(form) = &mut self.form else {
            return Task::none();
        };
        let url = form.command.trim().to_owned();
        if let Err(refused) = sherlock_mcp::check_address(&url) {
            form.problem = Some(problem(refused));
            return Task::none();
        }
        let token = form.token.trim().to_owned();
        if !token.is_empty() && !sherlock_mcp::token::valid(&token) {
            form.problem = Some(t::MCP_BAD_TOKEN.get());
            return Task::none();
        }
        let server = Server {
            name: name.clone(),
            transport: Transport::Url(url),
            disabled: false,
            disabled_tools: Vec::new(),
        };
        self.form = None;
        let written = self.write(Edit::Put(server));
        let check = Task::done(mcp(Change::Check(name.clone())));
        if token.is_empty() || !self.keyring {
            return written.chain(check);
        }
        let label = t::mcp_token_label(&name);
        let keep = Task::perform(
            async move { sherlock_mcp::token::keep(&name, &label, &token) },
            |kept| mcp(Change::TokenKept(kept)),
        );
        written.chain(keep).chain(check)
    }

    /// The line under a server's name: why it is left out, else its command or its address,
    /// and its last check.
    pub fn line(&self, name: &str, server: &Result<Server, Problem>) -> String {
        let command = match server {
            Err(refused) => return problem(*refused).to_owned(),
            Ok(Server {
                transport: Transport::Url(url),
                ..
            }) => url.clone(),
            Ok(Server {
                transport: Transport::Command { command, args, .. },
                ..
            }) => command_line(command, args),
        };
        match self.checks.get(name) {
            None => command,
            Some(Check::Running) => format!("{command} · {}", t::MCP_CHECKING.get()),
            Some(Check::Done(tools, took)) => {
                format!(
                    "{command} · {}",
                    t::mcp_checked(tools.len(), &seconds(*took))
                )
            }
            Some(Check::Failed(error)) => t::mcp_failed(error),
        }
    }
}

/// Runs the check and reads its one line.
fn run_check(program: &std::path::Path, name: &str) -> Check {
    let started = Instant::now();
    let output = std::process::Command::new(program)
        .args(["--mcp-check", name])
        .stdin(std::process::Stdio::null())
        .stderr(std::process::Stdio::null())
        .output();
    let took = started.elapsed();
    let output = match output {
        Ok(output) => output,
        Err(error) => return Check::Failed(error.to_string()),
    };
    let line: serde_json::Value = match serde_json::from_slice(&output.stdout) {
        Ok(line) => line,
        Err(_) => return Check::Failed(String::from("sherlockd --mcp-check")),
    };
    if line["ok"] != true {
        let error = line["error"].as_str().unwrap_or("?");
        // One line: the first of the error's chain is enough under a name.
        return Check::Failed(error.lines().next().unwrap_or(error).to_owned());
    }
    let tools = line["tools"]
        .as_array()
        .map(|tools| {
            tools
                .iter()
                .filter_map(|tool| {
                    let name = tool["name"].as_str()?.to_owned();
                    let description = tool["description"].as_str().unwrap_or("").to_owned();
                    Some((name, description))
                })
                .collect()
        })
        .unwrap_or_default();
    Check::Done(tools, took)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_command_line_is_split_as_a_shell_would_without_expanding() {
        assert_eq!(
            words("npx -y @modelcontextprotocol/server-filesystem '/home/camille/Mes documents'"),
            Some(vec![
                "npx".into(),
                "-y".into(),
                "@modelcontextprotocol/server-filesystem".into(),
                "/home/camille/Mes documents".into(),
            ])
        );
        assert_eq!(
            words(r#"run "a \"b\"" c\ d $HOME"#),
            Some(vec![
                "run".into(),
                "a \"b\"".into(),
                "c d".into(),
                "$HOME".into()
            ])
        );
        assert_eq!(words("  "), None);
        assert_eq!(words("open 'quote"), None);
        assert_eq!(
            variables("GITHUB_TOKEN=ghp_x  MODE='a b'"),
            Some(vec![
                ("GITHUB_TOKEN".into(), "ghp_x".into()),
                ("MODE".into(), "a b".into())
            ])
        );
        assert_eq!(variables(""), Some(Vec::new()));
        assert_eq!(variables("1X=a"), None);
        assert_eq!(variables("novalue"), None);
        let args = ["-y".to_owned(), "Mes documents".to_owned()];
        assert_eq!(command_line("npx", &args), "npx -y \"Mes documents\"");
        assert_eq!(
            words(&command_line("npx", &args)).unwrap()[2],
            "Mes documents"
        );
    }

    fn temporary(name: &str) -> PathBuf {
        let dir =
            std::env::temp_dir().join(format!("control-room-mcp-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        dir
    }

    /// Each change on the file as it is when written: a server added by hand meanwhile stays;
    /// the import takes Claude Desktop's servers once.
    #[test]
    fn changes_are_made_on_the_file_as_it_is_and_the_import_takes_once() {
        let dir = temporary("edits");
        let path = dir.join("sherlock/mcp.json");
        let write = |edit: Edit| {
            let mut file = Config::read(&path).unwrap();
            let said = edit.apply(&mut file).unwrap();
            file.write(&path).unwrap();
            said
        };
        write(Edit::Put(Server::command(
            "notes",
            "notes-mcp",
            &["--stdio"],
        )));
        // Written by hand meanwhile.
        let mut by_hand = Config::read(&path).unwrap();
        by_hand
            .put(&Server::command("hand", "hand-mcp", &[]))
            .unwrap();
        by_hand.write(&path).unwrap();
        write(Edit::Switch("notes".into(), false));
        write(Edit::Tool("hand".into(), "delete".into(), false));
        let file = Config::read(&path).unwrap();
        assert!(file.get("notes").unwrap().disabled);
        assert_eq!(file.get("hand").unwrap().disabled_tools, ["delete"]);
        let claude = dir.join("claude.json");
        std::fs::write(
            &claude,
            r#"{"mcpServers": {"github": {"command": "npx", "args": ["gh"]}, "notes": {"command": "x"}}}"#,
        )
        .unwrap();
        assert_eq!(
            write(Edit::Import(claude.clone())),
            Some(t::mcp_imported(1))
        );
        assert_eq!(write(Edit::Import(claude)), Some(t::mcp_imported(0)));
        assert_eq!(
            Config::read(&path)
                .unwrap()
                .get("notes")
                .map(|s| s.transport),
            Some(Transport::Command {
                command: "notes-mcp".into(),
                args: vec!["--stdio".into()],
                env: Vec::new()
            }),
            "a name already here stays"
        );
        write(Edit::Remove("notes".into()));
        assert!(Config::read(&path).unwrap().get("notes").is_none());
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn the_form_says_what_is_wrong_and_removing_asks_twice() {
        let mut card = Mcp::at(None, None);
        let _ = card.update(Change::Add);
        let _ = card.update(Change::Name("files".into()));
        let _ = card.update(Change::Command("x".into()));
        let _ = card.update(Change::Save);
        assert_eq!(
            card.form.as_ref().unwrap().problem,
            Some(t::MCP_RESERVED.get())
        );
        let _ = card.update(Change::Name("notes".into()));
        let _ = card.update(Change::Command("open 'quote".into()));
        let _ = card.update(Change::Save);
        assert_eq!(
            card.form.as_ref().unwrap().problem,
            Some(t::MCP_BAD_COMMAND.get())
        );
        let _ = card.update(Change::Command("notes-mcp".into()));
        let _ = card.update(Change::Env("TOKEN".into()));
        let _ = card.update(Change::Save);
        assert_eq!(
            card.form.as_ref().unwrap().problem,
            Some(t::MCP_BAD_ENV.get())
        );
        let _ = card.update(Change::Env("TOKEN=x".into()));
        let _ = card.update(Change::Save);
        assert!(card.form.is_none(), "saved");
        let _ = card.update(Change::Remove("notes".into()));
        assert_eq!(card.removing.as_deref(), Some("notes"), "asked once");
        let _ = card.update(Change::Open("other".into()));
        assert!(card.removing.is_none(), "anything else cancels it");
    }

    /// A server at an address (lot A-57): in clear only to this computer, its token one that
    /// fits a header; the keyring is never asked here (`Mcp::at`).
    #[test]
    fn an_address_takes_a_token_and_must_be_safe_to_send_it_to() {
        let mut card = Mcp::at(None, None);
        assert!(!card.keyring, "the tests never touch the owner's keyring");
        assert!(Mcp::of_session().keyring);
        let _ = card.update(Change::Add);
        let _ = card.update(Change::Name("notion".into()));
        let _ = card.update(Change::Command("  HTTPS://mcp.notion.com/mcp".into()));
        assert!(card.form.as_ref().unwrap().address());
        let _ = card.update(Change::Command("http://mcp.notion.com/mcp".into()));
        let _ = card.update(Change::Save);
        assert_eq!(
            card.form.as_ref().unwrap().problem,
            Some(t::MCP_BAD_ADDRESS.get())
        );
        let _ = card.update(Change::Command("https://mcp.notion.com/mcp".into()));
        let _ = card.update(Change::Token("deux mots".into()));
        let _ = card.update(Change::Save);
        assert_eq!(
            card.form.as_ref().unwrap().problem,
            Some(t::MCP_BAD_TOKEN.get())
        );
        let _ = card.update(Change::Token(" ntn_0123456789 ".into()));
        let _ = card.update(Change::Save);
        assert!(card.form.is_none(), "saved");
        let _ = card.update(Change::TokenKept(false));
        assert_eq!(card.notice.as_deref(), Some(t::MCP_TOKEN_NOT_KEPT.get()));
        let mut form = Form {
            command: "npx -y server".into(),
            ..Form::default()
        };
        assert!(!form.address());
        form.command = "http".into();
        assert!(!form.address());
    }

    #[test]
    fn a_check_opens_the_tools_and_its_line_says_how_long() {
        let mut card = Mcp::at(None, None);
        let server = Ok(Server::command("notes", "notes-mcp", &["--stdio"]));
        assert_eq!(card.line("notes", &server), "notes-mcp --stdio");
        let _ = card.update(Change::Check("notes".into()));
        assert!(card.line("notes", &server).ends_with(t::MCP_CHECKING.get()));
        let tools = vec![("search".to_owned(), "Cherche.".to_owned())];
        let took = Duration::from_millis(1240);
        let _ = card.update(Change::Checked("notes".into(), Check::Done(tools, took)));
        assert_eq!(card.open.as_deref(), Some("notes"));
        assert!(
            card.line("notes", &server)
                .contains(&t::mcp_checked(1, &seconds(took)))
        );
        let _ = card.update(Change::Checked(
            "notes".into(),
            Check::Failed("introuvable".into()),
        ));
        assert_eq!(card.line("notes", &server), t::mcp_failed("introuvable"));
        let url = Ok(Server {
            name: "remote".into(),
            transport: Transport::Url("https://example.com/mcp".into()),
            disabled: false,
            disabled_tools: Vec::new(),
        });
        assert_eq!(card.line("remote", &url), "https://example.com/mcp");
        assert_eq!(
            card.line("x", &Err(Problem::Name)),
            t::MCP_INVALID_NAME.get()
        );
    }

    /// The real `sherlockd --mcp-check` is not built here: a stand-in prints its line.
    #[test]
    fn the_check_reads_sherlockd_s_line() {
        let dir = temporary("check");
        let fake = dir.join("sherlockd");
        std::fs::write(
            &fake,
            "#!/bin/sh\nif [ \"$2\" = good ]; then printf '%s\\n' '{\"ok\":true,\"tools\":[{\"name\":\"a\",\"description\":\"A.\"}]}'; else printf '%s\\n' '{\"ok\":false,\"error\":\"no such server\\nmore\"}'; fi\n",
        )
        .unwrap();
        use std::os::unix::fs::PermissionsExt as _;
        std::fs::set_permissions(&fake, std::fs::Permissions::from_mode(0o755)).unwrap();
        match run_check(&fake, "good") {
            Check::Done(tools, _) => assert_eq!(tools, [("a".to_owned(), "A.".to_owned())]),
            other => panic!("{other:?}"),
        }
        assert_eq!(
            run_check(&fake, "bad"),
            Check::Failed("no such server".into())
        );
        assert!(matches!(
            run_check(&dir.join("absent"), "x"),
            Check::Failed(_)
        ));
        let _ = std::fs::remove_dir_all(&dir);
    }
}
