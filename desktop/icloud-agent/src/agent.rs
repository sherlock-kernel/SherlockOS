//! The account's state machine (ADR 0077, « A session service »): what each request of the bus,
//! each renewal and each sign-out does with the client and the vault. Blocking: it runs on the
//! service's own thread, never on the bus's. No secret is logged: the log names the state and
//! the error's identifier.

use std::path::PathBuf;
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use icloud::{Account, Approval, Client, Endpoints, Error, SessionData, Step};
use zeroize::Zeroizing;

use crate::status::{State, Status};
use crate::vault::Vault;

/// How long nothing is asked to Apple after it refused (ADR 0077).
pub const PAUSE: Duration = Duration::from_secs(15 * 60);

/// How long ADP's approval is awaited on the trusted devices before the service gives up
/// (lot IC-10): the user has time to find and unlock the iPhone.
pub const APPROVAL: Duration = Duration::from_secs(5 * 60);

/// Hears the session each time it is kept, and `None` at sign-out.
pub type Watch = Box<dyn FnMut(Option<&SessionData>)>;

/// What the bus, the timers and logind ask.
pub enum Command {
    SignIn {
        apple_id: String,
        password: Zeroizing<String>,
    },
    /// The code typed; `phone` 0 for a trusted device's, the phone's identifier for a text
    /// message's.
    SendCode {
        code: Zeroizing<String>,
        phone: u32,
    },
    SendSms(u32),
    /// The user asks again (after ADP, the web access, Apple refusing, the network).
    Retry,
    /// « Demander l'approbation sur l'iPhone »: ADP's approval asked on the trusted devices
    /// (lot IC-10).
    Approve,
    /// The timer while the approval is awaited: Apple asked whether it came.
    Poll,
    /// The timer or a wake-up: the kept session renewed.
    Renew,
    SignOut,
}

/// What the service must do besides publishing the status.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Effect {
    /// The notification « Reconnecte-toi à ton compte Apple ».
    NeedsPassword,
}

/// The account.
pub struct Agent<V: Vault> {
    endpoints: Endpoints,
    vault: V,
    /// The keyring item's label.
    label: String,
    client: Option<Client>,
    status: Status,
    /// The folder of the cache, wiped at sign-out.
    cache: Option<PathBuf>,
    /// Hears the session each time it is kept, and `None` at sign-out (iCloud Drive's clients).
    watch: Option<Watch>,
    /// When ADP's approval was asked, while it is awaited.
    approving: Option<SystemTime>,
}

fn seconds(time: SystemTime) -> u64 {
    time.duration_since(UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0)
}

impl<V: Vault> Agent<V> {
    /// The agent, with the session the vault kept, if any: `Offline` until it is renewed.
    pub fn new(endpoints: Endpoints, vault: V, label: String, cache: Option<PathBuf>) -> Self {
        let mut agent = Self {
            endpoints,
            vault,
            label,
            client: None,
            status: Status::default(),
            cache,
            watch: None,
            approving: None,
        };
        if let Some(data) = agent
            .vault
            .load()
            .and_then(|d| SessionData::from_document(&d))
        {
            agent.status = Status {
                state: State::Offline,
                apple_id: data.account.clone(),
                kept: true,
                ..Status::default()
            };
            match Client::new(agent.endpoints.clone(), Some(data)) {
                Ok(client) => agent.client = Some(client),
                Err(error) => {
                    tracing::warn!(error = error.id(), "icloud: no client");
                    agent.status = Status::default();
                }
            }
        }
        agent
    }

    pub fn status(&self) -> &Status {
        &self.status
    }

    /// Calls `watch` with the session now and each time it is kept or forgotten.
    pub fn watch_session(&mut self, mut watch: Watch) {
        watch(self.client.as_ref().map(Client::session));
        self.watch = Some(watch);
    }

    /// Whether a kept session waits to be renewed.
    pub fn has_session(&self) -> bool {
        self.client.is_some()
            && matches!(
                self.status.state,
                State::Ready | State::Offline | State::Blocked | State::Approving
            )
    }

    fn paused(&self, now: SystemTime) -> bool {
        self.status.paused_until > seconds(now)
    }

    /// Runs `command`; `publish` is called with each status on the way (« signing-in » before
    /// Apple answers).
    pub fn handle(
        &mut self,
        command: Command,
        now: SystemTime,
        publish: &mut dyn FnMut(&Status),
    ) -> Vec<Effect> {
        let before = self.status.state;
        let effects = match command {
            Command::SignIn { apple_id, password } => {
                self.sign_in(&apple_id, &password, now, publish);
                Vec::new()
            }
            Command::SendCode { code, phone } => {
                self.send_code(&code, phone, now, publish);
                Vec::new()
            }
            Command::SendSms(phone) => {
                self.send_sms(phone, now);
                Vec::new()
            }
            Command::Retry | Command::Renew => self.renew(now),
            Command::Approve => {
                self.approve(now, publish);
                Vec::new()
            }
            Command::Poll => {
                self.poll(now);
                Vec::new()
            }
            Command::SignOut => {
                self.sign_out();
                Vec::new()
            }
        };
        if self.status.state != before || !self.status.error.is_empty() {
            tracing::info!(
                state = self.status.state.id(),
                error = self.status.error.as_str(),
                "icloud"
            );
        }
        effects
    }

