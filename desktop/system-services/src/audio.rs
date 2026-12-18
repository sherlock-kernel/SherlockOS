//! Sound of the default output and of the default microphone through `pactl`, which PipeWire
//! answers through its PulseAudio server, or else through `wpctl`, WirePlumber's own command:
//! PipeWire has no D-Bus interface. The quick settings of the bar read and set the output
//! (`Pactl`); the media keys step it and mute it, and mute the microphone (`Mixer`). `guard`
//! keeps the applications' gain control off the microphone's level (lot Q-296).

use std::ffi::OsString;
use std::io::Read;
use std::path::Path;
use std::process::{Command, Stdio};
use std::time::{Duration, Instant};

use crate::{Problem, Result};

pub mod guard;

/// Longest wait for `pactl` or `wpctl`: past it, the command is killed and the sound reads as
/// unavailable.
pub const TIMEOUT: Duration = Duration::from_secs(3);
/// How often a running command is looked at.
const POLL: Duration = Duration::from_millis(10);
/// Step of the volume keys, in percent.
pub const STEP: u16 = 5;
/// Highest volume the keys give: louder distorts.
pub const MAX: u16 = 100;

/// Volume and mute switch of a sink or a source.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Sound {
    /// Volume of the first channel, in percent. It can exceed 100.
    pub volume: u16,
    pub muted: bool,
}

/// Parses the outputs of `pactl get-sink-volume @DEFAULT_SINK@` then `get-sink-mute`, joined
/// (or the same for a source).
pub fn parse(output: &str) -> Result<Sound> {
    let error = |detail: &str| Problem::Failed(format!("unreadable output from pactl: {detail}"));
    // "Volume: front-left: 36045 /  55% / -15.58 dB,   front-right: …"
    let volume = output
        .lines()
        .find(|line| line.starts_with("Volume:"))
        .and_then(|line| line.split('/').nth(1))
        .and_then(|part| part.trim().trim_end_matches('%').parse().ok())
        .ok_or_else(|| error("missing volume"))?;
    let mute = output
        .lines()
        .find_map(|line| line.strip_prefix("Mute:"))
        .map(str::trim);
    let muted = match mute {
        Some("yes") => true,
        Some("no") => false,
        _ => return Err(error("missing mute state")),
    };
    Ok(Sound { volume, muted })
}

/// Parses the output of `wpctl get-volume`: `Volume: 0.55`, with ` [MUTED]` when muted.
pub fn parse_wpctl(output: &str) -> Result<Sound> {
    let line = output.trim();
    let value = line
        .strip_prefix("Volume:")
        .and_then(|rest| rest.split_whitespace().next())
        .and_then(|v| v.parse::<f64>().ok())
        .ok_or_else(|| Problem::Failed(format!("unreadable output from wpctl: {line}")))?;
    Ok(Sound {
        volume: (value * 100.0).round().clamp(0.0, f64::from(u16::MAX)) as u16,
        muted: line.contains("[MUTED]"),
    })
}

/// The volume one key press away from `volume`: the next multiple of `STEP` up (at most `MAX`,
/// and never below a volume already louder) or down (at least 0).
pub fn step(volume: u16, up: bool) -> u16 {
    if up {
        let next = (volume / STEP + 1) * STEP;
        next.min(MAX).max(volume)
    } else {
        volume.saturating_sub(1) / STEP * STEP
    }
}

/// Reads `pipe` to its end on a thread of its own.
fn drain(mut pipe: impl Read + Send + 'static) -> std::thread::JoinHandle<Vec<u8>> {
    std::thread::spawn(move || {
        let mut bytes = Vec::new();
        let _ = pipe.read_to_end(&mut bytes);
        bytes
    })
}

/// Runs `program` (`wpctl`, `pw-metadata`) with `args` in the C locale and returns its standard
/// output, killing it past `TIMEOUT`: for the earbuds' microphone policy (ADR 0073).
pub fn run_command(program: &str, args: &[&str]) -> Result<String> {
    run(&OsString::from(program), args)
}

