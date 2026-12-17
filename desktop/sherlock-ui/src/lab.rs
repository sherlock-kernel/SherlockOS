//! The Lab (lot L-10): its sizes, styles and texts. The Labo board
//! (`docs/design/planches/Labo.dc.html`, `LaboClair.dc.html`) draws it: the sections on the
//! left over the card of Docker's engine, the section open on the right under its title. Only
//! the sections that do something are shown: « Bacs à sable » (lots L-12, L-18), « Conteneurs » (lot
//! L-11), « Modèles de projet » (lot L-14), « Outils » (lot L-13). See `docs/lab.md`.

use crate::i18n::Tr;

/// Default size of the window.
pub const WINDOW: (f32, f32) = (1180.0, 720.0);
/// The sections' column, as the board draws it: its width and padding (vertical, horizontal).
pub const SIDEBAR_WIDTH: f32 = 208.0;
pub const SIDEBAR_PADDING: (f32, f32) = (16.0, 10.0);
/// The section open: its padding (vertical, horizontal), and the gap under its title.
pub const PAGE_PADDING: (f32, f32) = (22.0, 24.0);
pub const PAGE_GAP: f32 = 20.0;
/// The card of the engine at the foot of the sections: its padding and radius.
pub const ENGINE_PADDING: f32 = 12.0;
pub const ENGINE_RADIUS: f32 = 12.0;
/// The dot of a state: the engine's, a container's.
pub const DOT: f32 = 8.0;
/// The widest a notice of the engine grows.
pub const NOTICE_MAX_WIDTH: f32 = 560.0;
/// A container of the list: its height, the gap between rows, the width of its state column.
pub const ROW_HEIGHT: f32 = 56.0;
pub const ROW_GAP: f32 = 2.0;
pub const STATE_WIDTH: f32 = 220.0;
/// The shelves over what Docker keeps (lot L-20).
pub const SHELVES_WIDTH: f32 = 480.0;
/// Narrower than this, the list puts a container's actions under its name and state.
pub const NARROW_LIST: f32 = 820.0;
/// Narrower than this, a template's buttons go under its texts.
pub const NARROW_TEMPLATES: f32 = 760.0;
/// A template's icon.
pub const TEMPLATE_ICON: f32 = 20.0;
/// The form of a new sandbox (lot L-18): the name's field; a preset's tile; the labels of
/// the advanced panel and its menus; the timeline's rail.
pub const NAME_FIELD_WIDTH: f32 = 280.0;
pub const PRESET_WIDTH: f32 = 216.0;
pub const PRESET_HEIGHT: f32 = 116.0;
pub const FIELD_LABEL_WIDTH: f32 = 130.0;
pub const SIZE_MENU_WIDTH: f32 = 120.0;
pub const NETWORK_MENU_WIDTH: f32 = 180.0;
pub const RAIL_WIDTH: f32 = 12.0;
/// A sandbox's state, network and usage, on the right of its card.
pub const FACTS_WIDTH: f32 = 300.0;
/// The width of a snapshot's note and age, its buttons beside it (lot L-43).
pub const MOMENT_TEXT_WIDTH: f32 = 360.0;
/// The width of a sandbox's « Plus » menu (lot L-43).
pub const MORE_MENU_WIDTH: f32 = 260.0;
/// The widest a fact of a sandbox's page reads, its bars included (lot L-23).
pub const FACT_MAX_WIDTH: f32 = 520.0;
/// Narrower than this, a tool's buttons go under its texts.
pub const NARROW_TOOLS: f32 = 700.0;
/// The field of a version, and the install's output: its height and the lines kept.
pub const VERSION_FIELD_WIDTH: f32 = 200.0;
pub const INSTALL_HEIGHT: f32 = 220.0;
pub const INSTALL_TAIL: usize = 200;
/// The lines of a log kept on screen, read again with each tick while followed.
pub const LOG_TAIL: usize = 500;

/// The texts of the Lab (`lab.ftl`).
pub mod text {
    use super::Tr;

