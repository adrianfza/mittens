//! What can be picked in a line of text. Written by hand, so it can be tested on any system.

use super::Kind;
use crate::select;
use std::net::{Ipv4Addr, Ipv6Addr};

const LONGEST: usize = 500;

const FILE_TYPES: &[&str] = &[
    "7z", "apk", "asm", "bak", "bat", "bin", "bmp", "c", "cc", "cfg", "class", "cmd", "conf",
    "cpp", "cs", "css", "csv", "cxx", "dart", "db", "deb", "diff", "dll", "doc", "docx", "elf",
    "env", "ex", "exe", "gif", "go", "gradle", "gz", "h", "hpp", "hs", "htm", "html", "ico", "ini",
    "ipynb", "iso", "iss", "jar", "java", "jpeg", "jpg", "js", "json", "jsx", "kt", "lib", "lock",
    "log", "lua", "md", "mjs", "ml", "mp3", "mp4", "msi", "nix", "o", "obj", "odt", "patch", "pdb",
    "pdf", "php", "png", "ppt", "pptx", "ps1", "py", "pyc", "rar", "rb", "rpm", "rs", "s", "scala",
    "sh", "sln", "so", "sql", "svg", "swift", "tar", "tex", "tgz", "toml", "ts", "tsx", "txt",
    "vim", "vue", "war", "wasm", "wav", "webp", "whl", "xls", "xlsx", "xml", "xz", "yaml", "yml",
    "zig", "zip", "zsh", "zst",
];

const DOT_FILES: &[&str] = &[
    ".bash_profile",
    ".bashrc",
    ".clang-format",
    ".dockerignore",
    ".editorconfig",
    ".env",
    ".gitattributes",
    ".gitconfig",
    ".gitignore",
    ".gitmodules",
    ".profile",
    ".vimrc",
    ".zshrc",
];

/// Something found in a line of text, as a half-open range of its characters.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) struct Found {
    pub(super) kind: Kind,
    pub(super) start: usize,
    pub(super) end: usize,
}

struct Claims {
    taken: Vec<bool>,
    found: Vec<Found>,
}

impl Claims {
    fn add(&mut self, kind: Kind, start: usize, end: usize) {
        if start < end && end - start <= LONGEST && !self.taken[start..end].contains(&true) {
            self.taken[start..end].fill(true);
            self.found.push(Found { kind, start, end });
        }
    }
}

/// Everything in `text` that can be picked, in order. Nothing overlaps.
pub(super) fn find(text: &[char]) -> Vec<Found> {
    let mut claims = Claims {
        taken: vec![false; text.len()],
        found: Vec::new(),
    };
    for (start, end) in select::find_urls(text) {
        claims.add(Kind::Url, start, end);
    }
    quoted_paths(text, &mut claims);
    paths(text, &mut claims);
    addresses(text, &mut claims);
    hashes(text, &mut claims);
    claims.found.sort_by_key(|f| f.start);
    claims.found
}

fn is_delimiter(c: char) -> bool {
    c.is_whitespace()
        || c.is_control()
        || matches!(
            c,
            '<' | '>' | '"' | '`' | '|' | ';' | '=' | '{' | '}' | '*' | '?' | '…'
        )
        || ('\u{2500}'..='\u{259f}').contains(&c)
        || ('\u{e000}'..='\u{f8ff}').contains(&c)
}

fn is_separator(c: char) -> bool {
    c == '/' || c == '\\'
}

fn has_drive(s: &[char]) -> bool {
    s.len() >= 3 && s[0].is_ascii_alphabetic() && s[1] == ':' && is_separator(s[2])
}

fn is_network_share(s: &[char]) -> bool {
    if s.len() < 5 || !(s.starts_with(&['\\', '\\']) || s.starts_with(&['/', '/'])) {
        return false;
    }
    let mut parts = s[2..].split(|&c| is_separator(c));
    let server = parts.next().unwrap_or(&[]);
    let share = parts.next().unwrap_or(&[]);
    !server.is_empty() && server.iter().all(|&c| is_name_char(c)) && !share.is_empty()
}

fn is_name_char(c: char) -> bool {
    c.is_alphanumeric() || matches!(c, '.' | '-' | '_' | '$')
}

