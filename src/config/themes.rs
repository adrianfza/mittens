//! Color themes: the ones that come with mittens, and your own.
//!
//! `theme = "nord"` in the config picks one. A theme sets the foreground,
//! background, cursor and the 16 palette colors; whatever the `[colors]` table
//! says is put on top of it, so a theme can be tweaked one color at a time.
//!
//! Your own themes are files in `themes\` next to the config file
//! (`%APPDATA%\mittens\themes\mine.toml` is `theme = "mine"`). A theme file
//! has the same entries as the `[colors]` table, with no table header.

use super::colors::{ColorOverrides, ColorSettings, Hex};
use std::path::{Path, PathBuf};

settings! {
    /// Which color theme to use.
    ThemeSettings {
        /// The name of a bundled theme, of a file in `themes\`, or a path to a
        /// theme file. Empty: mittens' own colors.
        name: String, "theme", String::new();
    }
}

/// A theme that comes with mittens.
pub struct Builtin {
    pub name: &'static str,
    /// Whether the background is light (the menu groups them).
    pub light: bool,
    foreground: &'static str,
    background: &'static str,
    cursor: &'static str,
    /// black, red, green, yellow, blue, magenta, cyan, white, then bright.
    palette: [&'static str; 16],
}

impl Builtin {
    pub fn colors(&self) -> ColorSettings {
        let c = |s: &str| Hex::parse(s).expect("built-in theme color");
        ColorSettings {
            foreground: c(self.foreground),
            background: c(self.background),
            cursor: c(self.cursor),
            palette: self.palette.map(c),
        }
    }
}

/// The themes that come with mittens, dark ones first. The colors are the
/// ones each project publishes for terminals.
pub const BUILTIN: &[Builtin] = &[
    Builtin {
        name: "catppuccin-mocha",
        light: false,
        foreground: "#cdd6f4",
        background: "#1e1e2e",
        cursor: "#f5e0dc",
        palette: [
            "#45475a", "#f38ba8", "#a6e3a1", "#f9e2af", "#89b4fa", "#f5c2e7", "#94e2d5", "#bac2de",
            "#585b70", "#f38ba8", "#a6e3a1", "#f9e2af", "#89b4fa", "#f5c2e7", "#94e2d5", "#a6adc8",
        ],
    },
    Builtin {
        name: "dracula",
        light: false,
        foreground: "#f8f8f2",
        background: "#282a36",
        cursor: "#f8f8f2",
        palette: [
            "#21222c", "#ff5555", "#50fa7b", "#f1fa8c", "#bd93f9", "#ff79c6", "#8be9fd", "#f8f8f2",
            "#6272a4", "#ff6e6e", "#69ff94", "#ffffa5", "#d6acff", "#ff92df", "#a4ffff", "#ffffff",
        ],
    },
    Builtin {
        name: "gruvbox-dark",
        light: false,
        foreground: "#ebdbb2",
        background: "#282828",
        cursor: "#ebdbb2",
        palette: [
            "#282828", "#cc241d", "#98971a", "#d79921", "#458588", "#b16286", "#689d6a", "#a89984",
            "#928374", "#fb4934", "#b8bb26", "#fabd2f", "#83a598", "#d3869b", "#8ec07c", "#ebdbb2",
        ],
    },
    Builtin {
        name: "kanagawa",
        light: false,
        foreground: "#dcd7ba",
        background: "#1f1f28",
        cursor: "#c8c093",
        palette: [
            "#090618", "#c34043", "#76946a", "#c0a36e", "#7e9cd8", "#957fb8", "#6a9589", "#c8c093",
            "#727169", "#e82424", "#98bb6c", "#e6c384", "#7fb4ca", "#938aa9", "#7aa89f", "#dcd7ba",
        ],
    },
    Builtin {
        name: "nord",
        light: false,
        foreground: "#d8dee9",
        background: "#2e3440",
        cursor: "#d8dee9",
        palette: [
            "#3b4252", "#bf616a", "#a3be8c", "#ebcb8b", "#81a1c1", "#b48ead", "#88c0d0", "#e5e9f0",
            "#4c566a", "#bf616a", "#a3be8c", "#ebcb8b", "#81a1c1", "#b48ead", "#8fbcbb", "#eceff4",
        ],
    },
    Builtin {
        name: "one-dark",
        light: false,
        foreground: "#abb2bf",
        background: "#282c34",
        cursor: "#528bff",
        palette: [
            "#3f4451", "#e06c75", "#98c379", "#e5c07b", "#61afef", "#c678dd", "#56b6c2", "#abb2bf",
            "#4f5666", "#ff616e", "#a5e075", "#f0a45d", "#4dc4ff", "#de73ff", "#4cd1e0", "#e6e6e6",
        ],
    },
    Builtin {
        name: "rose-pine",
        light: false,
        foreground: "#e0def4",
        background: "#191724",
        cursor: "#e0def4",
        palette: [
            "#26233a", "#eb6f92", "#31748f", "#f6c177", "#9ccfd8", "#c4a7e7", "#ebbcba", "#e0def4",
            "#6e6a86", "#eb6f92", "#31748f", "#f6c177", "#9ccfd8", "#c4a7e7", "#ebbcba", "#e0def4",
        ],
    },
    Builtin {
        name: "solarized-dark",
        light: false,
        foreground: "#839496",
        background: "#002b36",
        cursor: "#93a1a1",
        // Bright black is base01 and not base03 (the background), so text
        // that programs dim with it, like shell suggestions, stays readable.
        palette: [
            "#073642", "#dc322f", "#859900", "#b58900", "#268bd2", "#d33682", "#2aa198", "#eee8d5",
            "#586e75", "#cb4b16", "#859900", "#b58900", "#268bd2", "#6c71c4", "#2aa198", "#fdf6e3",
        ],
    },
    Builtin {
        name: "tokyo-night",
        light: false,
        foreground: "#c0caf5",
        background: "#1a1b26",
        cursor: "#c0caf5",
        palette: [
            "#15161e", "#f7768e", "#9ece6a", "#e0af68", "#7aa2f7", "#bb9af7", "#7dcfff", "#a9b1d6",
            "#414868", "#f7768e", "#9ece6a", "#e0af68", "#7aa2f7", "#bb9af7", "#7dcfff", "#c0caf5",
        ],
    },
    Builtin {
        name: "catppuccin-latte",
        light: true,
        foreground: "#4c4f69",
        background: "#eff1f5",
        cursor: "#dc8a78",
        palette: [
            "#5c5f77", "#d20f39", "#40a02b", "#df8e1d", "#1e66f5", "#ea76cb", "#179299", "#acb0be",
            "#6c6f85", "#d20f39", "#40a02b", "#df8e1d", "#1e66f5", "#ea76cb", "#179299", "#bcc0cc",
        ],
    },
    Builtin {
        name: "gruvbox-light",
        light: true,
        foreground: "#3c3836",
        background: "#fbf1c7",
        cursor: "#3c3836",
        palette: [
            "#fbf1c7", "#cc241d", "#98971a", "#d79921", "#458588", "#b16286", "#689d6a", "#7c6f64",
            "#928374", "#9d0006", "#79740e", "#b57614", "#076678", "#8f3f71", "#427b58", "#3c3836",
        ],
    },
    Builtin {
        name: "one-light",
        light: true,
        foreground: "#383a42",
        background: "#fafafa",
        cursor: "#526fff",
        palette: [
            "#383a42", "#e45649", "#50a14f", "#c18401", "#4078f2", "#a626a4", "#0184bc", "#a0a1a7",
            "#4f525e", "#e06c75", "#98c379", "#e5c07b", "#61afef", "#c678dd", "#56b6c2", "#ffffff",
        ],
    },
    Builtin {
        name: "solarized-light",
        light: true,
        foreground: "#657b83",
        background: "#fdf6e3",
        cursor: "#586e75",
        palette: [
            "#073642", "#dc322f", "#859900", "#b58900", "#268bd2", "#d33682", "#2aa198", "#eee8d5",
            "#586e75", "#cb4b16", "#859900", "#b58900", "#268bd2", "#6c71c4", "#2aa198", "#fdf6e3",
        ],
    },
];

/// The names of the bundled themes.
pub fn names() -> impl Iterator<Item = &'static str> {
    BUILTIN.iter().map(|t| t.name)
}

