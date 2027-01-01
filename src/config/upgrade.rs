use std::path::Path;

const HEADER: &str = "terminal config";
const MARKER: &str = "# mittens changed the old default cursor (block) to a thin line; the file as it was is config.toml.bak";

const OLD_RIGHT_CLICK: [&str; 3] = [
    "# What a right click does: \"paste\" (it copies the selection first, if there",
    "# is one) or \"none\".",
    "right_click = \"paste\"",
];
const NEW_RIGHT_CLICK: [&str; 4] = [
    "# What a right click does: \"menu\" (copy, paste, split, theme, settings...),",
    "# \"paste\" (it copies the selection first, if there is one) or \"none\". In a",
    "# program that uses the mouse, hold Shift.",
    "right_click = \"menu\"",
];

/// Turns on the right-click menu in a file that still has the line the old template wrote. The
/// comment above it changes too, so a later `right_click = "paste"` of yours is kept.
pub fn old_right_click_default(path: &Path) -> Option<String> {
    let text = std::fs::read_to_string(path).ok()?;
    let newline = if text.contains("\r\n") { "\r\n" } else { "\n" };
    let lines: Vec<&str> = text.lines().collect();
    let at = lines
        .windows(OLD_RIGHT_CLICK.len())
        .position(|w| w.iter().map(|l| l.trim_end()).eq(OLD_RIGHT_CLICK))?;
    let mut out: Vec<&str> = lines[..at].to_vec();
    out.extend(NEW_RIGHT_CLICK);
    out.extend(&lines[at + OLD_RIGHT_CLICK.len()..]);
    let mut out = out.join(newline);
    if text.ends_with('\n') {
        out.push_str(newline);
    }
    crate::config::parse_in(&out, path.parent()).ok()?;
    let backup = path.with_extension("toml.bak");
    if !backup.exists() && std::fs::copy(path, &backup).is_err() {
        return None;
    }
    std::fs::write(path, out).ok()?;
    Some(
        "a right click now opens a menu. To get paste back, choose it in Settings (Ctrl+Shift+,)"
            .to_string(),
    )
}

pub fn old_cursor_default(path: &Path) -> Option<String> {
    let text = std::fs::read_to_string(path).ok()?;
    let first = text.lines().next().unwrap_or_default();
    if !(first.starts_with("# ") && first.trim_end().ends_with(HEADER)) || text.contains(MARKER) {
        return None;
    }
    let mut table = String::new();
    let mut changed = false;
    let mut out = String::with_capacity(text.len() + MARKER.len() + 1);
    for line in text.split_inclusive('\n') {
        let trimmed = line.trim();
        if trimmed.starts_with('[') {
            table = trimmed.trim_matches(['[', ']']).to_string();
        }
        let is_old_style = table.is_empty()
            && trimmed.split_once('=').is_some_and(|(key, value)| {
                key.trim() == "cursor_style" && quoted(value) == Some("block")
            });
        if is_old_style {
            out += &line.replacen("block", "beam", 1);
            changed = true;
        } else {
            out += line;
        }
    }
    if !changed {
        return None;
    }
    let backup = path.with_extension("toml.bak");
    if !backup.exists() && std::fs::copy(path, &backup).is_err() {
        return None;
    }
    if !out.ends_with('\n') {
        out.push('\n');
    }
    out += MARKER;
    out.push('\n');
    std::fs::write(path, out).ok()?;
    Some(format!(
        "your config still had the old default cursor (a block), so it is now a thin line. The old file is saved as {}",
        backup.display()
    ))
}

