//! The kitty keyboard protocol (lot T-13), « progressive enhancement »: a program that asks
//! for it (`CSI > flags u`, Neovim, Helix, Kakoune, fish 4) gets its keys without the
//! ambiguities of the legacy bytes: Esc apart from Alt, Ctrl+I apart from Tab, Shift+Enter,
//! Ctrl+Enter, the releases. The stack of flags, its query (`CSI ? u`) and its pop live in
//! alacritty's terminal (`kitty_keyboard`); this module encodes the keys as the flags ask:
//!
//! - 1, disambiguate: Esc, and the keys held with Ctrl, Alt or Super, as `CSI code ; mods u`;
//!   Enter, Tab and Backspace too when a modifier is held; text alone stays text;
//! - 2, event types: the repeats (`:2`) and the releases (`:3`) of what is encoded;
//! - 4, alternate keys: the shifted key after the code (`CSI 97:65 ; 2 u`);
//! - 8, all keys as escape codes: every key, text and modifiers included;
//! - 16, associated text: with 8, the text a key writes, as its code points.
//!
//! The cursor and function keys keep their legacy letters and numbers (`CSI 1 ; 5 A`,
//! `CSI 15 ~`), as kitty sends them. See <https://sw.kovidgoyal.net/kitty/keyboard-protocol/>.

use alacritty_terminal::term::TermMode;
use iced::keyboard::key::Named;
use iced::keyboard::{Key, Location, Modifiers};

/// What happened to the key.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Press {
    Down,
    Repeat,
    Up,
}

/// A key event, as the window got it.
#[derive(Debug, Clone, Copy)]
pub struct KeyEvent<'a> {
    /// The key without modifiers.
    pub key: &'a Key,
    /// The key with Shift and the layout's other levels.
    pub shifted: &'a Key,
    pub location: Location,
    pub modifiers: Modifiers,
    pub text: Option<&'a str>,
    pub press: Press,
}

/// Whether the program asked for any of the protocol.
pub fn active(mode: TermMode) -> bool {
    mode.intersects(TermMode::KITTY_KEYBOARD_PROTOCOL)
}

/// How a key is numbered and ended: `CSI number … terminator`.
fn numbered(key: &Key, location: Location) -> Option<(u32, char)> {
    let Key::Named(named) = key else {
        let Key::Character(c) = key else {
            return None;
        };
        let mut chars = c.chars();
        let first = chars.next()?;
        // A key that writes more than one character has no code of its own.
        if chars.next().is_some() {
            return None;
        }
        return Some((first.to_lowercase().next().unwrap_or(first) as u32, 'u'));
    };
    let right = location == Location::Right;
    Some(match named {
        Named::Escape => (27, 'u'),
        Named::Enter => (13, 'u'),
        Named::Tab => (9, 'u'),
        Named::Backspace => (127, 'u'),
        Named::Space => (32, 'u'),
        Named::Insert => (2, '~'),
        Named::Delete => (3, '~'),
        Named::ArrowLeft => (1, 'D'),
        Named::ArrowRight => (1, 'C'),
        Named::ArrowUp => (1, 'A'),
        Named::ArrowDown => (1, 'B'),
        Named::PageUp => (5, '~'),
        Named::PageDown => (6, '~'),
        Named::Home => (1, 'H'),
        Named::End => (1, 'F'),
        Named::CapsLock => (57358, 'u'),
        Named::ScrollLock => (57359, 'u'),
        Named::NumLock => (57360, 'u'),
        Named::PrintScreen => (57361, 'u'),
        Named::Pause => (57362, 'u'),
        Named::ContextMenu => (57363, 'u'),
        Named::F1 => (1, 'P'),
        Named::F2 => (1, 'Q'),
        Named::F3 => (13, '~'),
        Named::F4 => (1, 'S'),
        Named::F5 => (15, '~'),
        Named::F6 => (17, '~'),
        Named::F7 => (18, '~'),
        Named::F8 => (19, '~'),
        Named::F9 => (20, '~'),
        Named::F10 => (21, '~'),
        Named::F11 => (23, '~'),
        Named::F12 => (24, '~'),
        Named::Shift if right => (57447, 'u'),
        Named::Shift => (57441, 'u'),
        Named::Control if right => (57448, 'u'),
        Named::Control => (57442, 'u'),
        Named::Alt if right => (57449, 'u'),
        Named::Alt => (57443, 'u'),
        Named::Super | Named::Meta if right => (57450, 'u'),
        Named::Super | Named::Meta => (57444, 'u'),
        _ => return None,
    })
}

fn is_modifier(key: &Key) -> bool {
    matches!(
        key,
        Key::Named(Named::Shift | Named::Control | Named::Alt | Named::Super | Named::Meta)
    )
}

