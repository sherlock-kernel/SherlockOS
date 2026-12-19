//! Inquiry's windows, one program (`tabs`): each window is the state of `app::App`, and a tab
//! goes from one to another with its panes as they are, their shells running. Ctrl + Shift + N
//! opens a window of this program, no longer a second one, so that its tabs can join the
//! others.
//!
//! What a window's view and subscriptions say comes as `Message::In(window, message)`; what
//! concerns every window (the panes' notes, the theme, the menus in the bar, the drops and the
//! carried tabs) comes once and goes to the window it is for.

use std::collections::BTreeMap;
use std::path::PathBuf;

use iced::futures::channel::mpsc::UnboundedSender;
use iced::{Element, Subscription, Task, window};
use sherlock_conversations::client::Client;

use crate::app::{App, Message};
use crate::dnd::{self, Told};
use crate::pane::{Launch, Note, Pane, PaneId};
use crate::tabs::Out;

/// The ids of each window beyond the first start this far from the previous one's.
const BASE_STEP: u64 = 1 << 32;

/// The windows, by their id on Wayland.
pub struct Windows {
    apps: BTreeMap<window::Id, App>,
    notes: Option<UnboundedSender<(PaneId, Note)>>,
    client: Option<Client>,
    prefs_path: Option<PathBuf>,
    menubar: Option<crate::menubar::MenuBar>,
    /// The window with the keyboard: the menus in the bar act on it.
    focused: Option<window::Id>,
    /// Where the ids of the next window start.
    base: u64,
}

impl Windows {
    /// The program with its first window, `first`, opened.
    pub fn new(mut first: App, client: Option<Client>) -> (Self, Task<Message>) {
        let open = first.open_window(crate::shell::window(None));
        let id = first.window();
        let prefs_path = first.prefs_path.clone();
        let mut windows = Self {
            apps: BTreeMap::new(),
            notes: None,
            client,
            prefs_path,
            menubar: None,
            focused: id,
            base: BASE_STEP,
        };
        if let Some(id) = id {
            windows.apps.insert(id, first);
        }
        (windows, open)
    }

    pub fn title(&self, id: window::Id) -> Option<String> {
        self.apps.get(&id).map(App::title)
    }

