//! Calls through HFP (lot PL-06, ADR 0078). PipeWire plays the hands-free of the phone and
//! publishes its calls (`telephony`); this follows them: an incoming call rings in a
//! notification with « Répondre » and « Refuser », answered or refused through PipeWire, the
//! audio on the computer; « Téléphone » dials, hangs up, sends tones, mutes the microphone.

use std::collections::{HashMap, HashSet};
use std::path::PathBuf;
use std::time::Instant;

use super::{RETRY, Service};
use crate::bus::Part;
use crate::desktop::{self, Spec};
use crate::telephony::{self, Call, Telephony};

/// The buttons of a ringing call's notification.
pub const ANSWER: &str = "answer";
pub const DECLINE: &str = "decline";
/// The iPhone's application of calls, whose ANCS notification rings instead of ours.
pub const CALLS_APP: &str = "com.apple.mobilephone";

/// The calls' side of the service.
#[derive(Debug, Default)]
pub struct Calls {
    pub telephony: Telephony,
    /// Whether PipeWire's telephony answered the last look.
    pub available: bool,
    pub dirty: bool,
    pub failed: Option<Instant>,
    /// The notifications of ringing calls: call path to notification.
    pub ringing: HashMap<String, u32>,
    /// The other way.
    pub notes: HashMap<u32, String>,
    /// The iPhone's own notifications of an incoming call (ANCS), shown.
    pub ancs_ring: HashSet<u32>,
    /// Whether the microphone was muted from here, to give it back after the call.
    pub muted: bool,
}

impl Calls {
    pub fn due(&mut self, now: Instant) -> bool {
        let due = self
            .failed
            .is_some_and(|at| now.duration_since(at) >= RETRY);
        if due {
            self.failed = None;
            self.dirty = true;
        }
        due
    }
}

/// `wpctl set-mute @DEFAULT_AUDIO_SOURCE@ <0|1>`, on a thread: the microphone the call takes.
fn set_mute(wpctl: Option<PathBuf>, mute: bool) {
    let wpctl = wpctl.unwrap_or_else(|| "wpctl".into());
    let spawned = std::thread::Builder::new()
        .name("phone-mute".into())
        .spawn(move || {
            let status = std::process::Command::new(&wpctl)
                .args([
                    "set-mute",
                    "@DEFAULT_AUDIO_SOURCE@",
                    if mute { "1" } else { "0" },
                ])
                .status();
            match status {
                Ok(status) if status.success() => {}
                Ok(status) => tracing::warn!(%status, "the microphone not muted"),
                Err(error) => tracing::warn!(%error, "wpctl not started"),
            }
        });
    if let Err(error) = spawned {
        tracing::warn!(%error, "no thread for wpctl");
    }
}

impl Service {
    pub(super) fn calls_part(&self) -> Part {
        if !self.config.calls {
            Part::Off
        } else if !self.calls.available || self.view.adapter.is_none() {
            Part::Unavailable
        } else if self.gateway().is_some() {
            Part::On
        } else {
            Part::Waiting
        }
    }

    /// The gateway of the chosen phone.
    pub(super) fn gateway(&self) -> Option<&telephony::Gateway> {
        let address = self.view.phone.as_ref().map(|p| p.address.as_str());
        self.calls.telephony.gateway(address)
    }

    fn our_calls(&self) -> Vec<Call> {
        match self.gateway() {
            Some(gateway) => self
                .calls
                .telephony
                .calls_of(&gateway.path)
                .cloned()
                .collect(),
            None => Vec::new(),
        }
    }

    /// The name shown for a call: the contact's, the phone's, the number, or « Numéro masqué ».
    pub(super) fn call_title(&self, call: &Call) -> String {
        if let Some(name) = self.contact_name(&call.number) {
            return name;
        }
        if !call.name.is_empty() {
            return call.name.clone();
        }
        if !call.number.is_empty() {
            return call.number.clone();
        }
        sherlock_ui::phone::HIDDEN_NUMBER.get().to_owned()
    }

    /// PipeWire's calls read again, then the notifications made to match.
    pub(super) async fn look_calls(&mut self) {
        self.calls.dirty = false;
        match telephony::look(&self.session).await {
            Ok(telephony) => {
                self.calls.available = true;
                self.calls.telephony = telephony;
            }
            Err(error) => {
                if self.calls.available || self.calls.failed.is_none() {
                    tracing::info!(%error, "PipeWire's telephony not reached: no calls");
                }
                self.calls.available = false;
                self.calls.telephony = Telephony::default();
                self.calls.failed = Some(Instant::now());
            }
        }
        self.reconcile_calls().await;
        self.publish().await;
    }

    /// While ANCS is up and the iPhone's calls are not muted, its own notification rings, with
    /// its buttons routed here: ours would come twice.
    fn ancs_rings(&self) -> bool {
        self.link.as_ref().is_some_and(|l| l.subscribed) && !self.config.is_muted(CALLS_APP)
    }

