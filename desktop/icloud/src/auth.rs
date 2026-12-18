//! The sign-in (ADR 0077, `docs/icloud.md`, « The sign-in, step by step »), as iCloud.com's page
//! does it and rclone (1.74+), pyicloud and icloudpd copy: `authorize/signin`, `federate`,
//! SRP's `signin/init` and `signin/complete`, the second factor (a code of a trusted device or of
//! a text message), `2sv/trust`, then `accountLogin` and `requestWebAccessState`. A kept session
//! comes back with `validate`, then `accountLogin` with its tokens; never with the password,
//! which this module drops once SRP's proofs are made.
//!
//! Blocking: the service calls it off its bus's thread. Every answer is bounded and parsed into
//! the few fields used; the log names the step and the case, never a value.

use std::collections::BTreeMap;
use std::time::{Duration, Instant};

use base64::Engine as _;
use base64::engine::general_purpose::STANDARD as B64;
use serde::Deserialize;
use serde_json::{Value, json};
use zeroize::Zeroizing;

use crate::clean;
use crate::error::Error;
use crate::http::{Answer, Call, Endpoints, Http, Method, Scope};
use crate::session::SessionData;
use crate::srp;

/// The client identifier of iCloud.com's sign-in page.
pub const WIDGET_KEY: &str = "d39ba9916b7251055b22c7f910e2ea796ee65e98b2ddecea8f5dde8d9d1a815d";

/// The longest answer of a sign-in step.
const MAX_ANSWER: usize = 1024 * 1024;

/// A code is said expired rather than wrong after this long (Apple's last 10 minutes).
const CODE_LIFE: Duration = Duration::from_secs(10 * 60);

/// The most phone numbers kept from Apple's list.
const MAX_PHONES: usize = 10;

/// The longest Apple ID taken (RFC 5321's address).
pub const MAX_APPLE_ID: usize = 254;
/// The longest password taken.
pub const MAX_PASSWORD: usize = 1024;

/// The account once signed in.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Account {
    /// The Apple ID, as typed, in lower case.
    pub apple_id: String,
    /// The account's full name, cleaned.
    pub name: String,
    /// iCloud Drive and iCloud Photos are there for this account (`webservices`).
    pub drive: bool,
    pub photos: bool,
}

/// A phone number Apple can send a code to: its identifier and the number as Apple hides it
/// (`•••• ••• •42`).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Phone {
    pub id: u32,
    pub number: String,
}

/// What the second factor offers.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Challenge {
    /// A code was asked to the trusted devices.
    pub device: bool,
    pub phones: Vec<Phone>,
    /// The text message already sent to this number (an account without trusted devices).
    pub sms_sent: Option<u32>,
}

/// Where a sign-in stands.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Step {
    Done(Account),
    NeedsCode(Challenge),
}

/// One account's client.
pub struct Client {
    pub(crate) endpoints: Endpoints,
    pub(crate) http: Http,
    pub(crate) data: SessionData,
    /// When the last code was asked, for `CodeExpired`.
    asked: Option<Instant>,
    /// A sign-in waits for its code.
    waiting: bool,
}

impl std::fmt::Debug for Client {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Client")
            .field("endpoints", &self.endpoints)
            .field("data", &self.data)
            .finish_non_exhaustive()
    }
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct InitAnswer {
    iteration: u32,
    salt: String,
    protocol: String,
    b: String,
    c: String,
}

#[derive(Deserialize, Default)]
#[serde(rename_all = "camelCase")]
struct PhoneAnswer {
    id: u32,
    #[serde(default)]
    obfuscated_number: String,
    #[serde(default)]
    number_with_dial_code: String,
}

#[derive(Deserialize, Default)]
#[serde(rename_all = "camelCase", default)]
struct AuthState {
    trusted_phone_numbers: Vec<PhoneAnswer>,
    trusted_phone_number: Option<PhoneAnswer>,
    no_trusted_devices: bool,
    authentication_type: String,
    fsa_challenge: Option<Value>,
    phone_number_verification: Option<Box<AuthState>>,
}

