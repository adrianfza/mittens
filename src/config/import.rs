//! Bringing in a color theme from another terminal: kitty's `.conf` theme files.

use super::themes;
use std::path::{Path, PathBuf};

const KEYS: [&str; 19] = [
    "foreground",
    "background",
    "cursor",
    "color0",
    "color1",
    "color2",
    "color3",
    "color4",
    "color5",
    "color6",
    "color7",
    "color8",
    "color9",
    "color10",
    "color11",
    "color12",
    "color13",
    "color14",
    "color15",
];

fn six_digits(value: &str) -> Option<String> {
    let digits = value.strip_prefix('#')?;
    if !digits.chars().all(|c| c.is_ascii_hexdigit()) {
        return None;
    }
    match digits.len() {
        6 => Some(digits.to_ascii_lowercase()),
        3 => Some(
            digits
                .chars()
                .flat_map(|c| [c, c])
                .collect::<String>()
                .to_ascii_lowercase(),
        ),
        _ => None,
    }
}

/// A mittens theme file made from the text of a kitty theme file. The last line for a key wins,
/// like in kitty; keys that mittens has no use for are skipped.
pub fn from_kitty(text: &str) -> Result<String, String> {
    let text = text.strip_prefix('\u{feff}').unwrap_or(text);
    let mut found: [Option<String>; KEYS.len()] = Default::default();
    for (i, line) in text.lines().enumerate() {
        let line = line.trim();
        if line.is_empty() || line.starts_with('#') {
            continue;
        }
        let Some((key, value)) = line.split_once(char::is_whitespace) else {
            continue;
        };
        let Some(slot) = KEYS.iter().position(|k| *k == key) else {
            continue;
        };
        let value = value.trim();
        if key == "cursor" && value.eq_ignore_ascii_case("none") {
            continue;
        }
        let digits = six_digits(value).ok_or_else(|| {
            format!(
                "line {}: {key} is {value:?}, not a color like #1e1e2e",
                i + 1
            )
        })?;
        found[slot] = Some(digits);
    }
    if found.iter().all(Option::is_none) {
        return Err(
            "no colors found; a kitty theme has lines like `foreground #dddddd` and \
                    `color1 #cc0000`"
                .into(),
        );
    }
    let mut out = String::new();
    for (key, digits) in KEYS.iter().zip(&found) {
        if let Some(digits) = digits {
            out += &format!("{key} = \"#{digits}\"\n");
        }
    }
    Ok(out)
}

/// The name a theme gets from the name of its file: lower case, letters and digits, `-` between.
pub fn theme_name(source: &Path) -> String {
    let stem = source
        .file_stem()
        .map(|s| s.to_string_lossy().to_lowercase())
        .unwrap_or_default();
    let mut name = String::new();
    for c in stem.chars() {
        if c.is_alphanumeric() {
            name.push(c);
        } else if !name.ends_with('-') {
            name.push('-');
        }
    }
    let name = name.trim_matches('-');
    if name.is_empty() {
        "imported".into()
    } else {
        name.into()
    }
}

