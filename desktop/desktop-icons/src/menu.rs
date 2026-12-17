//! The desktop's menus (lot DK-02): the menu of the desktop itself, a right click beside the
//! icons, and the menu of the items, a right click on one. Their entries, the submenus and the
//! keyboard's way through them; the popups that show them are in `app.rs`, the drawing in
//! `view.rs`. No iced here but its keys.

use sherlock_ui::ask::About;
use sherlock_ui::desktop::text as t;
use sherlock_ui::texts::evidence as e;

use crate::items::Arrange;

/// What an entry does.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Action {
    // The items' menu.
    Open,
    /// The application of this index in the « Ouvrir avec » submenu.
    OpenWith(usize),
    Rename,
    /// A launcher allowed to run, or no longer (lot Q-318), as GNOME's « Autoriser le
    /// lancement ».
    AllowLaunching,
    Copy,
    Cut,
    Trash,
    /// To an Apple device nearby (lot AD-06).
    Share,
    Ask(About),
    /// Evidence on the desktop folder, the items selected.
    ShowInEvidence,
    GetInfo,
    // The desktop's menu.
    NewFolder,
    NewText,
    /// The template of this index in the « Nouveau document » submenu.
    NewFromTemplate(usize),
    Paste,
    Arrange(Arrange),
    Align,
    SelectAll,
    Wallpaper,
    Displays,
    /// Control Room's « Bureau » page (lot DK-04).
    DesktopSettings,
    // The places' menu (lot DK-04).
    /// A disk ejected, or unmounted when it cannot be.
    Eject,
    /// A server disconnected.
    Disconnect,
}

/// A submenu.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Sub {
    OpenWith,
    Ask,
    NewDocument,
    ArrangeBy,
}

/// A line of a menu.
#[derive(Debug, Clone, PartialEq)]
pub enum Line {
    Action {
        action: Action,
        label: String,
        enabled: bool,
        /// The choice in effect, checked (« Ranger par »).
        checked: bool,
        shortcut: Option<&'static str>,
    },
    Submenu {
        sub: Sub,
        label: String,
        enabled: bool,
    },
    Separator,
}

impl Line {
    fn action(action: Action, label: impl Into<String>, enabled: bool) -> Self {
        Self::Action {
            action,
            label: label.into(),
            enabled,
            checked: false,
            shortcut: None,
        }
    }

    fn keys(mut self, keys: &'static str) -> Self {
        if let Self::Action { shortcut, .. } = &mut self {
            *shortcut = Some(keys);
        }
        self
    }

    fn submenu(sub: Sub, label: impl Into<String>, enabled: bool) -> Self {
        Self::Submenu {
            sub,
            label: label.into(),
            enabled,
        }
    }

    /// Whether the keyboard and the pointer can choose it.
    pub fn enabled(&self) -> bool {
        match self {
            Self::Action { enabled, .. } | Self::Submenu { enabled, .. } => *enabled,
            Self::Separator => false,
        }
    }
}

/// What the items' menu can offer for the selection.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct ItemsCan {
    /// The items selected.
    pub count: usize,
    /// Applications that open them all (the « Ouvrir avec » submenu).
    pub applications: usize,
    /// The sharing agent is there, and the selection is of files.
    pub share: bool,
    /// What Sherlock can be asked about them.
    pub ask: Vec<About>,
    /// A trash takes them.
    pub trash: bool,
    /// One launcher selected (lot Q-318): whether it is allowed to run.
    pub launcher: Option<bool>,
}

