//! iCloud Drive in Evidence (lot IC-07, ADR 0077): the place the service `sherlockos-icloud`
//! mounts, the state of each of its files, the account's standing, and the three requests of the
//! menu. Photos iCloud (lot IC-09): the library the service mounts read only beside it, its
//! photos shown from Apple's renderings, where the library stands. Evidence never speaks to
//! Apple: it reads the mounts and asks the service on the session bus
//! (`org.sherlockos.ICloud1`).

use std::path::{Path, PathBuf};
use std::sync::Mutex;
use std::time::Duration;

use iced::futures::channel::mpsc;
use iced::futures::{SinkExt as _, Stream, StreamExt as _};
use zbus::blocking::{Connection, MessageIterator, Proxy};

const NAME: &str = "org.sherlockos.ICloud1";
const PATH: &str = "/org/sherlockos/ICloud1";
/// The extended attribute the service gives each item of the mount.
const ATTRIBUTE: &str = "user.sherlockos.icloud.state";
/// The attributes of a photo that name Apple's renderings, relative to the mount (lot IC-09).
const THUMBNAIL: &str = "user.sherlockos.icloud.thumbnail";
const PREVIEW: &str = "user.sherlockos.icloud.preview";
/// The attribute of the library's root that tells where the library stands.
const LIBRARY: &str = "user.sherlockos.icloud.library";
/// How long a request of the menu may wait for the service (it answers at once).
const TIMEOUT: Duration = Duration::from_secs(5);

/// Where the service mounts iCloud Drive: `$XDG_RUNTIME_DIR/sherlockos-icloud/iCloud Drive`.
pub fn root() -> Option<PathBuf> {
    #[cfg(test)]
    if let Some(root) = TEST_ROOT.with(|r| r.borrow().clone()) {
        return Some(root);
    }
    std::env::var_os("XDG_RUNTIME_DIR")
        .map(PathBuf::from)
        .filter(|dir| dir.is_absolute())
        .map(|dir| dir.join("sherlockos-icloud").join("iCloud Drive"))
}

#[cfg(test)]
thread_local! {
    /// The mount as this test thread sees it: a temporary folder.
    static TEST_ROOT: std::cell::RefCell<Option<PathBuf>> = const { std::cell::RefCell::new(None) };
}

/// Makes `root` iCloud Drive's mount for the tests of this thread.
#[cfg(test)]
pub fn set_test_root(root: &Path) {
    TEST_ROOT.with(|r| *r.borrow_mut() = Some(root.to_path_buf()));
}

/// Where the service mounts Photos iCloud: `$XDG_RUNTIME_DIR/sherlockos-icloud/Photos iCloud`.
pub fn photos_root() -> Option<PathBuf> {
    #[cfg(test)]
    if let Some(root) = TEST_PHOTOS_ROOT.with(|r| r.borrow().clone()) {
        return Some(root);
    }
    std::env::var_os("XDG_RUNTIME_DIR")
        .map(PathBuf::from)
        .filter(|dir| dir.is_absolute())
        .map(|dir| dir.join("sherlockos-icloud").join("Photos iCloud"))
}

#[cfg(test)]
thread_local! {
    /// Photos iCloud's mount as this test thread sees it.
    static TEST_PHOTOS_ROOT: std::cell::RefCell<Option<PathBuf>> =
        const { std::cell::RefCell::new(None) };
}

/// Makes `root` Photos iCloud's mount for the tests of this thread.
#[cfg(test)]
pub fn set_test_photos_root(root: &Path) {
    TEST_PHOTOS_ROOT.with(|r| *r.borrow_mut() = Some(root.to_path_buf()));
}

/// Whether `path` is in iCloud Drive or Photos iCloud: each item may be in iCloud only, and a
/// look at its content downloads it.
pub fn is_icloud(path: &Path) -> bool {
    root().is_some_and(|root| path.starts_with(root)) || is_photos(path)
}

/// Whether `path` is in Photos iCloud: read only, its photos shown from Apple's renderings.
pub fn is_photos(path: &Path) -> bool {
    photos_root().is_some_and(|root| path.starts_with(root))
}

/// The extended attribute `name` of `path`, as text, within 512 bytes.
fn attribute(path: &Path, name: &str) -> Option<String> {
    let file = std::ffi::CString::new(path.as_os_str().as_encoded_bytes()).ok()?;
    let name = std::ffi::CString::new(name).ok()?;
    let mut buffer = [0u8; 512];
    // SAFETY: both strings end with a nul byte and live through the call; the buffer's length
    // is the one given.
    let read = unsafe {
        libc::getxattr(
            file.as_ptr(),
            name.as_ptr(),
            buffer.as_mut_ptr().cast(),
            buffer.len(),
        )
    };
    let read = usize::try_from(read).ok()?;
    std::str::from_utf8(buffer.get(..read)?)
        .ok()
        .map(str::to_owned)
}

