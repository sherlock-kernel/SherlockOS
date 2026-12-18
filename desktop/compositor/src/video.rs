//! Video wallpapers (lot PZ-13, ADR 0079): a video of the user's played in a loop, without
//! sound, behind everything, as the wallpaper.
//!
//! The compositor never decodes a video itself: a file from the Web is untrusted, and its
//! demuxers and decoders are a large surface. It starts mpv for it, on a Wayland connection of
//! its own (`WAYLAND_SOCKET`, as the lock program) and a control socket (`--input-ipc-client`),
//! in bubblewrap's sandbox when it is installed: no network, the system read only. mpv decodes on
//! the GPU (`--hwdec=auto-safe`: VA-API on AMD and Intel, NVDEC on NVIDIA) and draws each frame
//! into its window's buffer, a dmabuf the compositor imports as a texture without a copy. That
//! window is never a window of the desktop: the compositor takes its buffer as the wallpaper's
//! image, placed by `wallpaper::placement` like a picture (cover, contain, center), over the
//! still of the setting (`path`), which shows from the first frame of the session until the
//! video's first frame fades in. The frame callbacks of that window are sent only while the
//! video plays; paused, mpv decodes nothing. See "Video wallpapers" in `docs/compositor.md`.

use std::{
    cell::Cell,
    ffi::OsString,
    io::{ErrorKind, Read as _, Write as _},
    os::{
        fd::{AsRawFd as _, BorrowedFd},
        unix::{
            fs::DirBuilderExt as _,
            net::{UnixListener, UnixStream},
            process::CommandExt as _,
        },
    },
    path::{Path, PathBuf},
    process::{Child, Command, Stdio},
    sync::Arc,
    time::{Duration, Instant},
};

use smithay::{
    desktop::utils::send_frames_surface_tree,
    output::Output,
    reexports::calloop::{Interest, Mode, PostAction, RegistrationToken, generic::Generic},
    reexports::wayland_server::{
        Resource as _,
        backend::{ClientId, DisconnectReason},
        protocol::wl_surface::WlSurface,
    },
    wayland::shell::xdg::ToplevelSurface,
};

use crate::{ClientState, State};

/// The player: mpv, from the `PATH`.
pub const PLAYER: &str = "mpv";

/// The sandbox, when installed: bubblewrap.
pub const SANDBOX: &str = "bwrap";

/// Starts of the player for one video before it is given up: the still stays.
pub const MAX_ATTEMPTS: u32 = 3;

/// The pause before the player is started again, after its `attempts`-th start died: 2 s, 10 s,
/// then 60 s.
pub fn retry_delay(attempts: u32) -> Duration {
    match attempts {
        0 | 1 => Duration::from_secs(2),
        2 => Duration::from_secs(10),
        _ => Duration::from_secs(60),
    }
}

/// mpv's options: no configuration, script, network nor sound of any kind; looped; decoded on
/// the GPU when it can; drawn on the GPU (libplacebo), else by the processor into shared memory;
/// a window no larger than `largest` (the largest screen, in pixels), without border nor cursor,
/// that never keeps the screens awake; controlled through the socket `ipc` (a descriptor it
/// inherits); `paused` from its first frame. The video comes after `--`: a path, never an
/// option nor a URL.
pub fn mpv_arguments(video: &Path, ipc: i32, largest: (i32, i32), paused: bool) -> Vec<OsString> {
    let mut arguments: Vec<OsString> = [
        "--no-config",
        "--load-scripts=no",
        "--ytdl=no",
        "--access-references=no",
        "--load-unsafe-playlists=no",
        "--audio=no",
        "--ao=null",
        "--sub=no",
        "--osc=no",
        "--osd-level=0",
        "--input-default-bindings=no",
        "--input-vo-keyboard=no",
        "--input-cursor=no",
        "--cursor-autohide=always",
        "--border=no",
        "--stop-screensaver=no",
        "--force-window=no",
        "--idle=no",
        "--keep-open=no",
        "--loop-file=inf",
        "--hwdec=auto-safe",
        "--vo=gpu-next,gpu,wlshm",
        // On a software renderer too, rather than a second output whose first window has no
        // size.
        "--gpu-sw",
        // Wayland's EGL only: never the screens themselves (DRM) nor X11. One context: mpv
        // 0.37 (Ubuntu 24.04's) takes no list here.
        "--gpu-context=wayland",
        "--msg-level=all=error,vd=info",
    ]
    .into_iter()
    .map(OsString::from)
    .collect();
    let (w, h) = (largest.0.max(1), largest.1.max(1));
    arguments.push(format!("--autofit-larger={w}x{h}").into());
    arguments.push(format!("--input-ipc-client=fd://{ipc}").into());
    if paused {
        arguments.push("--pause".into());
    }
    arguments.push("--".into());
    arguments.push(video.as_os_str().to_owned());
    arguments
}