/// Runs `program` with `args` and returns its standard output, killing it past `TIMEOUT`.
fn run(program: &OsString, args: &[&str]) -> Result<String> {
    let shown = Path::new(program).file_name().unwrap_or(program).to_owned();
    let shown = shown.to_string_lossy();
    let mut child = Command::new(program)
        .args(args)
        .env("LC_ALL", "C")
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .map_err(|e| Problem::Absent(format!("{shown}: {e}")))?;
    // Read on threads of their own: a full pipe never holds the command back.
    let stdout = child.stdout.take().map(drain);
    let stderr = child.stderr.take().map(drain);
    let start = Instant::now();
    let status = loop {
        match child.try_wait() {
            Ok(Some(status)) => break status,
            Ok(None) if start.elapsed() < TIMEOUT => std::thread::sleep(POLL),
            Ok(None) => {
                let _ = child.kill();
                let _ = child.wait();
                return Err(Problem::Absent(format!(
                    "{shown} {} gave no answer in {TIMEOUT:?}",
                    args.join(" ")
                )));
            }
            Err(e) => return Err(Problem::Failed(format!("{shown}: {e}"))),
        }
    };
    let text = |reader: Option<std::thread::JoinHandle<Vec<u8>>>| {
        let bytes = reader.and_then(|r| r.join().ok()).unwrap_or_default();
        String::from_utf8_lossy(&bytes).into_owned()
    };
    let (out, err) = (text(stdout), text(stderr));
    if !status.success() {
        return Err(Problem::Failed(format!(
            "{shown} {}: {}",
            args.join(" "),
            err.trim()
        )));
    }
    Ok(out)
}

/// The default output.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Output {
    pub sound: Sound,
    /// Its description (« Haut-parleurs intégrés »), or its name without one.
    pub name: String,
}

/// `pactl`, or a stand-in for the tests.
#[derive(Debug, Clone)]
pub struct Pactl {
    pub program: OsString,
}

impl Default for Pactl {
    fn default() -> Self {
        Self {
            program: OsString::from("pactl"),
        }
    }
}

impl Pactl {
    fn run(&self, args: &[&str]) -> Result<String> {
        run(&self.program, args)
    }

    /// The output of `pactl list <what>` (`short sinks`, `sink-inputs`, …) in the C locale, as
    /// it is: for the earbuds' service, which finds the streams that go to them (ADR 0073).
    pub fn list(&self, what: &str) -> Result<String> {
        let mut args = vec!["list"];
        args.extend(what.split_whitespace());
        self.run(&args)
    }

    /// The volume and the mute switch of the default output, or of the default microphone.
    pub fn sound(&self, device: Device) -> Result<Sound> {
        let (kind, name) = device.pactl();
        let volume = self.run(&[&format!("get-{kind}-volume"), name])?;
        let mute = self.run(&[&format!("get-{kind}-mute"), name])?;
        parse(&format!("{volume}{mute}"))
    }

    /// The default output, its volume and its name.
    pub fn read(&self) -> Result<Output> {
        let sound = self.sound(Device::Output)?;
        let default = self.run(&["get-default-sink"])?;
        let sinks = self.run(&["list", "sinks"])?;
        Ok(Output {
            sound,
            name: description(&sinks, default.trim()),
        })
    }

    /// Sets the volume of the default output, 0 to 100 %.
    pub fn set_volume(&self, percent: u8) -> Result<()> {
        let value = format!("{}%", percent.min(100));
        self.run(&["set-sink-volume", "@DEFAULT_SINK@", &value])
            .map(|_| ())
    }

    pub fn set_mute(&self, muted: bool) -> Result<()> {
        self.mute(Device::Output, muted)
    }

    /// The outputs, or the microphones (lot D-26a).
    pub fn endpoints(&self, device: Device) -> Result<Vec<Endpoint>> {
        let (kind, _) = device.pactl();
        Ok(endpoints(&self.run(&["list", &format!("{kind}s")])?))
    }

    /// The name of the default output or microphone.
    pub fn default_name(&self, device: Device) -> Result<String> {
        let (kind, _) = device.pactl();
        Ok(self
            .run(&[&format!("get-default-{kind}")])?
            .trim()
            .to_owned())
    }

