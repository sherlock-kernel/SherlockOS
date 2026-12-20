//! The drive of the account signed in (lot IC-06): made when an account is there, mounted at
//! `$XDG_RUNTIME_DIR/sherlockos-icloud/iCloud Drive`, asking Apple only while the account is
//! ready, unmounted and forgotten at sign-out. Its worker sends what is written and downloads
//! what is asked. Its photo library likewise (lot IC-09), read only, at
//! `$XDG_RUNTIME_DIR/sherlockos-icloud/Photos iCloud`: its worker walks the library and
//! downloads what is asked and the thumbnails of the folder opened.

use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, PoisonError};
use std::thread::JoinHandle;

use icloud::{Endpoints, SessionData};
use sha2::{Digest as _, Sha256};

use crate::drive::remote::{Remote, Renew};
use crate::drive::store::Store;
use crate::drive::{self, Drive};
use crate::photos::{self, Library};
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
    library: Option<Arc<Library>>,
    photos_mounted: Option<crate::fuse::Mounted>,
    stop: Arc<AtomicBool>,
    workers: Vec<JoinHandle<()>>,
}

impl Drop for Active {
    fn drop(&mut self) {
        // Unmounted first: nothing reaches the drive or the library once their workers stop.
        self.mounted.take();
        self.photos_mounted.take();
        self.stop.store(true, Ordering::SeqCst);
        for worker in self.workers.drain(..) {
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
    /// Where the photo library is mounted.
    photos_point: Option<PathBuf>,
    renew: Arc<dyn Fn() + Send + Sync>,
    inner: Mutex<Inner>,
}

/// The cache folder of `account`'s drive: a hash, never the Apple ID.
pub fn account_folder(cache: &Path, account: &str) -> PathBuf {
    account_root(cache, account).join("drive")
}

/// The cache folder of `account`'s photo library.
pub fn photos_folder(cache: &Path, account: &str) -> PathBuf {
    account_root(cache, account).join("photos")
}

fn account_root(cache: &Path, account: &str) -> PathBuf {
    let hash: String = Sha256::digest(account.as_bytes())
        .iter()
        .take(16)
        .map(|b| format!("{b:02x}"))
        .collect();
    cache.join(hash)
}

impl Drives {
    pub fn new(
        endpoints: Endpoints,
        cache: Option<PathBuf>,
        mount_point: Option<PathBuf>,
        photos_point: Option<PathBuf>,
        renew: Arc<dyn Fn() + Send + Sync>,
    ) -> Self {
        Self {
            endpoints,
            cache,
            mount_point,
            photos_point,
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
            if let Some(library) = &active.library {
                library.remote().set_session(data.cloned());
            }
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
            if let Some(library) = &active.library {
                library
                    .remote()
                    .set_online(status.state == State::Ready && status.photos);
            }
        }
    }

    fn remote(&self, session: Option<SessionData>) -> Arc<Remote> {
        let renew = self.renew.clone();
        let hint: Renew = Box::new(move || renew());
        let remote = Arc::new(Remote::new(self.endpoints.clone(), hint));
        remote.set_session(session);
        remote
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
        let drive = Arc::new(Drive::new(
            store,
            self.remote(session.clone()),
            drive::Tuning::default(),
        ));
        let stop = Arc::new(AtomicBool::new(false));
        let mut workers = Vec::new();
        {
            let (drive, stop) = (drive.clone(), stop.clone());
            workers.extend(
                std::thread::Builder::new()
                    .name("icloud-drive".to_owned())
                    .spawn(move || drive.work(&stop))
                    .ok(),
            );
        }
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
        let library = match photos::store::Store::open(photos_folder(cache, account)) {
            Ok(store) => Some(Arc::new(Library::new(
                store,
                self.remote(session),
                photos::Names::from_texts(),
                None,
            ))),
            Err(error) => {
                tracing::warn!(%error, "icloud: the photos' cache");
                None
            }
        };
        if let Some(library) = &library {
            let (library, stop) = (library.clone(), stop.clone());
            workers.extend(
                std::thread::Builder::new()
                    .name("icloud-photos".to_owned())
                    .spawn(move || library.work(&stop))
                    .ok(),
            );
        }
        let photos_mounted = library.as_ref().zip(self.photos_point.as_ref()).and_then(
            |(library, path)| match photos::fuse::mount(library.clone(), path) {
                Ok(mounted) => {
                    tracing::info!("icloud: the photo library is mounted");
                    Some(mounted)
                }
                Err(error) => {
                    tracing::warn!(%error, "icloud: the photo library could not be mounted");
                    None
                }
            },
        );
        Some(Active {
            account: account.to_owned(),
            drive,
            mounted,
            library,
            photos_mounted,
            stop,
            workers,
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

    /// The photo library, while there is an account.
    pub fn library(&self) -> Option<Arc<Library>> {
        self.inner().active.as_ref().and_then(|a| a.library.clone())
    }

    /// Where the photo library is mounted, empty when it is not.
    pub fn photos_path(&self) -> String {
        self.inner()
            .active
            .as_ref()
            .and_then(|a| a.photos_mounted.as_ref())
            .map(|m| m.path.to_string_lossy().into_owned())
            .unwrap_or_default()
    }

    /// The files waiting to be sent.
    pub fn pending(&self) -> u32 {
        self.drive().map_or(0, |d| d.pending())
    }

    /// Does `ask` for each of `paths` (absolute, in the mounts) on a thread of its own: a
    /// folder may have to be listed on the way. The photo library is read only: nothing is kept
    /// there by choice, « Télécharger maintenant » and « Libérer de l'espace » only.
    pub fn ask(&self, paths: Vec<String>, ask: Ask) {
        let drive = self.drive();
        let library = self.library();
        let root = self.mount_point.clone();
        let photos_root = self.photos_point.clone();
        std::thread::spawn(move || {
            for path in paths {
                let path = Path::new(&path);
                let in_drive = root.as_ref().and_then(|r| path.strip_prefix(r).ok());
                let in_photos = photos_root.as_ref().and_then(|r| path.strip_prefix(r).ok());
                let done = match (in_drive, in_photos, &drive, &library) {
                    (Some(relative), _, Some(drive), _) => {
                        drive.resolve(relative).and_then(|ino| match ask {
                            Ask::Download => {
                                drive.fetch(ino);
                                Ok(())
                            }
                            Ask::Keep(on) => drive.keep(ino, on),
                            Ask::FreeUp => drive.free_up(ino),
                        })
                    }
                    (_, Some(relative), _, Some(library)) => {
                        library.resolve(relative).and_then(|ino| match ask {
                            Ask::Download => {
                                library.fetch(ino);
                                Ok(())
                            }
                            Ask::Keep(_) => Ok(()),
                            Ask::FreeUp => library.free_up(ino),
                        })
                    }
                    _ => continue,
                };
                if let Err(failure) = done {
                    tracing::info!(errno = failure.errno(), "icloud: a request of a mount");
                }
            }
        });
    }

    /// Stops the drive and the library and unmounts them (the service stops).
    pub fn stop(&self) {
        self.inner().active = None;
    }
}