/// bubblewrap's options around the player of `video`: the system read only, `/dev` for the GPU,
/// a `/tmp` of its own (the video still seen, read only, if it lies there), no network, its own
/// processes, gone with the compositor.
pub fn sandbox_arguments(video: &Path) -> Vec<OsString> {
    let video = video.as_os_str().to_owned();
    let mut arguments: Vec<OsString> = [
        "--ro-bind",
        "/",
        "/",
        "--dev-bind",
        "/dev",
        "/dev",
        "--proc",
        "/proc",
        "--tmpfs",
        "/tmp",
    ]
    .into_iter()
    .map(OsString::from)
    .collect();
    arguments.extend([OsString::from("--ro-bind-try"), video.clone(), video]);
    arguments.extend(
        [
            "--unshare-net",
            "--unshare-ipc",
            "--unshare-pid",
            "--unshare-uts",
            "--die-with-parent",
            "--new-session",
            "--",
        ]
        .into_iter()
        .map(OsString::from),
    );
    arguments
}

/// A Wayland socket for the player, `wayland` in a folder of its own of the runtime folder,
/// open to its owner only, listening.
fn player_socket() -> Option<(PathBuf, UnixListener)> {
    let runtime = std::env::var_os("XDG_RUNTIME_DIR").map(PathBuf::from)?;
    let dir = runtime.join(format!("sherlockos-video-{}", std::process::id()));
    let made = std::fs::DirBuilder::new()
        .mode(0o700)
        .create(&dir)
        .or_else(|err| match err.kind() {
            ErrorKind::AlreadyExists => Ok(()),
            _ => Err(err),
        });
    let socket = dir.join("wayland");
    let _ = std::fs::remove_file(&socket);
    let listener = made
        .and_then(|()| UnixListener::bind(&socket))
        .and_then(|listener| listener.set_nonblocking(true).map(|()| listener));
    match listener {
        Ok(listener) => Some((socket, listener)),
        Err(err) => {
            tracing::warn!(
                "video: no socket for the player in {}: {err}",
                dir.display()
            );
            None
        }
    }
}

/// Removes the player's socket and its folder.
fn remove_socket(socket: &Path) {
    let _ = std::fs::remove_file(socket);
    if let Some(dir) = socket.parent() {
        let _ = std::fs::remove_dir(dir);
    }
}

/// Whether the process `pid` is `ancestor` or one of its descendants, up to 8 generations: the
/// parents read in `/proc`.
pub fn descends_from(pid: u32, ancestor: u32) -> bool {
    let mut pid = pid;
    for _ in 0..8 {
        if pid == ancestor {
            return true;
        }
        let Some(parent) = parent_of(pid) else {
            return false;
        };
        if parent <= 1 {
            return false;
        }
        pid = parent;
    }
    false
}

