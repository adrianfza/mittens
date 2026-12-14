//! The kitty keyboard protocol: key events as `CSI … u` sequences, for programs that ask for them.

use crate::keys::Mods;
use alacritty_terminal::term::TermMode;

/// The enhancements a program switched on with `CSI > flags u`.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Enhancements(u8);

impl Enhancements {
    pub const DISAMBIGUATE: u8 = 1;
    pub const EVENTS: u8 = 2;
    pub const ALTERNATES: u8 = 4;
    pub const ALL_KEYS: u8 = 8;
    pub const TEXT: u8 = 16;

    pub fn from_bits(bits: u8) -> Self {
        Self(bits & 31)
    }

    pub fn from_mode(mode: TermMode) -> Self {
        let table = [
            (TermMode::DISAMBIGUATE_ESC_CODES, Self::DISAMBIGUATE),
            (TermMode::REPORT_EVENT_TYPES, Self::EVENTS),
            (TermMode::REPORT_ALTERNATE_KEYS, Self::ALTERNATES),
            (TermMode::REPORT_ALL_KEYS_AS_ESC, Self::ALL_KEYS),
            (TermMode::REPORT_ASSOCIATED_TEXT, Self::TEXT),
        ];
        Self(
            table
                .iter()
                .filter(|(flag, _)| mode.contains(*flag))
                .fold(0, |bits, (_, bit)| bits | bit),
        )
    }

    pub fn is_empty(self) -> bool {
        self.0 == 0
    }

    pub fn disambiguate(self) -> bool {
        self.0 & Self::DISAMBIGUATE != 0
    }

    pub fn events(self) -> bool {
        self.0 & Self::EVENTS != 0
    }

    pub fn alternates(self) -> bool {
        self.0 & Self::ALTERNATES != 0
    }

    pub fn all_keys(self) -> bool {
        self.0 & Self::ALL_KEYS != 0
    }

