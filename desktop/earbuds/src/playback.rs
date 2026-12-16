//! The players wear detection pauses and resumes (ADR 0073, lot EB-05): only those whose sound
//! goes to the earbuds, found through PipeWire's streams (`pactl`, its PulseAudio server) and
//! the players of the session (MPRIS).
//!
//! A stream goes to the earbuds when its sink is theirs: `bluez_output.<address>…`. A player is
//! the stream's when they are the same process, or one is the other's parent or child (a
//! browser plays from a child process); failing that, when they are the same program, or the
//! same Flatpak application (`DesktopEntry` against `pipewire.access.portal.app_id`). Only a
//! player that plays is paused; only a player still paused is resumed.

use std::collections::BTreeSet;

use system_services::audio::Pactl;
use system_services::mpris::PREFIX;
use zbus::blocking::Connection;
use zbus::zvariant::OwnedValue;

const PATH: &str = "/org/mpris/MediaPlayer2";
const ROOT: &str = "org.mpris.MediaPlayer2";
const PLAYER: &str = "org.mpris.MediaPlayer2.Player";
const PROPERTIES: &str = "org.freedesktop.DBus.Properties";

/// The most players and streams looked at, and the deepest a process's parents are followed.
pub const MAX_PLAYERS: usize = 32;
pub const MAX_STREAMS: usize = 128;
pub const MAX_PARENTS: usize = 32;

/// How the service pauses and resumes: MPRIS for real, a fake in the tests.
pub trait Playback: Send + Sync {
    /// Pauses the players whose sound goes to the earbuds at `address` (`AA:BB:…`); returns
    /// the bus names of those it paused.
    fn pause(&self, address: &str) -> Vec<String>;
    /// Resumes those of `players` that are still paused.
    fn resume(&self, players: &[String]);
}

/// A stream of PipeWire, as `pactl list sink-inputs` gives it.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Stream {
    pub sink: u32,
    pub pid: Option<u32>,
    /// `pipewire.sec.pid`: the process as PipeWire saw it connect, outside a sandbox's
    /// namespace (a Flatpak's `application.process.id` is the one inside it).
    pub host_pid: Option<u32>,
    /// `application.process.binary`.
    pub binary: Option<String>,
    /// `pipewire.access.portal.app_id`: a Flatpak application's id.
    pub app_id: Option<String>,
}

/// A player of the session.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Player {
    /// Its bus name, `org.mpris.MediaPlayer2.…`.
    pub name: String,
    pub pid: Option<u32>,
    /// MPRIS's `DesktopEntry`, the application's id without `.desktop`.
    pub desktop_entry: Option<String>,
    pub playing: bool,
}

/// What is known of the processes: `/proc`, or a fake in the tests.
pub trait Processes {
    fn parent(&self, pid: u32) -> Option<u32>;
    /// The file name of its program.
    fn program(&self, pid: u32) -> Option<String>;
}

/// Whether the sink `name` is the earbuds' at `address` (`AA:BB:…`). PipeWire names it
/// `bluez_output.AA_BB_….1`, `.a2dp-sink`, or with colons as WirePlumber versions go: the
/// comparison ignores the separators and the case.
pub fn is_earbuds_sink(name: &str, address: &str) -> bool {
    let plain = |text: &str| -> String {
        text.chars()
            .filter(char::is_ascii_alphanumeric)
            .map(|c| c.to_ascii_lowercase())
            .collect()
    };
    let wanted = plain(address);
    let name = plain(name);
    wanted.len() == 12
        && name
            .strip_prefix("bluezoutput")
            .is_some_and(|rest| rest.starts_with(&wanted))
}

/// The sinks of the earbuds at `address` in `pactl list short sinks`: their number and name.
pub fn sinks_of(listed: &str, address: &str) -> Vec<(u32, String)> {
    listed
        .lines()
        .filter_map(|line| {
            let mut columns = line.split('\t');
            let id = columns.next()?.trim().parse().ok()?;
            let name = columns.next()?.trim();
            is_earbuds_sink(name, address).then(|| (id, name.to_owned()))
        })
        .collect()
}