/// The parent of the process `pid`: the field after the state, past the name in brackets.
fn parent_of(pid: u32) -> Option<u32> {
    let stat = std::fs::read_to_string(format!("/proc/{pid}/stat")).ok()?;
    let rest = &stat[stat.rfind(')')? + 1..];
    rest.split_whitespace().nth(1)?.parse().ok()
}

/// The first program of `PATH` named `name`.
fn which(name: &str) -> Option<PathBuf> {
    let path = std::env::var_os("PATH")?;
    std::env::split_paths(&path)
        .map(|dir| dir.join(name))
        .find(|candidate| candidate.is_file())
}

/// Why the video does not play now: the player keeps its last frame, and decodes nothing.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct Hidden {
    /// The session is locked.
    pub locked: bool,
    /// The screens are dark, or going.
    pub dark: bool,
    /// Every screen is covered: a fullscreen or maximized window on each (lot PZ-14).
    pub covered: bool,
    /// A game's window is shown: the GPU is the game's (lot PZ-14).
    pub game: bool,
    /// On battery, as `video-on-battery` asks (lot PZ-14).
    pub battery: bool,
}

impl Hidden {
    /// Whether the video waits.
    pub fn pauses(self) -> bool {
        self.locked || self.dark || self.covered || self.game || self.battery
    }
}

/// Where the kernel lists the power supplies, read for the battery rule.
pub const POWER_SUPPLIES: &str = system_services::battery::SYSFS;

/// The battery's charge when the machine runs on it, `None` plugged in or without one.
pub fn on_battery(root: &Path) -> Option<u8> {
    let battery = system_services::battery::read(root)?;
    (battery.state == system_services::battery::State::Discharging).then_some(battery.percent)
}

/// The time between two frames of a video shown at `fps` frames per second at most.
pub fn frame_interval(fps: Option<u32>) -> Option<Duration> {
    fps.filter(|f| *f > 0)
        .map(|f| Duration::from_secs_f64(1.0 / f64::from(f)))
}

/// Whether a frame callback is due at `now`, the last one sent at `last`: at most one per
/// `interval`, give or take a quarter (the screens' blanks do not fall on it exactly).
pub fn frame_due(last: Option<Duration>, now: Duration, interval: Option<Duration>) -> bool {
    match (last, interval) {
        (Some(last), Some(interval)) => now.saturating_sub(last) >= interval * 3 / 4,
        _ => true,
    }
}

/// The player that runs, and its connections.
struct Player {
    child: Option<Child>,
    /// Its Wayland connections: mpv may open more than one (its clipboard, its video output).
    clients: Vec<ClientId>,
    ipc: Option<UnixStream>,
    /// Its own Wayland socket, in a folder of its own, and its source in the loop.
    socket: Option<(PathBuf, RegistrationToken)>,
}

/// The video of the setting and its player.
#[derive(Default)]
pub struct Video {
    /// The video the setting asks for.
    wanted: Option<PathBuf>,
    player: Option<Player>,
    /// Starts of the player for `wanted`, and when the next may come.
    attempts: u32,
    retry_at: Option<Instant>,
    /// The player's window, once it made one.
    surface: Option<ToplevelSurface>,
    /// What the player was last told: paused or playing.
    paused: Option<bool>,
    /// On battery as `video-on-battery` asks, read with the 2-second check (lot PZ-14).
    battery: bool,
    /// The folder of the power supplies, the tests' otherwise.
    power_supplies: Option<PathBuf>,
    /// When its last frame callback was sent, for the frame rate at most (lot PZ-14).
    last_frame: Cell<Option<Duration>>,
    /// Its window has entered the screens (after its first frame).
    entered: bool,
}

impl Video {
    /// The video's surface, once the player has made its window.
    pub fn surface(&self) -> Option<&WlSurface> {
        self.surface.as_ref().map(ToplevelSurface::wl_surface)
    }

    /// Whether the video's frames are wanted now: a player runs and is not paused.
    pub fn playing(&self) -> bool {
        self.surface.is_some() && self.paused == Some(false)
    }