/// The entries of the items' menu, as the Finder's and Windows': « Ouvrir », « Ouvrir avec »,
/// then « Renommer », « Copier », « Couper », « Mettre à la Corbeille », then the others.
pub fn items(can: &ItemsCan) -> Vec<Line> {
    let one = can.count == 1;
    let mut lines = vec![
        Line::action(Action::Open, e::OPEN.get(), can.count > 0).keys(e::KEY_OPEN.get()),
        Line::submenu(Sub::OpenWith, e::OPEN_WITH.get(), can.count > 0),
        Line::Separator,
        Line::action(Action::Rename, e::RENAME.get(), one).keys(e::KEY_RENAME.get()),
        Line::action(Action::Copy, e::COPY.get(), true).keys(e::KEY_COPY.get()),
        Line::action(Action::Cut, e::CUT.get(), true).keys(e::KEY_CUT.get()),
        Line::action(Action::Trash, e::MOVE_TO_TRASH.get(), can.trash).keys(e::KEY_TRASH.get()),
        Line::Separator,
    ];
    if let Some(allowed) = can.launcher {
        // Beside « Ouvrir », as GNOME's: the launcher allowed shows the check.
        let at = 2;
        let mut line = Line::action(Action::AllowLaunching, t::ALLOW_LAUNCHING.get(), true);
        if let Line::Action { checked, .. } = &mut line {
            *checked = allowed;
        }
        lines.insert(at, line);
    }
    if can.share {
        lines.push(Line::action(
            Action::Share,
            sherlock_ui::share::text::SEND_TO.get(),
            true,
        ));
    }
    if !can.ask.is_empty() {
        lines.push(Line::submenu(Sub::Ask, e::ASK_SHERLOCK.get(), true));
    }
    lines.push(Line::action(
        Action::ShowInEvidence,
        t::SHOW_IN_EVIDENCE.get(),
        true,
    ));
    lines.push(Line::action(Action::GetInfo, t::GET_INFO.get(), one));
    lines
}

/// What the items' menu offers when the selection holds places (lot DK-04): they open, the
/// disks eject, the servers disconnect; nothing else is done to them.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct PlacesCan {
    pub count: usize,
    /// Every item selected is a disk; a server.
    pub disks: bool,
    pub servers: bool,
    /// One item, which Evidence can tell about: not the trash.
    pub info: bool,
}

/// The entries of the items' menu for places: « Ouvrir », then « Éjecter » for disks or
/// « Se déconnecter » for servers, and « Lire les informations ».
pub fn places(can: &PlacesCan) -> Vec<Line> {
    let mut lines = vec![
        Line::action(Action::Open, e::OPEN.get(), can.count > 0).keys(e::KEY_OPEN.get()),
        Line::Separator,
    ];
    if can.disks {
        lines.push(Line::action(Action::Eject, e::EJECT.get(), true));
    }
    if can.servers {
        lines.push(Line::action(Action::Disconnect, e::DISCONNECT.get(), true));
    }
    lines.push(Line::action(Action::GetInfo, t::GET_INFO.get(), can.info));
    lines
}

/// What the desktop's menu can offer.
#[derive(Debug, Clone, PartialEq)]
pub struct DesktopCan {
    /// The clipboard holds files.
    pub paste: bool,
    /// The order of « Ranger par » in effect.
    pub arranged: Option<Arrange>,
    /// Items on the desktop: « Aligner » and « Tout sélectionner » have something to do.
    pub items: bool,
    /// The icons show (lot DK-04): hidden, the menu offers only the wallpaper, the screens
    /// and the desktop's settings, as GNOME's background menu without icons.
    pub icons: bool,
}

impl Default for DesktopCan {
    fn default() -> Self {
        Self {
            paste: false,
            arranged: None,
            items: false,
            icons: true,
        }
    }
}

