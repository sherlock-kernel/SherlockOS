//! The Lab (lot L-10): its sizes, styles and texts. The Labo board
//! (`docs/design/planches/Labo.dc.html`, `LaboClair.dc.html`) draws it: the sections on the
//! left over the card of Docker's engine, the section open on the right under its title. Only
//! the sections that do something are shown: « Bacs à sable » (lot L-12), « Conteneurs » (lot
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
/// Narrower than this, the list puts a container's actions under its name and state.
pub const NARROW_LIST: f32 = 820.0;
/// A sandbox's row is wider: its actions take more room.
pub const NARROW_SANDBOXES: f32 = 960.0;
/// Narrower than this, a template's buttons go under its texts.
pub const NARROW_TEMPLATES: f32 = 760.0;
/// A template's icon.
pub const TEMPLATE_ICON: f32 = 20.0;
/// The form of a new sandbox: the name's field, the image's menu.
pub const NAME_FIELD_WIDTH: f32 = 280.0;
pub const BASE_MENU_WIDTH: f32 = 220.0;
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
    /// The sandboxes (lot L-12): the list, the form that makes one, their actions.
    pub const SANDBOXES: Tr = Tr("lab-sandboxes");
    pub const SANDBOXES_LINE: Tr = Tr("lab-sandboxes-line");
    pub const NEW_SANDBOX: Tr = Tr("lab-new-sandbox");
    pub const NO_SANDBOX: Tr = Tr("lab-no-sandbox");
    pub const SANDBOX_NAME: Tr = Tr("lab-sandbox-name");
    pub const SANDBOX_NAME_RULE: Tr = Tr("lab-sandbox-name-rule");
    pub const SANDBOX_NAME_TAKEN: Tr = Tr("lab-sandbox-name-taken");
    pub const SANDBOX_SEALED: Tr = Tr("lab-sandbox-sealed");
    pub const CREATE: Tr = Tr("lab-create");
    pub const CREATING: Tr = Tr("lab-creating");
    pub const CANCEL: Tr = Tr("lab-cancel");
    pub const SANDBOX_FROZEN: Tr = Tr("lab-sandbox-frozen");
    pub const NETWORK_CUT: Tr = Tr("lab-network-cut");
    pub const NETWORK_OPEN: Tr = Tr("lab-network-open");
    pub const TERMINAL: Tr = Tr("lab-terminal");
    pub const FREEZE: Tr = Tr("lab-freeze");
    pub const THAW: Tr = Tr("lab-thaw");
    pub const LAUNCH: Tr = Tr("lab-launch");
    pub const CUT_NETWORK: Tr = Tr("lab-cut-network");
    pub const OPEN_NETWORK: Tr = Tr("lab-open-network");
    pub const THROW_AWAY: Tr = Tr("lab-throw-away");
    pub const SHELL_FAILED: Tr = Tr("lab-shell-failed");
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

    /// Docker's own words for a refusal.
    pub fn failed_refused(message: &str) -> String {
        crate::t!("lab-failed-refused", message = message)
    }

    pub fn logs_title(name: &str) -> String {
        crate::t!("lab-logs-title", name = name)
    }

    pub fn logs_line(count: usize) -> String {
        crate::t!("lab-logs-line", count = count)
    }

    /// The confirmation before a sandbox is thrown away.
    pub fn throw_away_ask(name: &str) -> String {
        crate::t!("lab-throw-away-ask", name = name)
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