    pub const APP_NAME: Tr = Tr("lab-name");
    pub const TAGLINE: Tr = Tr("lab-tagline");
    pub const MINIMIZE: Tr = Tr("lab-minimize");
    pub const MAXIMIZE: Tr = Tr("lab-maximize");
    pub const CLOSE: Tr = Tr("lab-close");
    pub const CONTAINERS: Tr = Tr("lab-containers");
    pub const CONTAINERS_LINE: Tr = Tr("lab-containers-line");
    /// Docker's engine: the card's title, its states, and what to do for each.
    pub const DOCKER: Tr = Tr("lab-docker");
    pub const DOCKER_READING: Tr = Tr("lab-docker-reading");
    pub const ENGINE_RUNNING: Tr = Tr("lab-engine-running");
    pub const ENGINE_ABSENT: Tr = Tr("lab-engine-absent");
    pub const ENGINE_STOPPED: Tr = Tr("lab-engine-stopped");
    pub const ENGINE_DENIED: Tr = Tr("lab-engine-denied");
    pub const DOCKER_ABSENT: Tr = Tr("lab-docker-absent");
    pub const DOCKER_ABSENT_LINE: Tr = Tr("lab-docker-absent-line");
    pub const DOCKER_STOPPED: Tr = Tr("lab-docker-stopped");
    pub const DOCKER_STOPPED_LINE: Tr = Tr("lab-docker-stopped-line");
    pub const DOCKER_DENIED: Tr = Tr("lab-docker-denied");
    pub const START_DOCKER: Tr = Tr("lab-start-docker");
    pub const STARTING: Tr = Tr("lab-starting");
    pub const START_REFUSED: Tr = Tr("lab-start-refused");
    /// The containers (lot L-11): the list, a container's state and actions, its logs.
    pub const REFRESH: Tr = Tr("lab-refresh");
    /// The shortcuts, in the tooltips of the buttons they double (lot L-38).
    pub const KEY_SECTIONS: [Tr; 4] = [
        Tr("lab-key-section-1"),
        Tr("lab-key-section-2"),
        Tr("lab-key-section-3"),
        Tr("lab-key-section-4"),
    ];
    pub const KEY_NEW: Tr = Tr("lab-key-new");
    pub const KEY_TERMINAL: Tr = Tr("lab-key-terminal");
    pub const KEY_REFRESH: Tr = Tr("lab-key-refresh");
    pub const KEY_TABS: Tr = Tr("lab-key-tabs");
    pub const NO_CONTAINER: Tr = Tr("lab-no-container");
    pub const CONTAINER_RUNNING: Tr = Tr("lab-container-running");
    pub const CONTAINER_PAUSED: Tr = Tr("lab-container-paused");
    pub const CONTAINER_RESTARTING: Tr = Tr("lab-container-restarting");
    pub const CONTAINER_EXITED: Tr = Tr("lab-container-exited");
    pub const CONTAINER_CREATED: Tr = Tr("lab-container-created");
    pub const CONTAINER_OTHER: Tr = Tr("lab-container-other");
    pub const START: Tr = Tr("lab-start");
    pub const STOP: Tr = Tr("lab-stop");
    pub const RESTART: Tr = Tr("lab-restart");
    pub const LOGS: Tr = Tr("lab-logs");
    pub const WORKING: Tr = Tr("lab-working");
    pub const FAILED_GONE: Tr = Tr("lab-failed-gone");
    pub const FAILED_SILENT: Tr = Tr("lab-failed-silent");
    pub const LOGS_READING: Tr = Tr("lab-logs-reading");
    pub const LOGS_EMPTY: Tr = Tr("lab-logs-empty");
    pub const BACK: Tr = Tr("lab-back");
    pub const FOLLOW: Tr = Tr("lab-follow");
    /// The sandboxes (lot L-18, ADR 0069): the engine's state, the form and its presets, a
    /// sandbox's card and actions, its timeline.
    pub const SANDBOXES: Tr = Tr("lab-sandboxes");
    pub const SANDBOXES_LINE: Tr = Tr("lab-sandboxes-line");
    pub const NEW_SANDBOX: Tr = Tr("lab-new-sandbox");
    pub const NO_SANDBOX: Tr = Tr("lab-no-sandbox");
    pub const CREATE: Tr = Tr("lab-create");
    pub const CREATING: Tr = Tr("lab-creating");
    pub const CANCEL: Tr = Tr("lab-cancel");
    pub const NETWORK_CUT: Tr = Tr("lab-network-cut");
    pub const NETWORK_OPEN: Tr = Tr("lab-network-open");
    pub const TERMINAL: Tr = Tr("lab-terminal");
    pub const FREEZE: Tr = Tr("lab-freeze");
    pub const THAW: Tr = Tr("lab-thaw");
    pub const SHELL_FAILED: Tr = Tr("lab-shell-failed");
    pub const SBX_READING: Tr = Tr("lab-sbx-reading");
    pub const SBX_UNAVAILABLE: Tr = Tr("lab-sbx-unavailable");
    pub const SBX_PRESETS: Tr = Tr("lab-sbx-presets");
    pub const SBX_NAME: Tr = Tr("lab-sbx-name");
    pub const SBX_CREATE: Tr = Tr("lab-sbx-create");
    pub const SBX_FORM_LINE: Tr = Tr("lab-sbx-form-line");
    pub const SBX_CREATING_LINE: Tr = Tr("lab-sbx-creating-line");
    pub const SBX_ADVANCED: Tr = Tr("lab-sbx-advanced");
    pub const SBX_CPUS: Tr = Tr("lab-sbx-cpus");
    pub const SBX_MEMORY: Tr = Tr("lab-sbx-memory");
    pub const SBX_DISK: Tr = Tr("lab-sbx-disk");
    pub const SBX_NETWORK: Tr = Tr("lab-sbx-network");
    pub const SBX_NETWORK_CUT: Tr = Tr("lab-sbx-network-cut");
    pub const SBX_NETWORK_OPEN: Tr = Tr("lab-sbx-network-open");
    pub const SBX_NETWORK_ALLOW: Tr = Tr("lab-sbx-network-allow");
    pub const SBX_NETWORK_LISTED: Tr = Tr("lab-sbx-network-listed");
    pub const SBX_DOMAINS: Tr = Tr("lab-sbx-domains");
    pub const SBX_PORTS_LABEL: Tr = Tr("lab-sbx-ports-label");
    pub const SBX_PORTS: Tr = Tr("lab-sbx-ports");
    pub const SBX_PERSISTENT: Tr = Tr("lab-sbx-persistent");
    pub const SBX_FOLDER: Tr = Tr("lab-sbx-folder");
    pub const SBX_NO_FOLDER: Tr = Tr("lab-sbx-no-folder");
    pub const SBX_CHOOSE_FOLDER: Tr = Tr("lab-sbx-choose-folder");
    pub const SBX_REMOVE_FOLDER: Tr = Tr("lab-sbx-remove-folder");
    pub const SBX_WRITABLE: Tr = Tr("lab-sbx-writable");
    pub const SBX_FILE: Tr = Tr("lab-sbx-file");
    pub const SBX_NO_FILE: Tr = Tr("lab-sbx-no-file");
    pub const SBX_CHOOSE_FILE: Tr = Tr("lab-sbx-choose-file");
    pub const SBX_FILE_NEEDED: Tr = Tr("lab-sbx-file-needed");
    pub const SBX_MICROVM: Tr = Tr("lab-sbx-microvm");
    pub const SBX_CONTAINER: Tr = Tr("lab-sbx-container");
    pub const SBX_THROWAWAY: Tr = Tr("lab-sbx-throwaway");
    pub const SBX_KEPT: Tr = Tr("lab-sbx-kept");
    /// A sandbox whose last creation or start failed (lot L-42).
    pub const SBX_FAILED: Tr = Tr("lab-sbx-failed");
    /// « Plus » and « Moins »: a sandbox's other actions (lot L-43).
    pub const SBX_MORE: Tr = Tr("lab-sbx-more");
    pub const SBX_NAME_LABEL: Tr = Tr("lab-sbx-name-label");
    pub const SBX_LESS: Tr = Tr("lab-sbx-less");
    pub const SBX_MORE_TIP: Tr = Tr("lab-sbx-more-tip");
    pub const SBX_BROWSE: Tr = Tr("lab-sbx-browse");
    pub const SBX_DISK_FULL: Tr = Tr("lab-sbx-disk-full");
    pub const SBX_START: Tr = Tr("lab-sbx-start");
    pub const SBX_STOP: Tr = Tr("lab-sbx-stop");
    pub const SBX_SNAPSHOTS: Tr = Tr("lab-sbx-snapshots");
    pub const SBX_REMOVE: Tr = Tr("lab-sbx-remove");
    pub const SBX_NOTE: Tr = Tr("lab-sbx-note");
    pub const SBX_TAKE: Tr = Tr("lab-sbx-take");
    pub const SBX_SNAPSHOTS_READING: Tr = Tr("lab-sbx-snapshots-reading");
    pub const SBX_NO_SNAPSHOT: Tr = Tr("lab-sbx-no-snapshot");
    pub const SBX_NO_NOTE: Tr = Tr("lab-sbx-no-note");
    pub const SBX_RESTORE: Tr = Tr("lab-sbx-restore");
    pub const SBX_CLONE: Tr = Tr("lab-sbx-clone");
    pub const SBX_IMAGE_READY: Tr = Tr("lab-sbx-image-ready");
    pub const SBX_IMAGE_MISSING: Tr = Tr("lab-sbx-image-missing");
    pub const SBX_PREPARE_ALL: Tr = Tr("lab-sbx-prepare-all");
    pub const SBX_PREPARE_LINE: Tr = Tr("lab-sbx-prepare-line");
    pub const SBX_STARTING: Tr = Tr("lab-sbx-starting");
    pub const SBX_STOPPING: Tr = Tr("lab-sbx-stopping");
    pub const SBX_FREEZING: Tr = Tr("lab-sbx-freezing");
    pub const SBX_THAWING: Tr = Tr("lab-sbx-thawing");
    pub const SBX_REMOVING: Tr = Tr("lab-sbx-removing");
    pub const SBX_SNAPSHOTTING: Tr = Tr("lab-sbx-snapshotting");
    pub const SBX_RESTORING: Tr = Tr("lab-sbx-restoring");
    pub const SBX_CLONING: Tr = Tr("lab-sbx-cloning");
    /// A sandbox's page (lot L-23): its tabs, its facts, its settings.
    pub const SBX_DETAILS: Tr = Tr("lab-sbx-details");
    pub const SBX_TAB_OVERVIEW: Tr = Tr("lab-sbx-tab-overview");
    pub const SBX_TAB_SETTINGS: Tr = Tr("lab-sbx-tab-settings");
    pub const SBX_RESTART: Tr = Tr("lab-sbx-restart");
    pub const SBX_RESTARTING: Tr = Tr("lab-sbx-restarting");
    pub const SBX_APPLYING: Tr = Tr("lab-sbx-applying");
    pub const SBX_APPLY: Tr = Tr("lab-sbx-apply");
    pub const SBX_REVERT: Tr = Tr("lab-sbx-revert");
    pub const SBX_SETTINGS_LINE: Tr = Tr("lab-sbx-settings-line");
    /// A sandbox's variables and start command, in its settings (lot L-28).
    pub const SBX_VARIABLES: Tr = Tr("lab-sbx-variables");
    pub const SBX_VARIABLES_LINE: Tr = Tr("lab-sbx-variables-line");
    pub const SBX_VARIABLE: Tr = Tr("lab-sbx-variable");
    pub const SBX_VARIABLE_ADD: Tr = Tr("lab-sbx-variable-add");
    pub const SBX_VARIABLE_REMOVE: Tr = Tr("lab-sbx-variable-remove");
    pub const SBX_COMMAND: Tr = Tr("lab-sbx-command");
    pub const SBX_COMMAND_HINT: Tr = Tr("lab-sbx-command-hint");
    pub const SBX_COMMAND_LINE: Tr = Tr("lab-sbx-command-line");
    pub const SBX_SETTINGS_SAME: Tr = Tr("lab-sbx-settings-same");
    pub const SBX_FACT_STATE: Tr = Tr("lab-sbx-fact-state");
    pub const SBX_FACT_ISOLATION: Tr = Tr("lab-sbx-fact-isolation");
    pub const SBX_FACT_CPU: Tr = Tr("lab-sbx-fact-cpu");
    pub const SBX_FACT_MEMORY: Tr = Tr("lab-sbx-fact-memory");
    pub const SBX_FACT_DISK: Tr = Tr("lab-sbx-fact-disk");
    pub const SBX_FACT_NETWORK: Tr = Tr("lab-sbx-fact-network");
    pub const SBX_FACT_PORTS: Tr = Tr("lab-sbx-fact-ports");
    pub const SBX_FACT_IMAGE: Tr = Tr("lab-sbx-fact-image");
    /// Under the new sandbox's image (lot L-31).
    pub const SBX_IMAGE_LINE: Tr = Tr("lab-sbx-image-line");
    pub const SBX_FACT_MADE: Tr = Tr("lab-sbx-fact-made");
    pub const SBX_NO_PORT: Tr = Tr("lab-sbx-no-port");
    pub const SBX_STOPPED_USAGE: Tr = Tr("lab-sbx-stopped-usage");
    pub const SBX_ISOLATION_MICROVM: Tr = Tr("lab-sbx-isolation-microvm");
    pub const SBX_ISOLATION_CONTAINER: Tr = Tr("lab-sbx-isolation-container");
    /// A sandbox's files (lot L-24).
    pub const SBX_TAB_FILES: Tr = Tr("lab-sbx-tab-files");
    pub const SBX_FILES_STOPPED: Tr = Tr("lab-sbx-files-stopped");
    pub const SBX_FILES_READING: Tr = Tr("lab-sbx-files-reading");
    pub const SBX_FILES_EMPTY: Tr = Tr("lab-sbx-files-empty");
    pub const SBX_UP: Tr = Tr("lab-sbx-up");
    pub const SBX_SEND: Tr = Tr("lab-sbx-send");
    pub const SBX_SEND_TITLE: Tr = Tr("lab-sbx-send-title");
    /// Under « Fichiers »'s bar: files dragged from Evidence are taken (lot L-33).
    pub const SBX_DROP_HINT: Tr = Tr("lab-sbx-drop-hint");
    pub const SBX_DOWNLOAD: Tr = Tr("lab-sbx-download");
    pub const SBX_SENDING: Tr = Tr("lab-sbx-sending");
    pub const SBX_DOWNLOADING: Tr = Tr("lab-sbx-downloading");
    pub const SBX_FOLDER_ENTRY: Tr = Tr("lab-sbx-folder-entry");
    /// A sandbox's journal and its copy (lot L-25).
    pub const SBX_TAB_LOGS: Tr = Tr("lab-sbx-tab-logs");
    pub const SBX_LOGS_READING: Tr = Tr("lab-sbx-logs-reading");
    pub const SBX_LOGS_EMPTY: Tr = Tr("lab-sbx-logs-empty");
    pub const SBX_LOGS_LINE: Tr = Tr("lab-sbx-logs-line");
    pub const SBX_DUPLICATE: Tr = Tr("lab-sbx-duplicate");
    pub const SBX_DUPLICATING: Tr = Tr("lab-sbx-duplicating");
    /// The models of one's own (lot L-30).
    pub const SBX_MODEL_SAVE: Tr = Tr("lab-sbx-model-save");
    pub const SBX_MODEL_SAVING: Tr = Tr("lab-sbx-model-saving");
    pub const SBX_MODEL_SAVE_LINE: Tr = Tr("lab-sbx-model-save-line");
    pub const SBX_MODEL_NAME: Tr = Tr("lab-sbx-model-name");
    pub const SBX_MODEL_KEEP: Tr = Tr("lab-sbx-model-keep");
    pub const SBX_MODEL_BADGE: Tr = Tr("lab-sbx-model-badge");
    /// « Depuis un Dockerfile… »: a model built from a project's Dockerfile (lot L-36).
    pub const SBX_DOCKERFILE: Tr = Tr("lab-sbx-dockerfile");
    pub const SBX_DOCKERFILE_LINE: Tr = Tr("lab-sbx-dockerfile-line");
    pub const SBX_DOCKERFILE_TITLE: Tr = Tr("lab-sbx-dockerfile-title");
    pub const SBX_BUILD_STARTING: Tr = Tr("lab-sbx-build-starting");
    pub const SBX_MODEL_LINE: Tr = Tr("lab-sbx-model-line");
    pub const SBX_MODEL_REMOVE: Tr = Tr("lab-sbx-model-remove");

