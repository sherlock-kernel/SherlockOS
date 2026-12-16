//! The dock's surface waits on no other thread (lot Q-315, as Evidence's since Q-297). Its
//! Wayland runtime (`iced_exwlshell`) reads its connection: it looks at its queue, then waits on
//! the socket (`blocking_dispatch` as it starts, its event loop afterwards). The thread of the
//! drags (`dnd`), on the same `wl_display`, read the socket too, every 16 ms: a second reader of
//! the runtime's socket, which takes the runtime's events off it. The thread now never reads the
//! socket: the runtime reads it, and the thread takes from its queue what the runtime read for it.
//!
//! The compositor is a `wayland-server` with a `wl_compositor` alone, for the surface the thread
//! is started on, on its own thread, answering at once. The runtime's `wl_display` stays open
//! until the end of the process, as in the dock: one test in this file.

// In a test module: the helpers may unwrap like the tests (clippy.toml).
#[cfg(test)]
mod tests {
    use std::os::fd::{AsFd as _, AsRawFd as _};
    use std::os::unix::net::UnixStream;
    use std::sync::atomic::{AtomicBool, Ordering};
    use std::sync::{Arc, mpsc};
    use std::thread::{self, JoinHandle};
    use std::time::Duration;

    use wayland_client::globals::{GlobalListContents, registry_queue_init};
    use wayland_client::protocol::wl_callback::{self, WlCallback};
    use wayland_client::protocol::wl_compositor::WlCompositor;
    use wayland_client::protocol::wl_registry::{self, WlRegistry};
    use wayland_client::protocol::wl_surface::WlSurface;
    use wayland_client::{Connection, Dispatch, QueueHandle, delegate_noop};
    use wayland_server::backend::{ClientData, ClientId, DisconnectReason};
    use wayland_server::protocol::{wl_compositor, wl_region, wl_surface};
    use wayland_server::{DataInit, Display, DisplayHandle, GlobalDispatch, New};

    struct Client;

    impl ClientData for Client {
        fn initialized(&self, _: ClientId) {}
        fn disconnected(&self, _: ClientId, _: DisconnectReason) {}
    }

    /// The compositor's side: a `wl_compositor` whose surfaces and regions do nothing.
    struct Server;

    impl GlobalDispatch<wl_compositor::WlCompositor, ()> for Server {
        fn bind(
            _: &mut Self,
            _: &DisplayHandle,
            _: &wayland_server::Client,
            resource: New<wl_compositor::WlCompositor>,
            _: &(),
            init: &mut DataInit<'_, Self>,
        ) {
            init.init(resource, ());
        }
    }

    impl wayland_server::Dispatch<wl_compositor::WlCompositor, ()> for Server {
        fn request(
            _: &mut Self,
            _: &wayland_server::Client,
            _: &wl_compositor::WlCompositor,
            request: wl_compositor::Request,
            _: &(),
            _: &DisplayHandle,
            init: &mut DataInit<'_, Self>,
        ) {
            match request {
                wl_compositor::Request::CreateSurface { id } => {
                    init.init(id, ());
                }
                wl_compositor::Request::CreateRegion { id } => {
                    init.init(id, ());
                }
                _ => {}
            }
        }
    }

    impl wayland_server::Dispatch<wl_surface::WlSurface, ()> for Server {
        fn request(
            _: &mut Self,
            _: &wayland_server::Client,
            _: &wl_surface::WlSurface,
            _: wl_surface::Request,
            _: &(),
            _: &DisplayHandle,
            _: &mut DataInit<'_, Self>,
        ) {
        }
    }

    impl wayland_server::Dispatch<wl_region::WlRegion, ()> for Server {
        fn request(
            _: &mut Self,
            _: &wayland_server::Client,
            _: &wl_region::WlRegion,
            _: wl_region::Request,
            _: &(),
            _: &DisplayHandle,
            _: &mut DataInit<'_, Self>,
        ) {
        }
    }

    /// Waits at most `ms` for `fd` to be readable.
    fn readable(fd: i32, ms: i32) -> bool {
        let mut poll = libc::pollfd {
            fd,
            events: libc::POLLIN,
            revents: 0,
        };
        // SAFETY: one valid `pollfd`, on the stack, for the duration of the call.
        unsafe { libc::poll(&mut poll, 1, ms) > 0 }
    }

