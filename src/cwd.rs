//! Finds the folder a shell says it is in. Shells report it with `OSC 7` (`file://host/path`) or
//! `OSC 9;9;path`; this reads those out of the output stream without touching the stream. It also
//! notices that a program sent a notification (`OSC 9;text`, `OSC 777;notify;...`) and keeps only
//! the fact, never the text.

use std::path::PathBuf;

const MAX_REPORT: usize = 4096;
const BEL: u8 = 0x07;
const ESC: u8 = 0x1b;
const CAN: u8 = 0x18;
const SUB: u8 = 0x1a;
const OSC7: &[u8] = b"7;";
const OSC9: &[u8] = b"9;";
const OSC777_NOTIFY: &[u8] = b"777;notify;";

#[derive(Debug, Default, Clone, Copy, PartialEq, Eq)]
enum State {
    #[default]
    Ground,
    Esc,
    Osc,
    OscEsc,
    Skip,
    SkipEsc,
}

#[derive(Debug, Default)]
pub struct Scanner {
    state: State,
    buf: Vec<u8>,
    notified: bool,
}

fn wanted(start: &[u8]) -> bool {
    [OSC7, OSC9, OSC777_NOTIFY]
        .iter()
        .any(|p| p.starts_with(start) || start.starts_with(p))
}

/// `OSC 9` carries a message unless it is one of ConEmu's numbered commands (`9;4;...` progress,
/// `9;9;...` folder, ...).
fn is_message(text: &[u8]) -> bool {
    let digits = text.iter().take_while(|b| b.is_ascii_digit()).count();
    let numbered_command = digits > 0 && matches!(text.get(digits), None | Some(b';'));
    !text.is_empty() && !numbered_command
}

impl Scanner {
    pub fn new() -> Self {
        Self::default()
    }

    /// Whether a notification was sent since the last call.
    pub fn take_notified(&mut self) -> bool {
        std::mem::take(&mut self.notified)
    }

    /// Looks through a piece of output (which may end in the middle of a sequence) and returns the
    /// last folder it reported, if any.
    pub fn scan(&mut self, bytes: &[u8]) -> Option<PathBuf> {
        let mut found = None;
        let mut i = 0;
        while i < bytes.len() {
            if self.state == State::Ground {
                match bytes[i..].iter().position(|&b| b == ESC) {
                    Some(n) => i += n,
                    None => break,
                }
            }
            if let Some(path) = self.step(bytes[i]) {
                found = Some(path);
            }
            i += 1;
        }
        found
    }

    fn step(&mut self, b: u8) -> Option<PathBuf> {
        match self.state {
            State::Ground => {
                if b == ESC {
                    self.state = State::Esc;
                }
            }
            State::Esc => {
                self.state = match b {
                    b']' => {
                        self.buf.clear();
                        State::Osc
                    }
                    ESC => State::Esc,
                    _ => State::Ground,
                };
            }
            State::Osc => match b {
                BEL => return self.finish(),
                ESC => self.state = State::OscEsc,
                CAN | SUB => self.state = State::Ground,
                _ => {
                    self.buf.push(b);
                    let start = &self.buf[..self.buf.len().min(OSC777_NOTIFY.len())];
                    if self.buf.len() > MAX_REPORT || !wanted(start) {
                        self.state = State::Skip;
                    }
                }
            },
            State::OscEsc => {
                if b == b'\\' {
                    return self.finish();
                }
                self.state = State::Esc;
                return self.step(b);
            }
            State::Skip => match b {
                BEL | CAN | SUB => self.state = State::Ground,
                ESC => self.state = State::SkipEsc,
                _ => {}
            },
            State::SkipEsc => {
                self.state = match b {
                    b'\\' => State::Ground,
                    b']' => {
                        self.buf.clear();
                        State::Osc
                    }
                    ESC => State::SkipEsc,
                    _ => State::Ground,
                };
            }
        }
        None
    }

    fn finish(&mut self) -> Option<PathBuf> {
        self.state = State::Ground;
        let notification = match self.buf.strip_prefix(OSC777_NOTIFY) {
            Some(text) => Some(!text.is_empty()),
            None => self.buf.strip_prefix(OSC9).map(is_message),
        };
        if let Some(message) = notification {
            self.notified |= message;
            if message {
                return None;
            }
        }
        let text = std::str::from_utf8(&self.buf).ok()?;
        if let Some(url) = text.strip_prefix("7;") {
            return from_url(url);
        }
        from_conemu(text.strip_prefix("9;9;")?)
    }
}