    /// Makes `name` the default output or microphone: the sound moves to it.
    pub fn set_default(&self, device: Device, name: &str) -> Result<()> {
        let (kind, _) = device.pactl();
        self.run(&[&format!("set-default-{kind}"), name])
            .map(|_| ())
    }

    /// Makes `name` the default output or microphone, and moves the streams that play or record
    /// now onto it, as macOS does (lot Q-72): a stream that remembers another device would stay
    /// there otherwise. A stream that ends meanwhile is no error.
    pub fn set_default_moving(&self, device: Device, name: &str) -> Result<()> {
        self.set_default(device, name)?;
        let (streams, mover) = match device {
            Device::Output => ("sink-inputs", "move-sink-input"),
            Device::Microphone => ("source-outputs", "move-source-output"),
        };
        let listed = self.run(&["list", "short", streams])?;
        for id in stream_ids(&listed) {
            if let Err(error) = self.run(&[mover, id, name]) {
                tracing::debug!(%error, id, "stream not moved");
            }
        }
        Ok(())
    }

    /// Sets the volume of the default output or microphone, 0 to 100 %.
    pub fn set_volume_of(&self, device: Device, percent: u8) -> Result<()> {
        let (kind, name) = device.pactl();
        let value = format!("{}%", percent.min(100));
        self.run(&[&format!("set-{kind}-volume"), name, &value])
            .map(|_| ())
    }

    /// Mutes or unmutes the default output or microphone.
    pub fn mute(&self, device: Device, muted: bool) -> Result<()> {
        let (kind, name) = device.pactl();
        let value = if muted { "1" } else { "0" };
        self.run(&[&format!("set-{kind}-mute"), name, value])
            .map(|_| ())
    }
}

impl Pactl {
    /// How each Bluetooth headset is linked now (lot PH-04c): its sinks' and sources' profile
    /// and codec, from `pactl list sinks` and `pactl list sources`.
    pub fn bluetooth_links(&self) -> Result<Vec<Link>> {
        let sinks = self.run(&["list", "sinks"])?;
        let sources = self.run(&["list", "sources"])?;
        Ok(links(&format!("{sinks}\n{sources}")))
    }
}

/// How sound goes to a Bluetooth device: the profile WirePlumber chose, which changes while an
/// application uses its microphone (`bluetooth.autoswitch-to-headset-profile`, lot EB-06).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Profile {
    /// A2DP: listening quality, no microphone.
    Listening,
    /// HFP or HSP: a call, the headset's microphone open, a narrower sound.
    Call,
    /// LE Audio (BAP): listening and the microphone at once.
    LeAudio,
}

/// A Bluetooth device's link, as PipeWire's nodes give it (`api.bluez5.*`).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Link {
    /// Its address, `AA:BB:CC:DD:EE:FF`.
    pub address: String,
    pub profile: Profile,
    /// The codec as people know it: `AAC`, `SBC`, `mSBC`, `LC3`… `None` when PipeWire does not
    /// say, or says something unknown.
    pub codec: Option<&'static str>,
}

impl Profile {
    /// From `api.bluez5.profile`: `a2dp-sink`, `headset-head-unit`, `bap-sink`…
    pub fn of(profile: &str) -> Option<Self> {
        if profile.starts_with("a2dp") {
            Some(Self::Listening)
        } else if profile.starts_with("headset")
            || profile.starts_with("hfp")
            || profile.starts_with("hsp")
        {
            Some(Self::Call)
        } else if profile.starts_with("bap") {
            Some(Self::LeAudio)
        } else {
            None
        }
    }
}

/// The codec's usual name from `api.bluez5.codec`, PipeWire's word.
pub fn codec_name(codec: &str) -> Option<&'static str> {
    Some(match codec {
        "sbc" => "SBC",
        "sbc_xq" => "SBC XQ",
        "aac" => "AAC",
        "aac_eld" => "AAC-ELD",
        "aptx" => "aptX",
        "aptx_hd" => "aptX HD",
        "aptx_ll" | "aptx_ll_duplex" => "aptX LL",
        "faststream" | "faststream_duplex" => "FastStream",
        "ldac" => "LDAC",
        "lc3plus_h3" => "LC3plus",
        "lc3" => "LC3",
        "msbc" => "mSBC",
        "cvsd" => "CVSD",
        "lc3_swb" => "LC3-SWB",
        c if c.starts_with("opus") => "Opus",
        _ => return None,
    })
}