/// The entries of the desktop's menu: « Nouveau dossier », « Nouveau document », « Coller »;
/// « Ranger par », « Aligner », « Tout sélectionner »; « Afficher dans Evidence »; the
/// wallpaper, the screens and the desktop's settings.
pub fn desktop(can: &DesktopCan) -> Vec<Line> {
    let settings = [
        Line::action(Action::Wallpaper, t::CHANGE_WALLPAPER.get(), true),
        Line::action(Action::Displays, t::DISPLAY_SETTINGS.get(), true),
        Line::action(Action::DesktopSettings, t::DESKTOP_SETTINGS.get(), true),
    ];
    if !can.icons {
        return settings.to_vec();
    }
    let mut lines = vec![
        Line::action(Action::NewFolder, e::NEW_FOLDER.get(), true).keys(e::KEY_NEW_FOLDER.get()),
        Line::submenu(Sub::NewDocument, t::NEW_DOCUMENT.get(), true),
        Line::action(Action::Paste, e::PASTE.get(), can.paste).keys(e::KEY_PASTE.get()),
        Line::Separator,
        Line::submenu(Sub::ArrangeBy, t::ARRANGE_BY.get(), can.items),
        Line::action(Action::Align, t::ALIGN.get(), can.items),
        Line::action(Action::SelectAll, t::SELECT_ALL.get(), can.items),
        Line::Separator,
        Line::action(Action::ShowInEvidence, t::SHOW_IN_EVIDENCE.get(), true),
    ];
    lines.extend(settings);
    lines
}

/// The lines of a submenu: the applications named, the templates named, what Sherlock can be
/// asked, the orders.
pub fn submenu(
    sub: Sub,
    applications: &[String],
    templates: &[String],
    ask: &[About],
    arranged: Option<Arrange>,
) -> Vec<Line> {
    match sub {
        Sub::OpenWith if applications.is_empty() => {
            vec![Line::action(
                Action::OpenWith(0),
                t::NO_APPLICATION.get(),
                false,
            )]
        }
        Sub::OpenWith => applications
            .iter()
            .enumerate()
            .map(|(i, name)| Line::action(Action::OpenWith(i), name.clone(), true))
            .collect(),
        Sub::Ask => ask
            .iter()
            .map(|about| Line::action(Action::Ask(*about), evidence::ask::label(*about), true))
            .collect(),
        Sub::NewDocument => {
            let mut lines = vec![Line::action(Action::NewText, t::NEW_TEXT.get(), true)];
            if !templates.is_empty() {
                lines.push(Line::Separator);
            }
            lines.extend(
                templates
                    .iter()
                    .enumerate()
                    .map(|(i, name)| Line::action(Action::NewFromTemplate(i), name.clone(), true)),
            );
            lines
        }
        Sub::ArrangeBy => Arrange::ALL
            .into_iter()
            .map(|arrange| Line::Action {
                action: Action::Arrange(arrange),
                label: arrange_label(arrange).to_owned(),
                enabled: true,
                checked: arranged == Some(arrange),
                shortcut: None,
            })
            .collect(),
    }
}

fn arrange_label(arrange: Arrange) -> &'static str {
    match arrange {
        Arrange::Name => t::ARRANGE_NAME.get(),
        Arrange::Kind => t::ARRANGE_KIND.get(),
        Arrange::Date => t::ARRANGE_DATE.get(),
        Arrange::Size => t::ARRANGE_SIZE.get(),
    }
}

/// The next line the keyboard can reach from `from`, down (`step` 1) or up (-1), around the
/// ends; the first one when nothing is lit.
pub fn step(lines: &[Line], from: Option<usize>, step: isize) -> Option<usize> {
    let count = lines.len() as isize;
    if count == 0 {
        return None;
    }
    let mut at = match from {
        Some(i) => i as isize,
        None if step > 0 => -1,
        None => count,
    };
    for _ in 0..count {
        at = (at + step).rem_euclid(count);
        if lines[at as usize].enabled() {
            return Some(at as usize);
        }
    }
    None
}

/// Height of a menu of `lines`, its padding and border included.
pub fn height(lines: &[Line]) -> f32 {
    use sherlock_ui::metrics;
    let (top, _) = metrics::MENU_SEPARATOR_MARGIN;
    let rows: f32 = lines
        .iter()
        .map(|line| match line {
            Line::Separator => 2.0 * top + metrics::BORDER_WIDTH,
            _ => metrics::MENU_ITEM_HEIGHT,
        })
        .sum();
    rows + 2.0 * (metrics::MENU_PADDING + metrics::BORDER_WIDTH)
}

