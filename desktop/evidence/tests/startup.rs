//! Evidence's window waits on no other thread (lot Q-297). Its Wayland runtime
//! (`iced_exwlshell`) reads the connection Evidence gives it: it looks at its queue, then waits on
//! the socket (`blocking_dispatch` as it starts, its event loop afterwards). The thread of the
//! drag and drop, on the same connection, read the socket too: when it took the runtime's events
//! off it between the runtime's look and its wait, they lay in the runtime's queue while the
//! runtime waited on a socket with nothing more to say. Main's user journey waited 45 s for
//! Evidence's window (15/12, run 49600442235, its log stopping at « drag and drop: the pointer is
//! followed »). The thread now never reads the socket: the runtime reads it and wakes the thread.
//!
//! The compositor is a `wayland-server` without any global, on its own thread, answering at once:
//! `wl_display.sync` and the registry are all the tests ask of it. Each test runs in its own
//! process (`dnd::share` keeps one connection per process): one test in this file.

#[cfg(test)]
mod tests {
    use std::os::fd::{AsFd as _, AsRawFd as _};
    use std::os::unix::net::UnixStream;
    use std::sync::atomic::{AtomicBool, Ordering};
    use std::sync::{Arc, mpsc};
    use std::thread::{self, JoinHandle};
    use std::time::Duration;

    use smithay::reexports::wayland_server::Display;
    use smithay::reexports::wayland_server::backend::{ClientData, ClientId, DisconnectReason};
    use wayland_client::protocol::wl_callback::{self, WlCallback};
    use wayland_client::{Connection, Dispatch, QueueHandle};

    struct Client;

    impl ClientData for Client {
        fn initialized(&self, _: ClientId) {}
        fn disconnected(&self, _: ClientId, _: DisconnectReason) {}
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
            let mut display: Display<()> = Display::new().expect("display");
            display
                .handle()
                .insert_client(stream, Arc::new(Client))
                .expect("client");
            while !stop.load(Ordering::Relaxed) {
                let _ = display.dispatch_clients(&mut ());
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

    /// The compositor's answer still waits in the socket: no other thread took it.
    fn unread(conn: &Connection) -> bool {
        // Without a guard, libwayland already holds events someone else read.
        let Some(guard) = conn.prepare_read() else {
            return false;
        };
        readable(guard.connection_fd().as_raw_fd(), 0)
    }

    #[test]
    fn the_runtime_alone_reads_the_connection_it_shares_with_the_drag_and_drop() {
        let (client, server) = UnixStream::pair().expect("socket pair");
        let stop = Arc::new(AtomicBool::new(false));
        let server = compositor(server, stop.clone());
        let conn = Connection::from_socket(client).expect("connection");

        // `shell::run`: the connection handed to the drag and drop, then to the runtime; the
        // application takes the thread as it is built.
        evidence::dnd::share(conn.clone());
        let started = evidence::dnd::early();
        assert!(started.is_some(), "the drag and drop's thread");

        // The runtime asks, then looks: its answer still waits in the socket, long after the
        // compositor sent it. The thread read the socket every 16 ms.
        let mut queue = conn.new_event_queue::<Runtime>();
        let qh = queue.handle();
        let mut runtime = Runtime::default();
        conn.display().sync(&qh, ());
        conn.flush().expect("flush");
        thread::sleep(Duration::from_millis(500));
        assert!(
            unread(&conn),
            "another thread read the runtime's answer off the socket: the runtime may wait on the \
             socket forever"
        );
        queue.blocking_dispatch(&mut runtime).expect("dispatch");
        assert!(runtime.synced);

        // The runtime's way of reading, as it starts (`exwlshellev`'s `blocking_dispatch` after its
        // binds), many times, while the thread lives: never a wait on a silent socket. On the
        // author's machine it waited forever after some 17 000 rounds when the thread read too.
        let (done, rounds) = mpsc::channel();
        let reader = conn.clone();
        thread::spawn(move || {
            let mut queue = reader.new_event_queue::<Runtime>();
            let qh = queue.handle();
            for round in 0..30_000_u32 {
                let mut runtime = Runtime::default();
                reader.display().sync(&qh, ());
                while !runtime.synced {
                    queue.blocking_dispatch(&mut runtime).expect("dispatch");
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

        drop(started);
        stop.store(true, Ordering::Relaxed);
        server.join().expect("compositor");
    }
}
