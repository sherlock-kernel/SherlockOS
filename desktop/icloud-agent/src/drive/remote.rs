//! The file system's way to Apple: clients made from the account's session, which the agent
//! hands over each time it changes, so that a download on one thread does not wait for a listing
//! on another. Offline, nothing is asked. A session Apple ended asks the agent to renew it, waits
//! for the new one and calls once more. An answer without ADP's cookies asks the renewal too
//! (lot IC-10), which asks them again or says the approval is over.

use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Condvar, Mutex, PoisonError};
use std::time::{Duration, Instant};

use icloud::{Client, Endpoints, Error, SessionData};

/// How long a call waits for the agent to renew the session.
const RENEWAL: Duration = Duration::from_secs(20);
/// The least time between two renewals asked by the file system.
const HINTS: Duration = Duration::from_secs(60);

/// What asks the agent to renew the session.
pub type Renew = Box<dyn Fn() + Send + Sync>;

struct Session {
    /// Counts the sessions handed over: a client of an older one is dropped.
    generation: u64,
    data: Option<SessionData>,
}

/// The account's way to Apple.
pub struct Remote {
    endpoints: Endpoints,
    session: Mutex<Session>,
    renewed: Condvar,
    clients: Mutex<Vec<(u64, Client)>>,
    online: AtomicBool,
    renew: Renew,
    asked: Mutex<Option<Instant>>,
}

impl Remote {
    pub fn new(endpoints: Endpoints, renew: Renew) -> Self {
        Self {
            endpoints,
            session: Mutex::new(Session {
                generation: 0,
                data: None,
            }),
            renewed: Condvar::new(),
            clients: Mutex::new(Vec::new()),
            online: AtomicBool::new(false),
            renew,
            asked: Mutex::new(None),
        }
    }

    /// The session the agent holds now (`None` signed out).
    pub fn set_session(&self, data: Option<SessionData>) {
        let mut session = self.session.lock().unwrap_or_else(PoisonError::into_inner);
        if session.data == data {
            return;
        }
        session.generation += 1;
        session.data = data;
        self.clients
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .clear();
        self.renewed.notify_all();
    }

    /// Whether Apple can be asked: the account is ready.
    pub fn set_online(&self, online: bool) {
        self.online.store(online, Ordering::SeqCst);
        // A call waiting for a renewal ends as soon as the account leaves `ready`.
        self.renewed.notify_all();
    }

    pub fn online(&self) -> bool {
        self.online.load(Ordering::SeqCst)
    }

    fn generation(&self) -> u64 {
        self.session
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .generation
    }

    fn client(&self) -> Result<(u64, Client), Error> {
        let generation = self.generation();
        let mut clients = self.clients.lock().unwrap_or_else(PoisonError::into_inner);
        if let Some(at) = clients.iter().position(|(g, _)| *g == generation) {
            return Ok(clients.swap_remove(at));
        }
        drop(clients);
        let session = self.session.lock().unwrap_or_else(PoisonError::into_inner);
        let data = session.data.clone().ok_or(Error::NeedsPassword)?;
        Ok((
            session.generation,
            Client::new(self.endpoints.clone(), Some(data))?,
        ))
    }

    fn give_back(&self, generation: u64, client: Client) {
        if generation == self.generation() {
            let mut clients = self.clients.lock().unwrap_or_else(PoisonError::into_inner);
            if clients.len() < 8 {
                clients.push((generation, client));
            }
        }
    }

    /// Asks the agent to renew the session, once a minute at most.
    fn hint(&self) {
        let mut asked = self.asked.lock().unwrap_or_else(PoisonError::into_inner);
        if asked.is_some_and(|at| at.elapsed() < HINTS) {
            return;
        }
        *asked = Some(Instant::now());
        drop(asked);
        (self.renew)();
    }

    /// Runs `call` with a client of the session. A session Apple ended is renewed by the agent,
    /// then `call` runs once more.
    pub fn call<T>(
        &self,
        mut call: impl FnMut(&mut Client) -> Result<T, Error>,
    ) -> Result<T, Error> {
        for attempt in 0..2 {
            if !self.online() {
                return Err(Error::Offline);
            }
            let (generation, mut client) = self.client()?;
            let result = call(&mut client);
            match result {
                Err(Error::Expired) if attempt == 0 => {
                    self.hint();
                    let session = self.session.lock().unwrap_or_else(PoisonError::into_inner);
                    let (session, _) = self
                        .renewed
                        .wait_timeout_while(session, RENEWAL, |s| {
                            s.generation == generation && self.online()
                        })
                        .unwrap_or_else(PoisonError::into_inner);
                    if session.generation == generation {
                        return Err(Error::Expired);
                    }
                }
                // ADP's cookies refused (lot IC-10): the renewal asks them again, or says the
                // approval is over and the account leaves `ready`. The call is not held for it.
                Err(Error::Adp) => {
                    self.hint();
                    return Err(Error::Adp);
                }
                Err(Error::Offline) => {
                    self.hint();
                    return Err(Error::Offline);
                }
                other => {
                    self.give_back(generation, client);
                    return other;
                }
            }
        }
        Err(Error::Expired)
    }
}