    /// Whether `client` is a connection of the player.
    fn is_player(&self, client: &ClientId) -> bool {
        self.player
            .as_ref()
            .is_some_and(|p| p.clients.contains(client))
    }

    /// Tells the player to pause or play, once per change. A full socket (the player stuck)
    /// drops the order: it is sent again at the next turn.
    fn tell_paused(&mut self, paused: bool) {
        if self.paused == Some(paused) {
            return;
        }
        let Some(ipc) = self.player.as_mut().and_then(|p| p.ipc.as_mut()) else {
            return;
        };
        let line = format!("{{\"command\":[\"set_property\",\"pause\",{paused}]}}\n");
        match ipc.write(line.as_bytes()) {
            Ok(n) if n == line.len() => self.paused = Some(paused),
            Ok(_) => tracing::debug!("video: the order to the player was cut"),
            Err(err) if err.kind() == ErrorKind::WouldBlock => {}
            Err(err) => tracing::debug!("video: the player's socket: {err}"),
        }
    }

    /// Reads and drops what the player says on its socket: its answers and events are of no use,
    /// and a full socket would hold it.
    fn drain(&mut self) {
        let Some(ipc) = self.player.as_mut().and_then(|p| p.ipc.as_mut()) else {
            return;
        };
        let mut buffer = [0u8; 4096];
        for _ in 0..16 {
            match ipc.read(&mut buffer) {
                Ok(0) | Err(_) => break,
                Ok(_) => {}
            }
        }
    }
}

impl State {
    /// Follows the setting's video (`wallpaper.conf`'s `video`): starts its player, stops it,
    /// or starts it again after it died. Called with the check of the setting, every 2 seconds.
    pub fn sync_video(&mut self) {
        let wanted = self
            .wallpaper
            .video()
            .filter(|_| !self.greeter && !crate::mode_switch::in_game_mode())
            .map(Path::to_path_buf);
        if wanted != self.video.wanted {
            self.stop_video_player();
            self.video.wanted = wanted;
            self.video.attempts = 0;
            self.video.retry_at = None;
        }
        // The player died: the still stays until it is started again.
        let died = self.video.player.as_mut().and_then(|player| {
            let child = player.child.as_mut()?;
            child.try_wait().ok().flatten()
        });
        if let Some(status) = died {
            tracing::warn!(%status, "video: the player stopped");
            self.stop_video_player();
            self.video.retry_at = Some(Instant::now() + retry_delay(self.video.attempts));
        }
        let Some(video) = self.video.wanted.clone() else {
            return;
        };
        let root = self.video.power_supplies.clone();
        let root = root.as_deref().unwrap_or(Path::new(POWER_SUPPLIES));
        self.video.battery = self.wallpaper.on_battery.pauses(on_battery(root));
        let due = self.video.retry_at.is_none_or(|at| Instant::now() >= at);
        if self.video.player.is_none() && due && self.video.attempts < MAX_ATTEMPTS {
            self.video.attempts += 1;
            self.start_video_player(&video);
        }
    }