#[derive(Deserialize, Default)]
#[serde(rename_all = "camelCase", default)]
struct DsInfo {
    dsid: Value,
    full_name: String,
    first_name: String,
    last_name: String,
}

#[derive(Deserialize, Default)]
#[serde(default)]
struct Service {
    url: String,
    status: String,
}

#[derive(Deserialize, Default)]
#[serde(rename_all = "camelCase", default)]
struct LoginAnswer {
    ds_info: DsInfo,
    webservices: BTreeMap<String, Service>,
    hsa_challenge_required: bool,
    hsa_trusted_browser: Option<bool>,
    terms_update_needed: bool,
}

#[derive(Deserialize, Default)]
#[serde(rename_all = "camelCase", default)]
struct WebAccess {
    is_web_access_allowed: Option<bool>,
    #[serde(rename = "isICDRSDisabled")]
    is_icdrs_disabled: bool,
}

/// Apple's error code in an answer, if it has one: `serviceErrors[0].code`, or `errorCode`.
fn service_code(body: &[u8]) -> String {
    let Ok(value) = serde_json::from_slice::<Value>(body) else {
        return String::new();
    };
    let code = value
        .get("serviceErrors")
        .and_then(|e| e.get(0))
        .and_then(|e| e.get("code"))
        .or_else(|| value.get("errorCode"))
        .or_else(|| value.get("serverErrorCode"));
    match code {
        Some(Value::String(text)) => text.chars().take(32).collect(),
        Some(Value::Number(number)) => number.to_string(),
        _ => String::new(),
    }
}

/// The case of a failed answer of `step`.
fn classify(step: &'static str, answer: &Answer) -> Error {
    let code = service_code(&answer.body);
    match code.as_str() {
        "-20101" | "-20751" => return Error::WrongPassword,
        "-20209" => return Error::Locked,
        "-21669" => return Error::WrongCode,
        _ => {}
    }
    match answer.status {
        429 | 503 => Error::Refused,
        // A bare 403: Apple's rate limit (kei, issue 1262).
        403 if code.is_empty() => Error::Refused,
        _ => Error::unexpected(step, answer.status, &code),
    }
}

/// A fresh identifier in the shape of a UUID, lower case.
fn uuid() -> Result<String, Error> {
    let mut bytes = [0u8; 16];
    getrandom::fill(&mut bytes).map_err(|_| Error::unexpected("random", 0, ""))?;
    bytes[6] = (bytes[6] & 0x0f) | 0x40;
    bytes[8] = (bytes[8] & 0x3f) | 0x80;
    let hex: String = bytes.iter().map(|b| format!("{b:02x}")).collect();
    Ok(format!(
        "{}-{}-{}-{}-{}",
        &hex[..8],
        &hex[8..12],
        &hex[12..16],
        &hex[16..20],
        &hex[20..]
    ))
}

impl Client {
    /// A client of `endpoints`, with a kept session or none.
    pub fn new(endpoints: Endpoints, data: Option<SessionData>) -> Result<Self, Error> {
        let http = Http::new(&endpoints)?;
        Ok(Self {
            endpoints,
            http,
            data: data.unwrap_or_default(),
            asked: None,
            waiting: false,
        })
    }

    /// The session, for the keyring.
    pub fn session(&self) -> &SessionData {
        &self.data
    }

    pub fn endpoints(&self) -> &Endpoints {
        &self.endpoints
    }

    /// The address of a service (`drivews`, `docws`, `ckdatabasews`), if the account has it.
    pub fn service(&self, name: &str) -> Option<&str> {
        self.data.services.get(name).map(String::as_str)
    }

    fn frame(&self) -> String {
        format!("auth-{}", self.data.frame)
    }