/// The Bluetooth links in the output of `pactl list sinks` and `pactl list sources`, one per
/// address: a call's sink and source are one link, the sink's word kept. Monitors are left out,
/// and a node without an address or a profile it knows.
pub fn links(list: &str) -> Vec<Link> {
    #[derive(Default)]
    struct Node {
        address: Option<String>,
        profile: Option<Profile>,
        codec: Option<&'static str>,
        monitor: bool,
    }
    let mut nodes: Vec<Node> = Vec::new();
    for line in list.lines().map(str::trim) {
        if line.starts_with("Sink #") || line.starts_with("Source #") {
            nodes.push(Node::default());
            continue;
        }
        let Some(node) = nodes.last_mut() else {
            continue;
        };
        if let Some(sink) = line.strip_prefix("Monitor of Sink:") {
            node.monitor = sink.trim() != "n/a";
            continue;
        }
        let Some((key, value)) = line.split_once(" = ") else {
            continue;
        };
        let value = value.trim().trim_matches('"');
        match key.trim() {
            "api.bluez5.address" => node.address = Some(value.to_ascii_uppercase()),
            "api.bluez5.profile" => node.profile = Profile::of(value),
            "api.bluez5.codec" => node.codec = codec_name(value),
            _ => {}
        }
    }
    let mut found: Vec<Link> = Vec::new();
    for node in nodes.into_iter().filter(|n| !n.monitor) {
        let (Some(address), Some(profile)) = (node.address, node.profile) else {
            continue;
        };
        if found.iter().any(|l| l.address == address) || found.len() >= MAX_LINKS {
            continue;
        }
        found.push(Link {
            address,
            profile,
            codec: node.codec,
        });
    }
    found
}

/// The link of the BlueZ device at `path` (`/org/bluez/hci0/dev_AA_BB_CC_DD_EE_FF`).
pub fn link_of<'a>(links: &'a [Link], path: &str) -> Option<&'a Link> {
    let (_, device) = path.rsplit_once("/dev_")?;
    let address = device.replace('_', ":").to_ascii_uppercase();
    links.iter().find(|link| link.address == address)
}

/// Bluetooth links read at most: more devices than a computer connects.
const MAX_LINKS: usize = 16;

/// The ids of the streams `pactl list short sink-inputs` (or `source-outputs`) lists: the first
/// column of each line, digits only.
fn stream_ids(listed: &str) -> Vec<&str> {
    listed
        .lines()
        .filter_map(|line| line.split_whitespace().next())
        .filter(|id| !id.is_empty() && id.bytes().all(|b| b.is_ascii_digit()))
        .collect()
}

/// A sink or a source, as Control Room lists them (lot D-26a).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Endpoint {
    /// Its name, which `set-default-sink` takes.
    pub name: String,
    /// What it is called (« Haut-parleurs intégrés »), or its name without a description.
    pub description: String,
}

/// The sinks or the sources of the output of `pactl list sinks` or `pactl list sources`, in
/// their order, without the monitors of the sinks, which are no microphone.
pub fn endpoints(list: &str) -> Vec<Endpoint> {
    let mut found: Vec<(Endpoint, bool)> = Vec::new();
    for line in list.lines().map(str::trim) {
        if let Some(name) = line.strip_prefix("Name:") {
            let name = name.trim().to_owned();
            let endpoint = Endpoint {
                description: name.clone(),
                name,
            };
            found.push((endpoint, false));
        } else if let Some((endpoint, monitor)) = found.last_mut() {
            if let Some(text) = line.strip_prefix("Description:") {
                // A Bluetooth output is described by the device's own name: cleaned.
                endpoint.description = crate::names::shown(text);
            } else if let Some(sink) = line.strip_prefix("Monitor of Sink:") {
                *monitor = sink.trim() != "n/a";
            }
        }
    }
    found
        .into_iter()
        .filter(|(endpoint, monitor)| !monitor && !endpoint.name.ends_with(".monitor"))
        .map(|(endpoint, _)| endpoint)
        .collect()
}

