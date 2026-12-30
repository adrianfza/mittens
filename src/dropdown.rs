//! The drop-down window: the key that calls it, where it goes and how it slides.

use crate::keymap::{KeyId, parse_combo};
use crate::layout::Rect;

/// A key combination that works in every program.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Hotkey {
    pub ctrl: bool,
    pub alt: bool,
    pub shift: bool,
    pub win: bool,
    pub key: KeyId,
}

const MOD_ALT: u32 = 0x0001;
const MOD_CONTROL: u32 = 0x0002;
const MOD_SHIFT: u32 = 0x0004;
const MOD_WIN: u32 = 0x0008;
const MOD_NOREPEAT: u32 = 0x4000;

impl Hotkey {
    /// The `MOD_` bits `RegisterHotKey` takes.
    pub fn modifiers(self) -> u32 {
        [
            (self.alt, MOD_ALT),
            (self.ctrl, MOD_CONTROL),
            (self.shift, MOD_SHIFT),
            (self.win, MOD_WIN),
        ]
        .into_iter()
        .filter(|(held, _)| *held)
        .fold(MOD_NOREPEAT, |bits, (_, bit)| bits | bit)
    }
}

/// The Windows virtual-key code of a key, on a US keyboard for punctuation.
pub fn virtual_key(key: KeyId) -> u32 {
    match key {
        KeyId::Char(c) => match c {
            ';' => 0xBA,
            '=' => 0xBB,
            ',' => 0xBC,
            '-' => 0xBD,
            '.' => 0xBE,
            '/' => 0xBF,
            '`' => 0xC0,
            '[' => 0xDB,
            '\\' => 0xDC,
            ']' => 0xDD,
            '\'' => 0xDE,
            c => u32::from(c.to_ascii_uppercase()),
        },
        KeyId::Backspace => 0x08,
        KeyId::Tab => 0x09,
        KeyId::Enter => 0x0D,
        KeyId::Escape => 0x1B,
        KeyId::Space => 0x20,
        KeyId::PageUp => 0x21,
        KeyId::PageDown => 0x22,
        KeyId::End => 0x23,
        KeyId::Home => 0x24,
        KeyId::Left => 0x25,
        KeyId::Up => 0x26,
        KeyId::Right => 0x27,
        KeyId::Down => 0x28,
        KeyId::Insert => 0x2D,
        KeyId::Delete => 0x2E,
        KeyId::Num0 => 0x60,
        KeyId::Add => 0x6B,
        KeyId::Subtract => 0x6D,
        KeyId::F(n) => 0x6F + u32::from(n),
    }
}

/// Parses "win+`", "ctrl+alt+space", "f9"...
pub fn parse_hotkey(text: &str) -> Result<Hotkey, String> {
    let mut win = false;
    let rest: Vec<&str> = text
        .split('+')
        .filter(|part| {
            let is_win = matches!(part.trim().to_ascii_lowercase().as_str(), "win" | "super");
            win |= is_win;
            !is_win
        })
        .collect();
    let rest = rest.join("+");
    if win && rest.trim().is_empty() {
        return Err(format!("\"{text}\": no key, only modifiers"));
    }
    let combo = parse_combo(&rest)
        .map_err(|e| e.replace(&format!("\"{rest}\""), &format!("\"{text}\"")))?;
    let hotkey = Hotkey {
        ctrl: combo.ctrl,
        alt: combo.alt,
        shift: combo.shift,
        win,
        key: combo.key,
    };
    let held = hotkey.ctrl || hotkey.alt || hotkey.win;
    if !held && !matches!(hotkey.key, KeyId::F(_)) {
        return Err(format!(
            "\"{text}\": a key that works in every program needs ctrl, alt or win (or an F key)"
        ));
    }
    if !held && !hotkey.shift && hotkey.key == KeyId::F(12) {
        return Err(format!("\"{text}\": Windows keeps F12 for debuggers"));
    }
    Ok(hotkey)
}

/// The window on a screen whose free area is `area`: the full width, at the top, `percent` of its
/// height.
pub fn place(area: Rect, percent: u32) -> Rect {
    let height = (i64::from(area.h) * i64::from(percent.min(100)) / 100) as i32;
    Rect::new(area.x, area.y, area.w, height.max(1))
}

/// How many pixels of a window `height` tall are still above the screen, `elapsed` milliseconds
/// into a slide that takes `duration`.
pub fn above(height: i32, elapsed: u32, duration: u32, showing: bool) -> i32 {
    let t = if elapsed >= duration {
        1.0
    } else {
        elapsed as f32 / duration as f32
    };
    let shown = if showing {
        1.0 - (1.0 - t).powi(3)
    } else {
        1.0 - t.powi(3)
    };
    height - (height as f32 * shown).round() as i32
}

