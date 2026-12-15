//! What the card can do, from `owly doctor --json`, and how each mode is used (ADR 0072).

use std::time::Duration;

use serde_json::Value;

/// How Owly runs the radio on this card.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Mode {
    /// AWDL on the access point's channel: the Wi-Fi stays connected.
    Shared,
    /// AWDL beside the connected station: the Wi-Fi stays connected.
    Concurrent,
    /// The Wi-Fi is down while the radio is held, an ad-hoc cell or hidden access point instead.
    Exclusive,
    /// The Wi-Fi is down while the radio is held, an active monitor instead.
    ActiveMonitor,
}

impl Mode {
    /// The mode of Owly's report, by its name there.
    pub fn parse(name: &str) -> Option<Mode> {
        match name {
            "shared" => Some(Mode::Shared),
            "concurrent" => Some(Mode::Concurrent),
            "exclusive" => Some(Mode::Exclusive),
            "active-monitor" => Some(Mode::ActiveMonitor),
            _ => None,
        }
    }

    /// Whether the Wi-Fi stays connected while the radio is held.
    pub fn keeps_wifi(self) -> bool {
        matches!(self, Mode::Shared | Mode::Concurrent)
    }

    /// How receiving and sending are used in this mode (ADR 0072's table).
    pub fn policy(self) -> Policy {
        if self.keeps_wifi() {
            Policy {
                window: Duration::from_secs(10 * 60),
                grace: TRANSFER_GRACE,
                confirm: false,
            }
        } else {
            Policy {
                window: Duration::from_secs(60),
                grace: TRANSFER_GRACE,
                confirm: true,
            }
        }
    }
}

/// How long a transfer accepted inside the window may run past its end.
pub const TRANSFER_GRACE: Duration = Duration::from_secs(5 * 60);

/// The longest the radio is held for sending: looking for the device, choosing it, the
/// transfer.
pub const SEND_BOUND: Duration = Duration::from_secs(6 * 60);

/// How the owner's rules apply to one mode.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Policy {
    /// How long receiving stays open.
    pub window: Duration,
    /// How long a transfer under way at the end of the window may still run.
    pub grace: Duration,
    /// Whether the sheet asks first, because the Wi-Fi is cut, and a notification says when it
    /// is back.
    pub confirm: bool,
}

impl Policy {
    /// The bound given to `owly radio up --for`: `owlyd` gives the radio back then, whatever
    /// happens to the session.
    pub fn radio_bound(&self) -> Duration {
        self.window + self.grace
    }
}

/// Why the feature is not offered, from `missing`'s identifiers, never Owly's English sentence.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Unable {
    /// No card Owly can use, or one it marks untested or broken.
    NoCard,
    /// The Wi-Fi is turned off or blocked.
    WifiOff,
    /// The mode shares the access point's channel and the Wi-Fi is not connected.
    NotConnected,
    /// The network or the country keeps AWDL off its channels.
    Network,
    /// `owlyd` cannot be reached, or Owly lacks a file of its own.
    Service,
    /// The report could not be read.
    Unreadable,
}

/// Whether the feature is offered.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Availability {
    Ready(Mode),
    Unable(Unable),
}

/// `owly doctor --json`, the parts the desktop uses.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Report {
    pub availability: Availability,
    /// The Wi-Fi interface, the driver and the PCI or USB ID, for Control Room.
    pub station: Option<String>,
    pub driver: Option<String>,
    pub device: Option<String>,
    /// The channel the radio would use.
    pub channel: Option<u8>,
}

/// Longest text kept from a field of the report.
const FIELD_MAX: usize = 64;

impl Report {
    /// Reads Owly's report. Anything unexpected is `Unable::Unreadable`, never a panic: the
    /// feature is then absent.
    pub fn parse(json: &str) -> Report {
        let Ok(value) = serde_json::from_str::<Value>(json) else {
            return Report::unable(Unable::Unreadable);
        };
        let text = |key: &str| {
            value[key]
                .as_str()
                .map(|s| crate::clean::cut(&crate::clean::strip(s), FIELD_MAX))
                .filter(|s| !s.is_empty())
        };
        let mut report = Report {
            availability: availability(&value),
            station: text("station"),
            driver: text("driver"),
            device: text("device"),
            channel: value["channel"].as_u64().and_then(|c| u8::try_from(c).ok()),
        };
        if !matches!(report.availability, Availability::Ready(_)) {
            report.channel = None;
        }
        report
    }

    /// A report that only says why.
    pub fn unable(why: Unable) -> Report {
        Report {
            availability: Availability::Unable(why),
            station: None,
            driver: None,
            device: None,
            channel: None,
        }
    }

    /// The mode, when the feature is offered.
    pub fn mode(&self) -> Option<Mode> {
        match self.availability {
            Availability::Ready(mode) => Some(mode),
            Availability::Unable(_) => None,
        }
    }
}

