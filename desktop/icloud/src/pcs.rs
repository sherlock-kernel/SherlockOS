//! Advanced Data Protection's approval (lot IC-10, ADR 0077, « Advanced Data Protection and the
//! web access »), as pyicloud and icloudpd ask it. With ADP on, `requestWebAccessState` says
//! `isICDRSDisabled`; iCloud Drive and Photos then answer only with the PCS cookies
//! (`X-APPLE-WEBAUTH-PCS-Documents`, `X-APPLE-WEBAUTH-PCS-Photos`), which a trusted device hands
//! over once the user approved:
//!
//! 1. `enableDeviceConsentForPCS` sends the request to the trusted devices
//!    (`isDeviceConsentNotificationSent`), unless `isDeviceConsentedForPCS` says it was approved
//!    already;
//! 2. `requestWebAccessState` is read again until `isDeviceConsentedForPCS` is true: the user
//!    approved on the iPhone;
//! 3. `requestPCS` with `{"appName": "iclouddrive" | "photos", "derivedFromUserAction": …}`
//!    (true the first time, false after) until its `status` is `success`: the cookies come with
//!    the answer, and the jar keeps them with the session's others, in the keyring only.
//!
//! Each call of `Client::ask_approval` and `Client::poll_approval` is one round, which returns at
//! once: the service polls every few seconds and gives up after its own time limit (Apple says
//! nothing of a refusal: the device's « Ne pas autoriser » looks like no answer). `requestPCS`
//! says why it waits only in English sentences, which are matched as pyicloud does; any other is
//! taken as a refusal.
//!
//! The renewal asks the cookies again (`Client::resume`): an approval Apple ended is
//! `AdpExpired`.

use std::collections::BTreeSet;

use serde::Deserialize;
use serde_json::{Value, json};

use crate::auth::Client;
use crate::error::Error;
use crate::http::Scope;

/// The apps whose cookies are asked: Apple's name, the cookie it gives, and the service of the
/// account that needs it.
pub const APPS: [(&str, &str, &str); 2] = [
    ("iclouddrive", "X-APPLE-WEBAUTH-PCS-Documents", "drivews"),
    ("photos", "X-APPLE-WEBAUTH-PCS-Photos", "ckdatabasews"),
];

/// `requestPCS`'s answers while the device has not uploaded the cookies yet.
const UPLOADING: [&str; 2] = [
    "Requested the device to upload cookies.",
    "Cookies not available yet on server.",
];

/// Where an approval stands after a round.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Approval {
    /// The cookies are there: iCloud Drive and Photos can be used.
    Approved,
    /// The request is on the trusted devices, or the cookies on their way: ask again soon.
    Waiting,
}

/// An approval under way.
#[derive(Debug, Default)]
pub(crate) struct Asking {
    /// `enableDeviceConsentForPCS` was sent.
    notified: bool,
    /// The apps `requestPCS` was sent for once already (`derivedFromUserAction` false after).
    asked: BTreeSet<&'static str>,
    /// The apps whose cookies came during this approval.
    given: BTreeSet<&'static str>,
}

/// What `requestWebAccessState` says of the account.
#[derive(Deserialize, Default)]
#[serde(rename_all = "camelCase", default)]
pub(crate) struct WebAccess {
    pub is_web_access_allowed: Option<bool>,
    #[serde(rename = "isICDRSDisabled")]
    pub is_icdrs_disabled: bool,
    #[serde(rename = "isDeviceConsentedForPCS")]
    pub is_device_consented_for_pcs: Option<bool>,
}

#[derive(Deserialize, Default)]
#[serde(rename_all = "camelCase", default)]
struct ConsentAnswer {
    is_device_consent_notification_sent: bool,
}

#[derive(Deserialize, Default)]
#[serde(default)]
struct PcsAnswer {
    status: String,
    message: String,
}

/// What `requestPCS` said for one app.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Pcs {
    Given,
    Uploading,
    Refused,
}

impl Client {
    /// The apps of the account whose cookies are needed; both when Apple named neither.
    fn pcs_apps(&self) -> Vec<(&'static str, &'static str)> {
        let apps: Vec<_> = APPS
            .iter()
            .filter(|(_, _, service)| self.data.services.contains_key(*service))
            .map(|(app, cookie, _)| (*app, *cookie))
            .collect();
        if apps.is_empty() {
            APPS.iter()
                .map(|(app, cookie, _)| (*app, *cookie))
                .collect()
        } else {
            apps
        }
    }

    /// Whether the session holds PCS cookies: an approval was given once.
    pub fn has_pcs(&self) -> bool {
        APPS.iter()
            .any(|(_, cookie, _)| self.data.jar.has(Scope::Icloud, cookie))
    }