    /// Starts mpv for `video`, on connections of its own.
    fn start_video_player(&mut self, video: &Path) {
        if !video.is_file() {
            tracing::warn!("video: {} is not a file", video.display());
            self.video.attempts = MAX_ATTEMPTS;
            return;
        }
        let Some(mpv) = which(PLAYER) else {
            tracing::warn!("video: mpv is not installed, the still stays");
            self.video.attempts = MAX_ATTEMPTS;
            return;
        };
        let (ipc_ours, ipc_theirs) = match UnixStream::pair() {
            Ok(pair) => pair,
            Err(err) => {
                tracing::warn!("video: no socket for the player: {err}");
                return;
            }
        };
        // A Wayland socket of its own, which accepts the player's processes only: mpv opens
        // more than one connection, which a single `WAYLAND_SOCKET` would not give it.
        let Some((socket, listener)) = player_socket() else {
            return;
        };
        let largest = self.views().iter().fold((0, 0), |(w, h), (_, view)| {
            (w.max(view.frame.size.w), h.max(view.frame.size.h))
        });
        let hidden = self.video_hidden().pauses();
        let ipc = ipc_theirs.as_raw_fd();
        let mut arguments = mpv_arguments(video, ipc, largest, hidden);
        let mut command = match which(SANDBOX) {
            Some(bwrap) => {
                let mut command = Command::new(bwrap);
                command.args(sandbox_arguments(video)).arg(mpv);
                command
            }
            None => {
                tracing::info!("video: bubblewrap is not installed, mpv runs without its sandbox");
                Command::new(mpv)
            }
        };
        command
            .args(arguments.drain(..))
            .env_remove("DISPLAY")
            .env_remove("WAYLAND_SOCKET")
            .env("WAYLAND_DISPLAY", &socket)
            // mpv says its errors on its standard output: the session's log, as the compositor's.
            .stdin(Stdio::null());
        // SAFETY: between fork and exec, only `fcntl` runs, which is async-signal-safe: it lets
        // the child keep its end of the control socket, which only it gets (the parent's copy
        // keeps close-on-exec, so no other program inherits it).
        unsafe {
            command.pre_exec(move || {
                let fd = BorrowedFd::borrow_raw(ipc);
                rustix::io::fcntl_setfd(fd, rustix::io::FdFlags::empty())
                    .map_err(std::io::Error::from)
            });
        }
        let spawned = command.spawn();
        drop(ipc_theirs);
        let child = match spawned {
            Ok(child) => child,
            Err(err) => {
                tracing::warn!("video: mpv cannot start: {err}");
                remove_socket(&socket);
                self.video.retry_at = Some(Instant::now() + retry_delay(self.video.attempts));
                return;
            }
        };
        let pid = child.id();
        tracing::info!(pid, video = %video.display(), "video: player started");
        let source = Generic::new(listener, Interest::READ, Mode::Level);
        let token = self
            .loop_handle
            .insert_source(source, move |_, listener, state| {
                while let Ok((stream, _)) = listener.accept() {
                    state.accept_video_client(stream, pid);
                }
                Ok(PostAction::Continue)
            });
        let token = match token {
            Ok(token) => Some((socket, token)),
            Err(err) => {
                tracing::warn!("video: the player's socket: {}", err.error);
                remove_socket(&socket);
                None
            }
        };
        self.plug_video_player(ipc_ours, Some(child), token);
        self.video.paused = Some(hidden);
    }

    /// A connection on the player's socket: taken if it comes from the player, `pid`, or one of
    /// its processes (bubblewrap's mpv); any other program of the user is refused.
    fn accept_video_client(&mut self, stream: UnixStream, pid: u32) {
        let peer = rustix::net::sockopt::socket_peercred(&stream).ok();
        let ours = peer
            .is_some_and(|cred| descends_from(cred.pid.as_raw_nonzero().get().unsigned_abs(), pid));
        if !ours {
            tracing::warn!(
                ?peer,
                "video: a connection that is not the player's, refused"
            );
            return;
        }
        self.insert_video_client(stream);
    }

    /// One more Wayland connection of the player.
    fn insert_video_client(&mut self, stream: UnixStream) {
        let data = Arc::new(ClientState::default());
        match self.display_handle.insert_client(stream, data) {
            Ok(client) => {
                if let Some(player) = self.video.player.as_mut() {
                    player.clients.push(client.id());
                }
            }
            Err(err) => tracing::warn!("video: the player's connection refused: {err}"),
        }
    }