    fn sign_in(
        &mut self,
        apple_id: &str,
        password: &str,
        now: SystemTime,
        publish: &mut dyn FnMut(&Status),
    ) {
        if matches!(self.status.state, State::SigningIn) {
            return;
        }
        let back = match self.status.state {
            State::NeedsPassword => State::NeedsPassword,
            _ => State::SignedOut,
        };
        if self.paused(now) {
            self.status.error = Error::Refused.id().to_owned();
            return;
        }
        let wanted = apple_id.trim().to_lowercase();
        // The same account keeps its trust token: no code asked again.
        let same = self
            .client
            .as_ref()
            .is_some_and(|c| c.session().account == wanted);
        if !same {
            self.client = match Client::new(self.endpoints.clone(), None) {
                Ok(client) => Some(client),
                Err(error) => {
                    self.status.error = error.id().to_owned();
                    return;
                }
            };
        }
        self.status.state = State::SigningIn;
        self.status.error.clear();
        publish(&self.status);
        let Some(client) = self.client.as_mut() else {
            return;
        };
        match client.sign_in(apple_id, password) {
            Ok(Step::Done(account)) => self.ready(&account),
            Ok(Step::NeedsCode(challenge)) => {
                self.status.state = State::NeedsCode;
                self.status.apple_id = wanted;
                self.status.phones = challenge
                    .phones
                    .iter()
                    .map(|p| (p.id, p.number.clone()))
                    .collect();
                self.status.code_sent = match (challenge.sms_sent, challenge.device) {
                    (Some(id), _) => format!("sms:{id}"),
                    (None, true) => "device".to_owned(),
                    (None, false) => String::new(),
                };
            }
            Err(error) => self.failed(error, back, now),
        }
    }

    fn send_code(
        &mut self,
        code: &str,
        phone: u32,
        now: SystemTime,
        publish: &mut dyn FnMut(&Status),
    ) {
        if self.status.state != State::NeedsCode {
            self.status.error = Error::NotSigningIn.id().to_owned();
            return;
        }
        let Some(client) = self.client.as_mut() else {
            return;
        };
        self.status.state = State::SigningIn;
        self.status.error.clear();
        publish(&self.status);
        let result = client.send_code(code, (phone != 0).then_some(phone));
        match result {
            Ok(account) => self.ready(&account),
            Err(error @ (Error::WrongCode | Error::CodeExpired | Error::TooManyAttempts)) => {
                self.status.state = State::NeedsCode;
                self.status.error = error.id().to_owned();
                if error.pause() {
                    self.status.paused_until = seconds(now + PAUSE);
                }
            }
            Err(error) => self.failed(error, State::SignedOut, now),
        }
    }

    fn send_sms(&mut self, phone: u32, now: SystemTime) {
        if self.status.state != State::NeedsCode {
            return;
        }
        let Some(client) = self.client.as_mut() else {
            return;
        };
        match client.send_sms(phone) {
            Ok(()) => {
                self.status.code_sent = format!("sms:{phone}");
                self.status.error.clear();
            }
            Err(error) => {
                if error.pause() {
                    self.status.paused_until = seconds(now + PAUSE);
                }
                self.status.error = error.id().to_owned();
            }
        }
    }

    /// « Demander l'approbation sur l'iPhone »: only while ADP blocks the account.
    fn approve(&mut self, now: SystemTime, publish: &mut dyn FnMut(&Status)) {
        let adp = Error::from_id(&self.status.error).is_some_and(|e| e.adp());
        if self.status.state != State::Blocked || !adp || self.paused(now) {
            return;
        }
        let Some(client) = self.client.as_mut() else {
            return;
        };
        self.status.state = State::Approving;
        self.status.error.clear();
        self.approving = Some(now);
        publish(&self.status);
        let result = client.ask_approval();
        self.approval(result, now);
    }

    /// One round of the approval awaited, or the end of its time.
    fn poll(&mut self, now: SystemTime) {
        if self.status.state != State::Approving {
            return;
        }
        let Some(client) = self.client.as_mut() else {
            return;
        };
        let asked = self.approving.unwrap_or(now);
        if now.duration_since(asked).unwrap_or_default() >= APPROVAL {
            client.stop_approval();
            self.approving = None;
            self.failed(Error::AdpDenied, State::Offline, now);
            return;
        }
        let result = client.poll_approval();
        self.approval(result, now);
    }