    /// « Enregistré depuis un bac à sable Python. »
    pub fn sbx_model_from(preset: &str) -> String {
        crate::t!("lab-sbx-model-from", preset = preset)
    }

    /// « Modèle « Mon API » enregistré : il est parmi les modèles de « Nouveau bac à sable ». »
    /// « Modèle « api » construit : … »: a model built from a Dockerfile (lot L-36).
    pub fn sbx_model_built(name: &str) -> String {
        crate::t!("lab-sbx-model-built", name = name)
    }

    pub fn sbx_model_saved(name: &str) -> String {
        crate::t!("lab-sbx-model-saved", name = name)
    }

    /// « Exporter » and « Importer… » (lot L-29).
    pub const SBX_EXPORT: Tr = Tr("lab-sbx-export");
    pub const SBX_EXPORTING: Tr = Tr("lab-sbx-exporting");
    pub const SBX_IMPORT: Tr = Tr("lab-sbx-import");
    pub const SBX_IMPORT_TITLE: Tr = Tr("lab-sbx-import-title");
    pub const SBX_IMPORTING: Tr = Tr("lab-sbx-importing");

    /// « Exporté dans ~/Téléchargements/site.sandbox.tar. »
    pub fn sbx_exported(file: &str) -> String {
        crate::t!("lab-sbx-exported", file = file)
    }

