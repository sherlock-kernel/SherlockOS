//! The drive of the account signed in (lot IC-06): made when an account is there, mounted at
//! `$XDG_RUNTIME_DIR/sherlockos-icloud/iCloud Drive`, asking Apple only while the account is
//! ready, unmounted and forgotten at sign-out. Its worker sends what is written and downloads
//! what is asked.

use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, PoisonError};
use std::thread::JoinHandle;

use icloud::{Endpoints, SessionData};
use sha2::{Digest as _, Sha256};

use crate::drive::remote::{Remote, Renew};
use crate::drive::store::Store;
use crate::drive::{self, Drive};
use crate::status::{State, Status};

/// What the bus asks of the drive's items.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Ask {
    /// « Télécharger maintenant ».
    Download,
    /// « Toujours conserver sur cet appareil », on or off.
    Keep(bool),
    /// « Libérer de l'espace ».
    FreeUp,
}

struct Active {
    account: String,
    drive: Arc<Drive>,
    mounted: Option<crate::fuse::Mounted>,
    stop: Arc<AtomicBool>,
    worker: Option<JoinHandle<()>>,
}

impl Drop for Active {
    fn drop(&mut self) {
        // Unmounted first: nothing reaches the drive once its worker stops.
        self.mounted.take();
        self.stop.store(true, Ordering::SeqCst);
        if let Some(worker) = self.worker.take() {
            let _ = worker.join();
        }
    }
}

#[derive(Default)]
struct Inner {
    active: Option<Active>,
    /// The last session the agent kept.
    session: Option<SessionData>,
}

/// The account's drive, while there is an account.
pub struct Drives {
    endpoints: Endpoints,
    /// `~/.cache/sherlockos/icloud`.
    cache: Option<PathBuf>,
    /// Where the drive is mounted; `None`: not mounted (the tests of the bus).
    mount_point: Option<PathBuf>,
    renew: Arc<dyn Fn() + Send + Sync>,
    inner: Mutex<Inner>,
}

/// The cache folder of `account`: a hash, never the Apple ID.
pub fn account_folder(cache: &Path, account: &str) -> PathBuf {
    let hash: String = Sha256::digest(account.as_bytes())
        .iter()
        .take(16)
        .map(|b| format!("{b:02x}"))
        .collect();
    cache.join(hash).join("drive")
}

impl Drives {
    pub fn new(
        endpoints: Endpoints,
        cache: Option<PathBuf>,
        mount_point: Option<PathBuf>,
        renew: Arc<dyn Fn() + Send + Sync>,
    ) -> Self {
        Self {
            endpoints,
            cache,
            mount_point,
            renew,
            inner: Mutex::new(Inner::default()),
        }
    }

    fn inner(&self) -> std::sync::MutexGuard<'_, Inner> {
        self.inner.lock().unwrap_or_else(PoisonError::into_inner)
    }

    /// The session the agent keeps now, or none.
    pub fn session(&self, data: Option<&SessionData>) {
        let mut inner = self.inner();
        inner.session = data.cloned();
        if let Some(active) = &inner.active {
            active.drive.remote().set_session(data.cloned());
        }
    }

    /// Follows the account: a drive for an account, none signed out, Apple asked only when
    /// ready.
    pub fn update(&self, status: &Status) {
        let mut inner = self.inner();
        let account = status.apple_id.clone();
        let wanted = !account.is_empty() && status.state != State::SignedOut;
        if inner
            .active
            .as_ref()
            .is_some_and(|a| !wanted || a.account != account)
        {
            inner.active = None;
        }
        if wanted && inner.active.is_none() {
            inner.active = self.start(&account, inner.session.clone());
        }
        if let Some(active) = &inner.active {
            active
                .drive
                .remote()
                .set_online(status.state == State::Ready && status.drive);
        }
    }

    fn start(&self, account: &str, session: Option<SessionData>) -> Option<Active> {
        let cache = self.cache.as_ref()?;
        let store = match Store::open(account_folder(cache, account)) {
            Ok(store) => store,
            Err(error) => {
                tracing::warn!(%error, "icloud: the drive's cache");
                return None;
            }
        };
        let renew = self.renew.clone();
        let hint: Renew = Box::new(move || renew());
        let remote = Arc::new(Remote::new(self.endpoints.clone(), hint));
        remote.set_session(session);
        let drive = Arc::new(Drive::new(store, remote, drive::Tuning::default()));
        let stop = Arc::new(AtomicBool::new(false));
        let worker = {
            let (drive, stop) = (drive.clone(), stop.clone());
            std::thread::Builder::new()
                .name("icloud-drive".to_owned())
                .spawn(move || drive.work(&stop))
                .ok()
        };
        let mounted = self.mount_point.as_ref().and_then(|path| {
            match crate::fuse::mount(drive.clone(), path) {
                Ok(mounted) => {
                    tracing::info!("icloud: the drive is mounted");
                    Some(mounted)
                }
                Err(error) => {
                    tracing::warn!(%error, "icloud: the drive could not be mounted");
                    None
                }
            }
        });
        Some(Active {
            account: account.to_owned(),
            drive,
            mounted,
            stop,
            worker,
        })
    }

    /// The drive, while there is an account.
    pub fn drive(&self) -> Option<Arc<Drive>> {
        self.inner().active.as_ref().map(|a| a.drive.clone())
    }

    /// Where the drive is mounted, empty when it is not.
    pub fn path(&self) -> String {
        self.inner()
            .active
            .as_ref()
            .and_then(|a| a.mounted.as_ref())
            .map(|m| m.path.to_string_lossy().into_owned())
            .unwrap_or_default()
    }

    /// The files waiting to be sent.
    pub fn pending(&self) -> u32 {
        self.drive().map_or(0, |d| d.pending())
    }

    /// Does `ask` for each of `paths` (absolute, in the mount) on a thread of its own: a folder
    /// may have to be listed on the way.
    pub fn ask(&self, paths: Vec<String>, ask: Ask) {
        let Some(drive) = self.drive() else {
            return;
        };
        let Some(root) = self.mount_point.clone() else {
            return;
        };
        std::thread::spawn(move || {
            for path in paths {
                let Ok(relative) = Path::new(&path).strip_prefix(&root) else {
                    continue;
                };
                let done = drive.resolve(relative).and_then(|ino| match ask {
                    Ask::Download => {
                        drive.fetch(ino);
                        Ok(())
                    }
                    Ask::Keep(on) => drive.keep(ino, on),
                    Ask::FreeUp => drive.free_up(ino),
                });
                if let Err(failure) = done {
                    tracing::info!(errno = failure.errno(), "icloud: a request of the drive");
                }
            }
        });
    }

    /// Stops the drive and unmounts it (the service stops).
    pub fn stop(&self) {
        self.inner().active = None;
    }
}