/// The description of the sink `name` in the output of `pactl list sinks`; the name itself
/// when it has none.
pub fn description(sinks: &str, name: &str) -> String {
    let mut current = false;
    for line in sinks.lines().map(str::trim) {
        if let Some(found) = line.strip_prefix("Name:") {
            current = found.trim() == name;
        } else if current && let Some(text) = line.strip_prefix("Description:") {
            return crate::names::shown(text);
        }
    }
    crate::names::shown(name)
}

/// The default output or the default microphone.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Device {
    Output,
    Microphone,
}

impl Device {
    fn pactl(self) -> (&'static str, &'static str) {
        match self {
            Self::Output => ("sink", "@DEFAULT_SINK@"),
            Self::Microphone => ("source", "@DEFAULT_SOURCE@"),
        }
    }

    fn wpctl(self) -> &'static str {
        match self {
            Self::Output => "@DEFAULT_AUDIO_SINK@",
            Self::Microphone => "@DEFAULT_AUDIO_SOURCE@",
        }
    }
}

/// What the media keys go through: `pactl` when it is there, `wpctl` otherwise.
#[derive(Debug, Clone)]
pub enum Mixer {
    Pactl(Pactl),
    Wpctl(OsString),
}

impl Mixer {
    /// `pactl` if `PATH` has it, else `wpctl` if it has that, else `pactl`, which will then
    /// report its absence.
    pub fn find() -> Self {
        let path = std::env::var_os("PATH").unwrap_or_default();
        let has = |name: &str| std::env::split_paths(&path).any(|dir| dir.join(name).is_file());
        if !has("pactl") && has("wpctl") {
            return Self::Wpctl(OsString::from("wpctl"));
        }
        Self::Pactl(Pactl::default())
    }

    /// The volume and mute switch of `device`.
    pub fn sound(&self, device: Device) -> Result<Sound> {
        match self {
            Self::Pactl(pactl) => pactl.sound(device),
            Self::Wpctl(program) => parse_wpctl(&run(program, &["get-volume", device.wpctl()])?),
        }
    }

    /// Sets the volume of the default output, in percent, and unmutes it.
    pub fn set_volume(&self, percent: u16) -> Result<()> {
        match self {
            Self::Pactl(pactl) => {
                let value = format!("{percent}%");
                pactl.run(&["set-sink-volume", "@DEFAULT_SINK@", &value])?;
            }
            Self::Wpctl(program) => {
                let value = format!("{:.2}", f64::from(percent) / 100.0);
                run(program, &["set-volume", Device::Output.wpctl(), &value])?;
            }
        }
        self.mute(Device::Output, false)
    }

    pub fn mute(&self, device: Device, muted: bool) -> Result<()> {
        match self {
            Self::Pactl(pactl) => pactl.mute(device, muted),
            Self::Wpctl(program) => {
                let value = if muted { "1" } else { "0" };
                run(program, &["set-mute", device.wpctl(), value]).map(|_| ())
            }
        }
    }

    /// `steps` steps of the output volume, up when positive, down when negative, set at once;
    /// it also unmutes it. Returns the new sound, and whether a step pushed against the end
    /// (`crate::press`).
    pub fn step_volume(&self, steps: i32) -> Result<(Sound, bool)> {
        let now = self.sound(Device::Output)?;
        let (volume, pushed) = crate::press(now.volume, steps, step);
        self.set_volume(volume)?;
        let sound = Sound {
            volume,
            muted: false,
        };
        Ok((sound, pushed))
    }