/// The streams of `pactl list sink-inputs` (in the C locale), at most `MAX_STREAMS`.
pub fn streams(listed: &str) -> Vec<Stream> {
    let mut found: Vec<Stream> = Vec::new();
    for line in listed.lines().map(str::trim) {
        if line.starts_with("Sink Input #") {
            if found.len() == MAX_STREAMS {
                break;
            }
            found.push(Stream::default());
            continue;
        }
        let Some(stream) = found.last_mut() else {
            continue;
        };
        if let Some(sink) = line.strip_prefix("Sink:") {
            stream.sink = sink.trim().parse().unwrap_or(u32::MAX);
        } else if let Some((key, value)) = line.split_once(" = ") {
            let value = value.trim().trim_matches('"').to_owned();
            match key.trim() {
                "application.process.id" => stream.pid = value.parse().ok(),
                "pipewire.sec.pid" => stream.host_pid = value.parse().ok(),
                "application.process.binary" => stream.binary = Some(value),
                "pipewire.access.portal.app_id" => stream.app_id = Some(value),
                _ => {}
            }
        }
    }
    found
}

/// `pid` and its parents, up to `MAX_PARENTS`, without init.
fn lineage(processes: &dyn Processes, pid: u32) -> Vec<u32> {
    let mut line = vec![pid];
    let mut at = pid;
    while line.len() < MAX_PARENTS {
        match processes.parent(at) {
            Some(parent) if parent > 1 && !line.contains(&parent) => {
                line.push(parent);
                at = parent;
            }
            _ => break,
        }
    }
    line
}

/// The players that play `streams`, among those that play: by process first, by program or
/// application only for a stream no player is found for by process.
pub fn choose(players: &[Player], streams: &[Stream], processes: &dyn Processes) -> Vec<String> {
    let playing: Vec<&Player> = players.iter().filter(|p| p.playing).collect();
    let mut chosen = BTreeSet::new();
    for stream in streams {
        let pids: Vec<u32> = stream.pid.into_iter().chain(stream.host_pid).collect();
        let by_process: Vec<&str> = playing
            .iter()
            .filter(|player| {
                player.pid.is_some_and(|ppid| {
                    pids.iter().any(|&pid| {
                        lineage(processes, pid).contains(&ppid)
                            || lineage(processes, ppid).contains(&pid)
                    })
                })
            })
            .map(|player| player.name.as_str())
            .collect();
        if !by_process.is_empty() {
            chosen.extend(by_process.into_iter().map(str::to_owned));
            continue;
        }
        let program = pids
            .iter()
            .find_map(|&pid| processes.program(pid))
            .or_else(|| stream.binary.clone());
        for player in &playing {
            let same_program =
                program.is_some() && player.pid.and_then(|pid| processes.program(pid)) == program;
            let same_app = stream.app_id.is_some() && player.desktop_entry == stream.app_id;
            if same_program || same_app {
                chosen.insert(player.name.clone());
            }
        }
    }
    chosen.into_iter().collect()
}

/// Why the players were chosen, or why none was: written in the log at each pause.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Reason {
    /// Their streams go to the earbuds (same process, program or application).
    Streams,
    /// No stream tied to a player, but the earbuds are the default output: the players that
    /// play, as an iPhone pauses what plays through the earbuds.
    DefaultOutput,
    /// No stream tied to a player, and every stream that plays goes to the earbuds.
    OnlyEarbudsPlay,
    /// No player of the session plays.
    NoPlayerPlays,
    /// Streams go to the earbuds, others elsewhere, and none is tied to a player that plays.
    Unmatched,
    /// Nothing plays to the earbuds and they are not the default output.
    NotOnEarbuds,
}

/// The players to pause, and why.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Choice {
    pub players: Vec<String>,
    pub reason: Reason,
}