    /// The headers of every call to Apple's sign-in.
    fn auth_headers(&self) -> Vec<(&'static str, String)> {
        let origin = self
            .endpoints
            .auth
            .trim_end_matches("/appleauth/auth")
            .to_owned();
        let frame = self.frame();
        let mut headers = vec![
            ("Accept", "application/json".to_owned()),
            ("Content-Type", "application/json".to_owned()),
            ("Origin", origin.clone()),
            ("Referer", format!("{origin}/")),
            ("X-Apple-Widget-Key", WIDGET_KEY.to_owned()),
            ("X-Apple-OAuth-Client-Id", WIDGET_KEY.to_owned()),
            ("X-Apple-OAuth-Client-Type", "firstPartyAuth".to_owned()),
            ("X-Apple-OAuth-Redirect-URI", self.endpoints.home.clone()),
            ("X-Apple-OAuth-Require-Grant-Code", "true".to_owned()),
            ("X-Apple-OAuth-Response-Mode", "web_message".to_owned()),
            ("X-Apple-OAuth-Response-Type", "code".to_owned()),
            ("X-Apple-OAuth-State", frame.clone()),
            // Without it, `signin/init` answers 503 since December 2026 (icloudpd 1557).
            ("X-Apple-Frame-Id", frame),
            ("X-Requested-With", "XMLHttpRequest".to_owned()),
            ("X-Apple-Mandate-Security-Upgrade", "0".to_owned()),
            ("X-Apple-I-Require-UE", "true".to_owned()),
            (
                "X-Apple-I-FD-Client-Info",
                json!({"U": crate::http::USER_AGENT, "L": "en-US", "Z": "GMT+01:00", "V": "1.1", "F": ""})
                    .to_string(),
            ),
        ];
        for (name, value) in [
            ("scnt", &self.data.scnt),
            ("X-Apple-ID-Session-Id", &self.data.session_id),
            ("X-Apple-Auth-Attributes", &self.data.auth_attributes),
        ] {
            if !value.is_empty() {
                headers.push((name, value.clone()));
            }
        }
        headers
    }

    /// The headers of every call to iCloud.
    pub(crate) fn icloud_headers(&self) -> Vec<(&'static str, String)> {
        vec![
            ("Accept", "application/json".to_owned()),
            ("Content-Type", "application/json".to_owned()),
            ("Origin", self.endpoints.home.clone()),
            ("Referer", format!("{}/", self.endpoints.home)),
        ]
    }

    /// Keeps the session's values an answer of the sign-in carries.
    fn take_headers(&mut self, answer: &Answer) {
        let bounded =
            |value: &str| value.len() <= 16 * 1024 && value.bytes().all(|b| b.is_ascii_graphic());
        for (header, field) in [
            ("X-Apple-ID-Account-Country", 0),
            ("X-Apple-ID-Session-Id", 1),
            ("X-Apple-Session-Token", 2),
            ("X-Apple-TwoSV-Trust-Token", 3),
            ("scnt", 4),
            ("X-Apple-Auth-Attributes", 5),
        ] {
            let Some(value) = answer.header(header).filter(|v| bounded(v)) else {
                continue;
            };
            let slot = match field {
                0 => &mut self.data.account_country,
                1 => &mut self.data.session_id,
                2 => &mut self.data.session_token,
                3 => &mut self.data.trust_token,
                4 => &mut self.data.scnt,
                _ => &mut self.data.auth_attributes,
            };
            *slot = value.to_owned();
        }
    }

    /// One call to Apple's sign-in.
    fn auth_call(
        &mut self,
        step: &'static str,
        method: Method,
        path: &str,
        body: Option<Value>,
    ) -> Result<Answer, Error> {
        let headers = self.auth_headers();
        let url = format!("{}{path}", self.endpoints.auth);
        let answer = self.http.send(Call {
            step,
            method,
            url,
            headers,
            body: body.map(|b| b.to_string().into_bytes()),
            scope: Scope::Apple,
            limit: MAX_ANSWER,
            jar: &mut self.data.jar,
        })?;
        self.take_headers(&answer);
        tracing::debug!(step, status = answer.status, "sign-in");
        Ok(answer)
    }

