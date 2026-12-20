//! The fake iCloud server of the tests (feature `fake`, ADR 0077): Apple's side on
//! `127.0.0.1`, in plain HTTP, one request per connection. It answers the calls the client makes
//! with the shapes rclone, pyicloud and icloudpd document, and plays every case a test sets: a
//! good and a wrong password, SRP's two protocols, an account with and without a second factor,
//! trusted devices or a text message only, a good, a wrong and an expired code, too many tries,
//! a locked account, a security key, new terms, ADP and its approval on a trusted device
//! (`FakeConsent`: pending, approved, refused or not answered, expired), the web access off, Apple
//! refusing, a session that expires; a drive (`fake_drive`), a photo library (`fake_photos`) and calendars (`fake_dav`). Every request is
//! recorded, so that tests can look for a secret in them.
//!
//! The accounts, passwords and codes are made up. Nothing here contacts Apple.

use std::collections::BTreeMap;
use std::io::{BufRead as _, BufReader, Read as _, Write as _};
use std::net::{TcpListener, TcpStream};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, MutexGuard};
use std::thread::JoinHandle;
use std::time::Duration;

use base64::Engine as _;
use base64::engine::general_purpose::STANDARD as B64;
use serde_json::{Value, json};

use crate::http::Endpoints;
use crate::srp;

/// The largest request read (uploads included).
const MAX_REQUEST: usize = 64 * 1024 * 1024;

/// An account of the fake server.
#[derive(Debug, Clone)]
pub struct FakeAccount {
    pub apple_id: String,
    pub password: String,
    pub name: String,
    /// `s2k` or `s2k_fo`.
    pub protocol: &'static str,
    pub iterations: u32,
    pub two_factor: bool,
    /// The account has trusted devices; without, a code comes by text message.
    pub devices: bool,
    pub phones: Vec<(u32, String)>,
    /// Only a security key: no code, no phone.
    pub security_key: bool,
    pub locked: bool,
    pub terms: bool,
    pub web_access: bool,
    pub adp: bool,
}

impl FakeAccount {
    /// Ada's account: two factors, an iPhone, one phone number, the web access on, no ADP.
    pub fn ada() -> Self {
        Self {
            apple_id: "ada@example.org".to_owned(),
            password: "correct horse battery staple".to_owned(),
            name: "Ada Lovelace".to_owned(),
            protocol: "s2k",
            iterations: 1000,
            two_factor: true,
            devices: true,
            phones: vec![(1, "•••• •• •• •• 42".to_owned())],
            security_key: false,
            locked: false,
            terms: false,
            web_access: true,
            adp: false,
        }
    }
}

/// What the trusted device does with ADP's approval request (lot IC-10).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Answer {
    /// « Autoriser ».
    Approve,
    /// « Ne pas autoriser »: Apple says nothing of it, the consent never comes and the request
    /// is gone from the iPhone.
    Refuse,
    /// The iPhone is away: nothing comes, the request stays on it and can be approved later.
    Ignore,
}

/// ADP's approval on the server's side, as pyicloud and icloudpd meet it.
#[derive(Debug, Clone)]
pub struct FakeConsent {
    /// What the device does with the request.
    pub answer: Answer,
    /// The reads of `requestWebAccessState` before the device's answer shows (the user takes
    /// time to unlock the iPhone).
    pub delay: u32,
    /// The `requestPCS` answered « the cookies are on their way » before they come.
    pub uploads: u32,
    /// `enableDeviceConsentForPCS` can reach a trusted device.
    pub can_notify: bool,
    /// `requestPCS` answers a failure it does not explain.
    pub fail: bool,
    /// The user approved (`isDeviceConsentedForPCS`).
    pub consented: bool,
    /// The requests sent to the devices.
    pub notifications: u32,
    /// The `requestPCS` asked: the app and `derivedFromUserAction`.
    pub asked: Vec<(String, bool)>,
    /// The PCS cookies given and still good, by name.
    pub given: BTreeMap<String, String>,
    /// A request is on the devices, not answered yet.
    pending: bool,
    waited: u32,
    uploaded: u32,
}

impl Default for FakeConsent {
    fn default() -> Self {
        Self {
            answer: Answer::Approve,
            delay: 1,
            uploads: 1,
            can_notify: true,
            fail: false,
            consented: false,
            notifications: 0,
            asked: Vec::new(),
            given: BTreeMap::new(),
            pending: false,
            waited: 0,
            uploaded: 0,
        }
    }
}

