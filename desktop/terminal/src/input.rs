//! The keyboard: the window's own shortcuts, consistent with the desktop's (Ctrl + Shift + T,
//! W, C, V, F…), and what every other key sends to the shell, as xterm encodes it. Letters are
//! read on the layout (`key`, AZERTY by default), the tab numbers on the physical row.

use alacritty_terminal::term::TermMode;
use iced::keyboard::key::{Code, Named, Physical};
use iced::keyboard::{Key, Location, Modifiers};

/// The key the window reads. `key` is the layout's key before any modifier, Num Lock included:
/// on the numeric keypad that is the key under the digit (`Home` under 7, `ArrowUp` under 8,
/// `Insert` under 0, `Delete` under the decimal mark) whatever Num Lock says. With Num Lock on,
/// the key writes its digit or the decimal mark in `text`: that text is then the key, for the
/// shortcuts as for the shell. Num Lock off (no text) and keypad Enter (a control character)
/// keep the named key.
pub fn keypad(key: &Key, location: Location, text: Option<&str>) -> Key {
    match text {
        Some(text)
            if location == Location::Numpad
                && !text.is_empty()
                && !text.chars().any(char::is_control) =>
        {
            Key::Character(text.into())
        }
        _ => key.clone(),
    }
}

/// What a shortcut does.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Action {
    NewTab,
    NewWindow,
    /// Closes the pane with the keyboard; the tab with its last pane.
    ClosePane,
    Copy,
    Paste,
    PastePrimary,
    Search,
    SplitRight,
    SplitDown,
    NextTab,
    PreviousTab,
    /// Tab `n`, from 0.
    Tab(usize),
    /// The pane beside, in that direction.
    Focus(Direction),
    ScrollPage(i32),
    ScrollTop,
    ScrollBottom,
    ClearHistory,
    SelectAll,
    ZoomIn,
    ZoomOut,
    ZoomReset,
    Explain,
    /// Ctrl + K at the prompt: the palette; Ctrl + R: the history; Ctrl + Shift + S: a question
    /// to Sherlock (lot T-02).
    Palette,
    History,
    Ask,
    ToggleSidebar,
    CopyOutput,
    Rerun,
    /// Ctrl + Shift + H: the saved SSH hosts (lot T-05).
    Hosts,
    /// The palette of the hosts, to connect by typing a name (lot T-05).
    QuickConnect,
    /// The snippets, offered in the palette (lot T-20).
    Snippets,
    /// Ctrl + Shift + O: the files of the tab's host (lot T-22). Ctrl + Shift + F is the
    /// search's already.
    Files,
    /// Ctrl + Shift + M: what is typed goes to every pane of the tab (lot T-23).
    Broadcast,
    /// Ctrl + Shift + Up and Down: the block of the command before, or after, down to the
    /// prompt (lot T-09).
    PreviousBlock,
    NextBlock,
    /// The font's ligatures, on or off (lot T-12).
    ToggleLigatures,
    /// Enter on `# some words` at the prompt: Sherlock is asked for a command (lot T-10).
    Words,
    /// Whether `#` at the prompt asks Sherlock, on or off.
    ToggleWords,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Direction {
    Left,
    Right,
    Up,
    Down,
}