    /// The query of iCloud.com's calls: its build, the frame's identifier and the account's.
    pub(crate) fn client_params(&self) -> String {
        let mut params = format!(
            "clientBuildNumber=2534Project66&clientMasteringNumber=2534B22&clientId={}",
            self.data.frame
        );
        if !self.data.dsid.is_empty() {
            params.push_str(&format!("&dsid={}", self.data.dsid));
        }
        params
    }

    /// One call to iCloud's setup.
    pub(crate) fn setup_call(
        &mut self,
        step: &'static str,
        path: &str,
        body: Value,
        with_params: bool,
    ) -> Result<Answer, Error> {
        let mut url = format!("{}{path}", self.endpoints.setup);
        if with_params {
            url.push('?');
            url.push_str(&self.client_params());
        }
        let headers = self.icloud_headers();
        let answer = self.http.send(Call {
            step,
            method: Method::Post,
            url,
            headers,
            body: Some(body.to_string().into_bytes()),
            scope: Scope::Icloud,
            limit: MAX_ANSWER,
            jar: &mut self.data.jar,
        })?;
        tracing::debug!(step, status = answer.status, "iCloud");
        Ok(answer)
    }

    /// Signs in with `apple_id` and `password`. The trust token kept, if any, is offered, so
    /// that a known computer is not asked for a code again.
    pub fn sign_in(&mut self, apple_id: &str, password: &str) -> Result<Step, Error> {
        let apple_id = apple_id.trim().to_lowercase();
        if apple_id.is_empty()
            || apple_id.len() > MAX_APPLE_ID
            || password.is_empty()
            || password.len() > MAX_PASSWORD
            || apple_id.chars().any(char::is_control)
        {
            return Err(Error::WrongPassword);
        }
        // Another account: nothing of the previous one is offered.
        if self.data.account != apple_id {
            self.data = SessionData {
                account: apple_id.clone(),
                ..SessionData::default()
            };
        }
        self.data.forget_steps();
        self.data.session_token.clear();
        self.data.jar.clear(Scope::Apple);
        if self.data.frame.is_empty() {
            self.data.frame = uuid()?;
        }
        self.waiting = false;

        let frame = self.frame();
        let start = format!(
            "/authorize/signin?frame_id={frame}&language=en_US&skVersion=7&iframeId={frame}&client_id={WIDGET_KEY}&redirect_uri={}&response_type=code&response_mode=web_message&state={frame}&authVersion=latest",
            self.endpoints.home
        );
        let answer = self.auth_call("authorize/signin", Method::Get, &start, None)?;
        if !answer.ok() {
            return Err(classify("authorize/signin", &answer));
        }
        let answer = self.auth_call(
            "federate",
            Method::Post,
            "/federate?isRememberMeEnabled=true",
            Some(json!({"accountName": apple_id, "rememberMe": true})),
        )?;
        if !answer.ok() {
            return Err(classify("federate", &answer));
        }

        let client = srp::Client::new().map_err(|_| Error::unexpected("srp", 0, "random"))?;
        let init_body = json!({
            "a": B64.encode(client.public()),
            "accountName": apple_id,
            "protocols": srp::PROTOCOLS,
        });
        let mut answer = self.auth_call(
            "signin/init",
            Method::Post,
            "/signin/init",
            Some(init_body.clone()),
        )?;
        // Apple's transient `-900007`: once more (icloudpd 1499).
        if answer.status == 400 && service_code(&answer.body) == "-900007" {
            answer =
                self.auth_call("signin/init", Method::Post, "/signin/init", Some(init_body))?;
        }
        if !answer.ok() {
            return Err(classify("signin/init", &answer));
        }
        let init: InitAnswer = serde_json::from_slice(&answer.body)
            .map_err(|_| Error::unexpected("signin/init", answer.status, "shape"))?;
        let salt = B64
            .decode(init.salt.as_bytes())
            .map_err(|_| Error::unexpected("signin/init", answer.status, "salt"))?;
        let server = B64
            .decode(init.b.as_bytes())
            .map_err(|_| Error::unexpected("signin/init", answer.status, "b"))?;
        let key = srp::derive(password, &salt, init.iteration, &init.protocol)
            .map_err(|_| Error::unexpected("signin/init", answer.status, "protocol"))?;
        let proofs = client
            .prove(&apple_id, &salt, &server, &key)
            .map_err(|_| Error::unexpected("signin/init", answer.status, "value"))?;
        drop(key);

        let trust: Vec<&str> = if self.data.trust_token.is_empty() {
            Vec::new()
        } else {
            vec![self.data.trust_token.as_str()]
        };
        let complete = json!({
            "accountName": apple_id,
            "m1": B64.encode(proofs.m1),
            "m2": B64.encode(proofs.m2),
            "c": init.c,
            "rememberMe": true,
            "trustTokens": trust,
        });
        let answer = self.auth_call(
            "signin/complete",
            Method::Post,
            "/signin/complete?isRememberMeEnabled=true",
            Some(complete),
        )?;
        match answer.status {
            200 => {}
            409 => return self.second_factor().map(Step::NeedsCode),
            412 => {
                let repair = self.auth_call(
                    "repair/complete",
                    Method::Post,
                    "/repair/complete",
                    Some(json!({})),
                )?;
                if !repair.ok() {
                    return Err(classify("repair/complete", &repair));
                }
            }
            // `signin/complete` says a wrong password with a 401 or a bare 403.
            401 | 403 if service_code(&answer.body).is_empty() => return Err(Error::WrongPassword),
            _ => return Err(classify("signin/complete", &answer)),
        }
        match self.account_login()? {
            Some(account) => Ok(Step::Done(account)),
            None => self.second_factor().map(Step::NeedsCode),
        }
    }