    /// « Bac à sable « site » importé. »
    pub fn sbx_imported(name: &str) -> String {
        crate::t!("lab-sbx-imported", name = name)
    }
    /// A container's terminal, details and removal (lot L-27).
    pub const CT_INSPECT: Tr = Tr("lab-ct-inspect");
    pub const CT_DETAILS_READING: Tr = Tr("lab-ct-details-reading");
    pub const CT_IMAGE: Tr = Tr("lab-ct-image");
    pub const CT_ID: Tr = Tr("lab-ct-id");
    pub const CT_COMMAND: Tr = Tr("lab-ct-command");
    pub const CT_CREATED: Tr = Tr("lab-ct-created");
    pub const CT_EXIT: Tr = Tr("lab-ct-exit");
    pub const CT_RESTART: Tr = Tr("lab-ct-restart");
    pub const CT_MOUNTS: Tr = Tr("lab-ct-mounts");
    pub const CT_NETWORKS: Tr = Tr("lab-ct-networks");
    pub const CT_VARIABLES: Tr = Tr("lab-ct-variables");
    pub const CT_NONE: Tr = Tr("lab-ct-none");
    /// Docker's restart policies, said.
    pub const CT_RESTART_NO: Tr = Tr("lab-ct-restart-no");
    pub const CT_RESTART_ALWAYS: Tr = Tr("lab-ct-restart-always");
    pub const CT_RESTART_UNLESS_STOPPED: Tr = Tr("lab-ct-restart-unless-stopped");
    pub const CT_RESTART_ON_FAILURE: Tr = Tr("lab-ct-restart-on-failure");