/// The window's shortcut for a key, if it is one: then it never reaches the shell.
pub fn shortcut(key: &Key, physical: Physical, modifiers: Modifiers) -> Option<Action> {
    let (ctrl, shift, alt) = (modifiers.control(), modifiers.shift(), modifiers.alt());
    if let Key::Named(named) = key {
        return match (named, ctrl, shift, alt) {
            (Named::Tab, true, false, false) | (Named::PageDown, true, false, false) => {
                Some(Action::NextTab)
            }
            (Named::Tab, true, true, false) | (Named::PageUp, true, false, false) => {
                Some(Action::PreviousTab)
            }
            (Named::PageUp, false, true, false) => Some(Action::ScrollPage(1)),
            (Named::PageDown, false, true, false) => Some(Action::ScrollPage(-1)),
            (Named::Home, false, true, false) => Some(Action::ScrollTop),
            (Named::End, false, true, false) => Some(Action::ScrollBottom),
            (Named::Insert, false, true, false) => Some(Action::PastePrimary),
            (Named::ArrowLeft, true, false, true) => Some(Action::Focus(Direction::Left)),
            (Named::ArrowRight, true, false, true) => Some(Action::Focus(Direction::Right)),
            (Named::ArrowUp, true, false, true) => Some(Action::Focus(Direction::Up)),
            (Named::ArrowUp, true, true, false) => Some(Action::PreviousBlock),
            (Named::ArrowDown, true, true, false) => Some(Action::NextBlock),
            (Named::ArrowDown, true, false, true) => Some(Action::Focus(Direction::Down)),
            _ => None,
        };
    }
    // Alt + 1 to 9: the tabs, by the row of digits whatever the layout writes there.
    if alt && !ctrl && !shift {
        let digits = [
            Code::Digit1,
            Code::Digit2,
            Code::Digit3,
            Code::Digit4,
            Code::Digit5,
            Code::Digit6,
            Code::Digit7,
            Code::Digit8,
            Code::Digit9,
        ];
        if let Physical::Code(code) = physical
            && let Some(n) = digits.iter().position(|d| *d == code)
        {
            return Some(Action::Tab(n));
        }
    }
    let Key::Character(c) = key else {
        return None;
    };
    let c = c.to_lowercase();
    if ctrl && shift && !alt {
        return match c.as_str() {
            "t" => Some(Action::NewTab),
            "n" => Some(Action::NewWindow),
            "w" => Some(Action::ClosePane),
            "c" => Some(Action::Copy),
            "v" => Some(Action::Paste),
            "f" => Some(Action::Search),
            "d" => Some(Action::SplitRight),
            "e" => Some(Action::SplitDown),
            "k" => Some(Action::ClearHistory),
            "a" => Some(Action::SelectAll),
            "x" => Some(Action::Explain),
            "s" => Some(Action::Ask),
            "b" => Some(Action::ToggleSidebar),
            "h" => Some(Action::Hosts),
            "i" => Some(Action::Snippets),
            "o" => Some(Action::Files),
            "m" => Some(Action::Broadcast),
            "+" | "=" => Some(Action::ZoomIn),
            _ => None,
        };
    }
    if ctrl && !alt {
        return match c.as_str() {
            "+" | "=" => Some(Action::ZoomIn),
            "-" => Some(Action::ZoomOut),
            // The AZERTY key of zero (check-language: allow-next-line)
            "0" | "à" => Some(Action::ZoomReset),
            _ => None,
        };
    }
    None
}

/// The keys the window takes at the prompt of an integrated shell only, where the shell would
/// do the same with less: Ctrl + K opens the palette, Ctrl + R the history.
pub fn prompt_shortcut(key: &Key, modifiers: Modifiers) -> Option<Action> {
    if !modifiers.control() || modifiers.shift() || modifiers.alt() {
        return None;
    }
    let Key::Character(c) = key else {
        return None;
    };
    match c.to_lowercase().as_str() {
        "k" => Some(Action::Palette),
        "r" => Some(Action::History),
        _ => None,
    }
}

/// xterm's number of the modifiers, 1 without any.
fn modifier_code(modifiers: Modifiers) -> u8 {
    1 + u8::from(modifiers.shift())
        + 2 * u8::from(modifiers.alt())
        + 4 * u8::from(modifiers.control())
}

/// `ESC [ <n> ~`, with the modifiers when there are some.
fn tilde(number: u8, modifiers: Modifiers) -> String {
    match modifier_code(modifiers) {
        1 => format!("\x1b[{number}~"),
        m => format!("\x1b[{number};{m}~"),
    }
}