impl FakeConsent {
    /// The approval is over: the consent and the cookies given are no longer good.
    pub fn expire(&mut self) {
        self.consented = false;
        self.given.clear();
        self.pending = false;
        self.waited = 0;
        self.uploaded = 0;
    }

    /// Whether `request` carries the PCS cookie `name` given and still good.
    pub fn carries(&self, request: &Recorded, name: &str) -> bool {
        cookie(request, name)
            .is_some_and(|value| self.given.get(name).map(String::as_str) == Some(value))
    }
}

/// One request as the server got it.
#[derive(Debug, Clone)]
pub struct Recorded {
    pub method: String,
    pub path: String,
    pub query: String,
    pub headers: Vec<(String, String)>,
    pub body: Vec<u8>,
}

impl Recorded {
    pub fn header(&self, name: &str) -> Option<&str> {
        self.headers
            .iter()
            .find(|(n, _)| n.eq_ignore_ascii_case(name))
            .map(|(_, v)| v.as_str())
    }
}

/// A sign-in under way on the server's side.
struct Pending {
    account: String,
    salt: Vec<u8>,
    server: srp::server::Server,
    c: String,
}

/// What the server knows and plays.
pub struct Fake {
    pub accounts: Vec<FakeAccount>,
    /// The code the trusted devices and the text messages give.
    pub code: String,
    /// `signin/init` answers a 503 page: Apple refusing.
    pub refuse: bool,
    /// A good code comes back as a 409 with `securityCode.valid` (Apple since mid-2026).
    pub conflict_on_good_code: bool,
    /// The step's session is gone when a code comes: a 401.
    pub code_expired: bool,
    /// The web session expires: `validate` answers 421.
    pub expire_web_session: bool,
    /// `accountLogin` refuses the kept tokens: 421.
    pub expire_tokens: bool,
    /// Wrong codes allowed before `securityCodeLocked`.
    pub tries: u32,
    /// What was asked, in order.
    pub requests: Vec<Recorded>,
    /// The text messages sent, by phone.
    pub sms: Vec<u32>,
    /// The device codes asked.
    pub pushes: u32,
    /// `logout` was called.
    pub logged_out: bool,
    /// iCloud Drive (lot IC-03).
    pub drive: crate::fake_drive::FakeDrive,
    /// iCloud Photos (lot IC-08).
    pub photos: crate::fake_photos::FakePhotos,
    /// Calendars' CalDAV (lot IC-11).
    pub dav: crate::fake_dav::FakeDav,
    /// ADP's approval (lot IC-10).
    pub consent: FakeConsent,
    base: String,
    counter: u64,
    pending: Option<Pending>,
    /// The step's session (`scnt`, `X-Apple-ID-Session-Id`) the server gave.
    scnt: String,
    session_id: String,
    /// The account whose password was proven, waiting for its second factor.
    proven: Option<String>,
    /// Session tokens given, by account; trust tokens given; the web cookie.
    session_tokens: BTreeMap<String, String>,
    trust_tokens: BTreeMap<String, String>,
    web_tokens: BTreeMap<String, String>,
}

impl Fake {
    pub fn new(accounts: Vec<FakeAccount>) -> Self {
        Self {
            accounts,
            code: "123456".to_owned(),
            refuse: false,
            conflict_on_good_code: false,
            code_expired: false,
            expire_web_session: false,
            expire_tokens: false,
            tries: 5,
            requests: Vec::new(),
            sms: Vec::new(),
            pushes: 0,
            logged_out: false,
            drive: crate::fake_drive::FakeDrive::sample(),
            photos: crate::fake_photos::FakePhotos::sample(),
            dav: crate::fake_dav::FakeDav::sample(),
            consent: FakeConsent::default(),
            base: String::new(),
            counter: 0,
            pending: None,
            scnt: String::new(),
            session_id: String::new(),
            proven: None,
            session_tokens: BTreeMap::new(),
            trust_tokens: BTreeMap::new(),
            web_tokens: BTreeMap::new(),
        }
    }

    pub fn account_mut(&mut self, apple_id: &str) -> Option<&mut FakeAccount> {
        self.accounts.iter_mut().find(|a| a.apple_id == apple_id)
    }