    pub fn ct_remove_ask(name: &str) -> String {
        crate::t!("lab-ct-remove-ask", name = name)
    }

    /// « PATH, HOME (valeurs cachées) ».
    pub fn ct_variables(names: &str) -> String {
        crate::t!("lab-ct-variables-hidden", names = names)
    }

    /// « db-data → /var/lib/postgresql, en écriture ».
    pub fn ct_mount(from: &str, to: &str, writable: bool) -> String {
        match writable {
            true => crate::t!("lab-ct-mount-rw", from = from, to = to),
            false => crate::t!("lab-ct-mount-ro", from = from, to = to),
        }
    }

    /// « Et 120 de plus, non affichés. »: a folder's entries past those shown.
    pub fn sbx_files_more(count: usize) -> String {
        crate::t!("lab-sbx-files-more", count = count)
    }

    /// « Envoyé dans /projet/notes.txt. »
    pub fn sbx_sent(path: &str) -> String {
        crate::t!("lab-sbx-sent", path = path)
    }

    /// « 3 fichiers envoyés dans ce dossier. »: files dropped from Evidence (lot L-33).
    pub fn sbx_sent_many(count: usize) -> String {
        crate::t!("lab-sbx-sent-many", count = count)
    }

    /// « Copié dans ~/Téléchargements/notes.txt. »
    pub fn sbx_downloaded(path: &str) -> String {
        crate::t!("lab-sbx-downloaded", path = path)
    }

    /// « 4 processeurs ».
    pub fn sbx_cpus(count: u8) -> String {
        crate::t!("lab-sbx-cpus-count", count = u32::from(count))
    }

    /// « 12 % d'un processeur »: a running sandbox's processor, once read twice.
    pub fn sbx_cpu_now(cpu: f32) -> String {
        let cpu = crate::i18n::Region::current().number(f64::from(cpu.round()), 0);
        crate::t!("lab-sbx-cpu-now", cpu = cpu)
    }

    /// « 340 Mio sur 4 Gio »: `memory` and `total` in bytes.
    pub fn sbx_memory_of(memory: u64, total: u64) -> String {
        crate::t!(
            "lab-sbx-memory-of",
            memory = size_mib(memory >> 20),
            total = size_mib(total >> 20)
        )
    }

    /// « 1,2 Go écrits, 20 Gio au plus », or the limit alone while unread.
    pub fn sbx_disk_of(used: Option<u64>, total_gib: u32) -> String {
        let total = size_mib(u64::from(total_gib) * 1024);
        match used {
            Some(used) => crate::t!(
                "lab-sbx-disk-of",
                used = crate::texts::size(used),
                total = total
            ),
            None => crate::t!("lab-sbx-disk-max", total = total),
        }
    }

    /// « Il y a 3 j »: when a sandbox was made.
    pub fn sbx_made_ago(seconds: i64) -> String {
        crate::t!("lab-sbx-made-ago", age = age(seconds))
    }

    /// « 43 % »: a download's share.
    pub fn percent(percent: u8) -> String {
        crate::t!("lab-percent", percent = u32::from(percent))
    }

    /// « L'image de « Rust » n'a pas pu être téléchargée. » and the engine's reason.
    pub fn sbx_prepare_failed(preset: &str, reason: &str) -> String {
        crate::t!("lab-sbx-prepare-failed", preset = preset, reason = reason)
    }
    /// « 512 Mio », « 2 Gio », « 1,5 Gio »: a size in mebibytes, as a VM's memory is given.
    pub fn size_mib(mib: u64) -> String {
        let region = crate::i18n::Region::current();
        match mib {
            ..1024 => crate::t!("lab-sbx-mib", size = region.number(mib as f64, 0)),
            _ => {
                let tenths = (mib * 10 + 512) / 1024;
                let digits = usize::from(!tenths.is_multiple_of(10));
                crate::t!(
                    "lab-sbx-gib",
                    size = region.number(tenths as f64 / 10.0, digits)
                )
            }
        }
    }

    /// « Processeur 12 % · mémoire 340 Mio sur 2 Gio »: a running sandbox's usage, the
    /// processor once read twice; `memory` and `total` in bytes.
    pub fn sbx_usage(cpu: Option<f32>, memory: u64, total: u64) -> String {
        let memory = size_mib(memory >> 20);
        let total = size_mib(total >> 20);
        match cpu {
            Some(cpu) => {
                let cpu = crate::i18n::Region::current().number(f64::from(cpu.round()), 0);
                crate::t!("lab-sbx-usage", cpu = cpu, memory = memory, total = total)
            }
            None => crate::t!("lab-sbx-usage-memory", memory = memory, total = total),
        }
    }

