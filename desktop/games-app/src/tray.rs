//! The notification area in the game mode (ADR 0066, lots G-12 and G-12b): the icons
//! applications register as `StatusNotifierItem` (Discord, the RSI Launcher through Wine, a
//! Proton game's launcher), which only the bar's watcher served on the desktop.
//!
//! In the game mode's session the bar does not run: the Games interface serves
//! `org.kde.StatusNotifierWatcher` itself (`serve`, the watcher of the crate `status-notifier`,
//! shared with the bar) and is its host. « Accès rapide » reads the items each time it reads
//! the machine (`items`): their name, their icon, their menu. A on an item sends `Activate`, what
//! a click on its icon does; X opens its menu (`com.canonical.dbusmenu`), drawn as a page of the
//! panel (`menu`, `clicked`), or, without one, sends `ContextMenu` for the application to show
//! its own.
//!
//! Every call has a time limit (`TIMEOUT`) and runs off the interface thread: an application
//! that hangs is left out, never the interface frozen.

use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::OnceLock;
use std::time::Duration;

use iced::widget::{image, svg};
use status_notifier::{ITEM, MAX_ITEMS, Properties, Source, Status, watcher};
use zbus::blocking::{Connection, Proxy};
use zbus::zvariant::{OwnedValue, Value};

const WATCHER: &str = watcher::NAME;
const WATCHER_PATH: &str = watcher::PATH;
/// The path of an item registered by its bus name alone.
const ITEM_PATH: &str = status_notifier::ITEM_PATH;
/// The interface of a menu.
const MENU: &str = "com.canonical.dbusmenu";
/// Longest wait for an application's answer.
pub const TIMEOUT: Duration = Duration::from_millis(1500);
/// Entries of one menu level kept, and characters of a label.
const MAX_ENTRIES: usize = 40;
const MAX_LABEL: usize = 128;
/// The side the icons are drawn at in the panel, in device pixels at scale 2.
const ICON_SIDE: u32 = (sherlock_ui::games::QUICK_ICON as u32) * 2;

/// The bus name and the object path of a registered item: `:1.42/org/ayatana/…`, or a name
/// alone.
pub fn address(entry: &str) -> (&str, &str) {
    match entry.find('/') {
        Some(at) => (&entry[..at], &entry[at..]),
        None => (entry, ITEM_PATH),
    }
}

/// Whether an item whose `Id` and `Title` are these is the companion's, named by `hint` in
/// lower case (`discord`, `rsi launcher`).
pub fn names(id: &str, title: &str, hint: &str) -> bool {
    [id, title]
        .iter()
        .any(|name| name.to_lowercase().contains(hint))
}

/// Sends `Activate` to the item of the companion named by `hint`: `true` when one took it.
/// Blocking: off the interface thread.
pub fn activate(hint: &str) -> bool {
    let Ok(bus) = Connection::session() else {
        return false;
    };
    let Ok(watcher) = Proxy::new(&bus, WATCHER, WATCHER_PATH, WATCHER) else {
        return false;
    };
    let Ok(items) = watcher.get_property::<Vec<String>>("RegisteredStatusNotifierItems") else {
        return false;
    };
    items.iter().take(MAX_ITEMS).any(|entry| {
        let (service, path) = address(entry);
        let Ok(item) = Proxy::new(&bus, service, path, ITEM) else {
            return false;
        };
        let id: String = item.get_property("Id").unwrap_or_default();
        let title: String = item.get_property("Title").unwrap_or_default();
        names(&id, &title, hint) && item.call_method("Activate", &(0i32, 0i32)).is_ok()
    })
}

/// Serves the watcher on the session bus, for the game mode's session (lot G-12b), on a thread
/// of its own: the interface starts at once, applications register as soon as the name is
/// there. When another watcher answers already, it is left alone and its items are read.
pub fn serve() {
    static BUS: OnceLock<Connection> = OnceLock::new();
    let started = std::thread::Builder::new()
        .name(String::from("tray-watcher"))
        .spawn(|| {
            let bus = match Connection::session() {
                Ok(bus) => bus,
                Err(error) => {
                    tracing::warn!(%error, "no session bus: no notification area");
                    return;
                }
            };
            match zbus::block_on(watcher::serve(bus.inner())) {
                Ok(_) => {
                    // The connection serves the watcher as long as the interface runs.
                    let _ = BUS.set(bus);
                }
                Err(error) => tracing::warn!(%error, "the notification area is not served"),
            }
        });
    if let Err(error) = started {
        tracing::warn!(%error, "the notification area is not served");
    }
}