    /// Whether the request's account has ADP on and lacks the PCS cookie `name`: iCloud Drive
    /// and Photos then refuse it.
    pub fn without_pcs(&self, request: &Recorded, name: &str) -> bool {
        web_account(self, request)
            .and_then(|account| self.account(&account).map(|a| a.adp))
            .unwrap_or(false)
            && !self.consent.carries(request, name)
    }

    fn account(&self, apple_id: &str) -> Option<&FakeAccount> {
        self.accounts.iter().find(|a| a.apple_id == apple_id)
    }

    fn next(&mut self, what: &str) -> String {
        self.counter += 1;
        format!("{what}-{}", self.counter)
    }

    /// The base address services are given at.
    pub fn base(&self) -> &str {
        &self.base
    }
}

/// An answer of the fake server.
pub struct Reply {
    pub status: u16,
    pub headers: Vec<(String, String)>,
    pub body: Vec<u8>,
}

impl Reply {
    pub fn json(status: u16, body: Value) -> Self {
        Self {
            status,
            headers: vec![("Content-Type".to_owned(), "application/json".to_owned())],
            body: body.to_string().into_bytes(),
        }
    }

    pub fn empty(status: u16) -> Self {
        Self {
            status,
            headers: Vec::new(),
            body: Vec::new(),
        }
    }

    pub fn with(mut self, name: &str, value: &str) -> Self {
        self.headers.push((name.to_owned(), value.to_owned()));
        self
    }

    fn error(status: u16, code: &str) -> Self {
        Self::json(
            status,
            json!({"serviceErrors": [{"code": code, "message": "fake", "suppressDismissal": false}]}),
        )
    }
}

/// A handler of more paths (Drive's, Photos'): `None` when the path is not its.
pub type Extra = Box<dyn Fn(&mut Fake, &Recorded) -> Option<Reply> + Send>;

/// The running server.
pub struct Server {
    base: String,
    state: Arc<Mutex<Fake>>,
    stop: Arc<AtomicBool>,
    thread: Option<JoinHandle<()>>,
}

impl Server {
    /// Starts `fake` on a free port of 127.0.0.1.
    pub fn start(fake: Fake) -> Self {
        Self::start_with(fake, Vec::new())
    }

    /// Starts `fake` with handlers for more paths, tried before the sign-in's.
    pub fn start_with(mut fake: Fake, extras: Vec<Extra>) -> Self {
        let listener = match TcpListener::bind("127.0.0.1:0") {
            Ok(listener) => listener,
            Err(error) => panic!("the fake iCloud server needs a port on 127.0.0.1: {error}"),
        };
        let port = listener.local_addr().map(|a| a.port()).unwrap_or(0);
        let base = format!("http://127.0.0.1:{port}");
        fake.base = base.clone();
        let state = Arc::new(Mutex::new(fake));
        let stop = Arc::new(AtomicBool::new(false));
        let thread = {
            let state = state.clone();
            let stop = stop.clone();
            std::thread::spawn(move || {
                for stream in listener.incoming() {
                    if stop.load(Ordering::SeqCst) {
                        break;
                    }
                    if let Ok(stream) = stream {
                        serve(stream, &state, &extras);
                    }
                }
            })
        };
        Self {
            base,
            state,
            stop,
            thread: Some(thread),
        }
    }

    pub fn endpoints(&self) -> Endpoints {
        Endpoints::local(&self.base)
    }

    pub fn base(&self) -> &str {
        &self.base
    }

    /// The server's state, to change a case or read what was asked.
    pub fn state(&self) -> MutexGuard<'_, Fake> {
        self.state.lock().unwrap_or_else(|e| e.into_inner())
    }
}

impl Drop for Server {
    fn drop(&mut self) {
        self.stop.store(true, Ordering::SeqCst);
        let _ = TcpStream::connect(self.base.trim_start_matches("http://"));
        if let Some(thread) = self.thread.take() {
            let _ = thread.join();
        }
    }
}