    /// Asks for a code: what Apple offers, and the trusted devices' code (which iOS 26.4 no
    /// longer sends by itself).
    fn second_factor(&mut self) -> Result<Challenge, Error> {
        let answer = self.auth_call("auth", Method::Get, "", None)?;
        if !answer.ok() {
            return Err(classify("auth", &answer));
        }
        let mut state: AuthState = serde_json::from_slice(&answer.body).unwrap_or_default();
        if state.authentication_type.is_empty()
            && let Some(nested) = state.phone_number_verification.take()
        {
            state = *nested;
        }
        if state.trusted_phone_numbers.is_empty()
            && let Some(one) = state.trusted_phone_number.take()
        {
            state.trusted_phone_numbers.push(one);
        }
        let phones: Vec<Phone> = state
            .trusted_phone_numbers
            .iter()
            .take(MAX_PHONES)
            .map(|p| Phone {
                id: p.id,
                number: clean::text(
                    if p.obfuscated_number.is_empty() {
                        &p.number_with_dial_code
                    } else {
                        &p.obfuscated_number
                    },
                    32,
                ),
            })
            .collect();
        if state.fsa_challenge.is_some() && phones.is_empty() {
            return Err(Error::SecurityKeyOnly);
        }
        self.waiting = true;
        self.asked = Some(Instant::now());
        let mut challenge = Challenge {
            device: false,
            phones,
            sms_sent: None,
        };
        if state.no_trusted_devices {
            if let [only] = challenge.phones.as_slice() {
                let id = only.id;
                self.send_sms(id)?;
                challenge.sms_sent = Some(id);
            }
        } else {
            let push = self.auth_call(
                "verify/trusteddevice",
                Method::Put,
                "/verify/trusteddevice/securitycode",
                None,
            )?;
            challenge.device = push.ok();
            if !push.ok() && push.status != 404 {
                let error = classify("verify/trusteddevice", &push);
                if error.pause() {
                    return Err(error);
                }
            }
        }
        Ok(challenge)
    }

    /// Sends a code by text message to the phone `id`.
    pub fn send_sms(&mut self, id: u32) -> Result<(), Error> {
        if !self.waiting {
            return Err(Error::NotSigningIn);
        }
        let answer = self.auth_call(
            "verify/phone",
            Method::Put,
            "/verify/phone",
            Some(json!({"phoneNumber": {"id": id}, "mode": "sms"})),
        )?;
        if !answer.ok() {
            return Err(self.code_error("verify/phone", &answer));
        }
        self.asked = Some(Instant::now());
        Ok(())
    }