    /// Mutes `device` if it plays, unmutes it otherwise. Returns the new sound.
    pub fn toggle_mute(&self, device: Device) -> Result<Sound> {
        let now = self.sound(device)?;
        self.mute(device, !now.muted)?;
        Ok(Sound {
            muted: !now.muted,
            ..now
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn outputs_and_microphones_are_listed_without_the_monitors() {
        let outputs = endpoints(include_str!("../fixtures/pactl-sinks.txt"));
        let names: Vec<&str> = outputs.iter().map(|e| e.description.as_str()).collect();
        assert_eq!(names, ["Haut-parleurs intégrés", "Sortie HDMI"]);
        assert_eq!(outputs[1].name, "alsa_output.pci-0000_05_00.1.hdmi-stereo");
        let inputs = endpoints(include_str!("../fixtures/pactl-sources.txt"));
        let names: Vec<&str> = inputs.iter().map(|e| e.description.as_str()).collect();
        assert_eq!(names, ["Microphone intégré", "Casque"]);
        // Without a description, the name.
        let bare = endpoints("Sink #1\n\tName: plain\n");
        assert_eq!(bare[0].description, "plain");
    }

    /// Lot PH-04c: what PipeWire says of each Bluetooth headset, as `pactl` writes it.
    #[test]
    fn the_profile_and_codec_of_each_headset_are_read() {
        let list = "Sink #63
\tState: RUNNING
\tName: bluez_output.AA_BB_CC_DD_EE_FF.1
\tDescription: AirPods Pro
\tProperties:
\t\tapi.bluez5.address = \"aa:bb:cc:dd:ee:ff\"
\t\tapi.bluez5.codec = \"aac\"
\t\tapi.bluez5.profile = \"a2dp-sink\"
\t\tdevice.bus = \"bluetooth\"
Sink #64
\tName: alsa_output.pci-0000_00_1f.3.analog-stereo
\tProperties:
\t\tdevice.bus = \"pci\"
Sink #70
\tName: bluez_output.11_22_33_44_55_66.1
\tProperties:
\t\tapi.bluez5.address = \"11:22:33:44:55:66\"
\t\tapi.bluez5.codec = \"msbc\"
\t\tapi.bluez5.profile = \"headset-head-unit\"

Source #71
\tName: bluez_input.11_22_33_44_55_66.0
\tProperties:
\t\tapi.bluez5.address = \"11:22:33:44:55:66\"
\t\tapi.bluez5.codec = \"msbc\"
\t\tapi.bluez5.profile = \"headset-head-unit\"
Source #72
\tName: bluez_output.AA_BB_CC_DD_EE_FF.1.monitor
\tMonitor of Sink: bluez_output.AA_BB_CC_DD_EE_FF.1
\tProperties:
\t\tapi.bluez5.address = \"AA:BB:CC:DD:EE:FF\"
\t\tapi.bluez5.profile = \"headset-head-unit\"
Sink #80
\tProperties:
\t\tapi.bluez5.address = \"77:88:99:AA:BB:CC\"
\t\tapi.bluez5.codec = \"lc3\"
\t\tapi.bluez5.profile = \"bap-sink\"
Sink #81
\tProperties:
\t\tapi.bluez5.address = \"DD:DD:DD:DD:DD:DD\"
\t\tapi.bluez5.codec = \"something-new\"
\t\tapi.bluez5.profile = \"a2dp-sink\"
Sink #82
\tProperties:
\t\tapi.bluez5.address = \"EE:EE:EE:EE:EE:EE\"
\t\tapi.bluez5.profile = \"off\"
";
        let link = |address: &str, profile, codec| Link {
            address: address.to_owned(),
            profile,
            codec,
        };
        assert_eq!(
            links(list),
            [
                link("AA:BB:CC:DD:EE:FF", Profile::Listening, Some("AAC")),
                link("11:22:33:44:55:66", Profile::Call, Some("mSBC")),
                link("77:88:99:AA:BB:CC", Profile::LeAudio, Some("LC3")),
                link("DD:DD:DD:DD:DD:DD", Profile::Listening, None),
            ]
        );
        assert_eq!(codec_name("sbc"), Some("SBC"));
        assert_eq!(codec_name("opus_05_duplex"), Some("Opus"));
        assert_eq!(Profile::of("headset-audio-gateway"), Some(Profile::Call));
        assert!(links("").is_empty());
        let read = links(list);
        let found = link_of(&read, "/org/bluez/hci0/dev_11_22_33_44_55_66");
        assert_eq!(found.map(|l| l.profile), Some(Profile::Call));
        assert_eq!(
            link_of(&read, "/org/bluez/hci0/dev_00_00_00_00_00_00"),
            None
        );
        assert_eq!(link_of(&read, "/org/bluez/hci0"), None);
        let many: String = (0..40)
            .map(|i| format!("Sink #{i}\n api.bluez5.address = \"00:00:00:00:00:{i:02}\"\n api.bluez5.profile = \"a2dp-sink\"\n"))
            .collect();
        assert_eq!(links(&many).len(), MAX_LINKS);
    }

    #[test]
    fn the_streams_playing_now_follow_the_new_output() {
        let listed =
            "71\t58\t70\tPipeWire\ts32le 2ch 48000Hz\n84\t58\t83\tPipeWire\tfloat32le\nbad line\n";
        assert_eq!(stream_ids(listed), ["71", "84"]);
        // A fake pactl that writes down what it is asked.
        let dir = std::env::temp_dir().join(format!("pactl-move-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let log = dir.join("calls");
        let script = dir.join("pactl");
        std::fs::write(
            &script,
            format!(
                "#!/bin/sh\necho \"$*\" >> {}\n[ \"$1\" = list ] && printf '7\\t1\\t2\\tx\\n9\\t1\\t2\\tx\\n'\nexit 0\n",
                log.display()
            ),
        )
        .unwrap();
        use std::os::unix::fs::PermissionsExt as _;
        std::fs::set_permissions(&script, std::fs::Permissions::from_mode(0o755)).unwrap();
        let pactl = Pactl {
            program: script.into_os_string(),
        };
        pactl.set_default_moving(Device::Output, "hdmi").unwrap();
        let calls = std::fs::read_to_string(&log).unwrap();
        assert_eq!(
            calls,
            "set-default-sink hdmi\nlist short sink-inputs\nmove-sink-input 7 hdmi\nmove-sink-input 9 hdmi\n"
        );
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn sound_on() {
        // Recorded on the reference laptop.
        let sound = parse(include_str!("../fixtures/pactl-55.txt")).unwrap();
        assert_eq!(
            sound,
            Sound {
                volume: 55,
                muted: false
            }
        );
    }

    #[test]
    fn sound_muted() {
        let sound = parse(include_str!("../fixtures/pactl-muted.txt")).unwrap();
        assert!(sound.muted);
    }

    #[test]
    fn incomplete_output_is_rejected() {
        assert!(parse("Mute: no\n").is_err());
        assert!(parse("Volume: front-left: 36045 /  55% / -15.58 dB\n").is_err());
    }

    #[test]
    fn wpctl_gives_a_fraction() {
        let sound = parse_wpctl("Volume: 0.55\n").unwrap();
        assert_eq!((sound.volume, sound.muted), (55, false));
        let sound = parse_wpctl("Volume: 0.30 [MUTED]\n").unwrap();
        assert_eq!((sound.volume, sound.muted), (30, true));
        assert!(parse_wpctl("nothing").is_err());
    }

    #[test]
    fn the_keys_step_by_five_up_to_one_hundred() {
        assert_eq!(step(55, true), 60);
        assert_eq!(step(57, true), 60);
        assert_eq!(step(57, false), 55);
        assert_eq!(step(55, false), 50);
        assert_eq!(step(0, false), 0);
        assert_eq!(step(3, false), 0);
        assert_eq!(step(98, true), 100);
        assert_eq!(step(100, true), 100);
        // Louder than the keys go, set elsewhere: up keeps it, down comes back.
        assert_eq!(step(120, true), 120);
        assert_eq!(step(120, false), 115);
    }

    #[test]
    fn the_output_is_named_by_its_description() {
        let sinks = include_str!("../fixtures/pactl-sinks.txt");
        let name = "alsa_output.pci-0000_05_00.6.analog-stereo";
        assert_eq!(description(sinks, name), "Haut-parleurs intégrés");
        let hdmi = "alsa_output.pci-0000_05_00.1.hdmi-stereo";
        assert_eq!(description(sinks, hdmi), "Sortie HDMI");
        assert_eq!(description(sinks, "unknown"), "unknown");
    }
}