fn serve(stream: TcpStream, state: &Mutex<Fake>, extras: &[Extra]) {
    let _ = stream.set_read_timeout(Some(Duration::from_secs(10)));
    let Ok(mut writer) = stream.try_clone() else {
        return;
    };
    let mut reader = BufReader::new(stream);
    let mut line = String::new();
    if reader.read_line(&mut line).unwrap_or(0) == 0 {
        return;
    }
    let mut parts = line.split_whitespace();
    let method = parts.next().unwrap_or("").to_owned();
    let target = parts.next().unwrap_or("").to_owned();
    let mut headers = Vec::new();
    let mut length = 0usize;
    loop {
        let mut header = String::new();
        if reader.read_line(&mut header).unwrap_or(0) == 0 {
            break;
        }
        let header = header.trim_end();
        if header.is_empty() {
            break;
        }
        if let Some((name, value)) = header.split_once(':') {
            let (name, value) = (name.trim().to_owned(), value.trim().to_owned());
            if name.eq_ignore_ascii_case("content-length") {
                length = value.parse().unwrap_or(0);
            }
            headers.push((name, value));
        }
    }
    if length > MAX_REQUEST {
        return;
    }
    let mut body = vec![0; length];
    if reader.read_exact(&mut body).is_err() {
        return;
    }
    let (path, query) = match target.split_once('?') {
        Some((path, query)) => (path.to_owned(), query.to_owned()),
        None => (target.clone(), String::new()),
    };
    let request = Recorded {
        method,
        path,
        query,
        headers,
        body,
    };
    let reply = {
        let mut fake = state.lock().unwrap_or_else(|e| e.into_inner());
        fake.requests.push(request.clone());
        extras
            .iter()
            .find_map(|extra| extra(&mut fake, &request))
            .unwrap_or_else(|| route(&mut fake, &request))
    };
    let mut head = format!(
        "HTTP/1.1 {} Fake\r\nContent-Length: {}\r\nConnection: close\r\n",
        reply.status,
        reply.body.len()
    );
    for (name, value) in &reply.headers {
        head.push_str(&format!("{name}: {value}\r\n"));
    }
    head.push_str("\r\n");
    let _ = writer.write_all(head.as_bytes());
    let _ = writer.write_all(&reply.body);
    let _ = writer.flush();
}

/// The request's JSON body.
fn body(request: &Recorded) -> Value {
    serde_json::from_slice(&request.body).unwrap_or(Value::Null)
}

/// A cookie of the request.
pub fn cookie<'a>(request: &'a Recorded, name: &str) -> Option<&'a str> {
    request.header("Cookie")?.split("; ").find_map(|pair| {
        let (n, v) = pair.split_once('=')?;
        (n == name).then_some(v)
    })
}

/// The account whose web session the request carries, if any.
pub fn web_account(fake: &Fake, request: &Recorded) -> Option<String> {
    let token = cookie(request, "X-APPLE-WEBAUTH-TOKEN")?;
    if fake.expire_web_session {
        return None;
    }
    fake.web_tokens
        .iter()
        .find(|(_, t)| t.as_str() == token)
        .map(|(account, _)| account.clone())
}