    /// The case of a code's failed answer.
    fn code_error(&self, step: &'static str, answer: &Answer) -> Error {
        let body: Value = serde_json::from_slice(&answer.body).unwrap_or(Value::Null);
        let flag = |name: &str| {
            body.get(name).and_then(Value::as_bool).unwrap_or(false)
                || body
                    .get("securityCode")
                    .and_then(|c| c.get(name))
                    .and_then(Value::as_bool)
                    .unwrap_or(false)
        };
        if flag("tooManyCodesSent") || flag("tooManyCodesValidated") || flag("securityCodeLocked") {
            return Error::TooManyAttempts;
        }
        let old = self.asked.is_some_and(|asked| asked.elapsed() > CODE_LIFE);
        match classify(step, answer) {
            Error::WrongCode if old => Error::CodeExpired,
            Error::Unexpected(_) if answer.status == 401 => Error::CodeExpired,
            Error::Unexpected(_)
                if answer.status == 400
                    && body
                        .get("securityCode")
                        .and_then(|c| c.get("valid"))
                        .and_then(Value::as_bool)
                        == Some(false) =>
            {
                if old {
                    Error::CodeExpired
                } else {
                    Error::WrongCode
                }
            }
            other => other,
        }
    }

    /// Sends the code typed: `phone` when it came by text message to that number. Then trusts
    /// this computer and signs in to iCloud.
    pub fn send_code(&mut self, code: &str, phone: Option<u32>) -> Result<Account, Error> {
        if !self.waiting {
            return Err(Error::NotSigningIn);
        }
        let code = Zeroizing::new(code.trim().to_owned());
        if code.len() != 6 || !code.bytes().all(|b| b.is_ascii_digit()) {
            return Err(Error::WrongCode);
        }
        let (step, path, body) = match phone {
            Some(id) => (
                "verify/phone/securitycode",
                "/verify/phone/securitycode",
                json!({"securityCode": {"code": code.as_str()}, "phoneNumber": {"id": id}, "mode": "sms"}),
            ),
            None => (
                "verify/trusteddevice/securitycode",
                "/verify/trusteddevice/securitycode",
                json!({"securityCode": {"code": code.as_str()}}),
            ),
        };
        let answer = self.auth_call(step, Method::Post, path, Some(body))?;
        let valid = serde_json::from_slice::<Value>(&answer.body)
            .ok()
            .and_then(|v| v.get("securityCode")?.get("valid")?.as_bool());
        // Since mid-2026 a good code can come back as a 409 with the session's token (rclone)
        // or `securityCode.valid` (pyicloud).
        let accepted = answer.ok()
            || (answer.status == 409
                && (answer.header("X-Apple-Session-Token").is_some() || valid == Some(true)));
        if !accepted {
            return Err(self.code_error(step, &answer));
        }
        let trust = self.auth_call("2sv/trust", Method::Get, "/2sv/trust", None)?;
        if !trust.ok() {
            return Err(classify("2sv/trust", &trust));
        }
        self.waiting = false;
        match self.account_login()? {
            Some(account) => Ok(account),
            None => Err(Error::unexpected("accountLogin", 200, "untrusted")),
        }
    }

    /// `accountLogin` with the session's tokens, then the web access. `None` when Apple wants a
    /// second factor still.
    fn account_login(&mut self) -> Result<Option<Account>, Error> {
        let body = json!({
            "accountCountryCode": self.data.account_country,
            "dsWebAuthToken": self.data.session_token,
            "extended_login": true,
            "trustToken": self.data.trust_token,
        });
        let answer = self.setup_call("accountLogin", "/accountLogin", body, false)?;
        if !answer.ok() {
            return Err(match answer.status {
                401 | 421 | 450 => Error::NeedsPassword,
                _ => classify("accountLogin", &answer),
            });
        }
        let login: LoginAnswer = serde_json::from_slice(&answer.body)
            .map_err(|_| Error::unexpected("accountLogin", answer.status, "shape"))?;
        if login.hsa_challenge_required && login.hsa_trusted_browser != Some(true) {
            return Ok(None);
        }
        self.finish(login).map(Some)
    }

