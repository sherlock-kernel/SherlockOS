//! Wayland compositor of the desktop, written with Smithay.
//!
//! The library holds the state and the logic, the binary picks the backend.
//! Architecture and tests: `docs/compositor.md`.

mod activation;
pub mod anim;
pub mod arrival;
pub mod background_effect;
pub mod bar_watchdog;
pub mod blur;
pub mod capture;
pub mod card;
pub mod clicks;
pub mod consent;
mod consent_draw;
pub mod controllers;
// The clipboard history of Super + V (lot D-42).
pub mod clipboard_history;
pub mod cursor;
pub mod curtain;
pub mod damage;
pub mod decorations;
pub mod displays;
pub mod dmabuf;
mod dnd;
mod dnd_x11;
pub mod dock_previews;
pub mod edid;
pub mod focus;
pub mod foreign;
pub mod fullscreen;
pub mod game_front;
pub mod game_panel;
pub mod game_windows;
pub mod genie;
pub mod gestures;
mod greeter;
mod handlers;
// The hook of the selections, for the clipboard history (lot D-42).
pub use handlers::{SECRET_HINT, SelectionOrigin, is_secret};
pub mod headless;
mod idle_notify;
pub mod inhibit;
mod input;
mod input_method;
pub mod keep_awake;
pub mod keyboard;
pub mod launcher;
mod layer;
pub mod layout;
pub mod light;
pub mod lock;
pub mod lock_keys;
pub mod log_sync;
pub mod media_keys;
pub mod mesa;
pub mod mission_control;
pub mod mode_switch;
pub mod num_lock;
pub mod options;
pub mod osd;
pub mod output;
pub mod output_management;
pub mod overscan;
pub mod pacing;
pub mod perf;
pub mod picture;
pub mod pointer_lock;
pub mod popup_anim;
pub mod power;
mod presentation;
pub mod projection;
mod projection_draw;
pub mod render;
pub mod scanout;
pub mod screencast;
mod screensaver;
pub mod screenshot_thumbnail;
pub mod screenshot_tool;
pub mod selection_ask;
mod shell;
pub mod sherlock_api;
pub mod show_desktop;
pub mod stats;
pub mod steam;
pub mod steam_click;
pub mod steam_install;
pub mod syncobj;
pub mod theme;
mod toplevel_drag;
pub mod touchpad;
pub mod trace;
pub mod triggers;
pub mod udev;
pub mod unresponsive;
pub mod video;
pub mod waiting_clock;
pub mod wallpaper;
pub mod window_anim;
pub mod winit;
mod x11_activation;
pub mod x11_cursor;
pub mod x11_keys;
mod x11_paste;
mod xdnd;
mod xwayland;
pub use xwayland::TEST_X_DISPLAY;

use std::{
    borrow::Cow,
    cell::{Cell, RefCell},
    ffi::{OsStr, OsString},
    fmt,
    os::unix::net::UnixStream,
    path::{Path, PathBuf},
    sync::{
        Arc,
        atomic::{AtomicBool, AtomicU64, Ordering},
    },
    time::{Duration, Instant},
};

use smithay::{
    desktop::{PopupManager, Space, Window, layer_map_for_output},
    input::{Seat, SeatState, keyboard::Keycode, pointer::CursorImageStatus},
    output::Output,
    reexports::{
        calloop::{
            EventLoop, Interest, LoopHandle, LoopSignal, Mode as LoopMode, PostAction,
            RegistrationToken, generic::Generic, ping::Ping,
        },
        wayland_server::{
            Display, DisplayHandle, ListeningSocket,
            backend::{ClientData, ClientId, DisconnectReason},
            protocol::wl_surface::WlSurface,
        },
    },
    utils::{IsAlive, Logical, Rectangle, SERIAL_COUNTER},
    wayland::{
        compositor::{CompositorClientState, CompositorState},
        cursor_shape::CursorShapeManagerState,
        fractional_scale::FractionalScaleManagerState,
        output::OutputManagerState,
        seat::WaylandFocus,
        selection::{data_device::DataDeviceState, primary_selection::PrimarySelectionState},
        shell::{
            wlr_layer::WlrLayerShellState,
            xdg::{XdgShellState, XdgToplevelSurfaceData},
        },
        shm::ShmState,
        viewporter::ViewporterState,
        xwayland_shell::XWaylandShellState,
    },
    xwayland::{X11Surface, X11Wm},
};

use crate::{
    focus::KeyboardFocus,
    layout::{Resize, Zone},
};

/// Keeps the memory of the real session's compositor to itself (lot D-25k, ADR 0023): no other
/// process of the user may trace it, read its memory (every key typed passes through it, the
/// passwords of the lock screen included) nor make it act; and no core dump of it is written.
/// Not inherited by the programs it starts: `execve` makes them dumpable again.
pub fn keep_memory_private() -> rustix::io::Result<()> {
    rustix::process::set_dumpable_behavior(rustix::process::DumpableBehavior::NotDumpable)
}