fn availability(value: &Value) -> Availability {
    let Some(missing) = value["missing"].as_array() else {
        return Availability::Unable(Unable::Unreadable);
    };
    if let Some(first) = missing.first() {
        let say = first["say"].as_str().unwrap_or_default();
        return Availability::Unable(match first["id"].as_str() {
            Some("hardware") => Unable::NoCard,
            Some("backend") => Unable::Service,
            Some("radio") if say.starts_with("Wi-Fi is turned off") => Unable::WifiOff,
            Some("radio") if say.starts_with("Wi-Fi isn't connected") => Unable::NotConnected,
            Some("radio") => Unable::Network,
            _ => Unable::Unreadable,
        });
    }
    if value["hardware"].as_bool() != Some(true) {
        return Availability::Unable(Unable::NoCard);
    }
    match value["mode"].as_str().and_then(Mode::parse) {
        Some(mode) => Availability::Ready(mode),
        None => Availability::Unable(Unable::Unreadable),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const READY: &str = r#"{"station":"wlan0","driver":"mt7921e","device":"14c3:7961",
        "status":"tested","mode":"exclusive","channel":44,"hardware":true,"missing":[],
        "issues":[]}"#;

    #[test]
    fn the_reference_laptops_card_is_ready_in_exclusive_mode() {
        let report = Report::parse(READY);
        assert_eq!(report.availability, Availability::Ready(Mode::Exclusive));
        assert_eq!(report.driver.as_deref(), Some("mt7921e"));
        assert_eq!(report.device.as_deref(), Some("14c3:7961"));
        assert_eq!(report.channel, Some(44));
    }

    #[test]
    fn every_mode_is_read_and_unknown_ones_are_refused() {
        for (name, mode) in [
            ("shared", Mode::Shared),
            ("concurrent", Mode::Concurrent),
            ("exclusive", Mode::Exclusive),
            ("active-monitor", Mode::ActiveMonitor),
        ] {
            let json = READY.replace("exclusive", name);
            assert_eq!(Report::parse(&json).mode(), Some(mode));
        }
        let odd = Report::parse(&READY.replace("exclusive", "mesh"));
        assert_eq!(odd.availability, Availability::Unable(Unable::Unreadable));
    }

    #[test]
    fn the_modes_follow_the_owners_rules() {
        for mode in [Mode::Shared, Mode::Concurrent] {
            let policy = mode.policy();
            assert!(mode.keeps_wifi() && !policy.confirm);
            assert_eq!(policy.window, Duration::from_secs(600));
            assert_eq!(policy.radio_bound(), Duration::from_secs(900));
        }
        for mode in [Mode::Exclusive, Mode::ActiveMonitor] {
            let policy = mode.policy();
            assert!(!mode.keeps_wifi() && policy.confirm);
            assert_eq!(policy.window, Duration::from_secs(60));
            assert_eq!(policy.radio_bound(), Duration::from_secs(360));
        }
    }

    #[test]
    fn what_is_missing_says_why_the_feature_is_absent() {
        let with = |id: &str, say: &str| {
            Report::parse(&format!(
                r#"{{"hardware":true,"mode":"shared","channel":6,"missing":[{{"id":"{id}","say":"{say}"}}]}}"#
            ))
        };
        let why = |r: Report| r.availability;
        assert_eq!(
            why(with("hardware", "Owly hasn't been tested")),
            Availability::Unable(Unable::NoCard)
        );
        assert_eq!(
            why(with("radio", "Wi-Fi is turned off on this computer.")),
            Availability::Unable(Unable::WifiOff)
        );
        assert_eq!(
            why(with("radio", "Wi-Fi isn't connected, and AirDrop shares")),
            Availability::Unable(Unable::NotConnected)
        );
        assert_eq!(
            why(with("radio", "Your Wi-Fi network is on 5180 MHz")),
            Availability::Unable(Unable::Network)
        );
        assert_eq!(
            why(with("backend", "owlyd can't be reached")),
            Availability::Unable(Unable::Service)
        );
        assert_eq!(
            why(with("other", "")),
            Availability::Unable(Unable::Unreadable)
        );
        assert_eq!(with("radio", "x").channel, None, "no channel when unable");
    }

    #[test]
    fn a_report_without_hardware_or_unreadable_is_unable() {
        let none = Report::parse(r#"{"hardware":false,"missing":[]}"#);
        assert_eq!(none.availability, Availability::Unable(Unable::NoCard));
        for odd in [
            "",
            "null",
            "[]",
            "{",
            r#"{"mode":"shared","hardware":true}"#,
        ] {
            assert_eq!(
                Report::parse(odd).availability,
                Availability::Unable(Unable::Unreadable),
                "{odd}"
            );
        }
    }

    #[test]
    fn the_reports_texts_are_bounded_and_clean() {
        let json = READY.replace("wlan0", &format!("wl\\u001b[31m{}", "a".repeat(200)));
        let station = Report::parse(&json).station.unwrap_or_default();
        assert!(!station.contains('\u{1b}'));
        assert!(station.chars().count() <= FIELD_MAX);
    }
}
