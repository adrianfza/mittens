//! Keyboard input → the bytes a shell expects (xterm conventions).
//!
//! Plain text arrives as characters (from Windows' WM_CHAR) and goes through
//! [`encode_char`]. Keys without a character (arrows, F-keys, ...) go through
//! [`encode_key`].

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Key {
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
    /// F1..=F12
    F(u8),
    /// Only reaches `encode_key` with Shift held (plain Tab is a character).
    Tab,
    /// Only reaches `encode_key` with Ctrl held (sends NUL).
    Space,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Mods {
    pub shift: bool,
    pub alt: bool,
    pub ctrl: bool,
}

impl Mods {
    pub fn any(self) -> bool {
        self.shift || self.alt || self.ctrl
    }

    /// xterm modifier parameter: 1 + shift(1) + alt(2) + ctrl(4).
    fn param(self) -> u8 {
        1 + self.shift as u8 + 2 * self.alt as u8 + 4 * self.ctrl as u8
    }
}

/// Bytes for a non-text key, or `None` if this key should be left to the
/// character path.
pub fn encode_key(key: Key, mods: Mods, app_cursor: bool) -> Option<Vec<u8>> {
    // Keys that end in a letter: ESC [ X, ESC O X, or ESC [ 1 ; m X
    let letter = |c: u8, ss3_without_mods: bool| -> Vec<u8> {
        if mods.any() {
            format!("\x1b[1;{}{}", mods.param(), c as char).into_bytes()
        } else if ss3_without_mods {
            vec![0x1b, b'O', c]
        } else {
            vec![0x1b, b'[', c]
        }
    };
    // Keys that end in a tilde: ESC [ n ~ or ESC [ n ; m ~
    let tilde = |n: u8| -> Vec<u8> {
        if mods.any() {
            format!("\x1b[{n};{}~", mods.param()).into_bytes()
        } else {
            format!("\x1b[{n}~").into_bytes()
        }
    };

    Some(match key {
        Key::Up => letter(b'A', app_cursor),
        Key::Down => letter(b'B', app_cursor),
        Key::Right => letter(b'C', app_cursor),
        Key::Left => letter(b'D', app_cursor),
        Key::Home => letter(b'H', app_cursor),
        Key::End => letter(b'F', app_cursor),
        Key::Insert => tilde(2),
        Key::Delete => tilde(3),
        Key::PageUp => tilde(5),
        Key::PageDown => tilde(6),
        Key::F(n @ 1..=4) => letter(b"PQRS"[n as usize - 1], true),
        Key::F(n @ 5..=12) => tilde([15, 17, 18, 19, 20, 21, 23, 24][n as usize - 5]),
        Key::F(_) => return None,
        Key::Tab if mods.shift => b"\x1b[Z".to_vec(),
        Key::Space if mods.ctrl => vec![0],
        Key::Tab | Key::Space => return None,
    })
}

/// Bytes for a typed character. `alt` adds the ESC prefix shells use for Meta.
pub fn encode_char(c: char, alt: bool) -> Vec<u8> {
    let c = match c {
        // Windows sends 0x08 for Backspace and 0x7f for Ctrl+Backspace;
        // Unix shells expect the opposite.
        '\u{8}' => '\u{7f}',
        '\u{7f}' => '\u{8}',
        c => c,
    };
    let mut out = Vec::with_capacity(5);
    if alt {
        out.push(0x1b);
    }
    let mut buf = [0u8; 4];
    out.extend_from_slice(c.encode_utf8(&mut buf).as_bytes());
    out
}

/// Bytes for pasted text. Newlines become CR (what Enter sends). In bracketed
/// paste mode the text is wrapped so the shell knows it was pasted, and ESC
/// bytes are removed so a paste can't break out of the brackets.
pub fn encode_paste(text: &str, bracketed: bool) -> Vec<u8> {
    let text = text.replace("\r\n", "\r").replace('\n', "\r");
    if bracketed {
        let clean: String = text.chars().filter(|&c| c != '\x1b').collect();
        format!("\x1b[200~{clean}\x1b[201~").into_bytes()
    } else {
        text.into_bytes()
    }
}

/// Joins UTF-16 halves from WM_CHAR into whole characters (emoji etc.).
#[derive(Default)]
pub struct Utf16Joiner {
    high: Option<u16>,
}

impl Utf16Joiner {
    pub fn push(&mut self, unit: u16) -> Option<char> {
        match unit {
            0xD800..=0xDBFF => {
                self.high = Some(unit);
                None
            }
            0xDC00..=0xDFFF => {
                let high = self.high.take()?;
                char::decode_utf16([high, unit]).next()?.ok()
            }
            _ => {
                self.high = None;
                char::from_u32(unit as u32)
            }
        }
    }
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
    const SHIFT: Mods = Mods {
        shift: true,
        alt: false,
        ctrl: false,
    };

    fn key(k: Key, m: Mods, app: bool) -> String {
        String::from_utf8(encode_key(k, m, app).unwrap()).unwrap()
    }

    #[test]
    fn arrows() {
        assert_eq!(key(Key::Up, NONE, false), "\x1b[A");
        assert_eq!(key(Key::Up, NONE, true), "\x1bOA");
        assert_eq!(key(Key::Left, CTRL, false), "\x1b[1;5D");
        assert_eq!(key(Key::Left, CTRL, true), "\x1b[1;5D");
        assert_eq!(
            key(
                Key::Right,
                Mods {
                    shift: true,
                    alt: true,
                    ctrl: false
                },
                false
            ),
            "\x1b[1;4C"
        );
        assert_eq!(key(Key::End, NONE, false), "\x1b[F");
    }

    #[test]
    fn tilde_keys_and_function_keys() {
        assert_eq!(key(Key::Delete, NONE, false), "\x1b[3~");
        assert_eq!(key(Key::PageUp, CTRL, false), "\x1b[5;5~");
        assert_eq!(key(Key::F(1), NONE, false), "\x1bOP");
        assert_eq!(key(Key::F(4), SHIFT, false), "\x1b[1;2S");
        assert_eq!(key(Key::F(5), NONE, false), "\x1b[15~");
        assert_eq!(key(Key::F(12), NONE, false), "\x1b[24~");
        assert!(encode_key(Key::F(13), NONE, false).is_none());
    }

    #[test]
    fn tab_and_space() {
        assert_eq!(key(Key::Tab, SHIFT, false), "\x1b[Z");
        assert!(encode_key(Key::Tab, NONE, false).is_none());
        assert_eq!(encode_key(Key::Space, CTRL, false), Some(vec![0]));
    }

    #[test]
    fn characters() {
        assert_eq!(encode_char('a', false), b"a");
        assert_eq!(encode_char('a', true), b"\x1ba");
        assert_eq!(encode_char('\u{8}', false), [0x7f]);
        assert_eq!(encode_char('\u{7f}', false), [0x08]);
        assert_eq!(encode_char('ă', false), "ă".as_bytes());
    }

    #[test]
    fn paste() {
        assert_eq!(encode_paste("a\r\nb\nc", false), b"a\rb\rc");
        assert_eq!(
            encode_paste("x\x1b[201~y", true),
            b"\x1b[200~x[201~y\x1b[201~"
        );
    }

    #[test]
    fn surrogate_pairs() {
        let mut j = Utf16Joiner::default();
        let units: Vec<u16> = "a😀".encode_utf16().collect();
        let out: Vec<char> = units.into_iter().filter_map(|u| j.push(u)).collect();
        assert_eq!(out, vec!['a', '😀']);
        assert_eq!(j.push(0xDC00), None); // lone low half is dropped
    }
}