fn starts_like_a_path(s: &[char]) -> bool {
    let dots = s.iter().take_while(|&&c| c == '.').count();
    has_drive(s)
        || is_network_share(s)
        || (s.len() > 2 && s[0] == '~' && is_separator(s[1]))
        || ((1..=2).contains(&dots) && s.len() > dots + 1 && is_separator(s[dots]))
}

fn extension(name: &[char]) -> Option<String> {
    let name = name.split(|&c| c == '#').next().unwrap_or(name);
    let dot = name.iter().rposition(|&c| c == '.')?;
    let ext = &name[dot + 1..];
    let plausible = dot > 0
        && (1..=10).contains(&ext.len())
        && ext.iter().all(char::is_ascii_alphanumeric)
        && ext.iter().any(char::is_ascii_alphabetic);
    plausible.then(|| ext.iter().collect::<String>().to_ascii_lowercase())
}

fn is_path(s: &[char], has_position: bool) -> bool {
    if s.len() < 2 || !s.iter().any(|c| c.is_alphanumeric()) {
        return false;
    }
    if starts_like_a_path(s) {
        return true;
    }
    let parts: Vec<&[char]> = s.split(|&c| is_separator(c)).collect();
    let trailing = parts.last().is_some_and(|p| p.is_empty());
    let names = if trailing {
        &parts[..parts.len() - 1]
    } else {
        &parts[..]
    };
    let rooted = is_separator(s[0]);
    let names = if rooted {
        &names[names.len().min(1)..]
    } else {
        names
    };
    if names.is_empty() || names.iter().any(|p| p.is_empty()) {
        return false;
    }
    let last = names[names.len() - 1];
    let ext = extension(last);
    if rooted {
        return names.len() >= 2 && names.iter().all(|p| p.len() >= 2) || ext.is_some();
    }
    if parts.len() == 1 {
        let whole: String = last.iter().collect();
        return DOT_FILES.contains(&whole.as_str())
            || ext.is_some_and(|e| has_position || FILE_TYPES.contains(&e.as_str()));
    }
    if ext.is_some() && !trailing {
        return true;
    }
    if s.contains(&'\\') {
        return false;
    }
    let words = names
        .iter()
        .all(|p| p.len() >= 2 && p.iter().any(|c| c.is_alphabetic()));
    let directory = trailing && (names.len() > 1 || last.len() >= 3);
    words && (names.len() >= 3 || directory)
}

fn digits(s: &[char], at: usize) -> usize {
    s[at.min(s.len())..]
        .iter()
        .take_while(|c| c.is_ascii_digit())
        .count()
}

/// The end of a `:12`, `:12:3`, `(12)` or `(12,3)` position that starts at `at`.
fn position_end(s: &[char], at: usize) -> Option<usize> {
    match s.get(at)? {
        ':' => {
            let line = digits(s, at + 1);
            if line == 0 {
                return None;
            }
            let mut end = at + 1 + line;
            let column = digits(s, end + 1);
            if s.get(end) == Some(&':') && column > 0 {
                end += 1 + column;
            }
            Some(end)
        }
        '(' => {
            let line = digits(s, at + 1);
            let mut end = at + 1 + line;
            let column = digits(s, end + 1);
            if line > 0 && s.get(end) == Some(&',') && column > 0 {
                end += 1 + column;
            }
            let closed = line > 0 && s.get(end) == Some(&')');
            let last = closed
                && s[end + 1..]
                    .iter()
                    .all(|&c| matches!(c, ':' | ',' | '.' | ')'));
            last.then_some(end + 1)
        }
        _ => None,
    }
}

fn trimmed_end(s: &[char], start: usize, mut end: usize) -> usize {
    while end > start {
        let part = &s[start..end];
        let count = |x: char| part.iter().filter(|&&c| c == x).count();
        let trim = match s[end - 1] {
            '.' | ',' | ':' | '!' | '\'' => true,
            ')' => count(')') > count('('),
            ']' => count(']') > count('['),
            _ => false,
        };
        if !trim {
            break;
        }
        end -= 1;
    }
    end
}