/// What keeps the compositor from starting.
#[derive(thiserror::Error)]
pub enum Error {
    #[error(
        "usage: compositor [--nested [--outputs N]] [--xwayland] [--measure] [--scale S]… \
         [--workspaces N] [--snap-gap PX] [--minimize-effect genie|scale|none] \
         [--window-animations on|off] [--greeter | --kiosk] [--] [command [arguments…]]"
    )]
    Usage,
    #[error("real session: {0}")]
    Session(String),
    #[error(
        "a graphical session already runs here (DISPLAY or WAYLAND_DISPLAY is set): the real \
         session starts from a text console or the login screen; use --nested to open the \
         compositor in a window"
    )]
    InSession,
    #[error("XWayland is off in the real session, unless --xwayland is given")]
    NoXwayland,
    #[error("cannot create the Wayland display: {0}")]
    Display(#[from] smithay::reexports::wayland_server::backend::InitError),
    #[error("cannot open the Wayland socket: {0}")]
    Socket(#[from] smithay::reexports::wayland_server::BindError),
    #[error("event loop: {0}")]
    EventLoop(#[from] smithay::reexports::calloop::Error),
    #[error("keyboard: {0}")]
    Keyboard(#[from] smithay::input::keyboard::Error),
    #[error("windowed backend: {0}")]
    Winit(#[from] smithay::backend::winit::Error),
    #[error("render programs: {0}")]
    Render(#[from] smithay::backend::renderer::gles::GlesError),
    #[error("cannot launch the command: {0}")]
    Spawn(#[from] std::io::Error),
    #[error("cannot launch Xwayland: {0}")]
    Xwayland(std::io::Error),
}

// `main` prints the error with Debug: put the readable message there.
impl fmt::Debug for Error {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        fmt::Display::fmt(self, f)
    }
}

/// State of the compositor, shared by the event loop.
pub struct State {
    pub display_handle: DisplayHandle,
    pub space: Space<Window>,
    pub seat: Seat<State>,
    pub loop_signal: LoopSignal,
    loop_handle: LoopHandle<'static, State>,
    start_time: Instant,
    compositor_state: CompositorState,
    xdg_shell_state: XdgShellState,
    shm_state: ShmState,
    /// GPU buffers (linux-dmabuf), offered once a renderer can import them.
    dmabuf: dmabuf::Dmabufs,
    /// Explicit synchronization, offered by the real session (lot D-15).
    syncobj: syncobj::Syncobj,
    _cursor_shape_state: CursorShapeManagerState,
    xwayland_shell_state: XWaylandShellState,
    layer_shell_state: WlrLayerShellState,
    /// Every client sees `zwlr_layer_shell_v1`, not only those of the shell socket: set by
    /// `State::share_layer_shell` (ADR 0021).
    layer_shell_shared: Arc<AtomicBool>,
    _output_manager_state: OutputManagerState,
    _fractional_scale_state: FractionalScaleManagerState,
    _viewporter_state: ViewporterState,
    data_device_state: DataDeviceState,
    primary_selection_state: PrimarySelectionState,
    seat_state: SeatState<State>,
    popups: PopupManager,
    /// Menu that a click elsewhere closes.
    popup_grab: Option<layer::PopupGrab>,
    /// Screen capture sessions, for screen sharing (lot D-28b).
    screencast: screencast::Screencast,

    /// The edges of fullscreen screens where the pointer brings the bar or the dock back
    /// (lot D-21e).
    reveals: fullscreen::Reveals,
    /// Anchored surfaces unmapped by a null buffer, with their screen: their next commit maps
    /// them again.
    unmapped_layers: Vec<(smithay::desktop::LayerSurface, smithay::output::Output)>,
    /// The bar, the dock and the notifications while no screen is lit (lot Q-300): kept, not
    /// closed, and placed on the main screen once one comes (`State::unpark_layers`).
    parked_layers: Vec<smithay::desktop::LayerSurface>,
    /// Starts the bar again when it shows nothing on a lit screen (lot Q-300).
    bar_watchdog: bar_watchdog::Watchdog,
    /// Screens and where they draw in the host frame.
    screens: Vec<output::Screen>,
    /// The screen the pointer was centred on, while nothing has moved it since (lot Q-162).
    pointer_home: Option<Output>,
    /// Screens switched off, and the saved setting of each screen (ADR 0025).
    displays: displays::Displays,
    /// The edges of televisions and projectors, by the card or inset (lot Q-323).
    screen_edges: overscan::ScreenEdges,
    /// `wlr-output-management`: the clients that read and change the screens (lot D-26b).
    output_management: output_management::OutputManagement,
    gesture: Option<input::Gesture>,
    /// Touchpad gestures in progress, and the protocol that hands them to clients (lot D-31).
    gestures: gestures::Gestures,
    /// Pointer lock, confinement and relative motion (lot Q-279).
    _pointer_lock: pointer_lock::PointerLock,
    /// Touchpad setting and the touchpads it applies to (lot D-31).
    touchpad: touchpad::Touchpad,
    /// The keyboards whose LEDs follow the lock keys (lot D-80a).
    lock_keys: lock_keys::LockKeys,
    /// Num Lock at the start, remembered, handed to the login screen (lot D-80b).
    num_lock: num_lock::NumLockStart,
    /// Keyboard layout and repeat of `keyboard.conf` (lot D-26c).
    keyboard_setting: keyboard::KeyboardSetting,
    /// While the keyboard goes to an X11 window that takes it by `SetInputFocus`: the window
    /// that loses it leaves the X focus as it is (lot Q-283, `focus.rs`).
    pub(crate) x11_handover: bool,
    /// Show the clicks: the setting and the rings of the last clicks (lot C-01).
    clicks: clicks::Clicks,
    /// « Afficher le bureau »: Super + D and the hot corner (lot DK-06).
    show_desktop: show_desktop::ShowDesktop,
    /// Drag and drop: the icon, Escape, the bridge to X11 (lot D-29c).
    dnd: dnd::Dnd,
    /// Windows carried by a drag: a tab torn off into a window (`xdg_toplevel_drag_v1`).
    toplevel_drags: toplevel_drag::ToplevelDrags,
    /// Cursor requested by the client that has the pointer.
    cursor_status: CursorImageStatus,
    /// Keys of a shortcut: their release does not go to the client, which did not see the press.
    intercepted_keys: Vec<Keycode>,
    /// The compositor runs in a window of another session (`--nested`).
    nested: bool,
    /// The compositor of the login screen (`--greeter`, `greeter.rs`).
    greeter: bool,
    /// The login screen's greeter has left and a session follows: the screens are left lit
    /// as they are on exit (`greeter.rs`).
    handoff: bool,
    /// Its first seconds, followed in the journal (lot D-24i, `trace.rs`).
    trace: Option<trace::Trace>,
    /// The bar and the dock arriving once the session opens (`arrival.rs`).
    arrival: arrival::Arrival,
    /// Switches to another console (Ctrl + Alt + Fn), in a real session.
    switch_vt: Option<Box<dyn FnMut(i32)>>,
    /// Writes the session's log to disk, while locked (lot D-25f).
    log_sync: log_sync::LogSync,
    /// Frame statistics, with `--measure`.
    pub frame_stats: Option<stats::FrameStats>,
    /// Wallpaper setting and the images decoded for it.
    pub wallpaper: wallpaper::Wallpaper,
    /// The video wallpaper's player and its surface (lot PZ-13).
    pub video: video::Video,
    /// X11 window manager, once XWayland is ready.
    xwm: Option<X11Wm>,
    /// Number of the X11 display (`DISPLAY=:N`), once XWayland is ready.
    pub x_display: Option<u32>,
    /// The file through which the Games interface asks for Steam's install dialog to be
    /// accepted (`steam_install.rs`); the tests give their own.
    pub steam_install_file: Option<PathBuf>,
    /// Steam's install dialog being accepted, and the channel its thread answers on.
    steam_accepting: Option<steam_install::Accepting>,
    steam_install_sender: Option<smithay::reexports::calloop::channel::Sender<steam_install::Said>>,
    /// Steam's windows mapped for the X server only, kept out of the space (`steam.rs`).
    steam_hidden: Vec<X11Surface>,
    /// Whether every window of Steam showed at the last look (`steam::lets_through`).
    steam_let_through: bool,
    /// First X11 display number tried, `None`: smithay's search from 0 (the tests start high,
    /// lot D-43).
    x_first_display: Option<u32>,
    /// The NVIDIA card renders the session (lot D-40): XWayland keeps NVIDIA's GBM backend
    /// (`mesa::xwayland_gbm`, lot G-03).
    x_nvidia_renders: bool,
    /// The Wayland socket the programs the compositor starts connect to (`WAYLAND_DISPLAY`).
    socket_name: Option<OsString>,
    /// The program of Super + Space, if not the usual launcher (`launcher.rs`).
    launcher_program: Option<PathBuf>,
    /// Sherlock's application, started by the screenshot thumbnail's button (the tests).
    sherlock_app_program: Option<PathBuf>,
    /// The program of Super + comma, if not Control Room (`launcher.rs`).
    settings_program: Option<PathBuf>,
    /// The program of F4 and of the four finger pinch, if not the usual one (`launcher.rs`).
    applications_program: Option<PathBuf>,
    /// The program of Super + V, if not the clipboard panel (`launcher.rs`).
    clipboard_program: Option<PathBuf>,
    /// XWayland source in the loop, to stop it.
    xwayland: Option<RegistrationToken>,
    /// Listening Wayland socket in the loop, removed by `shutdown`.
    listener: Option<RegistrationToken>,
    /// Windows, screens and workspaces for the shell programs (ADR 0021).
    shell: shell::Shell,
    /// Margin around snapped windows (`--snap-gap`, `SNAP_GAP` by default).
    snap_gap: i32,
    /// What minimizing and restoring a window shows (`--minimize-effect`, lot D-19).
    minimize_effect: genie::Effect,
    /// Moves on with every change that may show on a screen (see `queue_redraw`).
    redraw_epoch: u64,
    /// Wakes the real session's frame scheduling up when the epoch moves.
    redraw_ping: Option<Ping>,
    /// Epoch at the last `refresh_shell`: the shell is only read again after a change.
    shell_epoch: Option<u64>,
    /// Where the time of the event loop goes (lot P-01).
    pub perf: perf::LoopStats,
    /// Server-side decorations: their protocols, the pointer on them (lot D-08).
    decorations: decorations::Decorations,
    /// The theme of the appearance file and the fade towards it (lot D-05c).
    themes: theme::Themes,
    /// Mission Control (lot D-33).
    overview: mission_control::Overview,
    /// The previews of the windows above a dock icon (lot D-50).
    previews: dock_previews::Previews,
    /// Opening and closing of the windows (lot D-34).
    window_anims: window_anim::WindowAnims,
    /// The shell's menus and panels closing (lot UI-06).
    popup_anims: popup_anim::PopupAnims,
    /// The media keys, taken in the real session only (lot D-35).
    media_keys: Option<media_keys::MediaKeys>,
    /// What the media keys changed, on screen (lot D-35).
    osd: osd::Osd,
    /// Screenshots (lot D-35c).
    capture: capture::Capture,
    /// The session lock (lot D-25a, ADR 0023).
    lock: lock::SessionLock,
    /// The picture of the lock between the login, the session and the lock (lot D-24e).
    curtain: curtain::Curtain,
    /// What locks the session besides Super + L: inactivity, logind, the lid (lot D-25a3).
    triggers: triggers::Triggers,
    /// Sherlock's consent window, its socket and the requests waiting (lot A-11b).
    consent: consent::Consents,
    /// Super + P, the projection chooser (lot D-39).
    projection: projection::Chooser,
    /// Windows that do not answer (lot UX-16b).
    unresponsive: unresponsive::Unresponsive,
    /// The light mode chosen by itself on a slow machine (lot D-26q).
    light: light::Probe,
    /// Super + G's question while windows are open on the desktop (lot J-48).
    game_mode_ask: launcher::GameModeAsk,
    /// The last selection, for Sherlock's key (lot A-49).
    selection_ask: selection_ask::SelectionAsk,
    /// The windows socket of Sherlock's windows server (lot A-12).
    sherlock_api: sherlock_api::SherlockApi,
    /// Applications that bring their window forward, and the windows that ask for attention
    /// (lot Q-52).
    activation: activation::Activation,
    /// Windows handed between programs, for the portal's dialogs (lot D-75).
    foreign: smithay::wayland::xdg_foreign::XdgForeignState,
    /// What keeps the session awake: a visible video, the bus, logind (lot D-43).
    inhibitors: inhibit::Inhibitors,
    /// Applications told when the user is away (lot Q-332).
    idle_notify: idle_notify::IdleNotify,
    /// Input methods and on-screen keyboards (lot Q-333).
    _input_methods: input_method::InputMethods,
    /// logind's inhibitor held during a fullscreen video or game, or a presentation (D-47).
    keep_awake: keep_awake::KeepAwake,
    /// The screens off, like an old television (lot D-38).
    power: power::Power,
    _presentation: smithay::wayland::presentation::PresentationState,
    /// What was copied, for Super + V (lot D-42).
    clipboard: clipboard_history::ClipboardHistory,
    /// Discord's window in the game mode, shown over the screen or hidden (lot Q-220).
    game_panel: game_panel::Panel,
    /// The other windows of the game mode, as last written for the Games interface (lot J-47).
    game_windows: Option<String>,
    /// Keys and side buttons XWayland hears for Discord's push to talk (lot J-16).
    x11_keys: x11_keys::Forwarding,
}

/// Delay before a held key repeats, in milliseconds, and repeats per second, until the keyboard
/// setting says otherwise (`keyboard.conf`, lot D-26c): given to the clients with the keyboard,
/// and followed by the media keys.
pub const KEY_REPEAT_DELAY: i32 = desktop_config::keyboard::DEFAULT_REPEAT_DELAY as i32;
pub const KEY_REPEAT_RATE: i32 = desktop_config::keyboard::DEFAULT_REPEAT_RATE as i32;

/// Data attached to each window.
#[derive(Default)]
struct WindowData {
    /// The window has received its first content and has been placed. An X11 window is placed
    /// on its map request, and shown when XWayland associates its Wayland surface with it.
    shown: Cell<bool>,
    /// An X11 window shown before its first buffer: it takes the keyboard at that buffer
    /// (lot C-01).
    focus_on_content: Cell<bool>,
    /// Its first content was larger than the work area: it was asked to fit, and shows at its
    /// next content, whatever its size then (lot C-01).
    fitting: Cell<bool>,
    /// Geometry to return to when leaving maximized, fullscreen or a zone.
    restore: Cell<Option<Rectangle<i32, Logical>>>,
    /// Half or quarter of the screen where the window is snapped. Maximized, on the other hand,
    /// is an xdg-shell state that the client knows about.
    zone: Cell<Option<Zone>>,
    /// An X11 window made fullscreen because it asked for the size of its screen, without
    /// `_NET_WM_STATE_FULLSCREEN` (a game's borderless mode): it leaves fullscreen when it
    /// asks for a smaller size.
    inferred_fullscreen: Cell<bool>,
    /// Resize in progress, kept until the client's last commit.
    resize: Cell<Option<Resize>>,
    /// Animated opening and geometry changes.
    motion: RefCell<anim::WindowMotion>,
    /// When the window was last given the keyboard, as a count of `State::focus` calls; 0 if
    /// never.
    focused_at: Cell<u64>,
    /// The process of its client, once asked (lot D-74): an X11 one costs a round trip to the
    /// X server, made once.
    client_pid: Cell<Option<u32>>,
    /// The window it is a dialog of, once found (lot Q-316, `foreign.rs`).
    owner: RefCell<Option<Window>>,
    /// A claim of the portal made it modal: its owner does not take the keyboard.
    modal: Cell<bool>,
    /// Its owner closed, and it was asked to close too.
    orphaned: Cell<bool>,
}

fn window_data(window: &Window) -> &WindowData {
    window.user_data().get_or_insert(WindowData::default)
}

impl State {
    /// Creates the Wayland display, its protocols and the keyboard and mouse seat.
    pub fn new(event_loop: &EventLoop<'static, State>) -> Result<Self, Error> {
        let display = Display::<State>::new()?;
        let dh = display.handle();

        let mut seat_state = SeatState::new();
        let mut seat = seat_state.new_wl_seat(&dh, "seat0");
        // AZERTY by default, unless the environment or the system sets a layout. A layout xkb
        // does not know falls back to AZERTY: a session that does not start would be worse.
        let layout = keyboard::Layout::system();
        if let Err(err) = seat.add_keyboard(layout.xkb(), KEY_REPEAT_DELAY, KEY_REPEAT_RATE) {
            tracing::warn!(
                ?layout,
                "keyboard layout refused ({err}): French AZERTY instead"
            );
            seat.add_keyboard(
                keyboard::Layout::azerty().xkb(),
                KEY_REPEAT_DELAY,
                KEY_REPEAT_RATE,
            )?;
        }
        seat.add_pointer();

        event_loop
            .handle()
            .insert_source(
                Generic::new(display, Interest::READ, LoopMode::Level),
                |_, display, state| {
                    let since = state.perf.start();
                    // SAFETY: the display is neither replaced nor freed; we only read its clients.
                    let display = unsafe { display.get_mut() };
                    if let Err(err) = display.dispatch_clients(state) {
                        tracing::warn!("reading Wayland clients: {err}");
                    }
                    state.perf.stop(perf::Phase::Clients, since);
                    // Whatever a client asked for may show: a commit, a window closed, a
                    // request of the shell.
                    state.queue_redraw();
                    Ok(PostAction::Continue)
                },
            )
            .map_err(|err| err.error)?;
        // The blur behind glass, asked for by any client (lot D-37, ADR 0027).
        background_effect::create_global(&dh);
        // Which dialogs are modal, said by GTK 4 (lot Q-316).
        foreign::create_dialog_global(&dh);
        // A window carried by a drag, for tabs torn off into windows.
        toplevel_drag::create_global(&dh);

        let layer_shell_shared = Arc::new(AtomicBool::new(false));
        Ok(Self {
            compositor_state: CompositorState::new::<Self>(&dh),
            xdg_shell_state: XdgShellState::new::<Self>(&dh),
            shm_state: ShmState::new::<Self>(&dh, vec![]),
            dmabuf: dmabuf::Dmabufs::default(),
            syncobj: syncobj::Syncobj::default(),
            // Clients that know it name their cursor instead of drawing one.
            _cursor_shape_state: CursorShapeManagerState::new::<Self>(&dh),
            // Only XWayland sees this protocol: it associates its X11 windows with its surfaces.
            xwayland_shell_state: XWaylandShellState::new::<Self>(&dh),
            // Anchored surfaces of the shell (ADR 0005), for the clients of the shell socket only
            // (ADR 0021): an application must not cover the screens and take the keyboard with
            // an imitation of the lock screen or of a password dialog.
            layer_shell_state: WlrLayerShellState::new_with_filter::<Self, _>(&dh, {
                let shared = layer_shell_shared.clone();
                move |client| Self::is_shell_client(client) || shared.load(Ordering::Relaxed)
            }),
            layer_shell_shared,
            // Logical place and size of each screen, which toolkits read to size their surfaces.
            _output_manager_state: OutputManagerState::new_with_xdg_output::<Self>(&dh),
            // Fractional scale of each surface's screen, and buffers cropped and scaled by the
            // client (viewporter), with which it draws at that scale.
            _fractional_scale_state: FractionalScaleManagerState::new::<Self>(&dh),
            _viewporter_state: ViewporterState::new::<Self>(&dh),
            // Clipboard (CLIPBOARD) and primary selection, which XWayland relays too.
            data_device_state: DataDeviceState::new::<Self>(&dh),
            primary_selection_state: PrimarySelectionState::new::<Self>(&dh),
            seat_state,
            seat,
            space: Space::default(),
            popups: PopupManager::default(),
            popup_grab: None,
            screencast: screencast::Screencast::new(&dh),

            reveals: fullscreen::Reveals::default(),
            unmapped_layers: Vec::new(),
            parked_layers: Vec::new(),
            bar_watchdog: bar_watchdog::Watchdog::default(),
            screens: Vec::new(),
            pointer_home: None,
            displays: displays::Displays::default(),
            screen_edges: overscan::ScreenEdges::default(),
            output_management: {
                output_management::create_global(&dh);
                output_management::OutputManagement::default()
            },
            gesture: None,
            gestures: gestures::Gestures::new(&dh),
            _pointer_lock: pointer_lock::PointerLock::new(&dh),
            touchpad: touchpad::Touchpad::default(),
            lock_keys: lock_keys::LockKeys::default(),
            num_lock: num_lock::NumLockStart::default(),
            keyboard_setting: keyboard::KeyboardSetting::default(),
            x11_handover: false,
            clicks: clicks::Clicks::default(),
            show_desktop: show_desktop::ShowDesktop::default(),
            dnd: dnd::Dnd::default(),
            toplevel_drags: toplevel_drag::ToplevelDrags::default(),
            cursor_status: CursorImageStatus::default_named(),
            intercepted_keys: Vec::new(),
            nested: false,
            greeter: false,
            handoff: false,
            trace: None,
            arrival: arrival::Arrival::default(),
            switch_vt: None,
            log_sync: log_sync::LogSync::new(
                std::env::var_os(log_sync::LOG_VAR).map(std::path::PathBuf::from),
            ),
            frame_stats: None,
            wallpaper: wallpaper::Wallpaper::default(),
            video: video::Video::default(),
            xwm: None,
            x_display: None,
            steam_install_file: steam_install::default_file(),
            steam_accepting: None,
            steam_install_sender: None,
            steam_hidden: Vec::new(),
            steam_let_through: false,
            x_first_display: None,
            x_nvidia_renders: false,
            socket_name: None,
            launcher_program: None,
            sherlock_app_program: None,
            settings_program: None,
            applications_program: None,
            clipboard_program: None,
            xwayland: None,
            listener: None,
            shell: shell::Shell::new(&dh),
            snap_gap: sherlock_ui::window::SNAP_GAP,
            minimize_effect: genie::Effect::default(),
            redraw_epoch: 0,
            redraw_ping: None,
            shell_epoch: None,
            perf: perf::LoopStats::default(),
            decorations: decorations::Decorations::new(&dh),
            themes: theme::Themes::default(),
            overview: mission_control::Overview::default(),
            previews: dock_previews::Previews::default(),
            window_anims: window_anim::WindowAnims::default(),
            popup_anims: popup_anim::PopupAnims::default(),
            media_keys: None,
            osd: osd::Osd::default(),
            capture: capture::Capture::default(),
            lock: lock::SessionLock::new(&dh),
            curtain: curtain::Curtain::default(),
            triggers: triggers::Triggers::default(),
            consent: consent::Consents::default(),
            projection: projection::Chooser::default(),
            unresponsive: unresponsive::Unresponsive::default(),
            light: light::Probe::default(),
            game_mode_ask: launcher::GameModeAsk::default(),
            selection_ask: selection_ask::SelectionAsk::default(),
            sherlock_api: sherlock_api::SherlockApi::default(),
            activation: activation::Activation::new(
                smithay::wayland::xdg_activation::XdgActivationState::new::<Self>(&dh),
            ),
            foreign: smithay::wayland::xdg_foreign::XdgForeignState::new::<Self>(&dh),
            inhibitors: inhibit::Inhibitors::new(&dh),
            idle_notify: idle_notify::IdleNotify::new(&dh, &event_loop.handle()),
            _input_methods: input_method::InputMethods::new(&dh),
            keep_awake: keep_awake::KeepAwake::new(&dh),
            power: power::Power::new(),
            _presentation: presentation::create_global(&dh),
            clipboard: clipboard_history::ClipboardHistory::default(),
            game_panel: game_panel::Panel::default(),
            game_windows: None,
            x11_keys: x11_keys::Forwarding::default(),
            loop_signal: event_loop.get_signal(),
            loop_handle: event_loop.handle(),
            start_time: Instant::now(),
            display_handle: dh,
        })
    }

    /// Opens a `wayland-N` socket and accepts clients on it. Returns the socket name.
    pub fn listen(&mut self, event_loop: &EventLoop<'static, State>) -> Result<OsString, Error> {
        // Same range as smithay's `ListeningSocketSource::new_auto`: wayland-0 is skipped so
        // that clients without WAYLAND_DISPLAY do not end up here by accident.
        let socket = ListeningSocket::bind_auto("wayland", 1..33)?;
        let name = socket
            .socket_name()
            .map(OsStr::to_os_string)
            .unwrap_or_default();
        tracing::info!(socket = ?name, "Wayland socket open");
        self.accept_on(socket, event_loop)?;
        self.socket_name = Some(name.clone());
        if let Some(dir) = std::env::var_os("XDG_RUNTIME_DIR") {
            self.listen_private_next_to(&PathBuf::from(dir).join(&name), event_loop);
        }
        Ok(name)
    }

    /// Accepts clients on a socket at `path` (its lock file is `path` with the `.lock`
    /// extension). Used by the tests, which may run without `XDG_RUNTIME_DIR`.
    pub fn listen_at(
        &mut self,
        path: PathBuf,
        event_loop: &EventLoop<'static, State>,
    ) -> Result<(), Error> {
        let socket = ListeningSocket::bind_absolute(path.clone())?;
        self.accept_on(socket, event_loop)?;
        self.socket_name = Some(path.clone().into_os_string());
        self.listen_private_next_to(&path, event_loop);
        Ok(())
    }

    /// Opens the private sockets next to the Wayland socket at `path`: the shell's (ADR 0021),
    /// Sherlock's consent (A-11b) and Sherlock's windows (A-12). The session and the tests go
    /// through here alike, so that none of them is forgotten in the session (lot A-30). The
    /// login screen has none of them (`greeter.rs`).
    fn listen_private_next_to(&mut self, path: &Path, event_loop: &EventLoop<'static, State>) {
        if self.greeter {
            return;
        }
        self.listen_shell_next_to(path, event_loop);
        let peers = consent::Peers::Sherlockd;
        if let Err(err) = self.listen_consent_next_to(path, peers, event_loop) {
            // Without it Sherlock has nobody to ask: it refuses every action.
            tracing::warn!("no consent socket: {err}");
        }
        if let Err(err) = self.listen_sherlock_next_to(path, peers, event_loop) {
            // Without it Sherlock's windows server lists nothing and moves nothing.
            tracing::warn!("no windows socket for Sherlock: {err}");
        }
    }

    fn accept_on(
        &mut self,
        socket: ListeningSocket,
        event_loop: &EventLoop<'static, State>,
    ) -> Result<(), Error> {
        let source = Generic::new(socket, Interest::READ, LoopMode::Level);
        let token = event_loop
            .handle()
            .insert_source(source, |_, socket, state| {
                while let Some(stream) = socket.accept()? {
                    state.insert_client(stream);
                }
                Ok(PostAction::Continue)
            })
            .map_err(|err| err.error)?;
        self.listener = Some(token);
        Ok(())
    }

    /// Releases what the compositor leaves on disk: the Wayland socket and its lock, and
    /// XWayland with its own lock and socket. Call it when leaving the event loop.
    ///
    /// Dropping the event loop is not enough: smithay's `X11Wm` source keeps a handle to the
    /// loop, so the loop, and every source in it, is never freed. Removing a source drops it.
    pub fn shutdown(&mut self) {
        self.stop_xwayland();
        self.stop_shell_socket();
        self.stop_consent_socket();
        self.stop_sherlock_socket();
        if let Some(token) = self.listener.take() {
            self.loop_handle.remove(token);
        }
    }

    /// Plugs in an already connected client.
    pub fn insert_client(&mut self, stream: UnixStream) {
        // None at the login screen: what is typed there is a password (lot Q-333).
        let data = Arc::new(ClientState {
            input_method: !self.greeter && input_method::is_input_method(&stream),
            ..ClientState::default()
        });
        if let Err(err) = self.display_handle.insert_client(stream, data) {
            tracing::warn!("client refused: {err}");
        }
    }

    /// Window whose main surface is `surface`, Wayland or X11.
    pub fn window_for(&self, surface: &WlSurface) -> Option<Window> {
        self.space
            .elements()
            .find(|w| w.wl_surface().as_deref() == Some(surface))
            .cloned()
    }

    /// Window of the X11 window `surface`.
    pub fn x11_window(&self, surface: &X11Surface) -> Option<Window> {
        self.space
            .elements()
            .find(|w| w.x11_surface() == Some(surface))
            .cloned()
    }

    /// Window that has the keyboard.
    pub fn focused_window(&self) -> Option<Window> {
        match self.seat.get_keyboard()?.current_focus()? {
            KeyboardFocus::Wayland(surface) => self.window_for(&surface),
            KeyboardFocus::X11(surface) => self.x11_window(&surface),
        }
    }

    /// The shown window that last had the keyboard, X11 menus aside: the one that takes the
    /// keyboard back. Among windows that never had it, the topmost one.
    pub(crate) fn top_window(&self) -> Option<Window> {
        self.space
            .elements()
            .filter(|w| !is_override_redirect(w) && self.is_visible(w))
            .max_by_key(|w| window_data(w).focused_at.get())
            .cloned()
    }

    /// Title of a window, as the client gave it.
    pub fn title(window: &Window) -> Option<String> {
        if let Some(surface) = window.x11_surface() {
            return Some(surface.title());
        }
        let surface = window.toplevel()?.wl_surface();
        smithay::wayland::compositor::with_states(surface, |states| {
            states
                .data_map
                .get::<XdgToplevelSurfaceData>()?
                .lock()
                .ok()?
                .title
                .clone()
        })
    }

    /// Gives the keyboard to a window and raises it, or takes the keyboard away from everyone.
    pub fn focus(&mut self, window: Option<Window>) {
        static FOCUS_COUNT: AtomicU64 = AtomicU64::new(1);
        self.queue_redraw();
        // A window brought to the front while the desktop is shown: they all come back, as
        // on macOS (lot DK-06).
        if window.is_some() {
            self.windows_back(false);
        }
        // A window with a modal dialog open hands the keyboard to the dialog (lot Q-316).
        let window = window.map(|w| self.modal_front(w));
        match &window {
            Some(window) => {
                let count = FOCUS_COUNT.fetch_add(1, Ordering::Relaxed);
                window_data(window).focused_at.set(count);
                // It has what it asked for (lot Q-52).
                self.attention_done(Some(window));
                // A game kept under a panel: normal for X again once the panel no longer keeps
                // the keyboard (issue #976).
                if self.exclusive_layer().is_none() {
                    self.release_held(window, true);
                }
                // From behind another window, it comes to the front with an animation (lot D-19d).
                self.start_raise(window);
                // Its owners and dialogs come with it, each dialog above its owner (lot Q-316).
                self.raise_family(window);
            }
            None => self.space.elements().for_each(|w| {
                w.set_activated(false);
            }),
        }
        let target = window.and_then(|w| match (w.x11_surface(), w.toplevel()) {
            (Some(surface), _) => {
                // The window order on the X side follows ours.
                if let Some(Err(err)) = self.xwm.as_mut().map(|xwm| xwm.raise_window(surface)) {
                    tracing::warn!("raising the X11 window: {err}");
                }
                Some(KeyboardFocus::X11(surface.clone()))
            }
            (None, toplevel) => toplevel.map(|t| KeyboardFocus::Wayland(t.wl_surface().clone())),
        });
        self.set_keyboard_focus(target);
        for window in self.space.elements() {
            if let Some(toplevel) = window.toplevel() {
                toplevel.send_pending_configure();
            }
        }
    }

    /// Gives the keyboard to `target`, unless an anchored surface with an exclusive keyboard
    /// keeps it. While Mission Control is open, no window has it. While the session is
    /// locked, only a lock surface has it, whatever `target` is (lot D-25a).
    pub(crate) fn set_keyboard_focus(&mut self, target: Option<KeyboardFocus>) {
        let Some(keyboard) = self.seat.get_keyboard() else {
            return;
        };
        let target = if self.is_locked() {
            self.lock_focus()
        } else {
            let target = target.filter(|_| !self.overview.is_open());
            // Sherlock's consent window keeps every key: not even an exclusive layer has it
            // (lot A-11b).
            let exclusive = self.exclusive_layer().filter(|_| !self.consent_shown());
            exclusive
                .map(KeyboardFocus::Wayland)
                .or(target.filter(|_| !self.consent_shown()))
        };
        let unset = target.is_none();
        // From an X11 window to another, the X focus goes straight to the new one (lot Q-283).
        self.x11_handover = matches!(
            &target,
            Some(KeyboardFocus::X11(surface)) if focus::takes_focus_input(surface)
        );
        keyboard.set_focus(self, target, SERIAL_COUNTER.next_serial());
        self.x11_handover = false;
        if unset {
            // smithay calls `focus_changed` for a new focus only: the client that had the
            // keyboard would otherwise keep being offered the selections (lot D-29).
            self.unset_selection_focus();
        }
    }

    /// Surface that has the keyboard.
    pub fn keyboard_focus(&self) -> Option<WlSurface> {
        let focus = self.seat.get_keyboard()?.current_focus()?;
        focus.wl_surface().map(Cow::into_owned)
    }

    /// Geometry and opacity to draw for `window` at time `now`, counted from startup, in space
    /// coordinates. Advances its animations. `None` for a window without content, which has
    /// nothing to show, not even its shadow.
    pub fn window_visual(&self, window: &Window, now: Duration) -> Option<anim::Visual> {
        let geometry = self.space.element_geometry(window)?;
        if geometry.size.is_empty() || window.wl_surface().is_none() {
            return None;
        }
        // X11 menu or tooltip: drawn as is, without animation, like a Wayland menu.
        if is_override_redirect(window) {
            return Some(anim::Visual {
                rect: geometry.to_f64(),
                opacity: 1.0,
                moving: false,
                decoration: 0.0,
                scale: 1.0,
                shadow: 1.0,
            });
        }
        // Nothing drawn before the first content of the client: neither an empty frame nor
        // its title bar. Its opening starts with that content (lot C-01): an X11 window has
        // its surface before its first buffer.
        if !window_data(window).shown.get() || !has_buffer(window) {
            return None;
        }
        let arrangement = handlers::Arrangement::of(window);
        let mut motion = window_data(window).motion.borrow_mut();
        motion.set_bare(arrangement.maximized || arrangement.fullscreen);
        if self.opens_at_once(window) {
            motion.skip_opening();
        }
        let mut visual = motion.frame(now, geometry);
        if visual.scale != 1.0 {
            // The whole window opens around its center, its title bar with it.
            let inset = f64::from(decorations::inset(window));
            visual.rect = anim::scaled_whole(visual.rect, inset, visual.scale);
        }
        Some(visual)
    }

    /// Changes the margin around snapped windows; those already snapped take it at once.
    pub fn set_snap_gap(&mut self, gap: i32) {
        self.snap_gap = gap.max(0);
        self.queue_redraw();
        let outputs: Vec<_> = self.space.outputs().cloned().collect();
        for output in &outputs {
            self.reflow(output);
        }
    }

    /// Frame callbacks of `window`, drawn on `output`, at `time` from startup. A window out
    /// of view (minimized, or on another workspace) gets one per `HIDDEN_FRAME_INTERVAL` only:
    /// it saves the battery, and a client that waits for its callback before drawing again
    /// (Mesa's EGL in `eglSwapBuffers`) is slowed down, never blocked.
    pub fn send_window_frame(&self, window: &Window, output: &Output, time: Duration) {
        if self.workspace_shift(window, time).is_some() {
            window.send_frame(output, time, Some(Duration::ZERO), |_, _| {
                Some(output.clone())
            });
        } else {
            window.send_frame(output, time, Some(HIDDEN_FRAME_INTERVAL), |_, _| None);
        }
    }

    /// Frame callbacks of the surfaces shown on `output`: windows, anchored surfaces and the
    /// lock surface. After each frame of a screen, and slowly while the screens are dark.
    pub fn send_frames(&self, output: &Output) {
        let time = self.start_time.elapsed();
        for window in self.space.elements() {
            if self.window_output(window).as_ref() == Some(output) {
                self.send_window_frame(window, output, time);
            }
        }
        for layer in smithay::desktop::layer_map_for_output(output).layers() {
            layer.send_frame(output, time, Some(Duration::ZERO), |_, _| {
                Some(output.clone())
            });
        }
        self.send_lock_frames(output, time);
        self.send_drag_frames(output, time);
        self.send_video_frames(output, time);
    }

    /// Something that may show on a screen changed: the screens draw a frame, those of the
    /// real session at their next vertical blank. Called for every client request, input event,
    /// screen change and wallpaper loaded, and by the methods that change the desktop.
    pub fn queue_redraw(&mut self) {
        self.redraw_epoch = self.redraw_epoch.wrapping_add(1);
        if let Some(ping) = &self.redraw_ping {
            ping.ping();
        }
    }

    /// Time since startup: the clock of the animations.
    pub fn now(&self) -> Duration {
        self.start_time.elapsed()
    }

    /// Counts the changes: a frame built at an epoch is up to date until it moves on.
    pub fn redraw_epoch(&self) -> u64 {
        self.redraw_epoch
    }

    /// Wakes `ping` up at each `queue_redraw` (real session).
    pub(crate) fn set_redraw_ping(&mut self, ping: Option<Ping>) {
        self.redraw_ping = ping;
    }

    /// Cleanup after each loop iteration: dead windows, popups, flush to the clients. The
    /// shell programs are told what changed only when something did: an iteration woken by a
    /// vertical blank or a timer alone has nothing new for them.
    pub fn refresh(&mut self) {
        let since = self.perf.start();
        self.space.refresh();
        for output in self.space.outputs() {
            layer_map_for_output(output).cleanup();
        }
        self.popups.cleanup();
        self.attention_done(None);
        self.end_minimize_effects();
        self.end_closings();
        self.end_popup_closings();
        self.end_clicks();
        self.end_show_desktop();
        self.end_screenshot_tool();
        self.refresh_curtain();
        self.video_tick();
        self.refresh_screencast();
        self.end_drag_return();
        // Before the edges: a pointer held by a client brings nothing out (lot Q-279).
        self.refresh_pointer_constraint();
        self.refresh_reveals();
        self.unmapped_layers.retain(|(layer, _)| layer.alive());
        self.parked_layers.retain(IsAlive::alive);
        if self.popup_grab.as_ref().is_some_and(|g| !g.popup.alive()) {
            self.popup_grab = None;
        }
        self.update_scales();
        self.refresh_output_management();
        self.refresh_lock();
        self.refresh_power();
        self.release_sleep();
        self.perf.stop(perf::Phase::Refresh, since);
        if self.shell_epoch != Some(self.redraw_epoch) {
            let since = self.perf.start();
            // Something changed: the window under a still pointer may be another one.
            self.follow_still_pointer();
            self.refresh_shell();
            self.shell_epoch = Some(self.redraw_epoch);
            self.perf.stop(perf::Phase::Shell, since);
        }
        let since = self.perf.start();
        if let Err(err) = self.display_handle.flush_clients() {
            tracing::warn!("flushing Wayland clients: {err}");
        }
        self.perf.stop(perf::Phase::Refresh, since);
    }
}

/// Pace of the frame callbacks of a window out of view.
pub const HIDDEN_FRAME_INTERVAL: Duration = Duration::from_secs(1);

/// The client has given `window` a buffer: it has something to show.
pub(crate) fn has_buffer(window: &Window) -> bool {
    window
        .wl_surface()
        .is_some_and(|surface| layer::has_content(&surface))
}

/// X11 window that bypasses the window manager: menu, tooltip, drop-down list.
pub(crate) fn is_override_redirect(window: &Window) -> bool {
    window
        .x11_surface()
        .is_some_and(X11Surface::is_override_redirect)
}

/// Data of each connected client.
#[derive(Default)]
pub struct ClientState {
    compositor_state: CompositorClientState,
    /// Connected through the shell socket: sees the globals of the shell (ADR 0021).
    shell: bool,
    /// Sees the capture globals: the portal backend, on the shell socket (ADR 0028).
    capture: bool,
    /// Sees the globals of an input method: reads the keys, types (lot Q-333).
    input_method: bool,
}

impl ClientData for ClientState {
    fn initialized(&self, _client_id: ClientId) {}
    fn disconnected(&self, _client_id: ClientId, _reason: DisconnectReason) {}
}