    /// The compositor on its thread, answering as soon as a request comes, until `stop`.
    fn compositor(stream: UnixStream, stop: Arc<AtomicBool>) -> JoinHandle<()> {
        thread::spawn(move || {
            let mut display: Display<Server> = Display::new().unwrap();
            display
                .handle()
                .create_global::<Server, wl_compositor::WlCompositor, ()>(4, ());
            display
                .handle()
                .insert_client(stream, Arc::new(Client))
                .unwrap();
            let mut server = Server;
            while !stop.load(Ordering::Relaxed) {
                let _ = display.dispatch_clients(&mut server);
                let _ = display.flush_clients();
                let fd = display.backend().poll_fd().as_fd().as_raw_fd();
                readable(fd, 10);
            }
        })
    }

    /// The runtime's side: its answers come on an event queue of its own.
    #[derive(Default)]
    struct Runtime {
        synced: bool,
    }

    impl Dispatch<WlCallback, ()> for Runtime {
        fn event(
            state: &mut Self,
            _: &WlCallback,
            event: wl_callback::Event,
            _: &(),
            _: &Connection,
            _: &QueueHandle<Self>,
        ) {
            if let wl_callback::Event::Done { .. } = event {
                state.synced = true;
            }
        }
    }

    impl Dispatch<WlRegistry, GlobalListContents> for Runtime {
        fn event(
            _: &mut Self,
            _: &WlRegistry,
            _: wl_registry::Event,
            _: &GlobalListContents,
            _: &Connection,
            _: &QueueHandle<Self>,
        ) {
        }
    }

    delegate_noop!(Runtime: ignore WlCompositor);
    delegate_noop!(Runtime: ignore WlSurface);

    /// The compositor's answer still waits in the socket: no other thread took it.
    fn unread(conn: &Connection) -> bool {
        // Without a guard, libwayland already holds events someone else read.
        let Some(guard) = conn.prepare_read() else {
            return false;
        };
        readable(guard.connection_fd().as_raw_fd(), 0)
    }

    #[test]
    fn the_runtime_alone_reads_the_connection_it_shares_with_the_drags() {
        let (client, server) = UnixStream::pair().unwrap();
        let stop = Arc::new(AtomicBool::new(false));
        let server = compositor(server, stop.clone());
        let conn = Connection::from_socket(client).unwrap();

        // The runtime's surface, then the drags' thread on its `wl_display` (`Message::DndReady`).
        let (globals, mut queue) = registry_queue_init::<Runtime>(&conn).unwrap();
        let qh = queue.handle();
        let compositor: WlCompositor = globals.bind(&qh, 1..=4, ()).unwrap();
        let surface = compositor.create_surface(&qh, ());
        let mut runtime = Runtime::default();
        queue.roundtrip(&mut runtime).unwrap();
        let started = dock::dnd::start(dock::dnd::Handles::of(&conn, &surface));
        assert!(started.is_some(), "the drags' thread");

        // The runtime asks, then looks: its answer still waits in the socket, long after the
        // compositor sent it. The thread read the socket every 16 ms.
        let mut runtime = Runtime::default();
        conn.display().sync(&qh, ());
        conn.flush().unwrap();
        thread::sleep(Duration::from_millis(500));
        assert!(
            unread(&conn),
            "another thread read the runtime's answer off the socket: the runtime may wait on the \
             socket forever"
        );
        queue.blocking_dispatch(&mut runtime).unwrap();
        assert!(runtime.synced);

        // The runtime's way of reading, as it starts (`blocking_dispatch`), many times, while the
        // thread lives: never a wait on a silent socket.
        let (done, rounds) = mpsc::channel();
        let reader = conn.clone();
        thread::spawn(move || {
            let mut queue = reader.new_event_queue::<Runtime>();
            let qh = queue.handle();
            for round in 0..30_000_u32 {
                let mut runtime = Runtime::default();
                reader.display().sync(&qh, ());
                while !runtime.synced {
                    queue.blocking_dispatch(&mut runtime).unwrap();
                }
                if done.send(round).is_err() {
                    return;
                }
            }
        });
        let mut last = 0;
        while last + 1 < 30_000 {
            match rounds.recv_timeout(Duration::from_secs(10)) {
                Ok(round) => last = round,
                Err(_) => panic!("the runtime waited on a silent socket after {last} rounds"),
            }
        }

        // The thread stops on its own once its link is gone, and then destroys its event queue
        // on the runtime's `wl_display`: the display stays open until the process ends, as the
        // toolkit's does in the dock (lot Q-317). Disconnected at the end of the test, it was
        // freed under the thread now and then, and the queue's destruction crashed the test
        // (SIGSEGV on the CI, 11 of 600 runs side by side here).
        drop(started);
        std::mem::forget(conn);
        stop.store(true, Ordering::Relaxed);
        server.join().unwrap();
    }
}