/// What a press of the hotkey does.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Step {
    Show,
    Focus,
    Hide,
}

/// A window you can see but are not typing in comes to the front before it hides.
pub fn step(visible: bool, focused: bool) -> Step {
    match (visible, focused) {
        (false, _) => Step::Show,
        (true, false) => Step::Focus,
        (true, true) => Step::Hide,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn key(text: &str) -> Hotkey {
        parse_hotkey(text).unwrap()
    }

    #[test]
    fn hotkeys_are_read() {
        let k = key("win+`");
        assert!(k.win && !k.ctrl && !k.alt && !k.shift);
        assert_eq!(k.key, KeyId::Char('`'));
        assert_eq!(key(" Super + Backtick "), k);
        let k = key("ctrl+alt+space");
        assert!(k.ctrl && k.alt && !k.win);
        assert_eq!(key("f9").key, KeyId::F(9));
        assert_eq!(key("shift+f12").key, KeyId::F(12));
        assert_eq!(key("ctrl+f12").key, KeyId::F(12));
    }

    #[test]
    fn a_hotkey_may_not_take_a_typing_key_away_from_every_program() {
        for text in ["a", "shift+a", "`", "space", "enter", "shift+tab"] {
            let e = parse_hotkey(text).unwrap_err();
            assert!(e.contains("needs ctrl, alt or win"), "{text}: {e}");
        }
        assert!(parse_hotkey("f12").unwrap_err().contains("debuggers"));
    }

    #[test]
    fn a_wrong_hotkey_is_named_as_it_was_written() {
        let e = parse_hotkey("win+banana").unwrap_err();
        assert!(e.contains("\"win+banana\"") && e.contains("banana"), "{e}");
        for text in ["", "win", "ctrl+alt", "win+a+b", "win++"] {
            assert!(parse_hotkey(text).is_err(), "{text:?}");
        }
    }

    #[test]
    fn windows_numbers() {
        assert_eq!(key("win+`").modifiers(), 0x4008);
        assert_eq!(key("ctrl+alt+shift+a").modifiers(), 0x4007);
        assert_eq!(virtual_key(KeyId::Char('a')), 0x41);
        assert_eq!(virtual_key(KeyId::Char('7')), 0x37);
        assert_eq!(virtual_key(KeyId::Char('`')), 0xC0);
        assert_eq!(virtual_key(KeyId::F(1)), 0x70);
        assert_eq!(virtual_key(KeyId::F(24)), 0x87);
    }

    #[test]
    fn the_window_spans_the_top_of_the_free_area() {
        let area = Rect::new(-1920, 40, 1920, 1040);
        assert_eq!(place(area, 50), Rect::new(-1920, 40, 1920, 520));
        assert_eq!(place(area, 100), area);
        assert_eq!(place(area, 500), area);
        assert_eq!(place(Rect::new(0, 0, 10, 3), 20).h, 1);
    }

    #[test]
    fn a_slide_starts_and_ends_where_it_should() {
        assert_eq!(above(400, 0, 150, true), 400);
        assert_eq!(above(400, 150, 150, true), 0);
        assert_eq!(above(400, 0, 150, false), 0);
        assert_eq!(above(400, 150, 150, false), 400);
        assert_eq!(above(400, 9999, 150, true), 0);
        assert_eq!(above(400, 0, 0, true), 0);
        assert_eq!(above(400, 0, 0, false), 400);
    }

    #[test]
    fn a_slide_only_moves_one_way() {
        let down: Vec<i32> = (0..=15).map(|i| above(400, i * 10, 150, true)).collect();
        assert!(down.windows(2).all(|w| w[1] <= w[0]), "{down:?}");
        let up: Vec<i32> = (0..=15).map(|i| above(400, i * 10, 150, false)).collect();
        assert!(up.windows(2).all(|w| w[1] >= w[0]), "{up:?}");
        assert!(down[5] < 200, "it arrives gently: {down:?}");
        assert!(up[5] < 200, "it leaves gently: {up:?}");
    }

    #[test]
    fn the_key_shows_focuses_then_hides() {
        assert_eq!(step(false, false), Step::Show);
        assert_eq!(step(false, true), Step::Show);
        assert_eq!(step(true, false), Step::Focus);
        assert_eq!(step(true, true), Step::Hide);
    }
}
