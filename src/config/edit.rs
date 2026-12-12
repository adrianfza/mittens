//! Changing one setting in the config file without touching the rest of it.
//!
//! The window's right-click menu saves what you pick (tab bar, cursor trail,
//! title bar...). The file is the user's own, with their comments and their
//! order, so this edits the text instead of writing it out again.

use super::{DEFAULT_CONFIG, parse_in};
use std::path::Path;

/// Where the flat keys end: the first `[table]` header (or the end of the text).
fn flat_end(lines: &[&str]) -> usize {
    lines
        .iter()
        .position(|l| l.trim_start().starts_with('['))
        .unwrap_or(lines.len())
}

/// Does this line set `key`? (`key = ...`, with no `#` in front.)
fn sets(line: &str, key: &str) -> bool {
    let t = line.trim_start();
    t.strip_prefix(key)
        .is_some_and(|rest| rest.trim_start().starts_with('='))
}

/// Is this line `# key = ...`, a commented-out setting?
fn commented(line: &str, key: &str) -> bool {
    line.trim_start()
        .strip_prefix('#')
        .is_some_and(|rest| sets(rest, key))
}

/// The comment that ends a setting line (`  # like this`, spaces included),
/// or "" if it has none.
fn trailing_comment(line: &str) -> &str {
    let mut quoted = false;
    for (i, c) in line.char_indices() {
        match c {
            '"' => quoted = !quoted,
            '#' if !quoted => return &line[line[..i].trim_end().len()..],
            _ => {}
        }
    }
    ""
}

/// `text` with `key` set to `value` (a TOML value: `true`, `12`, `"hover"`).
///
/// - A line that already sets the key is changed in place, keeping its comment.
/// - Else a commented-out `# key = ...` line becomes the setting.
/// - Else the setting is added after the last flat setting.
///
/// The result is checked like a config file is when mittens starts; if it
/// wouldn't load, nothing is changed and the reason comes back.
pub fn set_key(text: &str, key: &str, value: &str) -> Result<String, String> {
    set_key_in(text, key, value, None)
}

/// Like [`set_key`], for a config file in the folder `dir` (a `theme` is
/// checked against the files in `dir\themes` too).
pub fn set_key_in(
    text: &str,
    key: &str,
    value: &str,
    dir: Option<&Path>,
) -> Result<String, String> {
    let lines: Vec<&str> = text.lines().collect();
    let end = flat_end(&lines);
    let flat = &lines[..end];
    let new_line = |old: &str| format!("{key} = {value}{}", trailing_comment(old));

    let mut out: Vec<String> = lines.iter().map(|l| l.to_string()).collect();
    if let Some(i) = flat.iter().position(|l| sets(l, key)) {
        out[i] = new_line(flat[i]);
    } else if let Some(i) = flat.iter().position(|l| commented(l, key)) {
        out[i] = format!("{key} = {value}");
    } else {
        // After the last line with a setting, so it lands with its neighbors
        // and not after the blank lines that lead into `[colors]`.
        let at = flat
            .iter()
            .rposition(|l| {
                let t = l.trim();
                !t.is_empty() && !t.starts_with('#')
            })
            .map_or(0, |i| i + 1);
        out.insert(at, format!("{key} = {value}"));
    }
    let mut result = out.join("\n");
    if text.ends_with('\n') || text.is_empty() {
        result.push('\n');
    }
    parse_in(&result, dir)?;
    Ok(result)
}

/// Save `key = value` in the config file at `path`. A missing file starts from
/// the template, so the user gets the comments too.
pub fn save_key(path: &Path, key: &str, value: &str) -> Result<(), String> {
    let text = match std::fs::read_to_string(path) {
        Ok(t) => t,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => DEFAULT_CONFIG.to_string(),
        Err(e) => return Err(format!("can't read {}: {e}", path.display())),
    };
    let text = set_key_in(&text, key, value, path.parent())?;
    if let Some(dir) = path.parent() {
        let _ = std::fs::create_dir_all(dir);
    }
    // Write next to it and rename, so a crash never leaves half a file.
    let tmp = path.with_extension("toml.tmp");
    std::fs::write(&tmp, text).map_err(|e| format!("can't write {}: {e}", tmp.display()))?;
    std::fs::rename(&tmp, path).map_err(|e| format!("can't replace {}: {e}", path.display()))
}