    /// Where a round of the approval leaves the account.
    fn approval(&mut self, result: Result<Approval, Error>, now: SystemTime) {
        match result {
            // Still awaited; the network gone for a moment is tried again at the next round.
            Ok(Approval::Waiting) | Err(Error::Offline) => {}
            // The web session ended meanwhile: renewed, and the approval awaited still.
            Err(Error::Expired) => {
                let Some(client) = self.client.as_mut() else {
                    return;
                };
                match client.resume() {
                    Ok(_) => {}
                    Err(error) if error.adp() || error == Error::Offline => {}
                    Err(error) => {
                        self.approving = None;
                        client.stop_approval();
                        self.failed(error, State::Offline, now);
                    }
                }
            }
            Ok(Approval::Approved) => {
                self.approving = None;
                let Some(client) = self.client.as_mut() else {
                    return;
                };
                match client.resume() {
                    Ok(account) => self.ready(&account),
                    Err(error) => self.failed(error, State::Offline, now),
                }
            }
            Err(error) => {
                self.approving = None;
                if let Some(client) = self.client.as_mut() {
                    client.stop_approval();
                }
                self.failed(error, State::Offline, now);
            }
        }
    }

    /// The kept session renewed: `validate`, then `accountLogin` with its tokens. Not while
    /// ADP's approval is awaited: the polls say more.
    fn renew(&mut self, now: SystemTime) -> Vec<Effect> {
        if !self.has_session() || self.paused(now) || self.status.state == State::Approving {
            return Vec::new();
        }
        let Some(client) = self.client.as_mut() else {
            return Vec::new();
        };
        match client.resume() {
            Ok(account) => {
                self.ready(&account);
                Vec::new()
            }
            Err(Error::Offline) => {
                self.status.state = State::Offline;
                Vec::new()
            }
            Err(Error::NeedsPassword) => {
                self.status.state = State::NeedsPassword;
                self.status.error = Error::NeedsPassword.id().to_owned();
                self.keep();
                vec![Effect::NeedsPassword]
            }
            Err(error) => {
                self.failed(error, State::Offline, now);
                Vec::new()
            }
        }
    }

    /// Signed in: the account shown, the session kept.
    fn ready(&mut self, account: &Account) {
        self.status.state = State::Ready;
        self.status.apple_id = account.apple_id.clone();
        self.status.name = account.name.clone();
        self.status.drive = account.drive;
        self.status.photos = account.photos;
        self.status.error.clear();
        self.status.phones.clear();
        self.status.code_sent.clear();
        self.status.paused_until = 0;
        self.keep();
    }

    /// The session in the vault, as it is now.
    fn keep(&mut self) {
        if let Some(client) = &self.client {
            self.status.kept = self
                .vault
                .keep(&client.session().to_document(), &self.label);
            if !self.status.kept {
                tracing::info!("icloud: the session lives in memory only");
            }
            if let Some(watch) = self.watch.as_mut() {
                watch(Some(client.session()));
            }
        }
    }

    /// An error: where it leaves the account.
    fn failed(&mut self, error: Error, back: State, now: SystemTime) {
        self.status.error = error.id().to_owned();
        if error.pause() && error != Error::Locked {
            self.status.paused_until = seconds(now + PAUSE);
        }
        match error {
            // Signed in, but iCloud's data is out of reach: the session is kept, « Réessayer »
            // comes back to it without the password.
            Error::Adp
            | Error::AdpDenied
            | Error::AdpExpired
            | Error::WebAccessOff
            | Error::Terms => {
                if let Some(client) = &self.client {
                    self.status.apple_id = client.session().account.clone();
                }
                self.status.state = State::Blocked;
                self.keep();
            }
            Error::Refused if back == State::Offline => self.status.state = State::Blocked,
            Error::Offline if back == State::Offline => self.status.state = State::Offline,
            Error::Expired | Error::NeedsPassword => self.status.state = State::NeedsPassword,
            _ => {
                self.status.state = back;
                if back == State::SignedOut {
                    self.status.phones.clear();
                    self.status.code_sent.clear();
                }
            }
        }
    }

    /// Everything forgotten: Apple told when it can be, the keyring item, the cache, the
    /// memory.
    fn sign_out(&mut self) {
        if let Some(mut client) = self.client.take() {
            client.sign_out();
        }
        self.approving = None;
        if let Some(watch) = self.watch.as_mut() {
            watch(None);
        }
        self.vault.forget();
        if let Some(cache) = &self.cache
            && let Err(error) = std::fs::remove_dir_all(cache)
            && error.kind() != std::io::ErrorKind::NotFound
        {
            tracing::warn!(%error, "icloud: the cache could not be wiped");
        }
        self.status = Status::default();
    }
}