fn route(fake: &mut Fake, request: &Recorded) -> Reply {
    if let Some(reply) = crate::fake_drive::route(fake, request) {
        return reply;
    }
    if let Some(reply) = crate::fake_photos::route(fake, request) {
        return reply;
    }
    if let Some(reply) = crate::fake_dav::route(fake, request) {
        return reply;
    }
    let path = request.path.as_str();
    if let Some(step) = path.strip_prefix("/appleauth/auth") {
        // Every step after the first echoes the step's session.
        let echoes = request.header("scnt") == Some(fake.scnt.as_str())
            && request.header("X-Apple-ID-Session-Id") == Some(fake.session_id.as_str());
        let framed = request
            .header("X-Apple-Frame-Id")
            .is_some_and(|f| f.starts_with("auth-"))
            && request.header("X-Apple-Widget-Key") == Some(crate::auth::WIDGET_KEY);
        return match (request.method.as_str(), step) {
            ("GET", "/authorize/signin") => {
                fake.scnt = fake.next("scnt");
                fake.session_id = fake.next("sid");
                Reply::empty(200)
                    .with("scnt", &fake.scnt.clone())
                    .with("X-Apple-ID-Session-Id", &fake.session_id.clone())
                    .with(
                        "Set-Cookie",
                        "aasp=fake-aasp; Domain=idmsa.apple.com; Path=/",
                    )
            }
            (_, _) if !echoes => Reply::empty(401),
            ("POST", "/federate") => Reply::json(200, json!({"hasSWP": false})),
            ("POST", "/signin/init") => signin_init(fake, request, framed),
            ("POST", "/signin/complete") => signin_complete(fake, request),
            ("POST", "/repair/complete") => Reply::empty(200),
            ("GET", "") => auth_state(fake),
            ("PUT", "/verify/trusteddevice/securitycode") => {
                fake.pushes += 1;
                Reply::empty(202)
            }
            ("PUT", "/verify/phone") => {
                let id = body(request)["phoneNumber"]["id"].as_u64().unwrap_or(0);
                fake.sms.push(u32::try_from(id).unwrap_or(0));
                Reply::json(200, json!({"trustedPhoneNumber": {"id": id}}))
            }
            ("POST", "/verify/trusteddevice/securitycode" | "/verify/phone/securitycode") => {
                verify(fake, request)
            }
            ("GET", "/2sv/trust") => trust(fake),
            _ => Reply::empty(404),
        };
    }
    if let Some(step) = path.strip_prefix("/setup/ws/1") {
        return match step {
            "/accountLogin" => account_login(fake, request),
            "/validate" => match web_account(fake, request) {
                Some(account) => Reply::json(200, login_body(fake, &account)),
                None => Reply::empty(421),
            },
            "/requestWebAccessState" => match web_account(fake, request) {
                Some(account) => {
                    let a = fake.account(&account).cloned();
                    let (allowed, adp) = a.map(|a| (a.web_access, a.adp)).unwrap_or((true, false));
                    let mut state = json!({"isWebAccessAllowed": allowed, "dsid": "1234567890"});
                    if adp {
                        let consent = &mut fake.consent;
                        if consent.pending {
                            consent.waited += 1;
                            if consent.waited > consent.delay {
                                match consent.answer {
                                    Answer::Approve => {
                                        consent.consented = true;
                                        consent.pending = false;
                                    }
                                    Answer::Refuse => consent.pending = false,
                                    // Still on the iPhone: it can be approved later.
                                    Answer::Ignore => {}
                                }
                            }
                        }
                        state["isICDRSDisabled"] = json!(true);
                        state["isDeviceConsentedForPCS"] = json!(consent.consented);
                    }
                    Reply::json(200, state)
                }
                None => Reply::empty(421),
            },
            "/enableDeviceConsentForPCS" => match web_account(fake, request) {
                Some(_) => {
                    let consent = &mut fake.consent;
                    let sent = consent.can_notify;
                    if sent {
                        consent.notifications += 1;
                        consent.pending = true;
                        consent.waited = 0;
                    }
                    Reply::json(200, json!({"isDeviceConsentNotificationSent": sent}))
                }
                None => Reply::empty(421),
            },
            "/requestPCS" => match web_account(fake, request) {
                Some(_) => request_pcs(fake, request),
                None => Reply::empty(421),
            },
            "/logout" => {
                fake.logged_out = true;
                Reply::json(200, json!({"success": true}))
                    .with("Set-Cookie", "X-APPLE-WEBAUTH-TOKEN=; Max-Age=0; Path=/")
            }
            _ => Reply::empty(404),
        };
    }
    Reply::empty(404)
}

/// `requestPCS`: the cookie of the app once the user approved and the device uploaded it.
fn request_pcs(fake: &mut Fake, request: &Recorded) -> Reply {
    let sent = body(request);
    let cookie = match sent["appName"].as_str() {
        Some("iclouddrive") => "X-APPLE-WEBAUTH-PCS-Documents",
        Some("photos") => "X-APPLE-WEBAUTH-PCS-Photos",
        _ => return Reply::error(400, "BAD_REQUEST"),
    };
    let Some(from_user) = sent["derivedFromUserAction"].as_bool() else {
        return Reply::error(400, "BAD_REQUEST");
    };
    let app = sent["appName"].as_str().unwrap_or("").to_owned();
    let value = fake.next("pcs");
    let consent = &mut fake.consent;
    consent.asked.push((app, from_user));
    let failure = |message: &str| {
        Reply::json(
            200,
            json!({"isWebAccessAllowed": true, "isDeviceConsentedForPCS": true, "status": "failure", "message": message}),
        )
    };
    if !consent.consented || consent.fail {
        return failure("Device consent missing.");
    }
    if consent.uploaded < consent.uploads {
        consent.uploaded += 1;
        return failure(match consent.uploaded {
            1 => "Requested the device to upload cookies.",
            _ => "Cookies not available yet on server.",
        });
    }
    consent.given.insert(cookie.to_owned(), value.clone());
    Reply::json(
        200,
        json!({"isWebAccessAllowed": true, "isDeviceConsentedForPCS": true, "status": "success", "message": "Cookies attached."}),
    )
    .with(
        "Set-Cookie",
        &format!("{cookie}={value}; Domain=.icloud.com; Path=/; Secure; HttpOnly"),
    )
}