/// Which of Apple's renderings of a photo.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Rendering {
    /// For the grid and the gallery's strip.
    Thumbnail,
    /// For the preview and the gallery's large picture.
    Preview,
}

/// Renderings the tests give to paths.
#[cfg(test)]
type Renderings = Mutex<std::collections::HashMap<(PathBuf, Rendering), PathBuf>>;
#[cfg(test)]
fn test_renderings() -> &'static Renderings {
    static RENDERINGS: std::sync::OnceLock<Renderings> = std::sync::OnceLock::new();
    RENDERINGS.get_or_init(Mutex::default)
}

/// Gives the photo `path` the rendering `file` for the tests.
#[cfg(test)]
pub fn set_test_rendering(path: &Path, which: Rendering, file: &Path) {
    if let Ok(mut renderings) = test_renderings().lock() {
        renderings.insert((path.to_path_buf(), which), file.to_path_buf());
    }
}

/// Apple's JPEG rendering of the photo or video `path` of Photos iCloud, as the service names it:
/// a thumbnail or a preview without downloading the original, a HEIC's or a video's picture
/// without decoding it. Reading it downloads only the rendering.
pub fn rendering(path: &Path, which: Rendering) -> Option<PathBuf> {
    if !is_photos(path) {
        return None;
    }
    #[cfg(test)]
    if let Some(file) = test_renderings()
        .lock()
        .ok()
        .and_then(|r| r.get(&(path.to_path_buf(), which)).cloned())
    {
        return Some(file);
    }
    let name = match which {
        Rendering::Thumbnail => THUMBNAIL,
        Rendering::Preview => PREVIEW,
    };
    let relative = PathBuf::from(attribute(path, name)?);
    // Only a hidden file of the mount: never a way out of it.
    let plain = relative
        .components()
        .all(|c| matches!(c, std::path::Component::Normal(_)));
    if !plain {
        return None;
    }
    Some(photos_root()?.join(relative))
}

/// Where the photo library stands, as the service tells it.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Library {
    /// Ready, or nothing said.
    #[default]
    Ready,
    /// iCloud is still indexing the library: its photos come later.
    Indexing,
    /// The first walk of the library is under way.
    Loading { done: u64, total: u64 },
}

impl Library {
    fn from_id(id: &str) -> Self {
        if id == "indexing" {
            return Self::Indexing;
        }
        let loading = id.strip_prefix("loading:").and_then(|counts| {
            let (done, total) = counts.split_once('/')?;
            Some(Self::Loading {
                done: done.parse().ok()?,
                total: total.parse().ok()?,
            })
        });
        loading.unwrap_or_default()
    }
}

#[cfg(test)]
thread_local! {
    static TEST_LIBRARY: std::cell::Cell<Option<Library>> = const { std::cell::Cell::new(None) };
}

/// Makes the library stand as `library` for the tests of this thread.
#[cfg(test)]
pub fn set_test_library(library: Library) {
    TEST_LIBRARY.with(|l| l.set(Some(library)));
}

/// Where the photo library stands now.
pub fn library() -> Library {
    #[cfg(test)]
    if let Some(library) = TEST_LIBRARY.with(std::cell::Cell::get) {
        return library;
    }
    photos_root()
        .and_then(|root| attribute(&root, LIBRARY))
        .map_or(Library::Ready, |id| Library::from_id(&id))
}

/// The state of a file of iCloud Drive, as the service tells it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum FileState {
    /// In iCloud only: opening it downloads it.
    Cloud,
    /// Downloaded.
    Local,
    /// « Conserver le téléchargement ».
    Kept,
    Downloading,
    /// Written here, to be sent.
    WaitingUpload,
    Uploading,
    /// The last download or upload failed.
    Error,
}

impl FileState {
    pub fn from_id(id: &str) -> Option<Self> {
        Some(match id {
            "cloud" => Self::Cloud,
            "local" => Self::Local,
            "kept" => Self::Kept,
            "downloading" => Self::Downloading,
            "waiting-upload" => Self::WaitingUpload,
            "uploading" => Self::Uploading,
            "error" => Self::Error,
            _ => return None,
        })
    }

    /// Its content is here: it opens offline, and reading it costs nothing.
    pub fn present(self) -> bool {
        !matches!(self, Self::Cloud | Self::Downloading)
    }
}