    pub fn view(&self, id: window::Id) -> Element<'_, Message> {
        match self.apps.get(&id) {
            Some(app) => app
                .view()
                .map(move |message| Message::In(id, Box::new(message))),
            None => iced::widget::space().into(),
        }
    }

    pub fn update(&mut self, message: Message) -> Task<Message> {
        match message {
            Message::In(id, message) => self.to(id, *message),
            Message::Ready(notes) => {
                self.notes = Some(notes.clone());
                let ids: Vec<window::Id> = self.apps.keys().copied().collect();
                Task::batch(
                    ids.into_iter()
                        .map(|id| self.to(id, Message::Ready(notes.clone()))),
                )
            }
            // A pane's note goes to the window that holds it now.
            Message::Note(pane, note) => match self.holder(pane) {
                Some(id) => self.to(id, Message::Note(pane, note)),
                None => Task::none(),
            },
            Message::Theme(theme) => self.broadcast(&Message::Theme(theme)),
            Message::MenuBar(crate::menubar::Event::Ready(menubar)) => {
                self.menubar = Some(menubar.clone());
                self.broadcast(&Message::MenuBar(crate::menubar::Event::Ready(menubar)))
            }
            Message::Dropped(drop) => match drop.window.or(self.focused) {
                Some(id) => self.to(id, Message::Dropped(drop)),
                None => Task::none(),
            },
            Message::WindowClosed(id) => {
                self.apps.remove(&id);
                if self.focused == Some(id) {
                    self.focused = self.apps.keys().next().copied();
                }
                if self.apps.is_empty() {
                    return iced::exit();
                }
                Task::none()
            }
            Message::Told(told) => self.told(told),
            // The menus in the bar, and what else has no window: the one with the keyboard.
            message => match self.focused {
                Some(id) => self.to(id, message),
                None => Task::none(),
            },
        }
    }

    /// `message` to window `id`, and what it asks of the windows.
    fn to(&mut self, id: window::Id, message: Message) -> Task<Message> {
        let Some(app) = self.apps.get_mut(&id) else {
            return Task::none();
        };
        let task = app
            .update(message)
            .map(move |message| Message::In(id, Box::new(message)));
        let outs = std::mem::take(&mut app.outbox);
        // The choices that last are the program's: each window shows them.
        let prefs = app.prefs;
        for other in self.apps.values_mut() {
            if other.prefs != prefs {
                other.apply_prefs(prefs);
            }
        }
        let asked = outs.into_iter().map(|out| self.out(id, out));
        Task::batch(std::iter::once(task).chain(asked.collect::<Vec<_>>()))
    }

    fn broadcast(&mut self, message: &Message) -> Task<Message> {
        let ids: Vec<window::Id> = self.apps.keys().copied().collect();
        Task::batch(ids.into_iter().map(|id| self.to(id, message.clone())))
    }

    /// The window that holds pane `pane`.
    fn holder(&self, pane: PaneId) -> Option<window::Id> {
        self.apps
            .iter()
            .find(|(_, app)| app.panes.contains_key(&pane))
            .map(|(id, _)| *id)
    }

    /// A new window's state, its panes' ids its own, starting in `directory`.
    fn new_app(&mut self, directory: Option<PathBuf>) -> App {
        let launch = Launch {
            directory,
            ..Launch::default()
        };
        let mut app = App::new(launch, self.client.clone()).with_base(self.base);
        self.base += BASE_STEP;
        app.prefs_path.clone_from(&self.prefs_path);
        if let Some(prefs) = self.apps.values().next().map(|app| app.prefs) {
            app.apply_prefs(prefs);
        }
        app.load_history();
        app
    }

    /// `app` in a window of its own, as large as window `like`; its first tab its own unless
    /// it holds one already.
    fn open(&mut self, mut app: App, like: window::Id) -> (window::Id, Task<Message>) {
        let size = self.apps.get(&like).map(|app| app.size);
        let open = app.open_window(crate::shell::window(size));
        let id = app.window().unwrap_or_else(window::Id::unique);
        if let Some(size) = size {
            app.size = size;
        }
        self.apps.insert(id, app);
        let mut tasks = vec![open];
        if let Some(menubar) = self.menubar.clone() {
            tasks.push(self.to(id, Message::MenuBar(crate::menubar::Event::Ready(menubar))));
        }
        if let Some(notes) = self.notes.clone() {
            tasks.push(self.to(id, Message::Ready(notes)));
        }
        (id, Task::batch(tasks))
    }

    /// What window `from` asked.
    fn out(&mut self, from: window::Id, out: Out) -> Task<Message> {
        match out {
            Out::NewWindow => {
                let folder = self
                    .apps
                    .get(&from)
                    .and_then(App::focused)
                    .and_then(Pane::folder);
                let app = self.new_app(folder);
                self.open(app, from).1
            }
            Out::Detach { index, grab } => {
                let Some(moved) = self.apps.get_mut(&from).and_then(|app| app.take_tab(index))
                else {
                    return Task::none();
                };
                let mut app = self.new_app(None);
                app.put_tab(moved, None);
                let (id, open) = self.open(app, from);
                if let Some(grab) = grab.filter(|_| dnd::can_carry()) {
                    dnd::carry(dnd::Carry {
                        origin: from,
                        window: id,
                        grab,
                    });
                }
                open
            }
            Out::CarryWindow { grab } if dnd::can_carry() => {
                dnd::carry(dnd::Carry {
                    origin: from,
                    window: from,
                    grab,
                });
                Task::none()
            }
            // Without the protocol, the window is moved as by its title bar.
            Out::CarryWindow { .. } => window::drag(from),
        }
    }

    fn told(&mut self, told: Told) -> Task<Message> {
        match told {
            Told::Focus(id) => self.focused = Some(id),
            Told::TabOver(id, x) => {
                if let Some(app) = self.apps.get_mut(&id) {
                    app.tab_slot =
                        x.map(|x| crate::place::tab_slot(&app.tab_places, app.tabs.len(), x));
                }
            }
            Told::CarryEnded(_) => {
                for app in self.apps.values_mut() {
                    app.tab_slot = None;
                }
            }
            Told::TabDropped { on, x, carried } => return self.join(on, x, carried),
        }
        Task::none()
    }

    /// The tabs of the carried window join window `on`, where they were dropped on its bar;
    /// the carried window closes when nothing is left in it.
    fn join(&mut self, on: window::Id, x: f32, carried: window::Id) -> Task<Message> {
        if on == carried || !self.apps.contains_key(&on) {
            return Task::none();
        }
        let Some(source) = self.apps.get_mut(&carried) else {
            return Task::none();
        };
        let mut moved = Vec::new();
        while let Some(tab) = source.take_tab(0) {
            moved.push(tab);
        }
        let empty = !source.home.open;
        let Some(target) = self.apps.get_mut(&on) else {
            return Task::none();
        };
        target.tab_slot = None;
        let slot = crate::place::tab_slot(&target.tab_places, target.tabs.len(), x);
        for (offset, tab) in moved.into_iter().enumerate() {
            target.put_tab(tab, Some(slot + offset));
        }
        self.focused = Some(on);
        let close = if empty {
            window::close(carried)
        } else {
            Task::none()
        };
        Task::batch([close, window::gain_focus(on)])
    }

    pub fn subscription(&self) -> Subscription<Message> {
        let appearance = match appearance_config::path() {
            Some(path) => Subscription::run_with(path, |path| crate::shell::appearance(path))
                .map(Message::Theme),
            None => Subscription::none(),
        };
        let menubar = if crate::menubar::enabled() {
            let state = self
                .focused
                .and_then(|id| self.apps.get(&id))
                .map(App::menubar_state)
                .unwrap_or_default();
            Subscription::run_with(crate::menubar::Start(state), |start| {
                crate::menubar::events(start.0.clone())
            })
            .map(Message::MenuBar)
        } else {
            Subscription::none()
        };
        let mut all = vec![
            Subscription::run(crate::shell::notes),
            appearance,
            menubar,
            Subscription::run(dnd::drops).map(Message::Dropped),
            Subscription::run(dnd::told).map(Message::Told),
            window::close_events().map(Message::WindowClosed),
            window::resize_events()
                .map(|(id, size)| Message::In(id, Box::new(Message::WindowSize(size)))),
        ];
        all.extend(self.apps.iter().map(|(id, app)| {
            app.subscription()
                .with(*id)
                .map(|(id, message)| Message::In(id, Box::new(message)))
        }));
        Subscription::batch(all)
    }
}