fn quoted(value: &str) -> Option<&str> {
    value.trim_start().strip_prefix('"')?.split('"').next()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn scratch(name: &str) -> std::path::PathBuf {
        let dir =
            std::env::temp_dir().join(format!("mittens-upgrade-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        dir.join("config.toml")
    }

    fn old_file(style: &str) -> String {
        format!(
            "# mittens {HEADER}\nfont_size = 12\ncursor_style = \"{style}\"   # the shape\n[colors]\ncursor = \"#f2c66d\"\n"
        )
    }

    #[test]
    fn the_old_default_becomes_a_beam_once() {
        let path = scratch("once");
        std::fs::write(&path, old_file("block")).unwrap();
        assert!(old_cursor_default(&path).is_some());
        let text = std::fs::read_to_string(&path).unwrap();
        assert!(text.contains("cursor_style = \"beam\"   # the shape"));
        assert!(text.contains("font_size = 12"));
        assert!(text.contains(MARKER));
        assert_eq!(
            std::fs::read_to_string(path.with_extension("toml.bak")).unwrap(),
            old_file("block")
        );
        assert!(old_cursor_default(&path).is_none());
        std::fs::write(&path, text.replace("beam", "block")).unwrap();
        assert!(old_cursor_default(&path).is_none());
        assert!(crate::config::parse(&std::fs::read_to_string(&path).unwrap()).is_ok());
    }

    #[test]
    fn other_shapes_and_other_files_are_left_alone() {
        let path = scratch("other");
        std::fs::write(&path, old_file("underline")).unwrap();
        assert!(old_cursor_default(&path).is_none());
        std::fs::write(&path, "cursor_style = \"block\"\n").unwrap();
        assert!(old_cursor_default(&path).is_none());
        assert_eq!(
            std::fs::read_to_string(&path).unwrap(),
            "cursor_style = \"block\"\n"
        );
        assert!(old_cursor_default(&path.with_file_name("missing.toml")).is_none());
    }

    #[test]
    fn the_untouched_right_click_line_becomes_the_menu_once() {
        let path = scratch("right-click");
        for newline in ["\n", "\r\n"] {
            let mut old = vec!["font_size = 12"];
            old.extend(OLD_RIGHT_CLICK);
            old.extend(["smooth_scroll = true", ""]);
            let old = old.join(newline);
            std::fs::write(&path, &old).unwrap();
            assert!(old_right_click_default(&path).is_some());
            let text = std::fs::read_to_string(&path).unwrap();
            let cfg = crate::config::parse(&text).unwrap();
            assert_eq!(cfg.mouse.right_click, crate::config::RightClick::Menu);
            assert_eq!(cfg.font.size, 12.0);
            assert!(text.contains(&format!("smooth_scroll = true{newline}")));
            assert_eq!(text.contains('\r'), newline == "\r\n");
            assert!(old_right_click_default(&path).is_none());
            let chosen = crate::config::set_key(&text, "right_click", "\"paste\"").unwrap();
            std::fs::write(&path, &chosen).unwrap();
            assert!(old_right_click_default(&path).is_none());
        }
    }

    #[test]
    fn a_right_click_line_you_wrote_yourself_is_kept() {
        let path = scratch("own-right-click");
        for own in [
            "right_click = \"paste\"\n",
            "# mine\nright_click = \"paste\"\n",
            "right_click = \"none\"\n",
        ] {
            std::fs::write(&path, own).unwrap();
            assert!(old_right_click_default(&path).is_none(), "{own:?}");
            assert_eq!(std::fs::read_to_string(&path).unwrap(), own);
        }
    }

    #[test]
    fn the_new_template_is_left_alone() {
        let path = scratch("template");
        std::fs::write(&path, crate::config::DEFAULT_CONFIG).unwrap();
        assert!(old_right_click_default(&path).is_none());
        let block = NEW_RIGHT_CLICK.join("\n");
        assert!(crate::config::DEFAULT_CONFIG.contains(&block));
    }

    #[test]
    fn a_block_cursor_in_a_table_is_not_the_setting() {
        let path = scratch("table");
        std::fs::write(
            &path,
            format!("# mittens {HEADER}\n[keys]\ncursor_style = \"block\"\n"),
        )
        .unwrap();
        assert!(old_cursor_default(&path).is_none());
    }
}