    async fn reconcile_calls(&mut self) {
        let calls = if self.config.calls {
            self.our_calls()
        } else {
            Vec::new()
        };
        let ringing: Vec<&Call> = calls.iter().filter(|c| c.state.rings()).collect();
        let gone: Vec<String> = self
            .calls
            .ringing
            .keys()
            .filter(|path| !ringing.iter().any(|c| &&c.path == path))
            .cloned()
            .collect();
        for path in gone {
            if let Some(id) = self.calls.ringing.remove(&path) {
                self.calls.notes.remove(&id);
                if let Err(error) = desktop::close(&self.session, id).await {
                    tracing::debug!(%error, "a call's notification not closed");
                }
            }
        }
        if !self.ancs_rings() {
            for call in ringing {
                if self.calls.ringing.contains_key(&call.path) {
                    continue;
                }
                let title = self.call_title(call);
                let body = if call.number.is_empty() || title == call.number {
                    sherlock_ui::phone::INCOMING_CALL.get().to_owned()
                } else {
                    format!(
                        "{}\n{}",
                        sherlock_ui::phone::INCOMING_CALL.get(),
                        crate::text::escape_markup(&call.number)
                    )
                };
                let spec = Spec {
                    replaces: 0,
                    app_name: sherlock_ui::phone::PHONE.get().to_owned(),
                    summary: title,
                    body,
                    actions: vec![
                        (
                            ANSWER.to_owned(),
                            sherlock_ui::phone::ANSWER.get().to_owned(),
                        ),
                        (
                            DECLINE.to_owned(),
                            sherlock_ui::phone::DECLINE.get().to_owned(),
                        ),
                    ],
                    urgency: 2,
                    quiet: false,
                    resident: true,
                };
                match desktop::notify(&self.session, &spec).await {
                    Ok(id) => {
                        self.calls.ringing.insert(call.path.clone(), id);
                        self.calls.notes.insert(id, call.path.clone());
                    }
                    Err(error) => tracing::warn!(%error, "a call's notification not shown"),
                }
            }
        }
        // The call over: the microphone given back.
        if calls.is_empty() && self.calls.muted {
            self.calls.muted = false;
            set_mute(self.paths.wpctl.clone(), false);
        }
    }

    /// A button of a call's notification, ours or the iPhone's own: whether it was one.
    pub(super) async fn call_action(&mut self, id: u32, key: &str) -> bool {
        let answer = match key {
            ANSWER | desktop::POSITIVE => true,
            DECLINE | desktop::NEGATIVE => false,
            _ => return false,
        };
        let path = if let Some(path) = self.calls.notes.get(&id) {
            path.clone()
        } else if self.calls.ancs_ring.contains(&id) {
            // The iPhone's notification: through HFP when PipeWire has the call, so that the
            // audio comes here; through ANCS otherwise.
            match self.our_calls().into_iter().find(|c| c.state.rings()) {
                Some(call) => call.path,
                None => return false,
            }
        } else {
            return false;
        };
        self.answer_or_hang_up(&path, answer).await;
        true
    }

    async fn answer_or_hang_up(&mut self, path: &str, answer: bool) {
        let method = if answer { "Answer" } else { "Hangup" };
        match telephony::call(&self.session, path, telephony::CALL, method).await {
            Ok(()) if answer => messaging_open_call(),
            Ok(()) => {}
            Err(error) => tracing::warn!(%error, method, "the call not reached"),
        }
        self.calls.dirty = true;
    }

    /// A request of « Téléphone ».
    pub(super) async fn call_request(&mut self, request: CallRequest) {
        if !self.config.calls {
            return;
        }
        let Some(gateway) = self.gateway().map(|g| g.path.clone()) else {
            tracing::info!("no phone to call with");
            return;
        };
        let done = match &request {
            CallRequest::Dial(number) => telephony::dial(&self.session, &gateway, number).await,
            CallRequest::Answer(path) | CallRequest::Hangup(path) => {
                if !self.our_calls().iter().any(|c| &c.path == path) {
                    return;
                }
                let answer = matches!(request, CallRequest::Answer(_));
                self.answer_or_hang_up(path, answer).await;
                Ok(())
            }
            CallRequest::HangupAll => {
                telephony::call(
                    &self.session,
                    &gateway,
                    telephony::AUDIO_GATEWAY,
                    "HangupAll",
                )
                .await
            }
            CallRequest::Tones(tones) => {
                telephony::send_tones(&self.session, &gateway, tones).await
            }
            CallRequest::AudioHere => {
                telephony::call(&self.session, &gateway, telephony::TRANSPORT, "Activate").await
            }
            CallRequest::Mute(mute) => {
                if self.our_calls().is_empty() {
                    return;
                }
                self.calls.muted = *mute;
                set_mute(self.paths.wpctl.clone(), *mute);
                self.publish().await;
                Ok(())
            }
        };
        if let Err(error) = done {
            tracing::warn!(%error, ?request, "the phone refused");
        }
        self.calls.dirty = true;
    }

    /// `Phone1`'s calls: path, number, title, state.
    pub(super) fn call_list(&self) -> Vec<(String, String, String, String)> {
        if !self.config.calls {
            return Vec::new();
        }
        self.our_calls()
            .iter()
            .map(|c| {
                (
                    c.path.clone(),
                    c.number.clone(),
                    self.call_title(c),
                    c.state.key().to_owned(),
                )
            })
            .collect()
    }
}

fn messaging_open_call() {
    super::messaging::open(super::messaging::APP_PROGRAM, &["--call"]);
}

/// What « Téléphone » asks of a call.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum CallRequest {
    /// A number, checked already.
    Dial(String),
    Answer(String),
    Hangup(String),
    HangupAll,
    /// DTMF tones, checked already.
    Tones(String),
    /// The call's audio brought to the computer.
    AudioHere,
    Mute(bool),
}