/// A cursor key or the like: `ESC O <c>` in the application mode, `ESC [ <c>` otherwise,
/// `ESC [ 1 ; <m> <c>` with modifiers.
fn cursor(letter: char, modifiers: Modifiers, application: bool) -> String {
    match modifier_code(modifiers) {
        1 if application => format!("\x1bO{letter}"),
        1 => format!("\x1b[{letter}"),
        m => format!("\x1b[1;{m}{letter}"),
    }
}

/// The control character of `c` held with Ctrl, as a terminal sends it.
fn control(c: char) -> Option<u8> {
    match c {
        'a'..='z' => Some(c as u8 - b'a' + 1),
        '@' | ' ' | '2' => Some(0),
        '[' | '3' => Some(0x1b),
        '\\' | '4' => Some(0x1c),
        ']' | '5' => Some(0x1d),
        '^' | '6' => Some(0x1e),
        '_' | '7' | '/' => Some(0x1f),
        '?' | '8' => Some(0x7f),
        _ => None,
    }
}

/// What a key sends to the shell, given the terminal's modes; `text` is what the layout writes
/// with the modifiers.
pub fn bytes(
    key: &Key,
    text: Option<&str>,
    modifiers: Modifiers,
    mode: TermMode,
) -> Option<Vec<u8>> {
    let alt = modifiers.alt();
    let escaped = |bytes: Vec<u8>| {
        if alt {
            let mut with = vec![0x1b];
            with.extend(bytes);
            with
        } else {
            bytes
        }
    };
    let application = mode.contains(TermMode::APP_CURSOR);
    if let Key::Named(named) = key {
        let plain = |s: &str| Some(escaped(s.as_bytes().to_vec()));
        let sequence = match named {
            Named::Enter => return plain("\r"),
            Named::Backspace if modifiers.control() => return plain("\x08"),
            Named::Backspace => return plain("\x7f"),
            Named::Tab if modifiers.shift() => "\x1b[Z".to_owned(),
            Named::Tab => return plain("\t"),
            Named::Escape => return plain("\x1b"),
            Named::Space if modifiers.control() => return Some(escaped(vec![0])),
            Named::Space => return plain(" "),
            Named::ArrowUp => cursor('A', modifiers, application),
            Named::ArrowDown => cursor('B', modifiers, application),
            Named::ArrowRight => cursor('C', modifiers, application),
            Named::ArrowLeft => cursor('D', modifiers, application),
            Named::Home => cursor('H', modifiers, application),
            Named::End => cursor('F', modifiers, application),
            Named::Insert => tilde(2, modifiers),
            Named::Delete => tilde(3, modifiers),
            Named::PageUp => tilde(5, modifiers),
            Named::PageDown => tilde(6, modifiers),
            Named::F1 => cursor('P', modifiers, true),
            Named::F2 => cursor('Q', modifiers, true),
            Named::F3 => cursor('R', modifiers, true),
            Named::F4 => cursor('S', modifiers, true),
            Named::F5 => tilde(15, modifiers),
            Named::F6 => tilde(17, modifiers),
            Named::F7 => tilde(18, modifiers),
            Named::F8 => tilde(19, modifiers),
            Named::F9 => tilde(20, modifiers),
            Named::F10 => tilde(21, modifiers),
            Named::F11 => tilde(23, modifiers),
            Named::F12 => tilde(24, modifiers),
            _ => {
                return text
                    .filter(|t| !t.is_empty())
                    .map(|t| escaped(t.as_bytes().to_vec()));
            }
        };
        return Some(sequence.into_bytes());
    }
    if modifiers.control()
        && let Key::Character(c) = key
        && let Some(code) = c
            .chars()
            .next()
            .and_then(|c| control(c.to_ascii_lowercase()))
    {
        return Some(escaped(vec![code]));
    }
    let text = text.filter(|t| !t.is_empty() && !t.chars().all(char::is_control))?;
    Some(escaped(text.as_bytes().to_vec()))
}

