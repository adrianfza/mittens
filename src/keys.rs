//! Keyboard input → the bytes a shell expects (xterm conventions).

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
    F(u8),
    Tab,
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

    pub(crate) fn param(self) -> u8 {
        1 + self.shift as u8 + 2 * self.alt as u8 + 4 * self.ctrl as u8
    }
}

/// Bytes for a non-text key, or `None` if this key should be left to the character path.
pub fn encode_key(key: Key, mods: Mods, app_cursor: bool) -> Option<Vec<u8>> {
    let letter = |c: u8, ss3_without_mods: bool| -> Vec<u8> {
        if mods.any() {
            format!("\x1b[1;{}{}", mods.param(), c as char).into_bytes()
        } else if ss3_without_mods {
            vec![0x1b, b'O', c]
        } else {
            vec![0x1b, b'[', c]
        }
    };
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

/// Bytes for a typed character.
pub fn encode_char(c: char, alt: bool) -> Vec<u8> {
    let c = match c {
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

/// Bytes for pasted text.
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
        assert_eq!(j.push(0xDC00), None);
    }

    #[test]
    fn all_cursor_keys_use_csi_without_application_mode() {
        for (key, final_byte) in [
            (Key::Up, b'A'),
            (Key::Down, b'B'),
            (Key::Right, b'C'),
            (Key::Left, b'D'),
            (Key::Home, b'H'),
            (Key::End, b'F'),
        ] {
            assert_eq!(
                encode_key(key, NONE, false),
                Some(vec![0x1b, b'[', final_byte])
            );
        }
    }

    #[test]
    fn cursor_keys_use_ss3_in_application_mode() {
        for (key, final_byte) in [
            (Key::Up, b'A'),
            (Key::Down, b'B'),
            (Key::Right, b'C'),
            (Key::Left, b'D'),
            (Key::Home, b'H'),
            (Key::End, b'F'),
        ] {
            assert_eq!(
                encode_key(key, NONE, true),
                Some(vec![0x1b, b'O', final_byte])
            );
        }
    }

    #[test]
    fn cursor_key_modifiers_use_xterm_parameter_values() {
        for (mods, parameter) in [
            (SHIFT, 2),
            (
                Mods {
                    shift: false,
                    alt: true,
                    ctrl: false,
                },
                3,
            ),
            (
                Mods {
                    shift: true,
                    alt: true,
                    ctrl: false,
                },
                4,
            ),
            (CTRL, 5),
            (
                Mods {
                    shift: false,
                    alt: true,
                    ctrl: true,
                },
                7,
            ),
            (
                Mods {
                    shift: true,
                    alt: true,
                    ctrl: true,
                },
                8,
            ),
        ] {
            assert_eq!(key(Key::Up, mods, false), format!("\x1b[1;{parameter}A"));
            assert_eq!(key(Key::End, mods, true), format!("\x1b[1;{parameter}F"));
        }
    }

    #[test]
    fn insert_delete_and_page_keys_use_documented_tilde_numbers() {
        for (key, expected) in [
            (Key::Insert, b"\x1b[2~".as_slice()),
            (Key::Delete, b"\x1b[3~".as_slice()),
            (Key::PageUp, b"\x1b[5~".as_slice()),
            (Key::PageDown, b"\x1b[6~".as_slice()),
        ] {
            assert_eq!(encode_key(key, NONE, false).unwrap(), expected);
        }
    }

    #[test]
    fn delete_with_ctrl_uses_parameter_five() {
        assert_eq!(encode_key(Key::Delete, CTRL, false).unwrap(), b"\x1b[3;5~");
    }

    #[test]
    fn function_keys_one_through_four_use_ss3() {
        for (n, expected) in [
            (1, b"\x1bOP".as_slice()),
            (2, b"\x1bOQ"),
            (3, b"\x1bOR"),
            (4, b"\x1bOS"),
        ] {
            assert_eq!(encode_key(Key::F(n), NONE, false).unwrap(), expected);
        }
    }

    #[test]
    fn function_keys_five_through_twelve_use_documented_tilde_numbers() {
        for (n, expected) in [
            (5, b"\x1b[15~".as_slice()),
            (6, b"\x1b[17~"),
            (7, b"\x1b[18~"),
            (8, b"\x1b[19~"),
            (9, b"\x1b[20~"),
            (10, b"\x1b[21~"),
            (11, b"\x1b[23~"),
            (12, b"\x1b[24~"),
        ] {
            assert_eq!(encode_key(Key::F(n), NONE, false).unwrap(), expected);
        }
    }

    #[test]
    fn function_keys_above_twelve_are_not_encoded() {
        assert_eq!(encode_key(Key::F(13), NONE, false), None);
        assert_eq!(encode_key(Key::F(24), NONE, false), None);
    }

    #[test]
    fn function_key_zero_is_not_encoded() {
        assert_eq!(encode_key(Key::F(0), NONE, false), None);
    }

    #[test]
    fn shift_tab_is_csi_z() {
        assert_eq!(encode_key(Key::Tab, SHIFT, false).unwrap(), b"\x1b[Z");
    }

    #[test]
    fn unmodified_tab_and_space_are_left_to_the_character_path() {
        assert_eq!(encode_key(Key::Tab, NONE, false), None);
        assert_eq!(encode_key(Key::Space, NONE, false), None);
    }

    #[test]
    fn ctrl_space_is_nul() {
        assert_eq!(encode_key(Key::Space, CTRL, false), Some(vec![0]));
    }

    #[test]
    fn encode_char_keeps_plain_ascii_bytes() {
        assert_eq!(encode_char('x', false), b"x");
    }

    #[test]
    fn encode_char_prefixes_alt_with_escape() {
        assert_eq!(encode_char('x', true), b"\x1bx");
    }

    #[test]
    fn encode_char_uses_utf8_for_non_ascii() {
        assert_eq!(encode_char('ă', false), &[0xc4, 0x83]);
    }

    #[test]
    fn encode_char_uses_four_utf8_bytes_for_emoji() {
        assert_eq!(encode_char('😀', false), &[0xf0, 0x9f, 0x98, 0x80]);
    }

    #[test]
    fn encode_char_swaps_backspace_and_delete_bytes() {
        assert_eq!(encode_char('\u{8}', false), [0x7f]);
        assert_eq!(encode_char('\u{7f}', false), [0x08]);
    }

    #[test]
    fn unbracketed_paste_normalizes_crlf_and_lf_to_cr() {
        assert_eq!(encode_paste("a\r\nb\nc", false), b"a\rb\rc");
    }

    #[test]
    fn bracketed_paste_wraps_text_in_xterm_markers() {
        assert_eq!(encode_paste("hello", true), b"\x1b[200~hello\x1b[201~");
    }

    #[test]
    fn bracketed_paste_removes_escape_bytes_from_text() {
        assert_eq!(
            encode_paste("before\x1bafter", true),
            b"\x1b[200~beforeafter\x1b[201~"
        );
    }

    #[test]
    fn bracketed_paste_escapes_a_terminator_like_text_sequence() {
        assert_eq!(
            encode_paste("x\x1b[201~y", true),
            b"\x1b[200~x[201~y\x1b[201~"
        );
    }

    #[test]
    fn unbracketed_paste_does_not_add_markers() {
        assert_eq!(encode_paste("hello", false), b"hello");
    }

    #[test]
    fn empty_bracketed_paste_has_adjacent_markers() {
        assert_eq!(encode_paste("", true), b"\x1b[200~\x1b[201~");
    }

    #[test]
    fn empty_unbracketed_paste_is_empty() {
        assert_eq!(encode_paste("", false), b"");
    }

    #[test]
    fn utf16_joiner_emits_a_normal_unit() {
        let mut joiner = Utf16Joiner::default();
        assert_eq!(joiner.push('A' as u16), Some('A'));
    }

    #[test]
    fn utf16_joiner_combines_a_surrogate_pair() {
        let mut joiner = Utf16Joiner::default();
        assert_eq!(joiner.push(0xD83D), None);
        assert_eq!(joiner.push(0xDE00), Some('😀'));
    }

    #[test]
    fn utf16_joiner_drops_pending_high_surrogate_before_normal_unit() {
        let mut joiner = Utf16Joiner::default();
        assert_eq!(joiner.push(0xD83D), None);
        assert_eq!(joiner.push('A' as u16), Some('A'));
        assert_eq!(joiner.push(0xDE00), None);
    }

    #[test]
    fn utf16_joiner_ignores_a_lone_low_surrogate() {
        let mut joiner = Utf16Joiner::default();
        assert_eq!(joiner.push(0xDE00), None);
    }

    #[test]
    fn utf16_joiner_replaces_pending_high_surrogate_with_new_high_surrogate() {
        let mut joiner = Utf16Joiner::default();
        assert_eq!(joiner.push(0xD800), None);
        assert_eq!(joiner.push(0xD83D), None);
        assert_eq!(joiner.push(0xDE00), Some('😀'));
    }

    #[test]
    fn utf16_joiner_keeps_a_pair_split_across_calls() {
        let mut joiner = Utf16Joiner::default();
        let high = joiner.push(0xD83D);
        let low = joiner.push(0xDE00);
        assert_eq!((high, low), (None, Some('😀')));
    }
}