    /// « Réseau limité à 10 domaines ».
    pub fn sbx_network_domains(count: usize) -> String {
        crate::t!("lab-sbx-network-domains", count = count)
    }

    /// A sandbox's folder, read only or writable.
    pub fn sbx_folder(folder: &str, writable: bool) -> String {
        match writable {
            true => crate::t!("lab-sbx-folder-rw", folder = folder),
            false => crate::t!("lab-sbx-folder-ro", folder = folder),
        }
    }

    /// A sandbox's port, its address left to « Ouvrir dans le navigateur » (lot L-43).
    pub fn sbx_port(port: u16) -> String {
        crate::t!("lab-sbx-port", port = port.to_string())
    }

    pub fn sbx_folder_inside(inside: &str) -> String {
        crate::t!("lab-sbx-folder-inside", inside = inside)
    }

    pub fn sbx_file_inside(inside: &str) -> String {
        crate::t!("lab-sbx-file-inside", inside = inside)
    }

    /// The confirmation before a sandbox is deleted.
    pub fn sbx_remove_ask(name: &str) -> String {
        crate::t!("lab-sbx-remove-ask", name = name)
    }

    /// « Il y a 3 min · 48 Mo »: a snapshot's age, in its largest whole unit, and its size.
    pub fn sbx_taken(seconds: i64, size: u64) -> String {
        crate::t!(
            "lab-sbx-taken",
            age = age(seconds),
            size = crate::texts::size(size)
        )
    }
    /// What Docker keeps besides the containers (lot L-20): the shelves, a row per image,
    /// volume or network, the prunes, a pull, the Compose projects.
    pub const DK_CONTAINERS: Tr = Tr("lab-dk-containers");
    pub const DK_IMAGES: Tr = Tr("lab-dk-images");
    pub const DK_VOLUMES: Tr = Tr("lab-dk-volumes");
    pub const DK_NETWORKS: Tr = Tr("lab-dk-networks");
    pub const DK_READING: Tr = Tr("lab-dk-reading");
    pub const DK_NO_IMAGE: Tr = Tr("lab-dk-no-image");
    pub const DK_NO_VOLUME: Tr = Tr("lab-dk-no-volume");
    pub const DK_NO_NETWORK: Tr = Tr("lab-dk-no-network");
    pub const DK_PROJECTS: Tr = Tr("lab-dk-projects");
    pub const DK_PULL_LABEL: Tr = Tr("lab-dk-pull-label");
    pub const DK_PULL_PLACEHOLDER: Tr = Tr("lab-dk-pull-placeholder");
    pub const DK_PULL: Tr = Tr("lab-dk-pull");
    pub const DK_PULL_INVALID: Tr = Tr("lab-dk-pull-invalid");
    pub const DK_REMOVE: Tr = Tr("lab-dk-remove");
    pub const DK_REMOVED: Tr = Tr("lab-dk-removed");
    pub const DK_PRUNE_IMAGES: Tr = Tr("lab-dk-prune-images");
    pub const DK_PRUNE_CACHE: Tr = Tr("lab-dk-prune-cache");
    pub const DK_PRUNE_VOLUMES: Tr = Tr("lab-dk-prune-volumes");
    pub const DK_PRUNE_NETWORKS: Tr = Tr("lab-dk-prune-networks");
    pub const DK_PRUNE_IMAGES_ASK: Tr = Tr("lab-dk-prune-images-ask");
    pub const DK_PRUNE_CACHE_ASK: Tr = Tr("lab-dk-prune-cache-ask");
    pub const DK_PRUNE_VOLUMES_ASK: Tr = Tr("lab-dk-prune-volumes-ask");
    pub const DK_PRUNE_NETWORKS_ASK: Tr = Tr("lab-dk-prune-networks-ask");

    /// « Images 4,2 Go · volumes 130 Mo · cache de build 12 Ko ».
    pub fn dk_room(images: u64, volumes: u64, cache: u64) -> String {
        use crate::texts::size;
        crate::t!(
            "lab-dk-room",
            images = size(images),
            volumes = size(volumes),
            cache = size(cache)
        )
    }

    pub fn dk_untagged(digits: &str) -> String {
        crate::t!("lab-dk-untagged", id = digits)
    }

    /// « 150 Mo · utilisée par 2 conteneurs · il y a 3 j ».
    pub fn dk_image_line(size: u64, containers: u32, seconds: i64) -> String {
        crate::t!(
            "lab-dk-image-line",
            size = crate::texts::size(size),
            count = containers,
            age = age(seconds)
        )
    }

    /// « 42 Mo · monté par un conteneur · projet site ».
    pub fn dk_volume_line(size: Option<u64>, containers: u32, project: Option<&str>) -> String {
        let size = size.map_or_else(|| crate::t!("lab-dk-size-unknown"), crate::texts::size);
        let line = crate::t!("lab-dk-volume-line", size = size, count = containers);
        match project {
            Some(project) => crate::t!("lab-dk-with-project", line = line, project = project),
            None => line,
        }
    }

    /// « bridge · 2 conteneurs », « host · réseau de Docker ».
    pub fn dk_network_line(driver: &str, containers: u32, builtin: bool) -> String {
        match builtin {
            true => crate::t!("lab-dk-network-builtin", driver = driver),
            false => crate::t!("lab-dk-network-line", driver = driver, count = containers),
        }
    }

    pub fn dk_project_running(running: usize, total: usize, dir: &str) -> String {
        crate::t!(
            "lab-dk-project-running",
            running = running,
            total = total,
            dir = dir
        )
    }

    pub fn dk_project_stopped(dir: &str) -> String {
        crate::t!("lab-dk-project-stopped", dir = dir)
    }

    pub fn dk_pulling(image: &str) -> String {
        crate::t!("lab-dk-pulling", image = image)
    }