/// `text` as a TOML string: in quotes, with `\` and `"` escaped.
pub fn toml_string(text: &str) -> String {
    let mut out = String::from("\"");
    for c in text.chars() {
        match c {
            '\\' => out.push_str("\\\\"),
            '"' => out.push_str("\\\""),
            c if c.is_control() => out.push(' '),
            c => out.push(c),
        }
    }
    out.push('"');
    out
}

/// Create the config file with its comments, if there is none yet, and set
/// `shell` in it when one is given. This is what the installer calls. A file
/// that exists is never touched: it is the user's. Returns whether the file
/// was created.
pub fn init(path: &Path, shell: Option<&str>) -> Result<bool, String> {
    if path.exists() {
        return Ok(false);
    }
    match shell {
        Some(shell) => save_key(path, "shell", &toml_string(shell))?,
        None => {
            if let Some(dir) = path.parent() {
                let _ = std::fs::create_dir_all(dir);
            }
            std::fs::write(path, DEFAULT_CONFIG)
                .map_err(|e| format!("can't write {}: {e}", path.display()))?;
        }
    }
    Ok(true)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::config::{Config, TabBarMode, TitleBarMode, parse};

    fn scratch(name: &str) -> std::path::PathBuf {
        let dir = std::env::temp_dir().join(format!("mittens-init-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        dir
    }

    #[test]
    fn init_writes_the_template_with_the_chosen_shell() {
        let dir = scratch("shell");
        let path = dir.join("config.toml");
        assert_eq!(init(&path, Some("zsh")), Ok(true));
        let text = std::fs::read_to_string(&path).unwrap();
        assert!(text.contains("shell = \"zsh\""), "{text}");
        assert!(text.contains("# font_size") || text.contains("font_size ="));
        assert_eq!(parse(&text).unwrap().shell.program, "zsh");
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn init_without_a_shell_is_the_template() {
        let dir = scratch("plain");
        let path = dir.join("sub").join("config.toml");
        assert_eq!(init(&path, None), Ok(true));
        assert_eq!(std::fs::read_to_string(&path).unwrap(), DEFAULT_CONFIG);
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn init_never_touches_a_file_that_exists() {
        let dir = scratch("keep");
        std::fs::create_dir_all(&dir).unwrap();
        let path = dir.join("config.toml");
        std::fs::write(&path, "font_size = 19\n").unwrap();
        assert_eq!(init(&path, Some("fish")), Ok(false));
        assert_eq!(std::fs::read_to_string(&path).unwrap(), "font_size = 19\n");
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn a_shell_path_is_quoted_so_the_file_still_loads() {
        let quoted = toml_string(r"C:\Program Files\PowerShell\7\pwsh.exe");
        assert_eq!(quoted, r#""C:\\Program Files\\PowerShell\\7\\pwsh.exe""#);
        let cfg = parse(&format!("shell = {quoted}")).unwrap();
        assert_eq!(cfg.shell.program, r"C:\Program Files\PowerShell\7\pwsh.exe");
        assert_eq!(toml_string("a\"b"), r#""a\"b""#);
    }

    #[test]
    fn changes_a_line_in_place_and_keeps_its_comment() {
        let text = "font_size = 12 # my size\ntab_bar = \"auto\"\n";
        let out = set_key(text, "tab_bar", "\"always\"").unwrap();
        assert_eq!(out, "font_size = 12 # my size\ntab_bar = \"always\"\n");
        let out = set_key(text, "font_size", "14").unwrap();
        assert_eq!(out, "font_size = 14 # my size\ntab_bar = \"auto\"\n");
    }

    #[test]
    fn a_hash_inside_a_string_is_not_a_comment() {
        let text = "font_family = \"Fira #1\" # note\n";
        let out = set_key(text, "font_family", "\"Cascadia Mono\"").unwrap();
        assert_eq!(out, "font_family = \"Cascadia Mono\" # note\n");
    }

    #[test]
    fn a_commented_setting_is_turned_on_where_it_stands() {
        let text = "font_size = 12\n# shell = \"zsh\"\ntab_bar = \"auto\"\n";
        let out = set_key(text, "shell", "\"bash\"").unwrap();
        assert_eq!(
            out,
            "font_size = 12\nshell = \"bash\"\ntab_bar = \"auto\"\n"
        );
    }

    #[test]
    fn a_new_setting_goes_after_the_flat_ones_and_before_the_tables() {
        let text = "font_size = 12\n\n[colors]\nbackground = \"#000000\"\n";
        let out = set_key(text, "tab_bar", "\"never\"").unwrap();
        assert_eq!(
            out,
            "font_size = 12\ntab_bar = \"never\"\n\n[colors]\nbackground = \"#000000\"\n"
        );
        let cfg = parse(&out).unwrap();
        assert_eq!(cfg.window.tab_bar, TabBarMode::Never);
    }

    #[test]
    fn works_on_an_empty_file() {
        let out = set_key("", "title_bar", "\"native\"").unwrap();
        assert_eq!(parse(&out).unwrap().window.title_bar, TitleBarMode::Native);
    }

    #[test]
    fn a_key_in_a_table_is_not_the_flat_key() {
        // The same name under [keys] is a shortcut, not the setting.
        let text = "tab_bar = \"auto\"\n\n[keys]\ntab_bar = \"ctrl+b\"\n";
        let out = set_key(text, "tab_bar", "\"never\"").unwrap();
        assert_eq!(out, "tab_bar = \"never\"\n\n[keys]\ntab_bar = \"ctrl+b\"\n");
    }

    #[test]
    fn refuses_a_value_that_would_break_the_file() {
        let text = "font_size = 12\n";
        let err = set_key(text, "tab_bar", "\"sometimes\"").unwrap_err();
        assert!(err.contains("tab_bar"), "{err}");
        let err = set_key(text, "no_such_setting", "1").unwrap_err();
        assert!(err.contains("no_such_setting"), "{err}");
    }

    #[test]
    fn the_template_stays_valid_after_every_menu_setting() {
        for (key, value) in [
            ("tab_bar", "\"always\""),
            ("title_bar", "\"native\""),
            ("cursor_trail", "0"),
            ("copy_on_select", "true"),
        ] {
            let out = set_key(DEFAULT_CONFIG, key, value).unwrap();
            assert!(parse(&out).is_ok(), "{key}");
            // Only that one line changed, the comments are all still there.
            assert_eq!(out.lines().count(), DEFAULT_CONFIG.lines().count(), "{key}");
        }
        let out = set_key(DEFAULT_CONFIG, "title_bar", "\"native\"").unwrap();
        let cfg: Config = parse(&out).unwrap();
        assert_eq!(cfg.window.title_bar, TitleBarMode::Native);
    }

    #[test]
    fn save_key_creates_the_file_from_the_template() {
        let dir = std::env::temp_dir().join(format!("mittens-edit-{}", std::process::id()));
        let path = dir.join("config.toml");
        let _ = std::fs::remove_dir_all(&dir);
        save_key(&path, "title_bar", "\"native\"").unwrap();
        let text = std::fs::read_to_string(&path).unwrap();
        assert!(text.contains("# ")); // the template's comments came along
        assert_eq!(parse(&text).unwrap().window.title_bar, TitleBarMode::Native);
        // Saving again changes the same line.
        save_key(&path, "title_bar", "\"hover\"").unwrap();
        let text = std::fs::read_to_string(&path).unwrap();
        let lines = text
            .lines()
            .filter(|l| l.starts_with("title_bar ="))
            .count();
        assert_eq!(lines, 1);
        assert_eq!(parse(&text).unwrap().window.title_bar, TitleBarMode::Hover);
        let _ = std::fs::remove_dir_all(&dir);
    }
}