/// The players to pause when an earbud leaves the ear: those of the streams that go to the
/// earbuds' `sinks`; failing a stream tied to a player, those that play when the earbuds are
/// the default output or when everything that plays goes to them. Never worse than nothing.
pub fn decide(
    sinks: &[(u32, String)],
    default_is_earbuds: bool,
    streams: &[Stream],
    players: &[Player],
    processes: &dyn Processes,
) -> Choice {
    let (ours, elsewhere): (Vec<Stream>, Vec<Stream>) = streams
        .iter()
        .cloned()
        .partition(|s| sinks.iter().any(|(id, _)| *id == s.sink));
    let playing: Vec<String> = players
        .iter()
        .filter(|p| p.playing)
        .map(|p| p.name.clone())
        .collect();
    let choice = |players: Vec<String>, reason| Choice { players, reason };
    if playing.is_empty() {
        return choice(Vec::new(), Reason::NoPlayerPlays);
    }
    let chosen = choose(players, &ours, processes);
    if !chosen.is_empty() {
        return choice(chosen, Reason::Streams);
    }
    if default_is_earbuds {
        return choice(playing, Reason::DefaultOutput);
    }
    if !ours.is_empty() && elsewhere.is_empty() {
        return choice(playing, Reason::OnlyEarbudsPlay);
    }
    if ours.is_empty() {
        return choice(Vec::new(), Reason::NotOnEarbuds);
    }
    choice(Vec::new(), Reason::Unmatched)
}

/// `/proc`.
pub struct Proc;

impl Processes for Proc {
    fn parent(&self, pid: u32) -> Option<u32> {
        let stat = std::fs::read_to_string(format!("/proc/{pid}/stat")).ok()?;
        // `pid (comm) state ppid …`: the name may hold spaces and parentheses.
        let after = stat.get(stat.rfind(')')? + 1..)?;
        after.split_whitespace().nth(1)?.parse().ok()
    }

    fn program(&self, pid: u32) -> Option<String> {
        let exe = std::fs::read_link(format!("/proc/{pid}/exe")).ok()?;
        Some(exe.file_name()?.to_string_lossy().into_owned())
    }
}

/// The players of the session through MPRIS, the streams through `pactl`.
pub struct Mpris {
    pub session: Connection,
    pub pactl: Pactl,
}

impl Mpris {
    fn property(&self, name: &str, interface: &str, property: &str) -> Option<OwnedValue> {
        let reply = self
            .session
            .call_method(
                Some(name),
                PATH,
                Some(PROPERTIES),
                "Get",
                &(interface, property),
            )
            .ok()?;
        reply.body().deserialize::<OwnedValue>().ok()
    }

    fn status(&self, name: &str) -> Option<String> {
        String::try_from(self.property(name, PLAYER, "PlaybackStatus")?).ok()
    }

    fn players(&self) -> Vec<Player> {
        let Ok(dbus) = zbus::blocking::fdo::DBusProxy::new(&self.session) else {
            return Vec::new();
        };
        let Ok(names) = dbus.list_names() else {
            return Vec::new();
        };
        names
            .into_iter()
            .filter(|name| name.as_str().starts_with(PREFIX))
            .take(MAX_PLAYERS)
            .map(|name| {
                let name = name.to_string();
                let pid = zbus::names::BusName::try_from(name.as_str())
                    .ok()
                    .and_then(|bus| dbus.get_connection_unix_process_id(bus).ok());
                Player {
                    playing: self.status(&name).as_deref() == Some("Playing"),
                    desktop_entry: self
                        .property(&name, ROOT, "DesktopEntry")
                        .and_then(|v| String::try_from(v).ok()),
                    pid,
                    name,
                }
            })
            .collect()
    }

    fn call(&self, name: &str, method: &str) -> bool {
        match self
            .session
            .call_method(Some(name), PATH, Some(PLAYER), method, &())
        {
            Ok(_) => true,
            Err(error) => {
                tracing::warn!(player = name, %error, method, "the player did not answer");
                false
            }
        }
    }
}