    pub fn dk_pulled(image: &str) -> String {
        crate::t!("lab-dk-pulled", image = image)
    }

    pub fn dk_removing(what: &str) -> String {
        crate::t!("lab-dk-removing", what = what)
    }

    pub fn dk_remove_ask(name: &str) -> String {
        crate::t!("lab-dk-remove-ask", name = name)
    }

    pub fn dk_freed(bytes: u64) -> String {
        crate::t!("lab-dk-freed", size = crate::texts::size(bytes))
    }

    /// An age in its largest whole unit: « il y a 3 min ».
    fn age(seconds: i64) -> String {
        let seconds = seconds.max(0);
        match seconds {
            ..60 => crate::t!("lab-seconds", count = seconds),
            60..3600 => crate::t!("lab-minutes", count = seconds / 60),
            3600..86_400 => crate::t!("lab-hours", count = seconds / 3600),
            _ => crate::t!("lab-days", count = seconds / 86_400),
        }
    }

    /// The project templates (lot L-14): the catalog, the form of a project, the project made.
    pub const TEMPLATES: Tr = Tr("lab-templates");
    pub const TEMPLATES_LINE: Tr = Tr("lab-templates-line");
    pub const TEMPLATE_RUST: Tr = Tr("lab-template-rust");
    pub const TEMPLATE_RUST_LINE: Tr = Tr("lab-template-rust-line");
    pub const TEMPLATE_RUST_FOLDER: Tr = Tr("lab-template-rust-folder");
    pub const TEMPLATE_PYTHON: Tr = Tr("lab-template-python");
    pub const TEMPLATE_PYTHON_LINE: Tr = Tr("lab-template-python-line");
    pub const TEMPLATE_PYTHON_FOLDER: Tr = Tr("lab-template-python-folder");
    pub const TEMPLATE_NODE: Tr = Tr("lab-template-node");
    pub const TEMPLATE_NODE_LINE: Tr = Tr("lab-template-node-line");
    pub const TEMPLATE_NODE_FOLDER: Tr = Tr("lab-template-node-folder");
    pub const TEMPLATE_GO: Tr = Tr("lab-template-go");
    pub const TEMPLATE_GO_LINE: Tr = Tr("lab-template-go-line");
    pub const TEMPLATE_GO_FOLDER: Tr = Tr("lab-template-go-folder");
    /// « Ouvrir dans un bac à sable »: a project made, in a sandbox of its language (L-26).
    pub const OPEN_SANDBOX: Tr = Tr("lab-open-sandbox");
    pub const TEMPLATE_WEB: Tr = Tr("lab-template-web");
    pub const TEMPLATE_WEB_LINE: Tr = Tr("lab-template-web-line");
    pub const TEMPLATE_WEB_FOLDER: Tr = Tr("lab-template-web-folder");
    pub const TEMPLATE_JAVA: Tr = Tr("lab-template-java");
    pub const TEMPLATE_JAVA_LINE: Tr = Tr("lab-template-java-line");
    pub const TEMPLATE_JAVA_FOLDER: Tr = Tr("lab-template-java-folder");
    pub const TEMPLATE_SPRING: Tr = Tr("lab-template-spring");
    pub const TEMPLATE_SPRING_LINE: Tr = Tr("lab-template-spring-line");
    pub const TEMPLATE_SPRING_FOLDER: Tr = Tr("lab-template-spring-folder");
    pub const TEMPLATE_NODE_POSTGRES: Tr = Tr("lab-template-node-postgres");
    pub const TEMPLATE_NODE_POSTGRES_LINE: Tr = Tr("lab-template-node-postgres-line");
    pub const TEMPLATE_NODE_POSTGRES_FOLDER: Tr = Tr("lab-template-node-postgres-folder");
    pub const CUSTOMIZE: Tr = Tr("lab-customize");
    pub const PROJECT_NAME: Tr = Tr("lab-project-name");
    pub const PROJECT_NAME_RULE: Tr = Tr("lab-project-name-rule");
    pub const CHOOSE_FOLDER: Tr = Tr("lab-choose-folder");
    pub const CHOOSE_FOLDER_TITLE: Tr = Tr("lab-choose-folder-title");
    pub const CHOOSER_FAILED: Tr = Tr("lab-chooser-failed");
    pub const PROJECT_EXISTS: Tr = Tr("lab-project-exists");
    pub const PROJECT_DENIED: Tr = Tr("lab-project-denied");
    pub const PROJECT_FAILED: Tr = Tr("lab-project-failed");
    pub const GIT_DONE: Tr = Tr("lab-git-done");
    pub const GIT_MISSING: Tr = Tr("lab-git-missing");
    pub const GIT_FAILED: Tr = Tr("lab-git-failed");
    pub const OPEN_TERMINAL: Tr = Tr("lab-open-terminal");
    pub const OPEN_FOLDER: Tr = Tr("lab-open-folder");
    pub const FOLDER_FAILED: Tr = Tr("lab-folder-failed");
    /// The tools (lot L-13): the project chosen, a row per tool, a pin's form, an install.
    pub const TOOLS: Tr = Tr("lab-tools");
    pub const TOOLS_LINE: Tr = Tr("lab-tools-line");
    pub const TOOLS_HINT: Tr = Tr("lab-tools-hint");
    pub const CHOOSE_PROJECT: Tr = Tr("lab-choose-project");
    pub const CHOOSE_PROJECT_TITLE: Tr = Tr("lab-choose-project-title");
    pub const NO_PROJECT: Tr = Tr("lab-no-project");
    pub const NO_PROJECT_LINE: Tr = Tr("lab-no-project-line");
    pub const PROJECT_READING: Tr = Tr("lab-project-reading");
    pub const TOOL_RUST: Tr = Tr("lab-tool-rust");
    pub const TOOL_NODE: Tr = Tr("lab-tool-node");
    pub const TOOL_PYTHON: Tr = Tr("lab-tool-python");
    pub const TOOL_JAVA: Tr = Tr("lab-tool-java");
    pub const TOOL_NOT_PINNED: Tr = Tr("lab-tool-not-pinned");
    pub const TOOL_INSTALLED: Tr = Tr("lab-tool-installed");
    pub const TOOL_MISSING: Tr = Tr("lab-tool-missing");
    pub const RUSTUP_MISSING: Tr = Tr("lab-rustup-missing");
    pub const MISE_MISSING: Tr = Tr("lab-mise-missing");
    pub const PIN: Tr = Tr("lab-pin");
    pub const SET_PIN: Tr = Tr("lab-set-pin");
    pub const VERSION: Tr = Tr("lab-version");
    pub const VERSION_RULE: Tr = Tr("lab-version-rule");
    pub const PIN_FAILED: Tr = Tr("lab-pin-failed");
    pub const INSTALL: Tr = Tr("lab-install");
    pub const INSTALL_STOPPED: Tr = Tr("lab-install-stopped");
    pub const INSTALL_CANCELLED: Tr = Tr("lab-install-cancelled");