    /// Keeps what a login or a validation says, then reads the web access.
    fn finish(&mut self, login: LoginAnswer) -> Result<Account, Error> {
        if login.terms_update_needed {
            return Err(Error::Terms);
        }
        let dsid = match &login.ds_info.dsid {
            Value::String(text) => text.clone(),
            Value::Number(number) => number.to_string(),
            _ => String::new(),
        };
        if !dsid.is_empty() && dsid.len() <= 32 && dsid.bytes().all(|b| b.is_ascii_digit()) {
            self.data.dsid = dsid;
        }
        let mut services = BTreeMap::new();
        for (name, service) in login.webservices {
            let usable = service.status.is_empty() || service.status == "active";
            if usable
                && name.len() <= 64
                && name.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'_')
                && service.url.len() <= 512
                && self.endpoints.allows(&service.url)
            {
                services.insert(name, service.url.trim_end_matches('/').to_owned());
            }
        }
        self.data.services = services;
        let name = if login.ds_info.full_name.trim().is_empty() {
            format!("{} {}", login.ds_info.first_name, login.ds_info.last_name)
        } else {
            login.ds_info.full_name.clone()
        };
        let account = Account {
            apple_id: self.data.account.clone(),
            name: clean::text(&name, 64),
            drive: self.data.services.contains_key("drivews")
                && self.data.services.contains_key("docws"),
            photos: self.data.services.contains_key("ckdatabasews"),
        };
        self.data.forget_steps();
        self.web_access()?;
        tracing::info!(drive = account.drive, photos = account.photos, "signed in");
        Ok(account)
    }

    /// Whether the web access is allowed and ADP is off (`requestWebAccessState`).
    fn web_access(&mut self) -> Result<(), Error> {
        let answer = self.setup_call(
            "requestWebAccessState",
            "/requestWebAccessState",
            json!({}),
            true,
        )?;
        if !answer.ok() {
            // An account Apple does not answer for is let through: the services say more.
            tracing::info!(status = answer.status, "no web access state");
            return Ok(());
        }
        let state: WebAccess = serde_json::from_slice(&answer.body).unwrap_or_default();
        if state.is_web_access_allowed == Some(false) {
            return Err(Error::WebAccessOff);
        }
        if state.is_icdrs_disabled {
            return Err(Error::Adp);
        }
        Ok(())
    }

    /// Comes back to the kept session: `validate` with its cookies, then `accountLogin` with
    /// its tokens. `NeedsPassword` when neither works.
    pub fn resume(&mut self) -> Result<Account, Error> {
        if self.data.account.is_empty() {
            return Err(Error::NeedsPassword);
        }
        if self.data.jar.has(Scope::Icloud, "X-APPLE-WEBAUTH-TOKEN") {
            let answer = self.setup_call("validate", "/validate", Value::Null, false)?;
            if answer.ok() {
                let login: LoginAnswer = serde_json::from_slice(&answer.body)
                    .map_err(|_| Error::unexpected("validate", answer.status, "shape"))?;
                return self.finish(login);
            }
            if !matches!(answer.status, 401 | 421 | 450 | 500) {
                return Err(classify("validate", &answer));
            }
            tracing::info!(status = answer.status, "session to renew");
        }
        if self.data.session_token.is_empty() {
            return Err(Error::NeedsPassword);
        }
        match self.account_login()? {
            Some(account) => Ok(account),
            None => Err(Error::NeedsPassword),
        }
    }

    /// Tells iCloud the session ends, and forgets everything. Without the network, only
    /// forgets.
    pub fn sign_out(&mut self) {
        if self.data.jar.has(Scope::Icloud, "X-APPLE-WEBAUTH-TOKEN") {
            let _ = self.setup_call(
                "logout",
                "/logout",
                json!({"trustBrowsers": false, "allBrowsers": false}),
                true,
            );
        }
        self.data = SessionData::default();
        self.waiting = false;
        self.asked = None;
    }
}