/// The top of line `index` in its menu box, under the padding.
pub fn top_of(lines: &[Line], index: usize) -> f32 {
    use sherlock_ui::metrics;
    height(&lines[..index.min(lines.len())]) - metrics::MENU_PADDING - metrics::BORDER_WIDTH
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_items_menu_offers_what_the_selection_allows() {
        let one = items(&ItemsCan {
            count: 1,
            applications: 2,
            trash: true,
            ..ItemsCan::default()
        });
        let enabled = |lines: &[Line], wanted: Action| {
            lines.iter().any(
                |l| matches!(l, Line::Action { action, enabled: true, .. } if *action == wanted),
            )
        };
        assert!(enabled(&one, Action::Rename));
        assert!(enabled(&one, Action::GetInfo));
        assert!(enabled(&one, Action::Trash));
        // Several items: one is renamed at a time, as everywhere.
        let two = items(&ItemsCan {
            count: 2,
            trash: true,
            ..ItemsCan::default()
        });
        assert!(!enabled(&two, Action::Rename));
        assert!(enabled(&two, Action::Copy));
        // The share entry only where the agent can.
        assert!(!one.iter().any(|l| matches!(
            l,
            Line::Action {
                action: Action::Share,
                ..
            }
        )));
    }

    #[test]
    fn the_desktop_menu_pastes_only_files() {
        let lines = desktop(&DesktopCan::default());
        assert!(lines.iter().any(|l| matches!(
            l,
            Line::Action {
                action: Action::Paste,
                enabled: false,
                ..
            }
        )));
        let checked = submenu(Sub::ArrangeBy, &[], &[], &[], Some(Arrange::Date));
        let marked: Vec<bool> = checked
            .iter()
            .map(|l| matches!(l, Line::Action { checked: true, .. }))
            .collect();
        assert_eq!(marked, [false, false, true, false]);
        assert!(!submenu(Sub::OpenWith, &[], &[], &[], None)[0].enabled());
        // « Réglages du bureau… » last, as GNOME's « Desktop Icons Settings » (lot DK-04).
        assert!(matches!(
            lines.last(),
            Some(Line::Action {
                action: Action::DesktopSettings,
                enabled: true,
                ..
            })
        ));
        // Without the icons, the settings only.
        let hidden = desktop(&DesktopCan {
            icons: false,
            ..DesktopCan::default()
        });
        let actions: Vec<Action> = hidden
            .iter()
            .filter_map(|l| match l {
                Line::Action { action, .. } => Some(*action),
                _ => None,
            })
            .collect();
        assert_eq!(
            actions,
            [Action::Wallpaper, Action::Displays, Action::DesktopSettings]
        );
    }

    #[test]
    fn a_place_opens_and_ejects_and_nothing_else() {
        let disk = places(&PlacesCan {
            count: 1,
            disks: true,
            info: true,
            ..PlacesCan::default()
        });
        let actions: Vec<Action> = disk
            .iter()
            .filter_map(|l| match l {
                Line::Action { action, .. } => Some(*action),
                _ => None,
            })
            .collect();
        assert_eq!(actions, [Action::Open, Action::Eject, Action::GetInfo]);
        let trash = places(&PlacesCan {
            count: 1,
            ..PlacesCan::default()
        });
        assert!(
            !trash.last().is_some_and(Line::enabled),
            "no information on the trash"
        );
    }

    #[test]
    fn the_keyboard_skips_separators_and_disabled_lines_around_the_ends() {
        let lines = desktop(&DesktopCan::default());
        // « Nouveau dossier », « Nouveau document », « Coller » disabled, then a separator.
        assert_eq!(step(&lines, None, 1), Some(0));
        assert_eq!(step(&lines, Some(1), 1), Some(8));
        assert_eq!(step(&lines, Some(0), -1), Some(lines.len() - 1));
        assert_eq!(step(&[], None, 1), None);
    }
}