/// States the tests give to paths, without a file system that keeps extended attributes.
#[cfg(test)]
type States = Mutex<std::collections::HashMap<PathBuf, FileState>>;
#[cfg(test)]
fn test_states() -> &'static States {
    static STATES: std::sync::OnceLock<States> = std::sync::OnceLock::new();
    STATES.get_or_init(Mutex::default)
}

/// Gives `path` the state `state` for the tests.
#[cfg(test)]
pub fn set_test_state(path: &Path, state: FileState) {
    if let Ok(mut states) = test_states().lock() {
        states.insert(path.to_path_buf(), state);
    }
}

/// The state of `path`, when it is in iCloud Drive and the service says one.
pub fn state(path: &Path) -> Option<FileState> {
    if !is_icloud(path) {
        return None;
    }
    #[cfg(test)]
    if let Some(state) = test_states().lock().ok().and_then(|s| s.get(path).copied()) {
        return Some(state);
    }
    FileState::from_id(&attribute(path, ATTRIBUTE)?)
}

/// Where the Apple account stands, for Evidence.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Standing {
    /// No service on the bus.
    #[default]
    Missing,
    /// No account: the onboarding card.
    SignedOut,
    /// A sign-in under way in Control Room.
    SigningIn,
    Ready,
    /// Apple out of reach: the cache answers.
    Offline,
    /// The session ended: the password is asked again in Control Room.
    NeedsPassword,
    /// ADP, the web access off, new terms, or Apple refusing for a while.
    Blocked,
}

impl Standing {
    fn from_id(id: &str) -> Self {
        match id {
            "signed-out" => Self::SignedOut,
            "signing-in" | "needs-code" => Self::SigningIn,
            "ready" => Self::Ready,
            "offline" => Self::Offline,
            "needs-password" => Self::NeedsPassword,
            "blocked" => Self::Blocked,
            _ => Self::Missing,
        }
    }

    /// An account is there: iCloud Drive is mounted and shows its files.
    pub fn signed_in(self) -> bool {
        matches!(
            self,
            Self::Ready | Self::Offline | Self::NeedsPassword | Self::Blocked
        )
    }
}

/// What the service says, as Evidence shows it.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct Account {
    pub standing: Standing,
    /// The files waiting to be sent.
    pub pending: u32,
}

/// The account, read from the service now.
fn read(connection: &Connection) -> Account {
    let Ok(proxy) = Proxy::new(connection, NAME, PATH, NAME) else {
        return Account::default();
    };
    let Ok(state) = proxy.get_property::<String>("State") else {
        return Account::default();
    };
    Account {
        standing: Standing::from_id(&state),
        pending: proxy.get_property("Pending").unwrap_or(0),
    }
}

/// Follows the service: sends the account once, then again after each of its signals and each
/// start or stop of the service. Runs on its threads until the receiver is gone.
fn watch(sender: mpsc::UnboundedSender<Account>) {
    let Ok(connection) = Connection::session() else {
        let _ = sender.unbounded_send(Account::default());
        return;
    };
    let last = std::sync::Arc::new(Mutex::new(None::<Account>));
    let send = {
        let (connection, last) = (connection.clone(), last.clone());
        move || {
            let account = read(&connection);
            let Ok(mut last) = last.lock() else {
                return false;
            };
            if *last == Some(account) {
                return true;
            }
            *last = Some(account);
            sender.unbounded_send(account).is_ok()
        }
    };
    if !send() {
        return;
    }
    let rules = [
        zbus::MatchRule::builder()
            .msg_type(zbus::message::Type::Signal)
            .path(PATH)
            .map(zbus::match_rule::Builder::build),
        zbus::MatchRule::builder()
            .msg_type(zbus::message::Type::Signal)
            .sender("org.freedesktop.DBus")
            .and_then(|b| b.member("NameOwnerChanged"))
            .and_then(|b| b.add_arg(NAME))
            .map(zbus::match_rule::Builder::build),
    ];
    let mut threads = Vec::new();
    for rule in rules {
        let Ok(messages) =
            rule.and_then(|rule| MessageIterator::for_match_rule(rule, &connection, None))
        else {
            tracing::warn!("iCloud's signals unavailable: its state will not refresh by itself");
            continue;
        };
        let send = send.clone();
        threads.push(std::thread::spawn(move || {
            for message in messages {
                if message.is_ok() && !send() {
                    return;
                }
            }
        }));
    }
    for thread in threads {
        let _ = thread.join();
    }
}