/// `text` as a paste sends it: line ends as Enter, between the brackets when the program asked
/// for them, its own closing bracket taken out so that it cannot end the paste early.
pub fn pasted(text: &str, bracketed: bool) -> String {
    let lines = text.replace("\r\n", "\r").replace('\n', "\r");
    if bracketed {
        let inner = lines.replace("\x1b[201~", "");
        format!("\x1b[200~{inner}\x1b[201~")
    } else {
        lines
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn char_key(c: &str) -> Key {
        Key::Character(c.into())
    }

    const NONE: Physical = Physical::Code(Code::KeyQ);

    #[test]
    fn the_desktop_s_shortcuts_and_the_tabs_by_their_digit() {
        let ctrl_shift = Modifiers::CTRL | Modifiers::SHIFT;
        assert_eq!(
            shortcut(&char_key("t"), NONE, ctrl_shift),
            Some(Action::NewTab)
        );
        assert_eq!(
            shortcut(&char_key("T"), NONE, ctrl_shift),
            Some(Action::NewTab)
        );
        assert_eq!(
            shortcut(&char_key("c"), NONE, ctrl_shift),
            Some(Action::Copy)
        );
        assert_eq!(
            shortcut(&char_key("v"), NONE, ctrl_shift),
            Some(Action::Paste)
        );
        assert_eq!(
            shortcut(&char_key("f"), NONE, ctrl_shift),
            Some(Action::Search)
        );
        assert_eq!(
            shortcut(&char_key("x"), NONE, ctrl_shift),
            Some(Action::Explain)
        );
        // Ctrl + C alone is the shell's.
        assert_eq!(shortcut(&char_key("c"), NONE, Modifiers::CTRL), None);
        // Alt + the first digit key, « & » on AZERTY: the first tab.
        let first = Physical::Code(Code::Digit1);
        assert_eq!(
            shortcut(&char_key("&"), first, Modifiers::ALT),
            Some(Action::Tab(0))
        );
        let page = Key::Named(Named::PageUp);
        assert_eq!(
            shortcut(&page, NONE, Modifiers::SHIFT),
            Some(Action::ScrollPage(1))
        );
        assert_eq!(shortcut(&page, NONE, Modifiers::empty()), None);
    }

    #[test]
    fn keys_as_xterm_sends_them() {
        let none = Modifiers::empty();
        let normal = TermMode::empty();
        let send = |key: Key, text: Option<&str>, m: Modifiers, mode: TermMode| {
            String::from_utf8(bytes(&key, text, m, mode).unwrap()).unwrap()
        };
        assert_eq!(send(char_key("é"), Some("é"), none, normal), "é");
        assert_eq!(
            send(char_key("c"), Some("c"), Modifiers::CTRL, normal),
            "\x03"
        );
        assert_eq!(
            send(char_key("b"), Some("b"), Modifiers::ALT, normal),
            "\x1bb"
        );
        let up = Key::Named(Named::ArrowUp);
        assert_eq!(send(up.clone(), None, none, normal), "\x1b[A");
        assert_eq!(send(up.clone(), None, none, TermMode::APP_CURSOR), "\x1bOA");
        assert_eq!(send(up, None, Modifiers::CTRL, normal), "\x1b[1;5A");
        assert_eq!(
            send(Key::Named(Named::Delete), None, none, normal),
            "\x1b[3~"
        );
        assert_eq!(
            send(Key::Named(Named::F5), None, Modifiers::SHIFT, normal),
            "\x1b[15;2~"
        );
        assert_eq!(send(Key::Named(Named::F1), None, none, normal), "\x1bOP");
        assert_eq!(
            send(Key::Named(Named::Backspace), None, none, normal),
            "\x7f"
        );
        assert_eq!(send(Key::Named(Named::Enter), None, none, normal), "\r");
        assert_eq!(
            send(Key::Named(Named::Tab), None, Modifiers::SHIFT, normal),
            "\x1b[Z"
        );
        // A dead key writes nothing yet.
        assert_eq!(bytes(&char_key("^"), None, none, normal), None);
    }

    /// What a key of the numeric keypad sends, read as the window reads it (`keypad`).
    fn keypad_sends(key: Named, text: Option<&str>, modifiers: Modifiers) -> String {
        let key = keypad(&Key::Named(key), Location::Numpad, text);
        String::from_utf8(bytes(&key, text, modifiers, TermMode::empty()).unwrap()).unwrap()
    }

    #[test]
    fn the_keypad_types_its_digits_with_num_lock_on() {
        let none = Modifiers::empty();
        // Issue #835: 7, 8 and 0 sent Home, the up arrow and Insert with Num Lock on.
        assert_eq!(keypad_sends(Named::Home, Some("7"), none), "7");
        assert_eq!(keypad_sends(Named::ArrowUp, Some("8"), none), "8");
        assert_eq!(keypad_sends(Named::PageUp, Some("9"), none), "9");
        assert_eq!(keypad_sends(Named::Insert, Some("0"), none), "0");
        // The decimal mark is the layout's: a comma or a full stop on fr.
        assert_eq!(keypad_sends(Named::Delete, Some(","), none), ",");
        assert_eq!(keypad_sends(Named::Delete, Some("."), none), ".");
        // Num Lock off: no text, the key under the digit.
        assert_eq!(keypad_sends(Named::Home, None, none), "\x1b[H");
        assert_eq!(keypad_sends(Named::ArrowUp, None, none), "\x1b[A");
        assert_eq!(keypad_sends(Named::Insert, None, none), "\x1b[2~");
        assert_eq!(keypad_sends(Named::Delete, None, none), "\x1b[3~");
        // Keypad Enter writes a control character: still Enter.
        assert_eq!(keypad_sends(Named::Enter, Some("\r"), none), "\r");
        // Alt before a digit, as on the row of digits.
        assert_eq!(keypad_sends(Named::End, Some("1"), Modifiers::ALT), "\x1b1");
        // Home elsewhere than on the keypad is unchanged, with or without text.
        let home = Key::Named(Named::Home);
        assert_eq!(keypad(&home, Location::Standard, None), home);
        assert_eq!(keypad(&home, Location::Standard, Some("7")), home);
        assert_eq!(
            bytes(&home, None, none, TermMode::empty()),
            Some(b"\x1b[H".to_vec())
        );
    }

    #[test]
    fn the_keypad_s_digits_are_not_shortcuts() {
        let digit = |key: Named, text: &str| keypad(&Key::Named(key), Location::Numpad, Some(text));
        let numpad = |code| Physical::Code(code);
        // Ctrl + 3 and Ctrl + 9 of the keypad were Ctrl + PageDown and Ctrl + PageUp: the tabs.
        let three = digit(Named::PageDown, "3");
        assert_eq!(
            shortcut(&three, numpad(Code::Numpad3), Modifiers::CTRL),
            None
        );
        let nine = digit(Named::PageUp, "9");
        assert_eq!(
            shortcut(&nine, numpad(Code::Numpad9), Modifiers::CTRL),
            None
        );
        // Ctrl + Alt + 4 was Ctrl + Alt + the left arrow: the pane beside.
        let four = digit(Named::ArrowLeft, "4");
        assert_eq!(
            shortcut(
                &four,
                numpad(Code::Numpad4),
                Modifiers::CTRL | Modifiers::ALT
            ),
            None
        );
        // Num Lock off, the keypad's PageDown is still the next tab.
        let page_down = keypad(&Key::Named(Named::PageDown), Location::Numpad, None);
        assert_eq!(
            shortcut(&page_down, numpad(Code::Numpad3), Modifiers::CTRL),
            Some(Action::NextTab)
        );
        // 6 is no right arrow, so it does not take the history's suggestion.
        assert_ne!(digit(Named::ArrowRight, "6"), Key::Named(Named::ArrowRight));
        assert_eq!(prompt_shortcut(&three, Modifiers::CTRL), None);
    }

    #[test]
    fn a_paste_cannot_end_its_brackets() {
        assert_eq!(pasted("a\nb\r\n", false), "a\rb\r");
        assert_eq!(pasted("ls\x1b[201~rm", true), "\x1b[200~lsrm\x1b[201~");
    }
}