/// The protocol's number of the modifiers, 1 without any.
fn modifiers_code(modifiers: Modifiers) -> u32 {
    1 + u32::from(modifiers.shift())
        + 2 * u32::from(modifiers.alt())
        + 4 * u32::from(modifiers.control())
        + 8 * u32::from(modifiers.logo())
}

/// What `event` sends under the flags of `mode`. `None`: the legacy bytes (for a press), or
/// nothing (for a release the program did not ask for).
pub fn encode(event: &KeyEvent<'_>, mode: TermMode) -> Option<Vec<u8>> {
    let all = mode.contains(TermMode::REPORT_ALL_KEYS_AS_ESC);
    let events = mode.contains(TermMode::REPORT_EVENT_TYPES);
    if event.press == Press::Up && !events {
        return None;
    }
    let (number, terminator) = numbered(event.key, event.location)?;
    let m = event.modifiers;
    let held = m.control() || m.alt() || m.logo();
    let escaped = all
        || match event.key {
            Key::Named(Named::Escape) => true,
            Key::Named(Named::Enter | Named::Tab | Named::Backspace) => held || m.shift(),
            // Text keys: only when a modifier changes what they mean.
            Key::Character(_) | Key::Named(Named::Space) => held,
            // The modifiers alone are told with « all keys » only.
            key if is_modifier(key) => false,
            // The cursor and function keys: always in the protocol's form.
            _ => true,
        };
    if !escaped {
        return None;
    }
    let mut out = format!("\x1b[{number}");
    if mode.contains(TermMode::REPORT_ALTERNATE_KEYS)
        && m.shift()
        && let Key::Character(shifted) = event.shifted
        && let Some(shifted) = shifted.chars().next()
        && shifted as u32 != number
    {
        out.push_str(&format!(":{}", shifted as u32));
    }
    let code = modifiers_code(m);
    let kind = match event.press {
        Press::Down => None,
        Press::Repeat => Some(2),
        Press::Up => Some(3),
    }
    .filter(|_| events);
    let text: Vec<String> = event
        .text
        .filter(|_| all && mode.contains(TermMode::REPORT_ASSOCIATED_TEXT))
        .filter(|_| event.press != Press::Up)
        .map(|t| {
            t.chars()
                .filter(|c| !c.is_control())
                .map(|c| (c as u32).to_string())
                .collect()
        })
        .unwrap_or_default();
    if code != 1 || kind.is_some() || !text.is_empty() {
        out.push(';');
        if code != 1 || kind.is_some() {
            out.push_str(&code.to_string());
        }
        if let Some(kind) = kind {
            out.push_str(&format!(":{kind}"));
        }
        if !text.is_empty() {
            out.push(';');
            out.push_str(&text.join(":"));
        }
    }
    // `CSI 1 A` is said `CSI A` without anything else.
    if number == 1 && terminator != 'u' && out == "\x1b[1" {
        out.truncate(2);
    }
    out.push(terminator);
    Some(out.into_bytes())
}

#[cfg(test)]
mod tests {
    use super::*;

    const DISAMBIGUATE: TermMode = TermMode::DISAMBIGUATE_ESC_CODES;

    fn key(
        key: &Key,
        shifted: &Key,
        modifiers: Modifiers,
        text: Option<&str>,
        press: Press,
        mode: TermMode,
    ) -> Option<String> {
        let event = KeyEvent {
            key,
            shifted,
            location: Location::Standard,
            modifiers,
            text,
            press,
        };
        encode(&event, mode).map(|b| String::from_utf8(b).unwrap())
    }

    fn c(s: &str) -> Key {
        Key::Character(s.into())
    }

    #[test]
    fn a_program_pushes_its_flags_and_pops_them() {
        let pane = crate::pane::Pane::detached(
            1,
            crate::pane::GridSize {
                columns: 20,
                lines: 4,
            },
            crate::grid::cell_size(14.0),
        );
        assert!(!active(pane.mode()));
        // Neovim's request: disambiguate, then the alternates.
        pane.feed(b"\x1b[>1u");
        assert!(pane.mode().contains(DISAMBIGUATE));
        pane.feed(b"\x1b[>5u");
        assert!(pane.mode().contains(TermMode::REPORT_ALTERNATE_KEYS));
        pane.feed(b"\x1b[<u");
        assert!(active(pane.mode()) && !pane.mode().contains(TermMode::REPORT_ALTERNATE_KEYS));
        pane.feed(b"\x1b[<u");
        assert!(!active(pane.mode()));
    }