/// The server named by a network path such as `\\server\share`. WSL's two names are this PC.
pub fn network_server(path: &str) -> Option<&str> {
    let separator = |c: char| c == '\\' || c == '/';
    let rest = path.strip_prefix(separator)?.strip_prefix(separator)?;
    let server = rest.split(separator).next().unwrap_or_default();
    let local = ["wsl$", "wsl.localhost"]
        .iter()
        .any(|name| server.eq_ignore_ascii_case(name));
    (!local).then_some(server)
}

/// A folder as Windows keeps it in a process (`C:\Users\me\`, with a closing backslash that only a
/// drive's root should have).
pub fn from_process(raw: &str) -> Option<PathBuf> {
    if raw.is_empty() || raw.chars().any(char::is_control) {
        return None;
    }
    let trimmed = raw.trim_end_matches('\\');
    let root = trimmed.len() == 2 && trimmed.ends_with(':');
    Some(PathBuf::from(if root || trimmed.is_empty() {
        raw
    } else {
        trimmed
    }))
}

/// Where a `UNICODE_STRING` in another process keeps its text: its length in bytes and the address
/// of the buffer, from the 16 bytes of the structure.
pub fn unicode_string(raw: &[u8; 16]) -> Option<(usize, usize)> {
    let length = usize::from(u16::from_le_bytes([raw[0], raw[1]]));
    let address = u64::from_le_bytes(raw[8..16].try_into().ok()?);
    if length == 0 || !length.is_multiple_of(2) || address == 0 {
        return None;
    }
    Some((length, usize::try_from(address).ok()?))
}

/// A folder read out of another process, as UTF-16 bytes.
pub fn from_utf16_le(bytes: &[u8]) -> Option<PathBuf> {
    if !bytes.len().is_multiple_of(2) {
        return None;
    }
    let (pairs, _) = bytes.as_chunks::<2>();
    let units: Vec<u16> = pairs.iter().map(|&c| u16::from_le_bytes(c)).collect();
    from_process(&String::from_utf16(&units).ok()?)
}

fn from_url(url: &str) -> Option<PathBuf> {
    let rest = url.strip_prefix("file://")?;
    let path = &rest[rest.find('/')?..];
    let decoded = percent_decode(path)?;
    windows_path(&decoded)
}

fn from_conemu(text: &str) -> Option<PathBuf> {
    let path = text.trim();
    let path = path
        .strip_prefix('"')
        .and_then(|p| p.strip_suffix('"'))
        .unwrap_or(path);
    if path.chars().any(char::is_control) {
        return None;
    }
    let bytes = path.as_bytes();
    let drive = bytes.len() >= 3
        && bytes[0].is_ascii_alphabetic()
        && bytes[1] == b':'
        && matches!(bytes[2], b'\\' | b'/');
    (drive || path.starts_with(r"\\")).then(|| PathBuf::from(path))
}

fn percent_decode(text: &str) -> Option<String> {
    let bytes = text.as_bytes();
    let mut out = Vec::with_capacity(bytes.len());
    let mut i = 0;
    while i < bytes.len() {
        if bytes[i] == b'%' {
            let hex = text.get(i + 1..i + 3)?;
            out.push(u8::from_str_radix(hex, 16).ok()?);
            i += 3;
        } else {
            out.push(bytes[i]);
            i += 1;
        }
    }
    let text = String::from_utf8(out).ok()?;
    (!text.chars().any(char::is_control)).then_some(text)
}

fn windows_path(path: &str) -> Option<PathBuf> {
    let rest = path
        .strip_prefix("/mnt/")
        .filter(|r| is_drive_then_slash(r))
        .or_else(|| path.strip_prefix('/'))?;
    let mut chars = rest.chars();
    let letter = chars.next()?;
    if !letter.is_ascii_alphabetic() {
        return None;
    }
    let tail = chars.as_str();
    let tail = tail.strip_prefix(':').unwrap_or(tail);
    if !(tail.is_empty() || tail.starts_with('/')) {
        return None;
    }
    let mut out = format!("{}:", letter.to_ascii_uppercase());
    if tail.is_empty() {
        out.push('\\');
    } else {
        out.push_str(&tail.replace('/', "\\"));
    }
    Some(PathBuf::from(out))
}