    /// The player's control socket and process, before its Wayland connections come.
    fn plug_video_player(
        &mut self,
        ipc: UnixStream,
        child: Option<Child>,
        socket: Option<(PathBuf, RegistrationToken)>,
    ) {
        if let Err(err) = ipc.set_nonblocking(true) {
            tracing::warn!("video: the player's socket: {err}");
        }
        let mut player = Player {
            child,
            clients: Vec::new(),
            ipc: Some(ipc),
            socket,
        };
        // mpv's events are of no use: it is told not to send them.
        if let Some(ipc) = player.ipc.as_mut() {
            let _ = ipc.write_all(b"{\"command\":[\"disable_event\",\"all\"]}\n");
        }
        self.video.player = Some(player);
        self.video.paused = Some(false);
    }

    /// Plugs in `wayland` and `ipc` as the connections of the video's player: what
    /// `start_video_player` does with the sockets it gives mpv (the tests, whose player runs in
    /// their own process). The player starts playing.
    pub fn insert_video_player(&mut self, wayland: UnixStream, ipc: UnixStream) {
        self.plug_video_player(ipc, None, None);
        self.insert_video_client(wayland);
    }

    /// Stops the player, its connection and its window: the still shows again.
    pub fn stop_video_player(&mut self) {
        let Some(mut player) = self.video.player.take() else {
            return;
        };
        for client in player.clients.drain(..) {
            self.display_handle
                .backend_handle()
                .kill_client(client, DisconnectReason::ConnectionClosed);
        }
        if let Some((socket, token)) = player.socket.take() {
            self.loop_handle.remove(token);
            remove_socket(&socket);
        }
        if let Some(mut child) = player.child.take() {
            let _ = child.kill();
            let _ = child.wait();
        }
        self.video.surface = None;
        self.video.paused = None;
        self.queue_redraw();
    }

    /// Why the video waits now.
    pub fn video_hidden(&self) -> Hidden {
        Hidden {
            locked: self.is_locked(),
            dark: self.power_phase() != crate::power::Phase::On,
            covered: self.screens_covered(),
            game: self
                .space
                .elements()
                .any(|w| self.is_visible(w) && crate::game_front::is_game(w)),
            battery: self.video.battery,
        }
    }

    /// Every screen has a fullscreen or maximized window of the active workspace over its
    /// wallpaper: nothing of the video shows but a blur behind the bar. Mission Control and
    /// « Afficher le bureau » show it.
    pub fn screens_covered(&self) -> bool {
        let outputs = self.outputs();
        if outputs.is_empty() || self.overview_open() || self.desktop_shown() {
            return false;
        }
        outputs.iter().all(|output| {
            self.space.elements().any(|w| {
                let arrangement = crate::handlers::Arrangement::of(w);
                (arrangement.fullscreen || arrangement.maximized)
                    && self.is_visible(w)
                    && crate::has_buffer(w)
                    && self.window_output(w).as_ref() == Some(output)
            })
        })
    }

    /// The folder of the power supplies the battery rule reads (the tests).
    pub fn set_video_power_supplies(&mut self, root: PathBuf) {
        self.video.power_supplies = Some(root);
    }

    /// At each turn of the loop: the player paused or playing as the desktop asks, and its
    /// socket read. Back to playing, a frame is drawn, which sends its frame callback.
    pub(crate) fn video_tick(&mut self) {
        if self.video.player.is_none() {
            return;
        }
        self.video.drain();
        let pause = self.video_hidden().pauses();
        let was = self.video.paused;
        self.video.tell_paused(pause);
        if was == Some(true) && self.video.paused == Some(false) {
            self.queue_redraw();
        }
    }

    /// A new toplevel of the player is the video's surface, never a window of the desktop.
    pub(crate) fn take_video_surface(&mut self, surface: &ToplevelSurface) -> bool {
        let client = surface.wl_surface().client().map(|c| c.id());
        if !client.is_some_and(|client| self.video.is_player(&client)) {
            return false;
        }
        self.video.surface = Some(surface.clone());
        self.video.entered = false;
        true
    }