    /// « En marche depuis 3 h »: `seconds` said in its largest whole unit.
    pub fn running_since(seconds: i64) -> String {
        let seconds = seconds.max(0);
        let duration = match seconds {
            ..60 => crate::t!("lab-seconds", count = seconds),
            60..3600 => crate::t!("lab-minutes", count = seconds / 60),
            3600..86_400 => crate::t!("lab-hours", count = seconds / 3600),
            _ => crate::t!("lab-days", count = seconds / 86_400),
        };
        crate::t!("lab-running-since", duration = duration)
    }

    /// What is said of a refusal of Docker, from its own words (lot UX-08): a sentence of
    /// ours for what they mean, a plain one otherwise. Its words are for « Détails ».
    pub fn failed_refused(message: &str) -> String {
        use crate::said::Docker;
        Tr(match crate::said::docker(message) {
            Some(Docker::PortTaken) => "lab-failed-port",
            Some(Docker::NameTaken) => "lab-failed-name",
            Some(Docker::NoImage) => "lab-failed-image",
            Some(Docker::Full) => "lab-failed-full",
            Some(Docker::Running) => "lab-failed-running",
            Some(Docker::Denied) => "lab-failed-denied",
            Some(Docker::Network) => "lab-failed-network",
            None => "lab-failed-refused",
        })
        .get()
        .to_owned()
    }

    pub fn logs_title(name: &str) -> String {
        crate::t!("lab-logs-title", name = name)
    }

    pub fn logs_line(count: usize) -> String {
        crate::t!("lab-logs-line", count = count)
    }

    /// « Conteneur de dev : rust:1 ».
    pub fn template_image(image: &str) -> String {
        crate::t!("lab-template-image", image = image)
    }

    /// Where the form will make the project.
    pub fn project_in(folder: &str) -> String {
        crate::t!("lab-project-in", folder = folder)
    }

    pub fn project_made(name: &str) -> String {
        crate::t!("lab-project-made", name = name)
    }

    /// « Version 22, fixée dans .tool-versions ».
    pub fn tool_pinned(version: &str, file: &str) -> String {
        crate::t!("lab-tool-pinned", version = version, file = file)
    }

    pub fn tool_unreadable(file: &str) -> String {
        crate::t!("lab-tool-unreadable", file = file)
    }

    /// The file a pin goes in, under its form.
    pub fn pin_in(file: &str) -> String {
        crate::t!("lab-pin-in", file = file)
    }

    /// A tool pinned in a file the Lab does not edit.
    pub fn pin_elsewhere(tool: &str, file: &str) -> String {
        crate::t!("lab-pin-elsewhere", tool = tool, file = file)
    }

    pub fn installing(tool: &str, version: &str) -> String {
        crate::t!("lab-installing", tool = tool, version = version)
    }

    pub fn install_done(tool: &str, version: &str) -> String {
        crate::t!("lab-install-done", tool = tool, version = version)
    }

    pub fn install_failed(code: i32) -> String {
        crate::t!("lab-install-failed", code = code)
    }

    /// What to do when the socket is closed to `user`: the group, and the login after.
    pub fn docker_denied_line(user: &str) -> String {
        crate::t!("lab-docker-denied-line", user = user)
    }
}

#[cfg(feature = "iced")]
pub use styles::*;

#[cfg(feature = "iced")]
mod styles {
    use iced::widget::container;
    use iced::{Background, Color, Theme, border};

    use crate::{metrics, theme};

    /// The card of the engine: the soft accent, as the board's « Docker natif ».
    pub fn engine(theme: &Theme) -> container::Style {
        let p = theme::palette(theme);
        container::Style {
            background: Some(Background::Color(p.accent_soft.into())),
            border: border::width(metrics::BORDER_WIDTH)
                .color(p.accent_border)
                .rounded(super::ENGINE_RADIUS),
            text_color: Some(p.text_primary.into()),
            ..container::Style::default()
        }
    }

    /// A state's dot, in `tint`.
    pub fn dot(tint: Color) -> impl Fn(&Theme) -> container::Style {
        move |_| container::Style {
            background: Some(Background::Color(tint)),
            border: border::rounded(super::DOT / 2.0),
            ..container::Style::default()
        }
    }

    /// The hairline between the sections and the section open.
    pub fn divider(theme: &Theme) -> container::Style {
        let p = theme::palette(theme);
        container::Style {
            background: Some(Background::Color(p.divider.into())),
            ..container::Style::default()
        }
    }
}