fn is_drive_then_slash(rest: &str) -> bool {
    let mut chars = rest.chars();
    chars.next().is_some_and(|c| c.is_ascii_alphabetic())
        && matches!(chars.next(), None | Some('/'))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn scan(text: &[u8]) -> Option<PathBuf> {
        Scanner::new().scan(text)
    }

    fn path(text: &str) -> Option<PathBuf> {
        Some(PathBuf::from(text))
    }

    fn osc7(url: &str) -> Vec<u8> {
        format!("\x1b]7;{url}\x07").into_bytes()
    }

    #[test]
    fn a_folder_reported_with_osc_7_is_found() {
        assert_eq!(
            scan(&osc7("file://PC/c/Users/adrian")),
            path(r"C:\Users\adrian")
        );
    }

    #[test]
    fn the_string_terminator_ends_a_report_too() {
        assert_eq!(scan(b"\x1b]7;file://PC/c/work\x1b\\"), path(r"C:\work"));
    }

    #[test]
    fn an_empty_host_is_fine() {
        assert_eq!(
            scan(&osc7("file:///C:/Users/adrian")),
            path(r"C:\Users\adrian")
        );
    }

    #[test]
    fn the_host_does_not_matter() {
        assert_eq!(scan(&osc7("file://localhost/d/x")), path(r"D:\x"));
        assert_eq!(scan(&osc7("file://some-pc.lan/d/x")), path(r"D:\x"));
    }

    #[test]
    fn a_wsl_path_to_a_windows_drive_is_translated() {
        assert_eq!(
            scan(&osc7("file://PC/mnt/c/Users/adrian/code")),
            path(r"C:\Users\adrian\code")
        );
        assert_eq!(scan(&osc7("file://PC/mnt/d")), path(r"D:\"));
    }

    #[test]
    fn a_path_that_is_only_inside_linux_is_not_a_windows_folder() {
        assert_eq!(scan(&osc7("file://PC/home/adrian")), None);
        assert_eq!(scan(&osc7("file://PC/usr/bin")), None);
        assert_eq!(scan(&osc7("file://PC/mnt/wsl/x")), None);
        assert_eq!(scan(&osc7("file://PC/")), None);
    }

    #[test]
    fn a_drive_letter_alone_is_the_root_of_the_drive() {
        assert_eq!(scan(&osc7("file://PC/c")), path(r"C:\"));
        assert_eq!(scan(&osc7("file://PC/c/")), path(r"C:\"));
        assert_eq!(scan(&osc7("file:///C:")), path(r"C:\"));
    }

    #[test]
    fn two_letters_are_not_a_drive() {
        assert_eq!(scan(&osc7("file://PC/cc/Users")), None);
    }

    #[test]
    fn percent_escapes_are_decoded() {
        assert_eq!(
            scan(&osc7("file://PC/c/My%20Projects/caf%C3%A9")),
            path(r"C:\My Projects\café")
        );
    }

    #[test]
    fn a_bad_percent_escape_gives_nothing() {
        assert_eq!(scan(&osc7("file://PC/c/a%zzb")), None);
        assert_eq!(scan(&osc7("file://PC/c/a%2")), None);
        assert_eq!(scan(&osc7("file://PC/c/a%")), None);
    }

    #[test]
    fn bytes_that_are_not_text_give_nothing() {
        assert_eq!(scan(&osc7("file://PC/c/%FF%FE")), None);
    }

    #[test]
    fn an_escaped_control_character_gives_nothing() {
        assert_eq!(scan(&osc7("file://PC/c/a%0Ab")), None);
        assert_eq!(scan(&osc7("file://PC/c/a%1Bb")), None);
    }

    #[test]
    fn something_that_is_not_a_file_url_gives_nothing() {
        assert_eq!(scan(&osc7("http://example.com/c/x")), None);
        assert_eq!(scan(&osc7("/c/x")), None);
        assert_eq!(scan(&osc7("")), None);
    }

    #[test]
    fn osc_9_9_gives_a_windows_path() {
        assert_eq!(
            scan(b"\x1b]9;9;C:\\Users\\adrian\x07"),
            path(r"C:\Users\adrian")
        );
    }

    #[test]
    fn osc_9_9_accepts_quotes_and_forward_slashes() {
        assert_eq!(
            scan(b"\x1b]9;9;\"C:\\My Dir\\x\"\x07"),
            path(r"C:\My Dir\x")
        );
        assert_eq!(scan(b"\x1b]9;9;D:/work\x07"), path("D:/work"));
    }

    #[test]
    fn osc_9_9_accepts_a_network_path() {
        assert_eq!(
            scan(b"\x1b]9;9;\\\\server\\share\\x\x07"),
            path(r"\\server\share\x")
        );
    }

    #[test]
    fn network_paths_name_their_server() {
        for path in [
            r"\\server\share\x",
            "//server/share",
            r"\/server\share",
            r"/\server\share",
        ] {
            assert_eq!(network_server(path), Some("server"), "{path}");
        }
        assert_eq!(network_server(r"\\?\UNC\server\share"), Some("?"));
        assert_eq!(network_server(r"\\.\pipe\x"), Some("."));
    }

    #[test]
    fn drives_and_wsl_are_on_this_pc() {
        for path in [
            r"C:\work",
            "/home/adrian",
            r"\work",
            "relative",
            "",
            r"\\wsl$\Ubuntu\home",
            r"\\WSL.localhost\Ubuntu",
        ] {
            assert_eq!(network_server(path), None, "{path}");
        }
    }

    #[test]
    fn osc_7_cannot_name_a_network_folder() {
        for url in [
            "file:////server/share",
            "file://server/share",
            "file://pc//server/share",
        ] {
            assert_eq!(scan(&osc7(url)), None, "{url}");
        }
    }

    #[test]
    fn osc_9_9_rejects_paths_that_are_not_windows_paths() {
        assert_eq!(scan(b"\x1b]9;9;/home/adrian\x07"), None);
        assert_eq!(scan(b"\x1b]9;9;relative\\dir\x07"), None);
        assert_eq!(scan(b"\x1b]9;9;C:\x07"), None);
        assert_eq!(scan(b"\x1b]9;9;\x07"), None);
    }

    #[test]
    fn other_osc_9_messages_are_not_folders() {
        assert_eq!(scan(b"\x1b]9;4;1;50\x07"), None);
        assert_eq!(scan(b"\x1b]9;hello\x07"), None);
    }

    fn notified(bytes: &[u8]) -> bool {
        let mut scanner = Scanner::new();
        scanner.scan(bytes);
        scanner.take_notified()
    }

    #[test]
    fn osc_9_with_text_is_a_notification() {
        assert!(notified(b"\x1b]9;build finished\x07"));
        assert!(notified(b"\x1b]9;build finished\x1b\\"));
        assert!(notified(b"\x1b]9;10 files done\x07"));
        assert!(notified(b"\x1b]9;4 warnings\x07"));
    }

    #[test]
    fn osc_777_notify_is_a_notification() {
        assert!(notified(b"\x1b]777;notify;Build;all green\x07"));
        assert!(notified(b"\x1b]777;notify;Build\x1b\\"));
    }

    #[test]
    fn progress_the_folder_and_the_other_numbered_commands_are_not() {
        for text in [
            &b"\x1b]9;4;1;50\x07"[..],
            b"\x1b]9;4\x07",
            b"\x1b]9;9;\"C:\\x\"\x07",
            b"\x1b]9;3;a tab title\x07",
            b"\x1b]9;12\x07",
            b"\x1b]9;\x07",
            b"\x1b]9\x07",
        ] {
            assert!(!notified(text), "{}", String::from_utf8_lossy(text));
        }
    }

    #[test]
    fn other_777_commands_and_other_sequences_are_not() {
        assert!(!notified(b"\x1b]777;precmd\x07"));
        assert!(!notified(b"\x1b]777;notify;\x07"));
        assert!(!notified(b"\x1b]777;notifyx;a;b\x07"));
        assert!(!notified(b"\x1b]0;9;not a title notification\x07"));
        assert!(!notified(b"\x1b]52;c;aGVsbG8=\x07"));
        assert!(!notified(b"plain 9;text"));
    }

    #[test]
    fn a_notification_is_reported_once_and_then_forgotten() {
        let mut scanner = Scanner::new();
        scanner.scan(b"\x1b]9;done\x07");
        assert!(scanner.take_notified());
        assert!(!scanner.take_notified());
    }

    #[test]
    fn two_notifications_in_one_piece_are_one_report() {
        let mut scanner = Scanner::new();
        scanner.scan(b"\x1b]9;a\x07text\x1b]777;notify;b;c\x07");
        assert!(scanner.take_notified());
        assert!(!scanner.take_notified());
    }

    #[test]
    fn a_notification_cut_between_two_pieces_is_still_found() {
        let data = b"\x1b]9;build finished\x07";
        for cut in 1..data.len() {
            let mut scanner = Scanner::new();
            scanner.scan(&data[..cut]);
            scanner.scan(&data[cut..]);
            assert!(scanner.take_notified(), "cut at {cut}");
        }
    }

    #[test]
    fn the_text_of_a_notification_is_not_kept_and_a_folder_beside_it_still_works() {
        let mut data = b"\x1b]9;".to_vec();
        data.extend(std::iter::repeat_n(b'x', 100_000));
        data.push(BEL);
        let mut scanner = Scanner::new();
        scanner.scan(&data);
        assert!(!scanner.take_notified(), "too long to be a message");
        assert!(scanner.buf.len() <= MAX_REPORT + 1);
        scanner.scan(b"\x1b]9;ok\x07");
        assert!(scanner.take_notified());
        assert_eq!(scanner.scan(&osc7("file://PC/c/after")), path(r"C:\after"));
    }

    #[test]
    fn a_notification_does_not_hide_a_folder_report() {
        let mut scanner = Scanner::new();
        let mut data = b"\x1b]9;done\x07".to_vec();
        data.extend(osc7("file://PC/c/work"));
        assert_eq!(scanner.scan(&data), path(r"C:\work"));
        assert!(scanner.take_notified());
    }

    #[test]
    fn other_sequences_are_ignored() {
        assert_eq!(scan(b"\x1b]0;a title\x07\x1b[31mred\x1b[0m"), None);
        assert_eq!(scan(b"plain text only"), None);
        assert_eq!(scan(b""), None);
    }

    #[test]
    fn the_report_can_sit_between_other_output() {
        let mut data = b"ls\r\nfile1  file2\r\n".to_vec();
        data.extend(osc7("file://PC/c/x"));
        data.extend(b"$ ");
        assert_eq!(scan(&data), path(r"C:\x"));
    }

    #[test]
    fn the_last_report_in_a_piece_wins() {
        let mut data = osc7("file://PC/c/one");
        data.extend(osc7("file://PC/c/two"));
        assert_eq!(scan(&data), path(r"C:\two"));
    }

    #[test]
    fn a_report_cut_between_two_pieces_is_still_found() {
        let whole = osc7("file://PC/c/Users/adrian");
        for cut in 1..whole.len() {
            let mut scanner = Scanner::new();
            let first = scanner.scan(&whole[..cut]);
            let second = scanner.scan(&whole[cut..]);
            assert_eq!(first.or(second), path(r"C:\Users\adrian"), "cut at {cut}");
        }
    }

    #[test]
    fn a_report_fed_one_byte_at_a_time_is_found() {
        let whole = b"x\x1b]7;file://PC/c/a\x1b\\y".to_vec();
        let mut scanner = Scanner::new();
        let mut found = None;
        for b in whole {
            found = scanner.scan(&[b]).or(found);
        }
        assert_eq!(found, path(r"C:\a"));
    }

    #[test]
    fn a_cut_escape_before_the_bracket_is_still_found() {
        let mut scanner = Scanner::new();
        assert_eq!(scanner.scan(b"abc\x1b"), None);
        assert_eq!(scanner.scan(b"]7;file://PC/c/z\x07"), path(r"C:\z"));
    }

    #[test]
    fn a_long_clipboard_message_is_skipped_without_trouble() {
        let mut data = b"\x1b]52;c;".to_vec();
        data.extend(std::iter::repeat_n(b'A', 100_000));
        data.push(BEL);
        let mut scanner = Scanner::new();
        assert_eq!(scanner.scan(&data), None);
        assert!(scanner.buf.len() <= 4, "the payload must not be kept");
        assert_eq!(scanner.scan(&osc7("file://PC/c/after")), path(r"C:\after"));
    }

    #[test]
    fn a_report_that_is_too_long_is_dropped_and_the_next_one_works() {
        let mut data = b"\x1b]7;file://PC/c/".to_vec();
        data.extend(std::iter::repeat_n(b'a', MAX_REPORT + 10));
        data.push(BEL);
        data.extend(osc7("file://PC/c/short"));
        assert_eq!(scan(&data), path(r"C:\short"));
    }

    #[test]
    fn an_unfinished_report_is_cancelled_by_cancel() {
        let mut data = b"\x1b]7;file://PC/c/lost".to_vec();
        data.push(CAN);
        data.extend(b"more text\x07");
        assert_eq!(scan(&data), None);
    }

    #[test]
    fn a_new_escape_sequence_inside_a_report_aborts_it() {
        let data = b"\x1b]7;file://PC/c/lost\x1b[31mred\x07".to_vec();
        assert_eq!(scan(&data), None);
    }

    #[test]
    fn a_new_report_right_after_an_aborted_one_is_found() {
        let data = b"\x1b]7;file://PC/c/lost\x1b]7;file://PC/c/kept\x07".to_vec();
        assert_eq!(scan(&data), path(r"C:\kept"));
    }

    #[test]
    fn a_skipped_message_ended_by_a_new_one_does_not_hide_it() {
        let data = b"\x1b]0;title\x1b]7;file://PC/c/kept\x07".to_vec();
        assert_eq!(scan(&data), path(r"C:\kept"));
    }

    #[test]
    fn a_lone_escape_does_not_confuse_what_follows() {
        let mut data = b"\x1b\x1b\x1b]7;file://PC/c/a\x07".to_vec();
        assert_eq!(scan(&data), path(r"C:\a"));
        data.clear();
        assert_eq!(scan(b"\x1bx\x1b]7;file://PC/c/b\x07"), path(r"C:\b"));
    }

    #[test]
    fn a_process_folder_loses_its_closing_backslash() {
        assert_eq!(from_process(r"C:\Users\me\"), path(r"C:\Users\me"));
        assert_eq!(from_process(r"C:\Users\me"), path(r"C:\Users\me"));
    }

    #[test]
    fn the_root_of_a_drive_keeps_its_backslash() {
        assert_eq!(from_process(r"C:\"), path(r"C:\"));
    }

    #[test]
    fn a_network_folder_is_kept() {
        assert_eq!(
            from_process(r"\\server\share\x\"),
            path(r"\\server\share\x")
        );
    }

    #[test]
    fn an_empty_or_odd_process_folder_gives_nothing() {
        assert_eq!(from_process(""), None);
        assert_eq!(from_process("C:\\a\nb\\"), None);
    }

    fn utf16(text: &str) -> Vec<u8> {
        text.encode_utf16().flat_map(u16::to_le_bytes).collect()
    }

    fn header(length: u16, address: u64) -> [u8; 16] {
        let mut raw = [0u8; 16];
        raw[..2].copy_from_slice(&length.to_le_bytes());
        raw[2..4].copy_from_slice(&length.to_le_bytes());
        raw[8..].copy_from_slice(&address.to_le_bytes());
        raw
    }

    #[test]
    fn a_unicode_string_header_gives_its_length_and_address() {
        assert_eq!(
            unicode_string(&header(40, 0x1f00_0000)),
            Some((40, 0x1f00_0000))
        );
    }

    #[test]
    fn an_empty_or_odd_or_null_header_gives_nothing() {
        assert_eq!(unicode_string(&header(0, 0x1000)), None);
        assert_eq!(unicode_string(&header(7, 0x1000)), None);
        assert_eq!(unicode_string(&header(8, 0)), None);
    }

    #[test]
    fn utf16_bytes_become_a_folder() {
        assert_eq!(
            from_utf16_le(&utf16(r"C:\Users\Zoë\")),
            path(r"C:\Users\Zoë")
        );
    }

    #[test]
    fn broken_utf16_gives_nothing() {
        assert_eq!(from_utf16_le(&[0x43, 0x00, 0x3a]), None);
        assert_eq!(from_utf16_le(&[0x00, 0xd8, 0x41, 0x00]), None);
        assert_eq!(from_utf16_le(&[]), None);
    }

    #[test]
    fn plain_output_is_scanned_quickly() {
        let data = vec![b'x'; 8 * 1024 * 1024];
        let mut scanner = Scanner::new();
        let start = std::time::Instant::now();
        for chunk in data.chunks(64 * 1024) {
            assert_eq!(scanner.scan(chunk), None);
        }
        assert!(start.elapsed() < std::time::Duration::from_millis(500));
    }
}