    /// A commit of the video's surface: configured once, at its first commit, at the size the
    /// player chooses; each frame is drawn at the next screen frame.
    pub(crate) fn video_commit(&mut self, surface: &WlSurface) -> bool {
        let Some(toplevel) = &self.video.surface else {
            return false;
        };
        if toplevel.wl_surface() != surface {
            return false;
        }
        // The scale of the first screen.
        if let Some(output) = self.space.outputs().next() {
            let scale = output.current_scale();
            smithay::wayland::compositor::with_states(surface, |states| {
                smithay::wayland::fractional_scale::with_fractional_scale(states, |fractional| {
                    fractional.set_preferred_scale(scale.fractional_scale());
                });
                smithay::wayland::compositor::send_surface_state(
                    surface,
                    states,
                    scale.integer_scale(),
                    smithay::utils::Transform::Normal,
                );
            });
        }
        if !toplevel.is_initial_configure_sent() {
            // Bounded by the largest screen: bounds of 0 by 0 make mpv's window as small.
            let largest = self
                .space
                .outputs()
                .filter_map(|o| self.space.output_geometry(o))
                .map(|g| g.size)
                .max_by_key(|s| s.w * s.h);
            toplevel.with_pending_state(|state| state.bounds = largest);
            toplevel.send_configure();
        }
        // On every screen once it shows its first frame, as a window mapped: entered sooner,
        // mpv sizes a window it has not sized yet, to nothing.
        let drawn = smithay::backend::renderer::utils::with_renderer_surface_state(surface, |s| {
            s.buffer().is_some()
        });
        if drawn == Some(true) && !self.video.entered {
            self.video.entered = true;
            for output in self.space.outputs() {
                output.enter(surface);
            }
        }
        true
    }

    /// The player closed its window.
    pub(crate) fn video_surface_destroyed(&mut self, surface: &ToplevelSurface) -> bool {
        if self.video.surface.as_ref() != Some(surface) {
            return false;
        }
        self.video.surface = None;
        self.queue_redraw();
        true
    }