/// Where the last `(` that is never closed ends, so that `call(file.rs` starts at the file.
fn after_open_paren(s: &[char], start: usize, end: usize) -> usize {
    let mut open = Vec::new();
    for (i, &c) in s.iter().enumerate().take(end).skip(start) {
        match c {
            '(' => open.push(i),
            ')' => {
                open.pop();
            }
            _ => {}
        }
    }
    open.last().map_or(start, |i| i + 1)
}

fn path_in(token: &[char]) -> Option<(usize, usize)> {
    if token.len() > LONGEST {
        return None;
    }
    let target = token.windows(2).rposition(|w| w == [']', '(']);
    let from = target.map_or(0, |i| i + 2);
    let mut start = from
        + token[from..]
            .iter()
            .position(|&c| !matches!(c, '(' | '[' | '\'' | ',' | ':'))?;
    let mut i = start + if has_drive(&token[start..]) { 3 } else { 0 };
    let mut position = None;
    while i < token.len() {
        if let Some(end) = position_end(token, i) {
            position = Some((i, end));
            break;
        }
        if matches!(token[i], ':' | ',') {
            break;
        }
        i += 1;
    }
    let (body_end, end) = match position {
        Some((at, end)) => (at, end),
        None => {
            let end = trimmed_end(token, start, i);
            (end, end)
        }
    };
    start = after_open_paren(token, start, body_end);
    is_path(&token[start..body_end], position.is_some()).then_some((start, end))
}

fn paths(text: &[char], claims: &mut Claims) {
    let mut start = 0;
    for end in 0..=text.len() {
        if end < text.len() && !is_delimiter(text[end]) {
            continue;
        }
        if let Some((a, b)) = path_in(&text[start..end]) {
            claims.add(Kind::Path, start + a, start + b);
        }
        start = end + 1;
    }
}

fn quoted_paths(text: &[char], claims: &mut Claims) {
    let mut i = 0;
    while i < text.len() {
        let quote = text[i];
        let opens = matches!(quote, '"' | '\'') && (i == 0 || !text[i - 1].is_alphanumeric());
        let close = opens
            .then(|| text[i + 1..].iter().position(|&c| c == quote))
            .flatten();
        let Some(length) = close else {
            i += 1;
            continue;
        };
        let inner = &text[i + 1..i + 1 + length];
        let rooted = inner.first() == Some(&'/') && is_path(inner, false);
        let plain = !inner.iter().any(|&c| c.is_control() || c == '`')
            && !inner.windows(2).any(|w| w == ['$', '('])
            && inner.last().is_some_and(|c| !c.is_whitespace());
        if plain && (starts_like_a_path(inner) || rooted) {
            claims.add(Kind::Path, i + 1, i + 1 + length);
            i += length + 2;
        } else {
            i += 1;
        }
    }
}

/// The runs of characters that `part` accepts, as half-open ranges.
fn runs(text: &[char], part: impl Fn(char) -> bool) -> Vec<(usize, usize)> {
    let mut found = Vec::new();
    let mut start = None;
    for i in 0..=text.len() {
        let inside = i < text.len() && part(text[i]);
        match (start, inside) {
            (None, true) => start = Some(i),
            (Some(s), false) => {
                found.push((s, i));
                start = None;
            }
            _ => {}
        }
    }
    found
}

fn stands_alone(text: &[char], start: usize, end: usize, joins: &[char]) -> bool {
    let free = |c: Option<&char>| c.is_none_or(|c| !c.is_alphanumeric() && !joins.contains(c));
    free(start.checked_sub(1).and_then(|i| text.get(i))) && free(text.get(end))
}

fn port_end(text: &[char], at: usize) -> usize {
    let n = digits(text, at + 1);
    let fits = |n: usize| {
        let port: String = text[at + 1..at + 1 + n].iter().collect();
        port.parse::<u16>().is_ok()
    };
    if text.get(at) == Some(&':') && (1..=5).contains(&n) && fits(n) {
        at + 1 + n
    } else {
        at
    }
}

fn addresses(text: &[char], claims: &mut Claims) {
    ipv6(text, claims);
    ipv4(text, claims);
}