/// Reads the kitty theme at `source` and writes it as a theme in the `themes` folder next to
/// the config file. Never replaces a theme that is already there. Returns the name to put after
/// `theme =` and where the file went.
pub fn import_kitty(source: &Path, config_path: &Path) -> Result<(String, PathBuf), String> {
    let text = std::fs::read_to_string(source)
        .map_err(|e| format!("can't read {}: {e}", source.display()))?;
    let theme = from_kitty(&text).map_err(|e| format!("{}: {e}", source.display()))?;
    let name = theme_name(source);
    let dir = themes::user_dir(config_path.parent().unwrap_or(Path::new("")));
    let target = dir.join(format!("{name}.toml"));
    if target.exists() {
        return Err(format!(
            "{} is already there; delete it first, or rename the file you are importing",
            target.display()
        ));
    }
    std::fs::create_dir_all(&dir).map_err(|e| format!("can't create {}: {e}", dir.display()))?;
    std::fs::write(&target, theme).map_err(|e| format!("can't write {}: {e}", target.display()))?;
    Ok((name, target))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::config::colors::{ColorOverrides, Hex};

    const KITTY: &str = "\
## name: Demo
## author: someone
# The basic colors
foreground              #c0caf5
background              #1a1b26
selection_foreground    #c0caf5
selection_background    #33467c
cursor                  #c0caf5
cursor_text_color       #1a1b26
url_color               #73daca

# The 16 colors
color0  #15161e
color1  #f7768e
color8  #414868
color15 #c0caf5
";

    fn read(theme: &str) -> ColorOverrides {
        toml::from_str(theme).unwrap()
    }

    #[test]
    fn the_colors_of_a_kitty_theme_come_across() {
        let t = read(&from_kitty(KITTY).unwrap());
        assert_eq!(t.foreground, Hex::parse("#c0caf5").ok());
        assert_eq!(t.background, Hex::parse("#1a1b26").ok());
        assert_eq!(t.cursor, Hex::parse("#c0caf5").ok());
        assert_eq!(t.color0, Hex::parse("#15161e").ok());
        assert_eq!(t.color1, Hex::parse("#f7768e").ok());
        assert_eq!(t.color8, Hex::parse("#414868").ok());
        assert_eq!(t.color15, Hex::parse("#c0caf5").ok());
        assert_eq!(t.color2, None);
    }

    #[test]
    fn keys_mittens_has_no_use_for_are_skipped() {
        let out = from_kitty(KITTY).unwrap();
        assert!(!out.contains("selection") && !out.contains("url"), "{out}");
        assert_eq!(out.lines().count(), 7);
    }

    #[test]
    fn the_last_line_for_a_key_wins() {
        let out = from_kitty("foreground #111111\nforeground #222222\n").unwrap();
        assert_eq!(out, "foreground = \"#222222\"\n");
    }

    #[test]
    fn short_colors_and_capitals_are_written_out() {
        let out = from_kitty("background #ABC\ncolor1 #FF00AA\n").unwrap();
        assert_eq!(out, "background = \"#aabbcc\"\ncolor1 = \"#ff00aa\"\n");
    }

    #[test]
    fn a_comment_line_is_not_a_color() {
        let out = from_kitty("# foreground #ffffff\nbackground #000000\n").unwrap();
        assert_eq!(out, "background = \"#000000\"\n");
    }

    #[test]
    fn a_cursor_of_none_is_left_to_the_theme_it_goes_on() {
        assert_eq!(
            from_kitty("cursor none\nbackground #000000\n").unwrap(),
            "background = \"#000000\"\n"
        );
    }

    #[test]
    fn windows_line_ends_and_a_byte_order_mark_are_fine() {
        let out = from_kitty("\u{feff}foreground #111111\r\nbackground #222222\r\n").unwrap();
        assert_eq!(out, "foreground = \"#111111\"\nbackground = \"#222222\"\n");
    }

    #[test]
    fn a_bad_color_names_its_line() {
        let e = from_kitty("foreground #111111\ncolor3 red\n").unwrap_err();
        assert!(
            e.contains("line 2") && e.contains("color3") && e.contains("red"),
            "{e}"
        );
        let e = from_kitty("color3 #12345\n").unwrap_err();
        assert!(e.contains("line 1"), "{e}");
        assert!(from_kitty("color3 #12345g\n").is_err());
    }

    #[test]
    fn a_file_without_colors_is_refused() {
        let e = from_kitty("font_size 12\n").unwrap_err();
        assert!(e.contains("no colors found"), "{e}");
        assert!(from_kitty("").is_err());
    }

    #[test]
    fn a_file_for_another_terminal_gives_nothing_to_import() {
        assert!(from_kitty("[colors.primary]\nbackground = \"#000000\"\n").is_err());
    }

    #[test]
    fn names_come_from_the_file_name() {
        let name = |s: &str| theme_name(Path::new(s));
        assert_eq!(name("Catppuccin-Mocha.conf"), "catppuccin-mocha");
        assert_eq!(name("Tokyo Night  (Storm).conf"), "tokyo-night-storm");
        assert_eq!(name("Zenbones_Dark.conf"), "zenbones-dark");
        assert_eq!(name("---.conf"), "imported");
        assert_eq!(name(""), "imported");
    }

    #[test]
    fn an_imported_theme_is_found_by_its_name() {
        let dir = std::env::temp_dir().join(format!("mittens-import-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let source = dir.join("Demo Night.conf");
        std::fs::write(&source, KITTY).unwrap();
        let config = dir.join("config.toml");

        let (name, file) = import_kitty(&source, &config).unwrap();
        assert_eq!(name, "demo-night");
        assert_eq!(file, dir.join("themes").join("demo-night.toml"));
        let colors = themes::find(&name, Some(&dir)).unwrap();
        assert_eq!(colors.background, Hex::parse("#1a1b26").unwrap());
        assert_eq!(colors.palette[1], Hex::parse("#f7768e").unwrap());

        let e = import_kitty(&source, &config).unwrap_err();
        assert!(e.contains("already there"), "{e}");
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn a_missing_or_bad_source_changes_nothing() {
        let dir = std::env::temp_dir().join(format!("mittens-import-bad-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let config = dir.join("config.toml");
        let e = import_kitty(&dir.join("gone.conf"), &config).unwrap_err();
        assert!(e.contains("can't read"), "{e}");
        let bad = dir.join("bad.conf");
        std::fs::write(&bad, "color1 nope\n").unwrap();
        assert!(import_kitty(&bad, &config).is_err());
        assert!(!dir.join("themes").exists());
        let _ = std::fs::remove_dir_all(&dir);
    }
}