    /// The frame callbacks of the video, after a frame of `output`, while it plays.
    pub(crate) fn send_video_frames(&self, output: &Output, time: Duration) {
        if !self.video.playing() {
            return;
        }
        // The frame rate at most (lot PZ-14): mpv shows the frames that are due when its
        // callback comes, and drops the others.
        let interval = frame_interval(self.wallpaper.video_fps);
        if !frame_due(self.video.last_frame.get(), time, interval) {
            return;
        }
        self.video.last_frame.set(Some(time));
        if let Some(surface) = self.video.surface() {
            // Not before its first frame.
            let drawn =
                smithay::backend::renderer::utils::with_renderer_surface_state(surface, |state| {
                    state.buffer().is_some()
                });
            if drawn != Some(true) {
                return;
            }
            send_frames_surface_tree(surface, output, time, Some(Duration::ZERO), |_, _| {
                Some(output.clone())
            });
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn mpv_plays_a_path_without_sound_network_nor_configuration() {
        let video = Path::new("/home/me/--vo=null.webm");
        let arguments = mpv_arguments(video, 7, (2560, 1440), false);
        let text: Vec<String> = arguments
            .iter()
            .map(|a| a.to_string_lossy().into_owned())
            .collect();
        for wanted in [
            "--no-config",
            "--load-scripts=no",
            "--ytdl=no",
            "--audio=no",
            "--ao=null",
            "--loop-file=inf",
            "--hwdec=auto-safe",
            "--stop-screensaver=no",
            "--autofit-larger=2560x1440",
            "--input-ipc-client=fd://7",
        ] {
            assert!(text.iter().any(|a| a == wanted), "{wanted} in {text:?}");
        }
        assert!(!text.iter().any(|a| a == "--pause"));
        // The video last, after `--`: whatever its name, never an option.
        assert_eq!(&text[text.len() - 2..], ["--", "/home/me/--vo=null.webm"]);
        let paused = mpv_arguments(video, 7, (0, 0), true);
        assert!(paused.iter().any(|a| a == "--pause"));
        assert!(paused.iter().any(|a| a == "--autofit-larger=1x1"));
    }

    #[test]
    fn only_the_players_processes_are_its_own() {
        let me = std::process::id();
        assert!(descends_from(me, me));
        let parent = parent_of(me).unwrap();
        assert!(descends_from(me, parent));
        // A process that is not an ancestor.
        let child = std::process::Command::new("sleep")
            .arg("5")
            .spawn()
            .unwrap();
        assert!(!descends_from(me, child.id()));
        assert!(descends_from(child.id(), me));
        let mut child = child;
        let _ = child.kill();
        let _ = child.wait();
    }

    #[test]
    fn the_sandbox_has_no_network_and_dies_with_the_compositor() {
        let sandbox = sandbox_arguments(Path::new("/tmp/clip.webm"));
        for wanted in ["--unshare-net", "--die-with-parent", "--ro-bind"] {
            assert!(sandbox.iter().any(|a| a == wanted), "{wanted}");
        }
        // A video in `/tmp`, hidden by the sandbox's own, is still seen.
        let tmp = sandbox.iter().position(|a| a == "/tmp").unwrap();
        let video = sandbox.iter().position(|a| a == "/tmp/clip.webm").unwrap();
        assert!(video > tmp);
        assert_eq!(sandbox.last().map(|a| a.as_os_str()), Some("--".as_ref()));
    }

    #[test]
    fn a_player_that_dies_is_started_again_later_and_later() {
        assert_eq!(retry_delay(1), Duration::from_secs(2));
        assert_eq!(retry_delay(2), Duration::from_secs(10));
        assert_eq!(retry_delay(3), Duration::from_secs(60));
        assert_eq!(MAX_ATTEMPTS, 3);
    }

    #[test]
    fn the_frame_rate_is_capped_when_asked() {
        let ms = Duration::from_millis;
        assert_eq!(frame_interval(None), None);
        let thirty = frame_interval(Some(30));
        assert_eq!(thirty, Some(Duration::from_secs_f64(1.0 / 30.0)));
        // At 60 Hz, one blank in two: 16.7 ms is too early, 33.3 ms is due.
        assert!(frame_due(None, ms(0), thirty));
        assert!(!frame_due(Some(ms(1000)), ms(1017), thirty));
        assert!(frame_due(Some(ms(1000)), ms(1033), thirty));
        // Native: at every frame.
        assert!(frame_due(Some(ms(1000)), ms(1001), None));
    }

    #[test]
    fn the_battery_is_read_only_when_discharging() {
        let dir = std::env::temp_dir().join(format!("video-battery-{}", std::process::id()));
        let bat = dir.join("BAT0");
        std::fs::create_dir_all(&bat).unwrap();
        std::fs::write(bat.join("type"), "Battery\n").unwrap();
        std::fs::write(bat.join("capacity"), "42\n").unwrap();
        std::fs::write(bat.join("status"), "Discharging\n").unwrap();
        assert_eq!(on_battery(&dir), Some(42));
        std::fs::write(bat.join("status"), "Charging\n").unwrap();
        assert_eq!(on_battery(&dir), None);
        // A desktop: no battery.
        assert_eq!(on_battery(&dir.join("none")), None);
        std::fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn the_video_waits_while_locked_or_dark() {
        assert!(!Hidden::default().pauses());
        let locked = Hidden {
            locked: true,
            ..Hidden::default()
        };
        assert!(locked.pauses());
        let dark = Hidden {
            dark: true,
            ..Hidden::default()
        };
        assert!(dark.pauses());
        for hidden in [
            Hidden {
                covered: true,
                ..Hidden::default()
            },
            Hidden {
                game: true,
                ..Hidden::default()
            },
            Hidden {
                battery: true,
                ..Hidden::default()
            },
        ] {
            assert!(hidden.pauses(), "{hidden:?}");
        }
    }
}