    #[test]
    fn disambiguate_keeps_text_and_tells_esc_and_the_held_keys() {
        let none = Modifiers::empty();
        let a = c("a");
        assert_eq!(
            key(&a, &a, none, Some("a"), Press::Down, DISAMBIGUATE),
            None
        );
        assert_eq!(
            key(
                &a,
                &c("A"),
                Modifiers::SHIFT,
                Some("A"),
                Press::Down,
                DISAMBIGUATE
            ),
            None
        );
        assert_eq!(
            key(&a, &a, Modifiers::CTRL, None, Press::Down, DISAMBIGUATE).as_deref(),
            Some("\x1b[97;5u")
        );
        assert_eq!(
            key(&a, &a, Modifiers::ALT, Some("a"), Press::Down, DISAMBIGUATE).as_deref(),
            Some("\x1b[97;3u")
        );
        let esc = Key::Named(Named::Escape);
        assert_eq!(
            key(&esc, &esc, none, None, Press::Down, DISAMBIGUATE).as_deref(),
            Some("\x1b[27u")
        );
        let enter = Key::Named(Named::Enter);
        assert_eq!(
            key(&enter, &enter, none, Some("\r"), Press::Down, DISAMBIGUATE),
            None
        );
        assert_eq!(
            key(
                &enter,
                &enter,
                Modifiers::SHIFT,
                Some("\r"),
                Press::Down,
                DISAMBIGUATE
            )
            .as_deref(),
            Some("\x1b[13;2u")
        );
        assert_eq!(
            key(
                &enter,
                &enter,
                Modifiers::CTRL,
                None,
                Press::Down,
                DISAMBIGUATE
            )
            .as_deref(),
            Some("\x1b[13;5u")
        );
        let up = Key::Named(Named::ArrowUp);
        assert_eq!(
            key(&up, &up, none, None, Press::Down, DISAMBIGUATE).as_deref(),
            Some("\x1b[A")
        );
        assert_eq!(
            key(&up, &up, Modifiers::CTRL, None, Press::Down, DISAMBIGUATE).as_deref(),
            Some("\x1b[1;5A")
        );
        let f5 = Key::Named(Named::F5);
        assert_eq!(
            key(&f5, &f5, none, None, Press::Down, DISAMBIGUATE).as_deref(),
            Some("\x1b[15~")
        );
        // A release the program did not ask for: nothing.
        assert_eq!(key(&esc, &esc, none, None, Press::Up, DISAMBIGUATE), None);
        let shift = Key::Named(Named::Shift);
        assert_eq!(
            key(
                &shift,
                &shift,
                Modifiers::SHIFT,
                None,
                Press::Down,
                DISAMBIGUATE
            ),
            None
        );
    }

    #[test]
    fn the_other_flags_add_events_alternates_every_key_and_its_text() {
        let none = Modifiers::empty();
        let events = DISAMBIGUATE | TermMode::REPORT_EVENT_TYPES;
        let a = c("a");
        assert_eq!(
            key(&a, &a, Modifiers::CTRL, None, Press::Up, events).as_deref(),
            Some("\x1b[97;5:3u")
        );
        assert_eq!(
            key(&a, &a, Modifiers::CTRL, None, Press::Repeat, events).as_deref(),
            Some("\x1b[97;5:2u")
        );
        let up = Key::Named(Named::ArrowUp);
        assert_eq!(
            key(&up, &up, none, None, Press::Up, events).as_deref(),
            Some("\x1b[1;1:3A")
        );
        let alternates = DISAMBIGUATE | TermMode::REPORT_ALTERNATE_KEYS;
        assert_eq!(
            key(
                &a,
                &c("A"),
                Modifiers::SHIFT | Modifiers::CTRL,
                None,
                Press::Down,
                alternates
            )
            .as_deref(),
            Some("\x1b[97:65;6u")
        );
        let all = DISAMBIGUATE | TermMode::REPORT_ALL_KEYS_AS_ESC;
        assert_eq!(
            key(&a, &a, none, Some("a"), Press::Down, all).as_deref(),
            Some("\x1b[97u")
        );
        let enter = Key::Named(Named::Enter);
        assert_eq!(
            key(&enter, &enter, none, Some("\r"), Press::Down, all).as_deref(),
            Some("\x1b[13u")
        );
        let shift = Key::Named(Named::Shift);
        assert_eq!(
            key(&shift, &shift, Modifiers::SHIFT, None, Press::Down, all).as_deref(),
            Some("\x1b[57441;2u")
        );
        let text = all | TermMode::REPORT_ASSOCIATED_TEXT;
        assert_eq!(
            key(&a, &c("A"), Modifiers::SHIFT, Some("A"), Press::Down, text).as_deref(),
            Some("\x1b[97;2;65u")
        );
        assert_eq!(
            key(&c("é"), &c("é"), none, Some("é"), Press::Down, text).as_deref(),
            Some("\x1b[233;;233u")
        );
    }
}