    /// `requestWebAccessState`; `None` when Apple does not answer it.
    pub(crate) fn web_access_state(&mut self) -> Result<Option<WebAccess>, Error> {
        let answer = self.setup_call(
            "requestWebAccessState",
            "/requestWebAccessState",
            json!({}),
            true,
        )?;
        if !answer.ok() {
            tracing::info!(status = answer.status, "no web access state");
            return Ok(None);
        }
        Ok(Some(
            serde_json::from_slice(&answer.body).unwrap_or_default(),
        ))
    }

    /// `requestPCS` for `app`.
    fn request_pcs(&mut self, app: &'static str, from_user: bool) -> Result<Pcs, Error> {
        let answer = self.setup_call(
            "requestPCS",
            "/requestPCS",
            json!({"appName": app, "derivedFromUserAction": from_user}),
            true,
        )?;
        if !answer.ok() {
            return Err(match answer.status {
                401 | 421 | 450 => Error::Expired,
                429 | 503 => Error::Refused,
                status => Error::unexpected("requestPCS", status, ""),
            });
        }
        let said: PcsAnswer = serde_json::from_slice(&answer.body).unwrap_or_default();
        let pcs = if said.status == "success" {
            Pcs::Given
        } else if UPLOADING.contains(&said.message.trim()) {
            Pcs::Uploading
        } else {
            Pcs::Refused
        };
        tracing::debug!(app, ?pcs, "requestPCS");
        Ok(pcs)
    }

    /// At each sign-in and renewal with ADP on (`state` read already): the cookies asked again
    /// without bothering the user. `Adp` when no approval was ever given, `AdpExpired` when one
    /// was and is over.
    pub(crate) fn refresh_pcs(&mut self, state: &WebAccess) -> Result<(), Error> {
        let missing = if self.has_pcs() {
            Error::AdpExpired
        } else {
            Error::Adp
        };
        if state.is_device_consented_for_pcs != Some(true) {
            return Err(missing);
        }
        for (app, _) in self.pcs_apps() {
            if self.request_pcs(app, false)? != Pcs::Given {
                return Err(missing);
            }
        }
        Ok(())
    }

    /// Asks the approval on the trusted devices (« Demander l'approbation sur l'iPhone »), and
    /// makes the first round.
    pub fn ask_approval(&mut self) -> Result<Approval, Error> {
        self.approval = Some(Asking::default());
        self.approval_round()
    }

    /// One more round of the approval asked: whether the user approved and the cookies came.
    pub fn poll_approval(&mut self) -> Result<Approval, Error> {
        if self.approval.is_none() {
            return Err(Error::Adp);
        }
        self.approval_round()
    }

    /// Forgets an approval under way (the service's time limit is over, or the user left).
    pub fn stop_approval(&mut self) {
        self.approval = None;
    }

    fn approval_round(&mut self) -> Result<Approval, Error> {
        let result = self.approval_step();
        if !matches!(result, Ok(Approval::Waiting) | Err(Error::Offline)) {
            self.approval = None;
        }
        result
    }

    fn approval_step(&mut self) -> Result<Approval, Error> {
        let state = self.web_access_state()?.unwrap_or_default();
        if state.is_web_access_allowed == Some(false) {
            return Err(Error::WebAccessOff);
        }
        if !state.is_icdrs_disabled {
            // ADP was turned off meanwhile: nothing to approve.
            return Ok(Approval::Approved);
        }
        let mut asking = self.approval.take().unwrap_or_default();
        let result = self.approval_with(&state, &mut asking);
        self.approval = Some(asking);
        result
    }

    fn approval_with(&mut self, state: &WebAccess, asking: &mut Asking) -> Result<Approval, Error> {
        if state.is_device_consented_for_pcs != Some(true) {
            if !asking.notified {
                let answer = self.setup_call(
                    "enableDeviceConsentForPCS",
                    "/enableDeviceConsentForPCS",
                    Value::Null,
                    true,
                )?;
                if !answer.ok() {
                    return Err(match answer.status {
                        401 | 421 | 450 => Error::Expired,
                        429 | 503 => Error::Refused,
                        status => Error::unexpected("enableDeviceConsentForPCS", status, ""),
                    });
                }
                let sent: ConsentAnswer = serde_json::from_slice(&answer.body).unwrap_or_default();
                if !sent.is_device_consent_notification_sent {
                    tracing::info!("icloud: no trusted device was asked");
                    return Err(Error::AdpDenied);
                }
                asking.notified = true;
                tracing::info!("icloud: the approval is asked on the trusted devices");
            }
            return Ok(Approval::Waiting);
        }
        let mut waiting = false;
        for (app, _) in self.pcs_apps() {
            if asking.given.contains(app) {
                continue;
            }
            let first = asking.asked.insert(app);
            match self.request_pcs(app, first)? {
                Pcs::Given => {
                    asking.given.insert(app);
                }
                Pcs::Uploading => waiting = true,
                Pcs::Refused => return Err(Error::AdpDenied),
            }
        }
        Ok(if waiting {
            Approval::Waiting
        } else {
            tracing::info!("icloud: the approval was given");
            Approval::Approved
        })
    }
}