fn ipv6(text: &[char], claims: &mut Claims) {
    for (mut start, mut end) in runs(text, |c| c.is_ascii_hexdigit() || c == ':' || c == '.') {
        while end > start
            && (text[end - 1] == '.'
                || (text[end - 1] == ':' && !text[start..end - 1].ends_with(&[':'])))
        {
            end -= 1;
        }
        let word: String = text[start..end].iter().collect();
        if !word.chars().any(|c| c.is_ascii_digit())
            || word.parse::<Ipv6Addr>().is_err()
            || !stands_alone(text, start, end, &['_'])
        {
            continue;
        }
        if start > 0 && text[start - 1] == '[' && text.get(end) == Some(&']') {
            let with_port = port_end(text, end + 1);
            if with_port > end + 1 {
                start -= 1;
                end = with_port;
            }
        }
        claims.add(Kind::Address, start, end);
    }
}

fn ipv4(text: &[char], claims: &mut Claims) {
    for (start, mut end) in runs(text, |c| c.is_ascii_digit() || c == '.') {
        while end > start && text[end - 1] == '.' {
            end -= 1;
        }
        let word: String = text[start..end].iter().collect();
        if word.parse::<Ipv4Addr>().is_ok() && stands_alone(text, start, end, &['_']) {
            claims.add(Kind::Address, start, port_end(text, end));
        }
    }
}