/// An icon ready to draw.
#[derive(Debug, Clone)]
pub enum Icon {
    /// The pixels the application sent, or a PNG of the theme decoded.
    Pixels(image::Handle),
    /// An SVG of the theme.
    Drawing(svg::Handle),
}

/// An item of the notification area, as « Accès rapide » shows it.
#[derive(Debug, Clone)]
pub struct Item {
    /// As the watcher lists it: its bus name, then its object path.
    pub key: String,
    /// Its title, else its tooltip's, else its id.
    pub name: String,
    pub icon: Option<Icon>,
    /// The object path of its menu, when it exports one.
    pub menu: Option<String>,
    /// It only has a menu: A opens it rather than activating the item.
    pub item_is_menu: bool,
}

impl Item {
    fn from(key: &str, properties: &Properties, finder: &Finder) -> Self {
        let source =
            if properties.status == Status::NeedsAttention && !properties.attention.is_empty() {
                &properties.attention
            } else {
                &properties.icon
            };
        Self {
            key: key.to_owned(),
            name: properties.label().0,
            icon: finder.find(source, properties.theme_path.as_deref()),
            menu: properties.menu.clone(),
            item_is_menu: properties.item_is_menu,
        }
    }
}

/// The connection of the notification area: the session bus, with `TIMEOUT` on every call.
async fn bus() -> zbus::Result<zbus::Connection> {
    static BUS: OnceLock<zbus::Connection> = OnceLock::new();
    if let Some(bus) = BUS.get() {
        return Ok(bus.clone());
    }
    let bus = zbus::connection::Builder::session()?
        .method_timeout(TIMEOUT)
        .build()
        .await?;
    Ok(BUS.get_or_init(|| bus).clone())
}

/// The items registered with the watcher that show (not passive), in their order. Nothing when
/// no watcher answers.
pub async fn items() -> Vec<Item> {
    match bus().await {
        Ok(bus) => items_on(&bus).await,
        Err(_) => Vec::new(),
    }
}

/// The items registered with the watcher of `bus` that show.
async fn items_on(bus: &zbus::Connection) -> Vec<Item> {
    let Ok(watcher) = zbus::Proxy::new(bus, WATCHER, WATCHER_PATH, WATCHER).await else {
        return Vec::new();
    };
    let Ok(keys) = watcher
        .get_property::<Vec<String>>("RegisteredStatusNotifierItems")
        .await
    else {
        return Vec::new();
    };
    let finder = Finder::get();
    let mut items = Vec::new();
    for key in keys.iter().take(MAX_ITEMS) {
        let (service, path) = address(key);
        let Ok(properties) = zbus::fdo::PropertiesProxy::builder(bus)
            .destination(service)
            .and_then(|b| b.path(path))
        else {
            continue;
        };
        let Ok(properties) = properties
            .cache_properties(zbus::proxy::CacheProperties::No)
            .build()
            .await
        else {
            continue;
        };
        let interface = zbus::names::InterfaceName::from_static_str_unchecked(ITEM);
        let Ok(values) = properties.get_all(interface).await else {
            continue;
        };
        let read = Properties::parse(&values);
        if read.status != Status::Passive {
            items.push(Item::from(key, &read, finder));
        }
    }
    items
}

/// Calls `method` of the item of `key` with `(0, 0)`: `Activate`, or `ContextMenu`.
async fn call(key: &str, method: &str) -> zbus::Result<()> {
    call_on(&bus().await?, key, method).await
}

async fn call_on(bus: &zbus::Connection, key: &str, method: &str) -> zbus::Result<()> {
    let (service, path) = address(key);
    bus.call_method(Some(service), path, Some(ITEM), method, &(0i32, 0i32))
        .await
        .map(|_| ())
}

/// A on an item: what a click on its icon does.
pub async fn activate_item(key: String) -> zbus::Result<()> {
    call(&key, "Activate").await
}