/// The account, as a stream for an iced subscription.
pub fn stream() -> impl Stream<Item = Account> {
    iced::stream::channel(4, |mut output: mpsc::Sender<Account>| async move {
        let (sender, mut receiver) = mpsc::unbounded();
        std::thread::spawn(move || watch(sender));
        while let Some(account) = receiver.next().await {
            if output.send(account).await.is_err() {
                break;
            }
        }
    })
}

/// How often a folder of iCloud Drive shown is read again: the mount sends no inotify event, and
/// the states of its files change as they download and upload.
const LOOK_AGAIN: Duration = Duration::from_secs(3);

/// The folder shown, again and again, while it is in iCloud Drive and the stream is kept.
pub fn looks(watched: &crate::watch::Watched) -> impl Stream<Item = PathBuf> + use<> {
    let dir = watched.0.clone();
    iced::stream::channel(1, |mut output: mpsc::Sender<PathBuf>| async move {
        let (sender, mut receiver) = mpsc::unbounded();
        let spawned = std::thread::Builder::new()
            .name("evidence-icloud".into())
            .spawn(move || {
                loop {
                    std::thread::sleep(LOOK_AGAIN);
                    if sender.unbounded_send(()).is_err() {
                        return;
                    }
                }
            });
        if spawned.is_err() {
            return;
        }
        while receiver.next().await.is_some() {
            if output.send(dir.clone()).await.is_err() {
                break;
            }
        }
    })
}

/// A request of the menu.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Ask {
    /// « Télécharger maintenant ».
    Download,
    /// « Conserver le téléchargement », on or off.
    Keep(bool),
    /// « Libérer de l'espace ».
    FreeUp,
}

/// Asks the service `ask` for `paths`. Blocking: run off the interface thread.
pub fn ask(ask: Ask, paths: &[PathBuf]) -> zbus::Result<()> {
    let connection = zbus::blocking::connection::Builder::session()?
        .method_timeout(TIMEOUT)
        .build()?;
    let proxy = Proxy::new(&connection, NAME, PATH, NAME)?;
    let paths: Vec<String> = paths
        .iter()
        .filter_map(|p| p.to_str().map(str::to_owned))
        .collect();
    match ask {
        Ask::Download => proxy.call::<_, _, ()>("Download", &(paths,)),
        Ask::Keep(on) => proxy.call::<_, _, ()>("Keep", &(paths, on)),
        Ask::FreeUp => proxy.call::<_, _, ()>("FreeUp", &(paths,)),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_path_is_in_icloud_drive_under_its_mount_only() {
        let root = std::env::temp_dir().join("icloud-root-test/iCloud Drive");
        set_test_root(&root);
        assert!(is_icloud(&root));
        assert!(is_icloud(&root.join("Documents/Notes.txt")));
        assert!(!is_icloud(Path::new("/home/ada/Documents")));
        assert_eq!(state(Path::new("/home/ada/Notes.txt")), None);
        set_test_state(&root.join("a.txt"), FileState::Kept);
        assert_eq!(state(&root.join("a.txt")), Some(FileState::Kept));
    }

    #[test]
    fn photos_icloud_is_its_own_place_and_a_rendering_stays_in_it() {
        let root = std::env::temp_dir().join("icloud-root-test/Photos iCloud");
        set_test_photos_root(&root);
        let photo = root.join("Favoris/IMG_0042.HEIC");
        assert!(is_photos(&photo) && is_icloud(&photo));
        assert!(!is_photos(Path::new("/home/ada/Images/IMG_0042.HEIC")));
        assert_eq!(
            rendering(Path::new("/home/ada/a.jpg"), Rendering::Thumbnail),
            None
        );
        let thumb = root.join(".renderings/ab-thumb.jpg");
        set_test_rendering(&photo, Rendering::Thumbnail, &thumb);
        assert_eq!(rendering(&photo, Rendering::Thumbnail), Some(thumb));
        assert_eq!(Library::from_id("indexing"), Library::Indexing);
        assert_eq!(
            Library::from_id("loading:200/1500"),
            Library::Loading {
                done: 200,
                total: 1500
            }
        );
        assert_eq!(Library::from_id("ready"), Library::Ready);
        assert_eq!(Library::from_id("loading:x"), Library::Ready);
    }

    #[test]
    fn the_services_words_are_read() {
        assert_eq!(
            FileState::from_id("waiting-upload"),
            Some(FileState::WaitingUpload)
        );
        assert_eq!(FileState::from_id("other"), None);
        assert!(FileState::Kept.present() && !FileState::Cloud.present());
        assert_eq!(Standing::from_id("needs-code"), Standing::SigningIn);
        assert_eq!(Standing::from_id(""), Standing::Missing);
        assert!(Standing::Offline.signed_in() && !Standing::SignedOut.signed_in());
    }
}
