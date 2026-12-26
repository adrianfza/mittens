//! "Open mittens here" in Explorer's right-click menu: what the entry is made of, and the folder
//! `--directory` starts in.

use std::path::{Path, PathBuf};

pub const LABEL: &str = "Open mittens here";

/// The keys of the entry below `HKEY_CURRENT_USER`: on a folder, inside a folder and on a drive.
pub const KEYS: [&str; 3] = [
    r"Software\Classes\Directory\shell\mittens",
    r"Software\Classes\Directory\Background\shell\mittens",
    r"Software\Classes\Drive\shell\mittens",
];

/// Every value of the entry as `(key, value name, value)`; the empty name is a key's default value.
/// The `\.` after the folder keeps the backslash of a drive from swallowing the closing quote.
pub fn values(exe: &str) -> Vec<(String, &'static str, String)> {
    KEYS.iter()
        .flat_map(|key| {
            [
                (key.to_string(), "", LABEL.to_string()),
                (key.to_string(), "Icon", format!("\"{exe}\",0")),
                (
                    format!("{key}\\command"),
                    "",
                    format!("\"{exe}\" --directory \"%V\\.\""),
                ),
            ]
        })
        .collect()
}

/// The folder `--directory` asks for, made absolute; `None` when there is no such folder.
pub fn folder(given: &Path) -> Option<PathBuf> {
    std::path::absolute(given).ok().filter(|path| path.is_dir())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_entry_has_a_name_an_icon_and_a_command_on_each_key() {
        let values = values(r"C:\apps\mittens.exe");
        assert_eq!(values.len(), KEYS.len() * 3);
        assert_eq!(
            values[0],
            (KEYS[0].to_string(), "", "Open mittens here".into())
        );
        assert_eq!(values[1].2, r#""C:\apps\mittens.exe",0"#);
        assert_eq!(values[2].0, format!("{}\\command", KEYS[0]));
        assert_eq!(values[2].2, r#""C:\apps\mittens.exe" --directory "%V\.""#);
    }

    #[test]
    fn only_a_folder_that_is_there_is_started_in() {
        let here = std::env::current_dir().unwrap();
        assert_eq!(folder(Path::new("src")), Some(here.join("src")));
        let dotted = here.join("src").join(".");
        assert_eq!(folder(&dotted), Some(here.join("src")));
        assert_eq!(folder(Path::new("no-such-folder")), None);
        assert_eq!(folder(Path::new("Cargo.toml")), None);
        assert_eq!(folder(Path::new("")), None);
    }
}