/// Names compare without caring about case, and `_` or a space counts as `-`.
fn same_name(a: &str, b: &str) -> bool {
    let norm = |s: &str| s.trim().to_lowercase().replace(['_', ' '], "-");
    norm(a) == norm(b)
}

/// The bundled theme called `name`.
pub fn builtin(name: &str) -> Option<&'static Builtin> {
    BUILTIN.iter().find(|t| same_name(t.name, name))
}

/// Where your own themes live: `themes\` next to the config file.
pub fn user_dir(config_dir: &Path) -> PathBuf {
    config_dir.join("themes")
}

fn looks_like_a_path(name: &str) -> bool {
    name.contains(['/', '\\']) || name.to_lowercase().ends_with(".toml")
}

/// Read a theme file: the entries of a `[colors]` table, on top of mittens'
/// own colors.
fn read_file(path: &Path) -> Result<ColorSettings, String> {
    let text = std::fs::read_to_string(path)
        .map_err(|e| format!("can't read the theme {}: {e}", path.display()))?;
    let overrides: ColorOverrides =
        toml::from_str(&text).map_err(|e| format!("theme file {}: {e}", path.display()))?;
    Ok(overrides.apply(ColorSettings::default()))
}

/// The colors of the theme called `name`. `config_dir` is the folder of the
/// config file, where your own themes are looked for first.
pub fn find(name: &str, config_dir: Option<&Path>) -> Result<ColorSettings, String> {
    if looks_like_a_path(name) {
        let path = Path::new(name);
        let full = match config_dir {
            Some(dir) if path.is_relative() => dir.join(path),
            _ => path.to_path_buf(),
        };
        return read_file(&full);
    }
    if let Some(dir) = config_dir {
        let file = user_dir(dir).join(format!("{}.toml", name.trim()));
        if file.is_file() {
            return read_file(&file);
        }
    }
    if let Some(t) = builtin(name) {
        return Ok(t.colors());
    }
    let list: Vec<&str> = names().collect();
    let near = super::closest(&name.to_lowercase(), &list)
        .map(|n| format!(", did you mean `{n}`?"))
        .unwrap_or_default();
    Err(format!(
        "unknown theme `{name}`{near} (the bundled ones are {}; your own go in a `themes` folder next to the config file)",
        list.join(", ")
    ))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_bundled_theme_is_complete_and_valid() {
        for t in BUILTIN {
            // `colors()` panics on a malformed color.
            let c = t.colors();
            assert_ne!(c.foreground, c.background, "{}", t.name);
            assert!(!t.name.contains(' ') && t.name == t.name.to_lowercase());
        }
    }

    #[test]
    fn names_are_unique() {
        let mut seen = std::collections::BTreeSet::new();
        for n in names() {
            assert!(seen.insert(n), "{n} twice");
        }
        assert!(seen.len() >= 10);
    }

    #[test]
    fn light_themes_have_light_backgrounds() {
        let lum = |h: Hex| 0.299 * h.r as f32 + 0.587 * h.g as f32 + 0.114 * h.b as f32;
        for t in BUILTIN {
            let c = t.colors();
            assert_eq!(t.light, lum(c.background) > 128.0, "{}", t.name);
            // The text can be read against the background.
            assert!(
                (lum(c.foreground) - lum(c.background)).abs() > 60.0,
                "{}",
                t.name
            );
        }
    }

    /// Text colors people see most (ANSI 1 to 6, normal and bright) must not
    /// vanish into the background.
    #[test]
    fn the_ansi_colors_show_up_on_the_background() {
        let lum = |h: Hex| 0.299 * h.r as f32 + 0.587 * h.g as f32 + 0.114 * h.b as f32;
        for t in BUILTIN {
            let c = t.colors();
            for i in (1..7).chain(9..15) {
                let d = (lum(c.palette[i]) - lum(c.background)).abs();
                assert!(d > 25.0, "{}: color {i} is hard to see ({d:.0})", t.name);
            }
        }
    }

    #[test]
    fn lookup_ignores_case_and_separators() {
        assert!(builtin("Nord").is_some());
        assert!(builtin("tokyo_night").is_some());
        assert!(builtin("Catppuccin Mocha").is_some());
        assert!(builtin("nope").is_none());
    }

    #[test]
    fn unknown_themes_get_a_hint_and_a_list() {
        let e = find("catpuccin-mocha", None).unwrap_err();
        assert!(e.contains("did you mean `catppuccin-mocha`"), "{e}");
        assert!(e.contains("nord") && e.contains("themes"), "{e}");
    }

    #[test]
    fn your_own_theme_files_win_over_bundled_ones() {
        let dir = std::env::temp_dir().join(format!("mittens-themes-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(user_dir(&dir)).unwrap();
        std::fs::write(
            user_dir(&dir).join("nord.toml"),
            "background = \"#000001\"\ncolor1 = \"#ff0000\"\n",
        )
        .unwrap();
        std::fs::write(user_dir(&dir).join("mine.toml"), "foreground = \"#123456\"").unwrap();

        let nord = find("nord", Some(&dir)).unwrap();
        assert_eq!(nord.background, Hex::parse("#000001").unwrap());
        assert_eq!(nord.palette[1], Hex::parse("#ff0000").unwrap());

        let mine = find("mine", Some(&dir)).unwrap();
        assert_eq!(mine.foreground, Hex::parse("#123456").unwrap());
        // What the file leaves out is mittens' own.
        assert_eq!(mine.background, ColorSettings::default().background);

        // By path, relative to the config folder.
        assert!(find("themes/mine.toml", Some(&dir)).is_ok());
        let e = find("themes/gone.toml", Some(&dir)).unwrap_err();
        assert!(e.contains("can't read the theme"), "{e}");

        std::fs::write(user_dir(&dir).join("bad.toml"), "foreground = \"red\"").unwrap();
        let e = find("bad", Some(&dir)).unwrap_err();
        assert!(e.contains("bad.toml") && e.contains("not a color"), "{e}");
        let _ = std::fs::remove_dir_all(&dir);
    }
}