fn hashes(text: &[char], claims: &mut Claims) {
    for (start, end) in runs(text, |c| c.is_ascii_digit() || ('a'..='f').contains(&c)) {
        let word = &text[start..end];
        let length = (7..=40).contains(&word.len()) || word.len() == 64;
        let mixed =
            word.iter().any(char::is_ascii_digit) && word.iter().any(|c| !c.is_ascii_digit());
        if length && mixed && stands_alone(text, start, end, &['-', '_', '#']) {
            claims.add(Kind::Hash, start, end);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn hits(s: &str) -> Vec<(Kind, String)> {
        let text: Vec<char> = s.chars().collect();
        find(&text)
            .into_iter()
            .map(|f| (f.kind, text[f.start..f.end].iter().collect()))
            .collect()
    }

    fn texts(s: &str) -> Vec<String> {
        hits(s).into_iter().map(|h| h.1).collect()
    }

    fn assert_finds(cases: &[(&str, &[&str])]) {
        for (line, expected) in cases {
            assert_eq!(texts(line), *expected, "in {line:?}");
        }
    }

    #[test]
    fn finds_windows_paths() {
        assert_finds(&[
            (r"C:\Users\rovij> dir", &[r"C:\Users\rovij"]),
            (
                r"at C:\src\mittens\main.rs:42: here",
                &[r"C:\src\mittens\main.rs:42"],
            ),
            (
                "see C:/dev/mittens/Cargo.toml.",
                &["C:/dev/mittens/Cargo.toml"],
            ),
            (r"(\\server\share\file.txt)", &[r"\\server\share\file.txt"]),
            ("//server/share/a.log", &["//server/share/a.log"]),
            (
                r"run .\target\debug\mittens.exe --bench",
                &[r".\target\debug\mittens.exe"],
            ),
            (r"cd ..\other", &[r"..\other"]),
            (r"src\win\app.rs(12,5): error", &[r"src\win\app.rs(12,5)"]),
            (r"C:\x\main.cpp(7): warning", &[r"C:\x\main.cpp(7)"]),
            (r"C:\x\file(1).txt", &[r"C:\x\file(1).txt"]),
        ]);
    }

    #[test]
    fn a_quoted_path_may_hold_spaces() {
        assert_finds(&[
            (
                r#"open "C:\Program Files (x86)\Git\bin\bash.exe" now"#,
                &[r"C:\Program Files (x86)\Git\bin\bash.exe"],
            ),
            (
                "File '/home/a/my notes.py', line 3",
                &["/home/a/my notes.py"],
            ),
            (r#"say "/help shows the commands""#, &[]),
            (r#""C:\a $(calc) b""#, &[r"C:\a"]),
            ("it's in ./docs, isn't it", &["./docs"]),
        ]);
    }

    #[test]
    fn finds_unix_and_relative_paths() {
        assert_finds(&[
            ("modified:   src/win/app/find.rs", &["src/win/app/find.rs"]),
            ("  --> src/main.rs:42:7", &["src/main.rs:42:7"]),
            (
                "~/OneDrive/Desktop/mittens $",
                &["~/OneDrive/Desktop/mittens"],
            ),
            ("cp /etc/hosts /dev/null", &["/etc/hosts", "/dev/null"]),
            (
                "diff --git a/src/lib.rs b/src/lib.rs",
                &["a/src/lib.rs", "b/src/lib.rs"],
            ),
            ("Untracked: docs/", &["docs/"]),
            (
                "--manifest-path=vendor/x/Cargo.toml",
                &["vendor/x/Cargo.toml"],
            ),
            ("├── layout.rs", &["layout.rs"]),
            (
                "Cargo.lock  README.md  .gitignore",
                &["Cargo.lock", "README.md", ".gitignore"],
            ),
            (
                "error in main.rs:7, see build.xyz:9",
                &["main.rs:7", "build.xyz:9"],
            ),
            ("origin/feat/app-icon", &["origin/feat/app-icon"]),
        ]);
    }

    #[test]
    fn ordinary_words_are_left_alone() {
        for line in [
            "and/or TCP/IP I/O km/h w/ 1/2 3.5/4.0",
            "e.g. this, i.e. that. Version 0.1.0 of U.S.A",
            "12/22/2026 at 12:34:56",
            r"printf 'hello\r\n\t'",
            "cmd /c dir /a",
            "std::vector<int> a::b aa:bb:cc:dd:ee:ff",
            "defaced 1234567 acceded #1a2b3c4",
            "550e8400-e29b-41d4-a716-446655440000",
            "999.1.1.1 10.0.19045.3803 v1.2.3",
            "a // comment, and https:// alone",
            "</p> <br/> s/x/y/",
            "",
        ] {
            assert_eq!(hits(line), [], "in {line:?}");
        }
    }

    #[test]
    fn finds_links_first() {
        assert_eq!(
            hits("see https://github.com/a/b/commit/1a2b3c4d5e."),
            [(
                Kind::Url,
                "https://github.com/a/b/commit/1a2b3c4d5e".to_string()
            )]
        );
        assert_eq!(
            hits("http://127.0.0.1:8080/index.html and 127.0.0.1:8080"),
            [
                (Kind::Url, "http://127.0.0.1:8080/index.html".to_string()),
                (Kind::Address, "127.0.0.1:8080".to_string()),
            ]
        );
    }

    #[test]
    fn finds_hashes() {
        assert_finds(&[
            ("050ced8 Feat/app icon (#34)", &["050ced8"]),
            (
                "commit 050ced8a9562ea43bf6b5775cc1565b34bc4da23 (HEAD)",
                &["050ced8a9562ea43bf6b5775cc1565b34bc4da23"],
            ),
            ("739d633..050ced8  main", &["739d633", "050ced8"]),
        ]);
        assert_eq!(hits("050ced8")[0].0, Kind::Hash);
    }

    #[test]
    fn finds_ip_addresses() {
        assert_finds(&[
            ("ping 192.168.0.1.", &["192.168.0.1"]),
            ("listening on 0.0.0.0:3000", &["0.0.0.0:3000"]),
            ("inet 10.0.0.1/24", &["10.0.0.1"]),
            ("at fe80::1c2b:3d4e and ::1", &["fe80::1c2b:3d4e", "::1"]),
            ("2001:db8::8a2e:370:7334:", &["2001:db8::8a2e:370:7334"]),
            ("http on [::1]:8080 now", &["[::1]:8080"]),
        ]);
        assert!(hits("::1 1.2.3.4").iter().all(|h| h.0 == Kind::Address));
    }

    #[test]
    fn the_file_is_taken_out_of_what_surrounds_it() {
        assert_finds(&[
            ("  at com.example.Foo.bar(Foo.java:42)", &["Foo.java:42"]),
            (
                "see [the page](docs/index.md#start).",
                &["docs/index.md#start"],
            ),
            ("app/(group)/page.tsx", &["app/(group)/page.tsx"]),
            ("src/main.rs:12:    let x = 1;", &["src/main.rs:12"]),
            (
                "pip: requests-2.31.0-py3-none-any.whl",
                &["requests-2.31.0-py3-none-any.whl"],
            ),
        ]);
    }
}