/// X on an item without a menu of its own on the bus: the application shows its own.
pub async fn context_menu(key: String) -> zbus::Result<()> {
    call(&key, "ContextMenu").await
}

/// A node of a layout as the bus sends it: its id, its properties, its children.
type Node = (i32, HashMap<String, OwnedValue>, Vec<OwnedValue>);

/// An entry of an item's menu, one level.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Entry {
    pub id: i32,
    /// Without its mnemonic marks.
    pub label: String,
    pub enabled: bool,
    /// A check mark or a radio choice, on or off.
    pub toggle: Option<bool>,
    /// It opens a menu of its own.
    pub submenu: bool,
}

/// `label` without its mnemonic marks: `_Quit` is « Quit », `__` an underscore.
pub fn strip_mnemonic(label: &str) -> String {
    let mut out = String::with_capacity(label.len());
    let mut chars = label.chars().peekable();
    while let Some(c) = chars.next() {
        if c == '_' {
            if chars.peek() == Some(&'_') {
                chars.next();
                out.push('_');
            }
            continue;
        }
        out.push(c);
    }
    out.chars().take(MAX_LABEL).collect()
}

/// One entry of a layout, `(ia{sv}av)`, when it shows: no separator, nothing hidden.
pub fn entry(value: &Value<'_>) -> Option<Entry> {
    // A child of `av` may come as a variant that holds the node.
    if let Value::Value(inner) = value {
        return entry(inner);
    }
    let value = value.try_clone().ok()?;
    let (id, properties, children) = Node::try_from(value).ok()?;
    let text = |name: &str| match properties.get(name).map(|v| &**v) {
        Some(Value::Str(s)) => Some(s.as_str().to_owned()),
        _ => None,
    };
    let flag = |name: &str| match properties.get(name).map(|v| &**v) {
        Some(Value::Bool(b)) => Some(*b),
        _ => None,
    };
    if text("type").as_deref() == Some("separator") || flag("visible") == Some(false) {
        return None;
    }
    let label = strip_mnemonic(&text("label").unwrap_or_default());
    if label.is_empty() {
        return None;
    }
    let on = matches!(
        properties.get("toggle-state").map(|v| &**v),
        Some(Value::I32(1))
    );
    let toggle = match text("toggle-type").as_deref() {
        Some("checkmark" | "radio") => Some(on),
        _ => None,
    };
    Some(Entry {
        id,
        label,
        enabled: flag("enabled").unwrap_or(true),
        toggle,
        submenu: text("children-display").as_deref() == Some("submenu") || !children.is_empty(),
    })
}

/// The entries under `parent` (0: the menu itself) of the menu at `menu` of the item of `key`.
/// `AboutToShow` first, for the applications that fill a menu before it opens.
pub async fn menu(key: String, menu: String, parent: i32) -> zbus::Result<Vec<Entry>> {
    menu_on(&bus().await?, &key, &menu, parent).await
}

async fn menu_on(
    bus: &zbus::Connection,
    key: &str,
    menu: &str,
    parent: i32,
) -> zbus::Result<Vec<Entry>> {
    let (service, _) = address(key);
    let _ = bus
        .call_method(Some(service), menu, Some(MENU), "AboutToShow", &parent)
        .await;
    let properties: &[&str] = &[];
    let reply = bus
        .call_method(
            Some(service),
            menu,
            Some(MENU),
            "GetLayout",
            &(parent, 1i32, properties),
        )
        .await?;
    let (_, (_, _, children)): (u32, Node) = reply.body().deserialize()?;
    Ok(children
        .iter()
        .filter_map(|child| entry(child))
        .take(MAX_ENTRIES)
        .collect())
}

/// A on an entry: `Event` « clicked », as a click in a menu sends.
pub async fn clicked(key: String, menu: String, id: i32) -> zbus::Result<()> {
    clicked_on(&bus().await?, &key, &menu, id).await
}

async fn clicked_on(bus: &zbus::Connection, key: &str, menu: &str, id: i32) -> zbus::Result<()> {
    let (service, _) = address(key);
    let data = Value::from(0i32);
    bus.call_method(
        Some(service),
        menu,
        Some(MENU),
        "Event",
        &(id, "clicked", data, 0u32),
    )
    .await
    .map(|_| ())
}