fn signin_init(fake: &mut Fake, request: &Recorded, framed: bool) -> Reply {
    if fake.refuse || !framed {
        return Reply {
            status: 503,
            headers: vec![("Content-Type".to_owned(), "text/html".to_owned())],
            body: b"<html><body>Service Unavailable</body></html>".to_vec(),
        };
    }
    let asked = body(request);
    let name = asked["accountName"].as_str().unwrap_or("").to_owned();
    let Some(account) = fake.account(&name).cloned() else {
        return Reply::error(401, "-20101");
    };
    if account.locked {
        return Reply::error(403, "-20209");
    }
    let protocols = asked["protocols"].as_array().cloned().unwrap_or_default();
    if !protocols
        .iter()
        .any(|p| p.as_str() == Some(account.protocol))
    {
        return Reply::error(400, "-20000");
    }
    if asked["a"]
        .as_str()
        .and_then(|a| B64.decode(a).ok())
        .is_none()
    {
        return Reply::error(400, "-20000");
    }
    let salt = format!("salt-of-{}", account.apple_id).into_bytes();
    let Ok(key) = srp::derive(
        &account.password,
        &salt,
        account.iterations,
        account.protocol,
    ) else {
        return Reply::error(400, "-20000");
    };
    let stored = srp::server::stored(&salt, &key);
    let mut secret = [0u8; 32];
    let _ = getrandom::fill(&mut secret);
    let server = srp::server::Server::new(stored, secret);
    let c = fake.next("c");
    let reply = json!({
        "iteration": account.iterations,
        "salt": B64.encode(&salt),
        "protocol": account.protocol,
        "b": B64.encode(server.public()),
        "c": c,
    });
    // The client's A is checked when the proofs come.
    fake.pending = Some(Pending {
        account: name,
        salt,
        server,
        c,
    });
    Reply::json(200, reply)
}

fn signin_complete(fake: &mut Fake, request: &Recorded) -> Reply {
    let sent = body(request);
    let Some(pending) = fake.pending.take() else {
        return Reply::error(400, "-20000");
    };
    let name = sent["accountName"].as_str().unwrap_or("");
    if name != pending.account || sent["c"].as_str() != Some(pending.c.as_str()) {
        return Reply::error(400, "-20000");
    }
    // A is in the init request the server recorded last.
    let client = fake
        .requests
        .iter()
        .rev()
        .find(|r| r.path.ends_with("/signin/init"))
        .and_then(|r| body(r)["a"].as_str().map(str::to_owned))
        .and_then(|a| B64.decode(a).ok());
    let expected = client.and_then(|a| pending.server.expected(name, &pending.salt, &a));
    let m1 = sent["m1"].as_str().and_then(|m| B64.decode(m).ok());
    let m2 = sent["m2"].as_str().and_then(|m| B64.decode(m).ok());
    let Some(expected) = expected else {
        return Reply::error(401, "-20101");
    };
    if m1.as_deref() != Some(&expected.m1[..]) || m2.as_deref() != Some(&expected.m2[..]) {
        return Reply::error(401, "-20101");
    }
    let Some(account) = fake.account(name).cloned() else {
        return Reply::error(401, "-20101");
    };
    let offered: Vec<String> = sent["trustTokens"]
        .as_array()
        .map(|t| {
            t.iter()
                .filter_map(|t| t.as_str().map(str::to_owned))
                .collect()
        })
        .unwrap_or_default();
    let trusted = fake
        .trust_tokens
        .get(name)
        .is_some_and(|token| offered.contains(token));
    if account.two_factor && !trusted {
        fake.proven = Some(name.to_owned());
        return Reply::json(409, json!({"authType": "hsa2"}));
    }
    let token = fake.next("session-token");
    fake.session_tokens.insert(name.to_owned(), token.clone());
    Reply::json(200, json!({"authType": "hsa2"})).with("X-Apple-Session-Token", &token)
}