impl Playback for Mpris {
    fn pause(&self, address: &str) -> Vec<String> {
        let read = |what: &str| match self.pactl.list(what) {
            Ok(text) => text,
            Err(problem) => {
                tracing::warn!(%problem, what, "PipeWire not read");
                String::new()
            }
        };
        let sinks = sinks_of(&read("short sinks"), address);
        let default = self
            .pactl
            .default_name(system_services::audio::Device::Output)
            .unwrap_or_default();
        let default_is_earbuds = is_earbuds_sink(&default, address);
        let streams = streams(&read("sink-inputs"));
        let players = self.players();
        let choice = decide(&sinks, default_is_earbuds, &streams, &players, &Proc);
        let on_earbuds = streams
            .iter()
            .filter(|s| sinks.iter().any(|(id, _)| *id == s.sink))
            .count();
        let playing: Vec<&str> = players
            .iter()
            .filter(|p| p.playing)
            .map(|p| p.name.as_str())
            .collect();
        let sink_names: Vec<&str> = sinks.iter().map(|(_, name)| name.as_str()).collect();
        tracing::info!(
            address,
            sinks = ?sink_names,
            default = %default,
            streams = streams.len(),
            on_earbuds,
            players = players.len(),
            ?playing,
            reason = ?choice.reason,
            chosen = ?choice.players,
            "an earbud left the ear: the players to pause"
        );
        choice
            .players
            .into_iter()
            .filter(|name| self.call(name, "Pause"))
            .inspect(|name| tracing::info!(player = %name, "paused: an earbud left the ear"))
            .collect()
    }