/// Where icons are looked for: SherlockOS's theme, the user's, `hicolor`, `pixmaps`.
struct Finder {
    lookup: icon_theme::Lookup,
}

impl Finder {
    fn get() -> &'static Self {
        static FINDER: OnceLock<Finder> = OnceLock::new();
        FINDER.get_or_init(|| {
            let home = std::env::var_os("HOME").map_or_else(PathBuf::new, PathBuf::from);
            let dirs = mime_apps::Dirs::from_env(&home);
            let data: Vec<PathBuf> = dirs.data().cloned().collect();
            let theme = icon_theme::user_theme(&dirs.config_home);
            Self {
                lookup: icon_theme::session_lookup(&data, Some(&home), theme.as_deref()),
            }
        })
    }

    /// The icon of `source`: its name in `theme_path`, then in the theme, then its pixels.
    fn find(&self, source: &Source, theme_path: Option<&str>) -> Option<Icon> {
        let named = source.name.as_deref().and_then(|name| {
            let file = theme_path
                .and_then(|folder| in_folder(Path::new(folder), name))
                .or_else(|| self.lookup.find(name, ICON_SIDE / 2, 2))?;
            drawing(&file)
        });
        named.or_else(|| {
            let pixmap = status_notifier::best(&source.pixmaps, ICON_SIDE as i32)?;
            let rgba = pixmap.rgba()?;
            let (width, height) = (pixmap.width as u32, pixmap.height as u32);
            Some(Icon::Pixels(image::Handle::from_rgba(width, height, rgba)))
        })
    }
}

/// `name` straight in `folder`, as Electron and libappindicator put their icons.
fn in_folder(folder: &Path, name: &str) -> Option<PathBuf> {
    ["svg", "png"]
        .iter()
        .map(|ext| folder.join(format!("{name}.{ext}")))
        .find(|file| file.is_file())
}

/// Pictures read at most, in bytes: an icon, not a wallpaper.
const MAX_ICON_FILE: u64 = 4 * 1024 * 1024;