fn auth_state(fake: &Fake) -> Reply {
    let Some(account) = fake.proven.as_deref().and_then(|a| fake.account(a)) else {
        return Reply::empty(401);
    };
    if account.security_key {
        return Reply::json(
            200,
            json!({"fsaChallenge": {"challenge": "x", "keyHandles": ["k"]}, "trustedPhoneNumbers": [], "authenticationType": "hsa2"}),
        );
    }
    let phones: Vec<Value> = account
        .phones
        .iter()
        .map(|(id, number)| json!({"id": id, "obfuscatedNumber": number, "pushMode": "sms", "numberWithDialCode": "+33 6 00 00 00 42"}))
        .collect();
    // Some accounts nest the answer under `phoneNumberVerification`.
    Reply::json(
        200,
        json!({"phoneNumberVerification": {
            "trustedPhoneNumbers": phones,
            "noTrustedDevices": !account.devices,
            "authenticationType": "hsa2",
            "hsa2Account": true,
        }}),
    )
}

fn verify(fake: &mut Fake, request: &Recorded) -> Reply {
    if fake.proven.is_none() || fake.code_expired {
        return Reply::empty(401);
    }
    if fake.tries == 0 {
        return Reply::json(400, json!({"securityCodeLocked": true}));
    }
    let sent = body(request);
    let code = sent["securityCode"]["code"].as_str().unwrap_or("");
    if code != fake.code {
        fake.tries -= 1;
        return Reply::json(
            400,
            json!({"securityCode": {"valid": false}, "serviceErrors": [{"code": "-21669"}]}),
        );
    }
    let token = fake.next("session-token");
    if let Some(name) = fake.proven.clone() {
        fake.session_tokens.insert(name, token.clone());
    }
    if fake.conflict_on_good_code {
        return Reply::json(409, json!({"securityCode": {"valid": true}}));
    }
    Reply::empty(204).with("X-Apple-Session-Token", &token)
}

fn trust(fake: &mut Fake) -> Reply {
    let Some(name) = fake.proven.take() else {
        return Reply::empty(401);
    };
    let session = fake.next("session-token");
    let trust = fake.next("trust-token");
    fake.session_tokens.insert(name.clone(), session.clone());
    fake.trust_tokens.insert(name, trust.clone());
    Reply::empty(204)
        .with("X-Apple-Session-Token", &session)
        .with("X-Apple-TwoSV-Trust-Token", &trust)
}

fn login_body(fake: &Fake, name: &str) -> Value {
    let account = fake.account(name);
    let base = &fake.base;
    json!({
        "dsInfo": {
            "dsid": "1234567890",
            "fullName": account.map(|a| a.name.as_str()).unwrap_or(""),
            "appleId": name,
            "hsaVersion": 2,
        },
        "hsaChallengeRequired": false,
        "hsaTrustedBrowser": true,
        "termsUpdateNeeded": account.is_some_and(|a| a.terms),
        "webservices": {
            "drivews": {"url": format!("{base}/drivews"), "status": "active", "pcsRequired": true},
            "docws": {"url": format!("{base}/docws"), "status": "active", "pcsRequired": true},
            "ckdatabasews": {"url": format!("{base}/ckdatabasews"), "status": "active", "pcsRequired": true},
            "elsewhere": {"url": "https://evil.example.org/x", "status": "active"},
        },
    })
}

fn account_login(fake: &mut Fake, request: &Recorded) -> Reply {
    let sent = body(request);
    let token = sent["dsWebAuthToken"].as_str().unwrap_or("");
    let Some(name) = fake
        .session_tokens
        .iter()
        .find(|(_, t)| !token.is_empty() && t.as_str() == token)
        .map(|(n, _)| n.clone())
    else {
        return Reply::empty(421);
    };
    if fake.expire_tokens {
        return Reply::empty(421);
    }
    let web = fake.next("webauth-token");
    fake.web_tokens.insert(name.clone(), web.clone());
    Reply::json(200, login_body(fake, &name))
        .with(
            "Set-Cookie",
            &format!("X-APPLE-WEBAUTH-TOKEN={web}; Domain=.icloud.com; Path=/; Secure; HttpOnly"),
        )
        .with(
            "Set-Cookie",
            "X-APPLE-WEBAUTH-USER=\"v=1:s=0:d=1234567890\"; Domain=.icloud.com; Path=/",
        )
}