    fn resume(&self, players: &[String]) {
        for name in players {
            // Stopped, playing again, or gone: the user decided, nothing is resumed.
            let status = self.status(name);
            if status.as_deref() == Some("Paused") && self.call(name, "Play") {
                tracing::info!(player = %name, "resumed: the earbud is back");
            } else {
                tracing::info!(player = %name, ?status, "not resumed: no longer paused by us");
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use std::collections::HashMap;

    use super::*;

    const SINKS: &str = "56\talsa_output.pci-0000_00_1f.3.analog-stereo\tPipeWire\ts32le 2ch 48000Hz\tSUSPENDED\n\
                         57\tbluez_output.AC_12_34_56_78_9A.1\tPipeWire\tfloat32le 2ch 48000Hz\tRUNNING\n\
                         58\tbluez_output.AC_12_34_56_78_9B.1\tPipeWire\tfloat32le 2ch 48000Hz\tIDLE\n";

    const INPUTS: &str = "Sink Input #70\n\tDriver: PipeWire\n\tOwner Module: n/a\n\tClient: 69\n\tSink: 57\n\
                          \tProperties:\n\t\tapplication.name = \"Firefox\"\n\
                          \t\tapplication.process.id = \"501\"\n\
                          \t\tapplication.process.binary = \"firefox\"\n\
                          Sink Input #71\n\tSink: 56\n\tProperties:\n\
                          \t\tapplication.process.id = \"600\"\n\
                          \t\tapplication.process.binary = \"mpv\"\n\
                          Sink Input #72\n\tSink: 57\n\tProperties:\n\
                          \t\tapplication.process.id = \"700\"\n\
                          \t\tpipewire.access.portal.app_id = \"com.spotify.Client\"\n";

    struct Fake(HashMap<u32, (u32, &'static str)>);

    impl Processes for Fake {
        fn parent(&self, pid: u32) -> Option<u32> {
            self.0.get(&pid).map(|(parent, _)| *parent)
        }
        fn program(&self, pid: u32) -> Option<String> {
            self.0.get(&pid).map(|(_, program)| (*program).to_owned())
        }
    }

    fn player(name: &str, pid: u32, entry: Option<&str>, playing: bool) -> Player {
        Player {
            name: name.to_owned(),
            pid: Some(pid),
            desktop_entry: entry.map(str::to_owned),
            playing,
        }
    }

    #[test]
    fn the_earbuds_sinks_and_their_streams_are_read() {
        assert_eq!(
            sinks_of(SINKS, "AC:12:34:56:78:9A"),
            vec![(57, String::from("bluez_output.AC_12_34_56_78_9A.1"))]
        );
        assert_eq!(sinks_of(SINKS, "ac:12:34:56:78:9b")[0].0, 58);
        assert!(sinks_of(SINKS, "AC:12:34:56:78:9").is_empty());
        let streams = streams(INPUTS);
        assert_eq!(streams.len(), 3);
        assert_eq!(
            streams[0],
            Stream {
                sink: 57,
                pid: Some(501),
                binary: Some(String::from("firefox")),
                ..Stream::default()
            }
        );
        assert_eq!(streams[2].app_id.as_deref(), Some("com.spotify.Client"));
    }

    #[test]
    fn only_the_players_of_the_earbuds_streams_are_chosen() {
        // Firefox plays from a child (501) of its main process (500), which owns the MPRIS
        // name; mpv plays to the speakers; Spotify, a Flatpak, behind a proxy's pid (900).
        let processes = Fake(HashMap::from([
            (501, (500, "firefox")),
            (500, (1, "firefox")),
            (600, (1, "mpv")),
            (700, (650, "spotify")),
            (900, (1, "xdg-dbus-proxy")),
        ]));
        let players = [
            player(
                "org.mpris.MediaPlayer2.firefox.instance_1_500",
                500,
                Some("firefox"),
                true,
            ),
            player("org.mpris.MediaPlayer2.mpv", 600, None, true),
            player(
                "org.mpris.MediaPlayer2.spotify",
                900,
                Some("com.spotify.Client"),
                true,
            ),
            player("org.mpris.MediaPlayer2.vlc", 800, None, false),
        ];
        let to_earbuds: Vec<Stream> = streams(INPUTS)
            .into_iter()
            .filter(|s| s.sink == 57)
            .collect();
        assert_eq!(
            choose(&players, &to_earbuds, &processes),
            vec![
                String::from("org.mpris.MediaPlayer2.firefox.instance_1_500"),
                String::from("org.mpris.MediaPlayer2.spotify"),
            ]
        );
        // A player paused already is not taken.
        let mut paused = players.clone();
        paused[0].playing = false;
        assert_eq!(
            choose(&paused, &to_earbuds, &processes),
            vec![String::from("org.mpris.MediaPlayer2.spotify")]
        );
    }

    #[test]
    fn the_same_program_counts_only_without_a_process_found() {
        // Two mpv: the one whose process plays to the earbuds, not the other.
        let processes = Fake(HashMap::from([(10, (1, "mpv")), (20, (1, "mpv"))]));
        let players = [
            player("org.mpris.MediaPlayer2.mpv.a", 10, None, true),
            player("org.mpris.MediaPlayer2.mpv.b", 20, None, true),
        ];
        let stream = Stream {
            sink: 57,
            pid: Some(20),
            binary: Some(String::from("mpv")),
            ..Stream::default()
        };
        assert_eq!(
            choose(&players, std::slice::from_ref(&stream), &processes),
            vec![String::from("org.mpris.MediaPlayer2.mpv.b")]
        );
        // A stream of a process gone: the program's players.
        let gone = Stream {
            pid: Some(30),
            ..stream
        };
        assert_eq!(choose(&players, &[gone], &processes).len(), 2);
        // A stream of no player: nothing.
        let other = Stream {
            sink: 57,
            pid: Some(40),
            binary: Some(String::from("game")),
            ..Stream::default()
        };
        assert!(choose(&players, &[other], &processes).is_empty());
    }

    #[test]
    fn the_earbuds_sink_is_known_whatever_its_separators() {
        let address = "74:77:86:0D:A3:6C";
        for name in [
            "bluez_output.74_77_86_0D_A3_6C.1",
            "bluez_output.74_77_86_0D_A3_6C.a2dp-sink",
            "bluez_output.74:77:86:0D:A3:6C.1",
            "bluez_output.74_77_86_0d_a3_6c",
        ] {
            assert!(is_earbuds_sink(name, address), "{name}");
        }
        for name in [
            "bluez_output.74_77_86_0D_A3_6D.1",
            "bluez_input.74_77_86_0D_A3_6C.0",
            "alsa_output.pci-0000_00_1f.3.analog-stereo",
            "",
        ] {
            assert!(!is_earbuds_sink(name, address), "{name}");
        }
        assert!(!is_earbuds_sink("bluez_output.", ""));
    }

    #[test]
    fn a_flatpak_is_matched_by_the_pid_pipewire_saw() {
        // The browser's stream says 2 (its pid inside the sandbox); PipeWire saw 4242, a
        // child of the process that owns the MPRIS name.
        let processes = Fake(HashMap::from([
            (4242, (4200, "firefox")),
            (4200, (1, "bwrap")),
        ]));
        let stream = Stream {
            sink: 57,
            pid: Some(2),
            host_pid: Some(4242),
            ..Stream::default()
        };
        let players = [player(
            "org.mpris.MediaPlayer2.firefox.instance_1_4200",
            4200,
            None,
            true,
        )];
        assert_eq!(
            choose(&players, &[stream], &processes),
            vec![String::from(
                "org.mpris.MediaPlayer2.firefox.instance_1_4200"
            )]
        );
    }

    #[test]
    fn without_a_stream_tied_to_a_player_the_players_that_play_are_paused_on_the_earbuds() {
        let none = Fake(HashMap::new());
        let sinks = [(57, String::from("bluez_output.AC_12_34_56_78_9A.1"))];
        // YouTube in a browser whose stream names no process the player owns.
        let to_earbuds = Stream {
            sink: 57,
            pid: Some(31337),
            ..Stream::default()
        };
        let to_speakers = Stream {
            sink: 56,
            pid: Some(600),
            ..Stream::default()
        };
        let players = [
            player(
                "org.mpris.MediaPlayer2.chromium.instance9",
                9,
                Some("chromium"),
                true,
            ),
            player("org.mpris.MediaPlayer2.vlc", 8, None, false),
        ];
        let browser = vec![String::from("org.mpris.MediaPlayer2.chromium.instance9")];
        // The earbuds are the default output: what plays is paused.
        let choice = decide(
            &sinks,
            true,
            &[to_earbuds.clone(), to_speakers.clone()],
            &players,
            &none,
        );
        assert_eq!(
            choice,
            Choice {
                players: browser.clone(),
                reason: Reason::DefaultOutput
            }
        );
        // Not the default, but all that plays goes to them.
        let choice = decide(
            &sinks,
            false,
            std::slice::from_ref(&to_earbuds),
            &players,
            &none,
        );
        assert_eq!(
            choice,
            Choice {
                players: browser,
                reason: Reason::OnlyEarbudsPlay
            }
        );
        // Not the default, something plays elsewhere: nothing is guessed.
        let choice = decide(
            &sinks,
            false,
            &[to_earbuds, to_speakers.clone()],
            &players,
            &none,
        );
        assert_eq!(choice.reason, Reason::Unmatched);
        assert!(choice.players.is_empty());
        // Nothing to the earbuds, not the default: nothing.
        let choice = decide(&sinks, false, &[to_speakers], &players, &none);
        assert_eq!(choice.reason, Reason::NotOnEarbuds);
        // No player plays: nothing.
        let choice = decide(&sinks, true, &[], &players[1..], &none);
        assert_eq!(choice.reason, Reason::NoPlayerPlays);
    }

    #[test]
    fn a_process_that_names_itself_strangely_is_read() {
        // `/proc/<pid>/stat` of this very test: its parent is a number.
        assert!(Proc.parent(std::process::id()).is_some());
        assert!(Proc.program(std::process::id()).is_some());
    }
}