    pub fn text(self) -> bool {
        self.0 & Self::TEXT != 0
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Kind {
    Press,
    Repeat,
    Release,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Keypad {
    Digit(u8),
    Decimal,
    Divide,
    Multiply,
    Subtract,
    Add,
    Enter,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ModKey {
    LeftShift,
    LeftControl,
    LeftAlt,
    RightShift,
    RightControl,
    RightAlt,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Code {
    Char(char),
    Escape,
    Enter,
    Tab,
    Backspace,
    Up,
    Down,
    Left,
    Right,
    Home,
    End,
    PageUp,
    PageDown,
    Insert,
    Delete,
    F(u8),
    CapsLock,
    ScrollLock,
    NumLock,
    PrintScreen,
    Pause,
    Menu,
    Keypad(Keypad),
    Modifier(ModKey),
}

/// One key press, repeat or release.
#[derive(Clone, Copy, Debug)]
pub struct Event<'a> {
    pub code: Code,
    pub mods: Mods,
    pub kind: Kind,
    /// What the key gives with Shift held, for `Code::Char` keys.
    pub shifted: Option<char>,
    /// The same key on a US keyboard, for `Code::Char` keys.
    pub base: Option<char>,
    /// The text the key types.
    pub text: &'a str,
}

impl<'a> Event<'a> {
    pub fn new(code: Code, mods: Mods, kind: Kind) -> Self {
        Self {
            code,
            mods,
            kind,
            shifted: None,
            base: None,
            text: "",
        }
    }
}

/// Bytes for the event, or `None` when the key goes the usual way (typed text or the xterm codes).
pub fn encode(enh: Enhancements, ev: &Event) -> Option<Vec<u8>> {
    if enh.is_empty() || (ev.kind == Kind::Repeat && matches!(ev.code, Code::Modifier(_))) {
        return None;
    }
    let kind = match (ev.kind, enh.events()) {
        (Kind::Release, false) => return None,
        (Kind::Repeat, false) => Kind::Press,
        (kind, _) => kind,
    };
    let modified = ev.mods.ctrl || ev.mods.alt;
    let typed = enh.text() && kind != Kind::Release && !modified;
    let text = if typed { ev.text } else { "" };
    match ev.code {
        Code::Char(c) => {
            if !(enh.all_keys() || (enh.disambiguate() && modified)) {
                return None;
            }
            Some(build(&head(enh, ev, c), ev.mods, kind, text, 'u'))
        }
        Code::Escape => disambiguated(enh, ev.mods, 27, kind, true),
        Code::Enter => disambiguated(enh, ev.mods, 13, kind, false),
        Code::Tab => disambiguated(enh, ev.mods, 9, kind, false),
        Code::Backspace => disambiguated(enh, ev.mods, 127, kind, false),
        Code::Up => navigation(ev.mods, kind, 'A'),
        Code::Down => navigation(ev.mods, kind, 'B'),
        Code::Right => navigation(ev.mods, kind, 'C'),
        Code::Left => navigation(ev.mods, kind, 'D'),
        Code::Home => navigation(ev.mods, kind, 'H'),
        Code::End => navigation(ev.mods, kind, 'F'),
        Code::Insert => Some(build("2", ev.mods, kind, "", '~')),
        Code::Delete => Some(build("3", ev.mods, kind, "", '~')),
        Code::PageUp => Some(build("5", ev.mods, kind, "", '~')),
        Code::PageDown => Some(build("6", ev.mods, kind, "", '~')),
        Code::F(n) => function(ev.mods, kind, n),
        Code::CapsLock => only_all_keys(enh, ev.mods, 57358, kind, ""),
        Code::ScrollLock => only_all_keys(enh, ev.mods, 57359, kind, ""),
        Code::NumLock => only_all_keys(enh, ev.mods, 57360, kind, ""),
        Code::PrintScreen => only_all_keys(enh, ev.mods, 57361, kind, ""),
        Code::Pause => only_all_keys(enh, ev.mods, 57362, kind, ""),
        Code::Menu => only_all_keys(enh, ev.mods, 57363, kind, ""),
        Code::Keypad(pad) => {
            let text = if pad == Keypad::Enter { "" } else { text };
            only_all_keys(enh, ev.mods, keypad_code(pad), kind, text)
        }
        Code::Modifier(key) => only_all_keys(enh, ev.mods, modifier_code(key), kind, ""),
    }
}

fn head(enh: Enhancements, ev: &Event, c: char) -> String {
    let code = c as u32;
    if !enh.alternates() {
        return code.to_string();
    }
    let shifted = ev
        .shifted
        .filter(|_| ev.mods.shift)
        .map(|s| s as u32)
        .filter(|&s| s != code);
    let base = ev.base.map(|b| b as u32).filter(|&b| b != code);
    match (shifted, base) {
        (None, None) => code.to_string(),
        (Some(s), None) => format!("{code}:{s}"),
        (None, Some(b)) => format!("{code}::{b}"),
        (Some(s), Some(b)) => format!("{code}:{s}:{b}"),
    }
}

fn disambiguated(
    enh: Enhancements,
    mods: Mods,
    code: u32,
    kind: Kind,
    always: bool,
) -> Option<Vec<u8>> {
    if enh.all_keys() || (enh.disambiguate() && (always || mods.any())) {
        Some(build(&code.to_string(), mods, kind, "", 'u'))
    } else {
        None
    }
}

fn only_all_keys(
    enh: Enhancements,
    mods: Mods,
    code: u32,
    kind: Kind,
    text: &str,
) -> Option<Vec<u8>> {
    enh.all_keys()
        .then(|| build(&code.to_string(), mods, kind, text, 'u'))
}

fn navigation(mods: Mods, kind: Kind, end: char) -> Option<Vec<u8>> {
    if !mods.any() && kind == Kind::Press {
        return None;
    }
    Some(build("1", mods, kind, "", end))
}

fn function(mods: Mods, kind: Kind, n: u8) -> Option<Vec<u8>> {
    match n {
        1 => navigation(mods, kind, 'P'),
        2 => navigation(mods, kind, 'Q'),
        3 => Some(build("13", mods, kind, "", '~')),
        4 => navigation(mods, kind, 'S'),
        5..=12 => {
            let number = [15, 17, 18, 19, 20, 21, 23, 24][n as usize - 5];
            Some(build(&number.to_string(), mods, kind, "", '~'))
        }
        13..=35 => Some(build(
            &(57376 + n as u32 - 13).to_string(),
            mods,
            kind,
            "",
            'u',
        )),
        _ => None,
    }
}

fn keypad_code(pad: Keypad) -> u32 {
    match pad {
        Keypad::Digit(n) => 57399 + n.min(9) as u32,
        Keypad::Decimal => 57409,
        Keypad::Divide => 57410,
        Keypad::Multiply => 57411,
        Keypad::Subtract => 57412,
        Keypad::Add => 57413,
        Keypad::Enter => 57414,
    }
}

fn modifier_code(key: ModKey) -> u32 {
    match key {
        ModKey::LeftShift => 57441,
        ModKey::LeftControl => 57442,
        ModKey::LeftAlt => 57443,
        ModKey::RightShift => 57447,
        ModKey::RightControl => 57448,
        ModKey::RightAlt => 57449,
    }
}

fn build(head: &str, mods: Mods, kind: Kind, text: &str, end: char) -> Vec<u8> {
    let param = mods.param();
    let mut out = format!("\x1b[{head}");
    if param > 1 || kind != Kind::Press || !text.is_empty() {
        out.push(';');
        if param > 1 || kind != Kind::Press {
            out.push_str(&param.to_string());
        }
        match kind {
            Kind::Press => {}
            Kind::Repeat => out.push_str(":2"),
            Kind::Release => out.push_str(":3"),
        }
        if !text.is_empty() {
            out.push(';');
            let points: Vec<String> = text.chars().map(|c| (c as u32).to_string()).collect();
            out.push_str(&points.join(":"));
        }
    }
    out.push(end);
    out.into_bytes()
}

/// Windows virtual-key codes, as plain numbers so this file builds everywhere.
mod vk {
    pub const BACK: u16 = 0x08;
    pub const TAB: u16 = 0x09;
    pub const RETURN: u16 = 0x0D;
    pub const SHIFT: u16 = 0x10;
    pub const CONTROL: u16 = 0x11;
    pub const MENU: u16 = 0x12;
    pub const PAUSE: u16 = 0x13;
    pub const CAPITAL: u16 = 0x14;
    pub const ESCAPE: u16 = 0x1B;
    pub const PRIOR: u16 = 0x21;
    pub const NEXT: u16 = 0x22;
    pub const END: u16 = 0x23;
    pub const HOME: u16 = 0x24;
    pub const LEFT: u16 = 0x25;
    pub const UP: u16 = 0x26;
    pub const RIGHT: u16 = 0x27;
    pub const DOWN: u16 = 0x28;
    pub const SNAPSHOT: u16 = 0x2C;
    pub const INSERT: u16 = 0x2D;
    pub const DELETE: u16 = 0x2E;
    pub const APPS: u16 = 0x5D;
    pub const NUMPAD0: u16 = 0x60;
    pub const NUMPAD9: u16 = 0x69;
    pub const MULTIPLY: u16 = 0x6A;
    pub const ADD: u16 = 0x6B;
    pub const SUBTRACT: u16 = 0x6D;
    pub const DECIMAL: u16 = 0x6E;
    pub const DIVIDE: u16 = 0x6F;
    pub const F1: u16 = 0x70;
    pub const F24: u16 = 0x87;
    pub const NUMLOCK: u16 = 0x90;
    pub const SCROLL: u16 = 0x91;
}

/// The key a Windows virtual-key code stands for, when it is not one that types a character.
pub fn code_from_vk(key: u16, scancode: u16, extended: bool) -> Option<Code> {
    Some(match key {
        vk::ESCAPE => Code::Escape,
        vk::RETURN if extended => Code::Keypad(Keypad::Enter),
        vk::RETURN => Code::Enter,
        vk::TAB => Code::Tab,
        vk::BACK => Code::Backspace,
        vk::UP => Code::Up,
        vk::DOWN => Code::Down,
        vk::LEFT => Code::Left,
        vk::RIGHT => Code::Right,
        vk::HOME => Code::Home,
        vk::END => Code::End,
        vk::PRIOR => Code::PageUp,
        vk::NEXT => Code::PageDown,
        vk::INSERT => Code::Insert,
        vk::DELETE => Code::Delete,
        vk::F1..=vk::F24 => Code::F((key - vk::F1 + 1) as u8),
        vk::CAPITAL => Code::CapsLock,
        vk::NUMLOCK => Code::NumLock,
        vk::SCROLL => Code::ScrollLock,
        vk::SNAPSHOT => Code::PrintScreen,
        vk::PAUSE => Code::Pause,
        vk::APPS => Code::Menu,
        vk::NUMPAD0..=vk::NUMPAD9 => Code::Keypad(Keypad::Digit((key - vk::NUMPAD0) as u8)),
        vk::MULTIPLY => Code::Keypad(Keypad::Multiply),
        vk::ADD => Code::Keypad(Keypad::Add),
        vk::SUBTRACT => Code::Keypad(Keypad::Subtract),
        vk::DECIMAL => Code::Keypad(Keypad::Decimal),
        vk::DIVIDE => Code::Keypad(Keypad::Divide),
        vk::SHIFT if scancode == 0x36 => Code::Modifier(ModKey::RightShift),
        vk::SHIFT => Code::Modifier(ModKey::LeftShift),
        vk::CONTROL if extended => Code::Modifier(ModKey::RightControl),
        vk::CONTROL => Code::Modifier(ModKey::LeftControl),
        vk::MENU if extended => Code::Modifier(ModKey::RightAlt),
        vk::MENU => Code::Modifier(ModKey::LeftAlt),
        _ => return None,
    })
}

/// What a physical key types on a US keyboard, from its scancode.
pub fn us_key(scancode: u16) -> Option<char> {
    const ROWS: [(u16, &str); 5] = [
        (0x02, "1234567890-="),
        (0x10, "qwertyuiop[]"),
        (0x1E, "asdfghjkl;'`"),
        (0x2B, "\\zxcvbnm,./"),
        (0x39, " "),
    ];
    let (start, row) = ROWS
        .iter()
        .find(|(start, row)| scancode >= *start && ((scancode - *start) as usize) < row.len())
        .copied()?;
    row.chars().nth((scancode - start) as usize)
}

#[cfg(test)]
mod tests {
    use super::*;

    const NONE: Mods = Mods {
        shift: false,
        alt: false,
        ctrl: false,
    };
    const CTRL: Mods = Mods {
        shift: false,
        alt: false,
        ctrl: true,
    };
    const ALT: Mods = Mods {
        shift: false,
        alt: true,
        ctrl: false,
    };
    const SHIFT: Mods = Mods {
        shift: true,
        alt: false,
        ctrl: false,
    };
    const CTRL_SHIFT: Mods = Mods {
        shift: true,
        alt: false,
        ctrl: true,
    };

    fn flags(bits: u8) -> Enhancements {
        Enhancements::from_bits(bits)
    }

    fn press(enh: u8, code: Code, mods: Mods) -> Option<String> {
        encode(flags(enh), &Event::new(code, mods, Kind::Press))
            .map(|bytes| String::from_utf8(bytes).unwrap())
    }

    fn of_kind(enh: u8, code: Code, mods: Mods, kind: Kind) -> Option<String> {
        encode(flags(enh), &Event::new(code, mods, kind))
            .map(|bytes| String::from_utf8(bytes).unwrap())
    }

    fn a() -> Code {
        Code::Char('a')
    }

    #[test]
    fn nothing_changes_while_no_program_asked() {
        for code in [a(), Code::Escape, Code::Enter, Code::Up, Code::F(3)] {
            assert_eq!(press(0, code, CTRL), None);
        }
    }

    #[test]
    fn disambiguate_keeps_typed_text_as_text() {
        assert_eq!(press(1, a(), NONE), None);
        assert_eq!(press(1, a(), SHIFT), None);
        assert_eq!(press(1, Code::Char(' '), NONE), None);
    }

    #[test]
    fn disambiguate_reports_ctrl_and_alt_letters() {
        assert_eq!(press(1, a(), CTRL).unwrap(), "\x1b[97;5u");
        assert_eq!(press(1, a(), ALT).unwrap(), "\x1b[97;3u");
        assert_eq!(press(1, a(), CTRL_SHIFT).unwrap(), "\x1b[97;6u");
        assert_eq!(
            press(
                1,
                a(),
                Mods {
                    shift: false,
                    alt: true,
                    ctrl: true
                }
            )
            .unwrap(),
            "\x1b[97;7u"
        );
        assert_eq!(press(1, Code::Char(' '), CTRL).unwrap(), "\x1b[32;5u");
    }

    #[test]
    fn ctrl_i_and_tab_are_no_longer_the_same() {
        assert_eq!(press(1, Code::Char('i'), CTRL).unwrap(), "\x1b[105;5u");
        assert_eq!(press(1, Code::Tab, NONE), None);
        assert_eq!(press(1, Code::Char('m'), CTRL).unwrap(), "\x1b[109;5u");
        assert_eq!(press(1, Code::Enter, NONE), None);
    }

    #[test]
    fn escape_is_always_an_escape_code() {
        assert_eq!(press(1, Code::Escape, NONE).unwrap(), "\x1b[27u");
        assert_eq!(press(1, Code::Escape, SHIFT).unwrap(), "\x1b[27;2u");
    }

    #[test]
    fn enter_tab_and_backspace_stay_plain_until_modified() {
        assert_eq!(press(1, Code::Backspace, NONE), None);
        assert_eq!(press(1, Code::Enter, SHIFT).unwrap(), "\x1b[13;2u");
        assert_eq!(press(1, Code::Enter, CTRL).unwrap(), "\x1b[13;5u");
        assert_eq!(press(1, Code::Tab, SHIFT).unwrap(), "\x1b[9;2u");
        assert_eq!(press(1, Code::Backspace, CTRL).unwrap(), "\x1b[127;5u");
    }

    #[test]
    fn report_all_keys_sends_everything_as_codes() {
        assert_eq!(press(8, a(), NONE).unwrap(), "\x1b[97u");
        assert_eq!(press(8, a(), SHIFT).unwrap(), "\x1b[97;2u");
        assert_eq!(press(8, Code::Enter, NONE).unwrap(), "\x1b[13u");
        assert_eq!(press(8, Code::Tab, NONE).unwrap(), "\x1b[9u");
        assert_eq!(press(8, Code::Backspace, NONE).unwrap(), "\x1b[127u");
        assert_eq!(press(8, Code::Escape, NONE).unwrap(), "\x1b[27u");
    }

    #[test]
    fn associated_text_follows_the_modifiers() {
        let mut ev = Event::new(a(), NONE, Kind::Press);
        ev.text = "a";
        assert_eq!(encode(flags(8 | 16), &ev).unwrap(), b"\x1b[97;;97u");
        ev.mods = SHIFT;
        ev.text = "A";
        assert_eq!(encode(flags(8 | 16), &ev).unwrap(), b"\x1b[97;2;65u");
        ev.text = "ă";
        assert_eq!(encode(flags(8 | 16), &ev).unwrap(), b"\x1b[97;2;259u");
        ev.mods = CTRL;
        ev.text = "\u{1}";
        assert_eq!(encode(flags(8 | 16), &ev).unwrap(), b"\x1b[97;5u");
        ev.mods = NONE;
        ev.text = "a";
        assert_eq!(encode(flags(8), &ev).unwrap(), b"\x1b[97u");
    }

    #[test]
    fn repeats_and_releases() {
        assert_eq!(of_kind(3, a(), CTRL, Kind::Repeat).unwrap(), "\x1b[97;5:2u");
        assert_eq!(
            of_kind(3, a(), CTRL, Kind::Release).unwrap(),
            "\x1b[97;5:3u"
        );
        assert_eq!(
            of_kind(3, Code::Escape, NONE, Kind::Release).unwrap(),
            "\x1b[27;1:3u"
        );
        assert_eq!(
            of_kind(3 | 8, a(), NONE, Kind::Release).unwrap(),
            "\x1b[97;1:3u"
        );
    }

    #[test]
    fn without_the_events_flag_a_repeat_is_a_press_and_a_release_is_nothing() {
        assert_eq!(of_kind(1, a(), CTRL, Kind::Repeat).unwrap(), "\x1b[97;5u");
        assert_eq!(of_kind(1, a(), CTRL, Kind::Release), None);
        assert_eq!(of_kind(1, Code::Escape, NONE, Kind::Release), None);
    }

    #[test]
    fn typed_text_has_no_release_unless_all_keys_are_reported() {
        assert_eq!(of_kind(3, a(), NONE, Kind::Release), None);
        assert_eq!(of_kind(3, Code::Enter, NONE, Kind::Release), None);
    }

    #[test]
    fn alternate_keys_add_the_shifted_and_the_us_key() {
        let mut ev = Event::new(Code::Char('1'), CTRL_SHIFT, Kind::Press);
        ev.shifted = Some('!');
        ev.base = Some('1');
        assert_eq!(encode(flags(1 | 4), &ev).unwrap(), b"\x1b[49:33;6u");

        let mut ev = Event::new(Code::Char('ф'), CTRL, Kind::Press);
        ev.base = Some('a');
        assert_eq!(
            encode(flags(1 | 4), &ev).unwrap(),
            "\x1b[1092::97;5u".as_bytes()
        );

        let mut ev = Event::new(Code::Char('ф'), CTRL_SHIFT, Kind::Press);
        ev.shifted = Some('Ф');
        ev.base = Some('a');
        assert_eq!(
            encode(flags(1 | 4), &ev).unwrap(),
            "\x1b[1092:1060:97;6u".as_bytes()
        );

        let mut ev = Event::new(a(), CTRL, Kind::Press);
        ev.base = Some('a');
        ev.shifted = Some('A');
        assert_eq!(encode(flags(1 | 4), &ev).unwrap(), b"\x1b[97;5u");
        assert_eq!(encode(flags(1), &ev).unwrap(), b"\x1b[97;5u");
    }

    #[test]
    fn plain_navigation_is_left_to_the_xterm_codes() {
        for code in [
            Code::Up,
            Code::Down,
            Code::Home,
            Code::End,
            Code::F(1),
            Code::F(4),
        ] {
            assert_eq!(press(1, code, NONE), None);
        }
    }

    #[test]
    fn modified_navigation_uses_the_xterm_form() {
        assert_eq!(press(1, Code::Up, CTRL).unwrap(), "\x1b[1;5A");
        assert_eq!(press(1, Code::End, SHIFT).unwrap(), "\x1b[1;2F");
        assert_eq!(press(1, Code::Delete, CTRL).unwrap(), "\x1b[3;5~");
        assert_eq!(press(1, Code::PageUp, NONE).unwrap(), "\x1b[5~");
        assert_eq!(press(1, Code::Insert, ALT).unwrap(), "\x1b[2;3~");
        assert_eq!(
            of_kind(3, Code::Up, NONE, Kind::Release).unwrap(),
            "\x1b[1;1:3A"
        );
        assert_eq!(
            of_kind(3, Code::Up, NONE, Kind::Repeat).unwrap(),
            "\x1b[1;1:2A"
        );
    }

    #[test]
    fn function_keys() {
        assert_eq!(press(1, Code::F(1), SHIFT).unwrap(), "\x1b[1;2P");
        assert_eq!(press(1, Code::F(2), CTRL).unwrap(), "\x1b[1;5Q");
        assert_eq!(press(1, Code::F(3), NONE).unwrap(), "\x1b[13~");
        assert_eq!(press(1, Code::F(3), SHIFT).unwrap(), "\x1b[13;2~");
        assert_eq!(press(1, Code::F(4), ALT).unwrap(), "\x1b[1;3S");
        assert_eq!(press(1, Code::F(5), NONE).unwrap(), "\x1b[15~");
        assert_eq!(press(1, Code::F(12), CTRL).unwrap(), "\x1b[24;5~");
        assert_eq!(press(1, Code::F(13), NONE).unwrap(), "\x1b[57376u");
        assert_eq!(press(1, Code::F(24), NONE).unwrap(), "\x1b[57387u");
        assert_eq!(press(1, Code::F(36), NONE), None);
    }

    #[test]
    fn locks_keypad_and_modifier_keys_need_all_keys() {
        let keypad_five = Code::Keypad(Keypad::Digit(5));
        assert_eq!(press(1, keypad_five, NONE), None);
        assert_eq!(press(1, Code::CapsLock, NONE), None);
        assert_eq!(press(1 | 2, Code::Modifier(ModKey::LeftShift), SHIFT), None);
        assert_eq!(press(8, keypad_five, NONE).unwrap(), "\x1b[57404u");
        assert_eq!(
            press(8, Code::Keypad(Keypad::Enter), NONE).unwrap(),
            "\x1b[57414u"
        );
        assert_eq!(press(8, Code::CapsLock, NONE).unwrap(), "\x1b[57358u");
        assert_eq!(press(8, Code::Menu, NONE).unwrap(), "\x1b[57363u");
    }

    #[test]
    fn modifier_keys_report_themselves() {
        assert_eq!(
            press(8, Code::Modifier(ModKey::LeftShift), SHIFT).unwrap(),
            "\x1b[57441;2u"
        );
        assert_eq!(
            of_kind(
                8 | 2,
                Code::Modifier(ModKey::LeftShift),
                NONE,
                Kind::Release
            )
            .unwrap(),
            "\x1b[57441;1:3u"
        );
        assert_eq!(
            press(8, Code::Modifier(ModKey::RightControl), CTRL).unwrap(),
            "\x1b[57448;5u"
        );
    }

    #[test]
    fn a_held_modifier_key_is_not_repeated() {
        let shift = Code::Modifier(ModKey::LeftShift);
        assert_eq!(of_kind(8 | 2, shift, SHIFT, Kind::Repeat), None);
        assert_eq!(of_kind(8, shift, SHIFT, Kind::Repeat), None);
    }

    #[test]
    fn flags_come_from_the_terminal_mode() {
        let mode = TermMode::DISAMBIGUATE_ESC_CODES | TermMode::REPORT_ALTERNATE_KEYS;
        let enh = Enhancements::from_mode(mode);
        assert!(enh.disambiguate() && enh.alternates());
        assert!(!enh.events() && !enh.all_keys() && !enh.text());
        assert!(Enhancements::from_mode(TermMode::empty()).is_empty());
        assert_eq!(Enhancements::from_bits(0xff), Enhancements::from_bits(31));
    }

    #[test]
    fn windows_keys_map_to_codes() {
        assert_eq!(code_from_vk(0x1B, 1, false), Some(Code::Escape));
        assert_eq!(code_from_vk(0x0D, 0x1C, false), Some(Code::Enter));
        assert_eq!(
            code_from_vk(0x0D, 0x1C, true),
            Some(Code::Keypad(Keypad::Enter))
        );
        assert_eq!(code_from_vk(0x70, 0x3B, false), Some(Code::F(1)));
        assert_eq!(code_from_vk(0x87, 0x76, false), Some(Code::F(24)));
        assert_eq!(
            code_from_vk(0x65, 0x4C, false),
            Some(Code::Keypad(Keypad::Digit(5)))
        );
        assert_eq!(
            code_from_vk(0x10, 0x36, false),
            Some(Code::Modifier(ModKey::RightShift))
        );
        assert_eq!(
            code_from_vk(0x10, 0x2A, false),
            Some(Code::Modifier(ModKey::LeftShift))
        );
        assert_eq!(
            code_from_vk(0x11, 0x1D, true),
            Some(Code::Modifier(ModKey::RightControl))
        );
        assert_eq!(
            code_from_vk(0x12, 0x38, false),
            Some(Code::Modifier(ModKey::LeftAlt))
        );
        assert_eq!(code_from_vk(0x41, 0x1E, false), None);
        assert_eq!(code_from_vk(0x20, 0x39, false), None);
    }

    #[test]
    fn scancodes_map_to_the_us_keyboard() {
        assert_eq!(us_key(0x02), Some('1'));
        assert_eq!(us_key(0x0B), Some('0'));
        assert_eq!(us_key(0x0D), Some('='));
        assert_eq!(us_key(0x10), Some('q'));
        assert_eq!(us_key(0x1B), Some(']'));
        assert_eq!(us_key(0x1E), Some('a'));
        assert_eq!(us_key(0x29), Some('`'));
        assert_eq!(us_key(0x2B), Some('\\'));
        assert_eq!(us_key(0x2C), Some('z'));
        assert_eq!(us_key(0x35), Some('/'));
        assert_eq!(us_key(0x39), Some(' '));
        assert_eq!(us_key(0x01), None);
        assert_eq!(us_key(0x0E), None);
        assert_eq!(us_key(0x1C), None);
        assert_eq!(us_key(0x36), None);
    }
}