/// The drawing of `file`: an SVG as it is, a PNG decoded.
fn drawing(file: &Path) -> Option<Icon> {
    if std::fs::metadata(file).ok()?.len() > MAX_ICON_FILE {
        return None;
    }
    match file.extension().and_then(|e| e.to_str()) {
        Some("svg") => Some(Icon::Drawing(svg::Handle::from_memory(
            std::fs::read(file).ok()?,
        ))),
        Some("png") => {
            let picture = ::image::open(file).ok()?.into_rgba8();
            let (width, height) = picture.dimensions();
            Some(Icon::Pixels(image::Handle::from_rgba(
                width,
                height,
                picture.into_raw(),
            )))
        }
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use zbus::zvariant::StructureBuilder;

    #[test]
    fn an_item_is_found_by_its_address_and_its_names() {
        assert_eq!(
            address(":1.42/org/ayatana/NotificationItem/discord"),
            (":1.42", "/org/ayatana/NotificationItem/discord")
        );
        assert_eq!(
            address("org.kde.StatusNotifierItem-12-1"),
            ("org.kde.StatusNotifierItem-12-1", "/StatusNotifierItem")
        );
        assert!(names("chrome_status_icon_1", "Discord", "discord"));
        assert!(names("RSI Launcher", "", "rsi launcher"));
        assert!(!names("chrome_status_icon_1", "Slack", "discord"));
        assert!(!names("", "", "discord"));
    }

    fn node(id: i32, properties: &[(&str, Value<'static>)], children: usize) -> Value<'static> {
        let properties: HashMap<String, Value<'static>> = properties
            .iter()
            .map(|(k, v)| ((*k).to_owned(), v.try_clone().unwrap()))
            .collect();
        let children: Vec<Value<'static>> = (0..children)
            .map(|i| Value::new(node(100 + i as i32, &[], 0)))
            .collect();
        StructureBuilder::new()
            .add_field(id)
            .add_field(properties)
            .add_field(children)
            .build()
            .unwrap()
            .into()
    }

    #[test]
    fn a_menu_s_entries_are_read_as_they_show() {
        let quit = node(3, &[("label", Value::from("_Quitter Discord"))], 0);
        assert_eq!(
            entry(&quit),
            Some(Entry {
                id: 3,
                label: String::from("Quitter Discord"),
                enabled: true,
                toggle: None,
                submenu: false,
            })
        );
        let mute = node(
            4,
            &[
                ("label", Value::from("Couper le micro")),
                ("toggle-type", Value::from("checkmark")),
                ("toggle-state", Value::from(1i32)),
                ("enabled", Value::from(false)),
            ],
            0,
        );
        let mute = entry(&mute).unwrap();
        assert_eq!((mute.toggle, mute.enabled), (Some(true), false));
        let more = node(5, &[("label", Value::from("Plus"))], 2);
        assert!(entry(&more).unwrap().submenu);
        let line = node(6, &[("type", Value::from("separator"))], 0);
        assert_eq!(entry(&line), None);
        let hidden = node(
            7,
            &[("label", Value::from("x")), ("visible", Value::from(false))],
            0,
        );
        assert_eq!(entry(&hidden), None);
        assert_eq!(strip_mnemonic("Save __as"), "Save _as");
    }

    /// A private bus: its own `dbus-daemon`, never the user's, killed on drop.
    struct Bus {
        daemon: std::process::Child,
        address: String,
        dir: PathBuf,
    }

    impl Bus {
        fn start() -> Self {
            use std::io::BufRead as _;
            let dir = std::env::temp_dir().join(format!("games-tray-{}", std::process::id()));
            let _ = std::fs::remove_dir_all(&dir);
            std::fs::create_dir_all(&dir).unwrap();
            let config = dir.join("bus.conf");
            std::fs::write(
                &config,
                format!(
                    "<busconfig><type>session</type><listen>unix:dir={}</listen>\
                     <auth>EXTERNAL</auth><policy context=\"default\">\
                     <allow send_destination=\"*\" eavesdrop=\"true\"/><allow eavesdrop=\"true\"/>\
                     <allow own=\"*\"/></policy></busconfig>",
                    dir.display()
                ),
            )
            .unwrap();
            let mut daemon = std::process::Command::new("dbus-daemon")
                .arg(format!("--config-file={}", config.display()))
                .args(["--nofork", "--print-address"])
                .stdout(std::process::Stdio::piped())
                .spawn()
                .expect("dbus-daemon (package dbus-daemon) is needed by this test");
            let mut address = String::new();
            let stdout = daemon.stdout.take().unwrap();
            std::io::BufReader::new(stdout)
                .read_line(&mut address)
                .unwrap();
            Self {
                daemon,
                address: address.trim().to_owned(),
                dir,
            }
        }

        fn connect(&self) -> zbus::Connection {
            zbus::block_on(async {
                zbus::connection::Builder::address(self.address.as_str())
                    .unwrap()
                    .method_timeout(TIMEOUT)
                    .build()
                    .await
                    .unwrap()
            })
        }
    }

    impl Drop for Bus {
        fn drop(&mut self) {
            let _ = self.daemon.kill();
            let _ = self.daemon.wait();
            let _ = std::fs::remove_dir_all(&self.dir);
        }
    }

    /// An application's item, as Discord's: its names, its pixels, a menu of two entries.
    struct FakeItem {
        activated: std::sync::Arc<std::sync::atomic::AtomicU32>,
        status: &'static str,
    }

    #[zbus::interface(name = "org.kde.StatusNotifierItem")]
    impl FakeItem {
        fn activate(&self, _x: i32, _y: i32) {
            self.activated
                .fetch_add(1, std::sync::atomic::Ordering::SeqCst);
        }
        #[zbus(property)]
        fn id(&self) -> String {
            String::from("chrome_status_icon_1")
        }
        #[zbus(property)]
        fn title(&self) -> String {
            String::from("Discord")
        }
        #[zbus(property)]
        fn status(&self) -> String {
            self.status.to_owned()
        }
        #[zbus(property)]
        fn icon_pixmap(&self) -> Vec<(i32, i32, Vec<u8>)> {
            vec![(2, 2, vec![255; 16])]
        }
        #[zbus(property)]
        fn menu(&self) -> zbus::zvariant::OwnedObjectPath {
            zbus::zvariant::OwnedObjectPath::try_from("/MenuBar").unwrap()
        }
    }

    struct FakeMenu {
        clicked: std::sync::Arc<std::sync::Mutex<Vec<i32>>>,
    }

    #[zbus::interface(name = "com.canonical.dbusmenu")]
    impl FakeMenu {
        fn about_to_show(&self, _id: i32) -> bool {
            false
        }
        fn get_layout(&self, _parent: i32, _depth: i32, _properties: Vec<String>) -> (u32, Node) {
            let child = |id: i32, label: &str| -> OwnedValue {
                let properties: HashMap<String, Value<'static>> =
                    HashMap::from([(String::from("label"), Value::from(label.to_owned()))]);
                let node: Value<'static> = StructureBuilder::new()
                    .add_field(id)
                    .add_field(properties)
                    .add_field(Vec::<Value<'static>>::new())
                    .build()
                    .unwrap()
                    .into();
                OwnedValue::try_from(Value::new(node)).unwrap()
            };
            (
                1,
                (
                    0,
                    HashMap::new(),
                    vec![child(1, "_Couper le micro"), child(2, "Quitter Discord")],
                ),
            )
        }
        fn event(&self, id: i32, kind: &str, _data: Value<'_>, _time: u32) {
            if kind == "clicked" {
                self.clicked.lock().unwrap().push(id);
            }
        }
    }

    /// Lot G-12b, on a private bus: the watcher served as the Games interface serves it in the
    /// game mode, an application's item registered there, read with its name and its pixels
    /// (a passive one left out), activated, its menu read and an entry clicked.
    #[test]
    fn an_item_is_read_activated_and_its_menu_used() {
        use std::sync::atomic::Ordering;
        let bus = Bus::start();
        let host = bus.connect();
        assert!(
            zbus::block_on(watcher::serve(&host)).unwrap(),
            "the watcher is ours"
        );
        let activated = std::sync::Arc::default();
        let clicked = std::sync::Arc::default();
        let app = bus.connect();
        let passive = bus.connect();
        zbus::block_on(async {
            app.object_server()
                .at(
                    ITEM_PATH,
                    FakeItem {
                        activated: std::sync::Arc::clone(&activated),
                        status: "Active",
                    },
                )
                .await
                .unwrap();
            app.object_server()
                .at(
                    "/MenuBar",
                    FakeMenu {
                        clicked: std::sync::Arc::clone(&clicked),
                    },
                )
                .await
                .unwrap();
            passive
                .object_server()
                .at(
                    ITEM_PATH,
                    FakeItem {
                        activated: std::sync::Arc::default(),
                        status: "Passive",
                    },
                )
                .await
                .unwrap();
            for connection in [&app, &passive] {
                let name = connection.unique_name().unwrap().to_string();
                connection
                    .call_method(
                        Some(WATCHER),
                        WATCHER_PATH,
                        Some(WATCHER),
                        "RegisterStatusNotifierItem",
                        &name,
                    )
                    .await
                    .unwrap();
            }
        });
        let reader = bus.connect();
        let items = zbus::block_on(items_on(&reader));
        assert_eq!(items.len(), 1, "the passive one left out: {items:?}");
        let item = &items[0];
        assert_eq!(item.name, "Discord");
        assert_eq!(item.menu.as_deref(), Some("/MenuBar"));
        assert!(matches!(item.icon, Some(Icon::Pixels(_))), "its pixels");
        zbus::block_on(call_on(&reader, &item.key, "Activate")).unwrap();
        assert_eq!(activated.load(Ordering::SeqCst), 1);
        let entries = zbus::block_on(menu_on(&reader, &item.key, "/MenuBar", 0)).unwrap();
        let labels: Vec<&str> = entries.iter().map(|e| e.label.as_str()).collect();
        assert_eq!(labels, ["Couper le micro", "Quitter Discord"]);
        zbus::block_on(clicked_on(&reader, &item.key, "/MenuBar", 2)).unwrap();
        assert_eq!(*clicked.lock().unwrap(), [2]);
    }
}
