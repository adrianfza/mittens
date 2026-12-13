//! User configuration, loaded from `%APPDATA%\mittens\config.toml`.
//!
//! Every setting has a default, so an empty file (or no file) is valid. On
//! first launch the commented template in [`DEFAULT_CONFIG`] is written to disk
//! so the user has something to edit.
//!
//! The settings are split in groups, one struct each, like the option groups of
//! kitty. The file itself stays flat (`font_size = 12`), plus the tables
//! `[colors]` and `[keys]` and the list `[[profiles]]`.
//!
//! | group                    | in `Config`   | what it holds                              |
//! |--------------------------|---------------|--------------------------------------------|
//! | [`ShellSettings`]        | `shell`       | which shell, MSYS2 location                |
//! | [`FontSettings`]         | `font`        | font family, fallbacks, size               |
//! | [`TypographySettings`]   | `typography`  | line height, letter spacing                |
//! | [`WindowSettings`]       | `window`      | size, padding, title bar, tab bar          |
//! | [`CursorSettings`]       | `cursor`      | shape and the trail                        |
//! | [`MouseSettings`]        | `mouse`       | copy on select, right click                |
//! | [`TerminalSettings`]     | `terminal`    | scrollback, OSC 52, bell                   |
//! | [`RenderSettings`]       | `render`      | GPU or GDI                                 |
//! | [`ThemeSettings`]        | `theme`       | which color theme                          |
//! | [`ColorSettings`]        | `colors`      | the theme and `[colors]` put together      |
//! | [`Shortcuts`]            | `shortcuts`   | `[keys]`                                   |

#[macro_use]
mod group;

mod colors;
mod cursor;
mod edit;
mod font;
mod mouse;
pub mod profiles;
pub mod reload;
mod render;
mod shell;
mod shortcuts;
mod template;
mod terminal;
pub mod themes;
mod typography;
pub mod upgrade;
mod window;

pub use colors::{ColorOverrides, ColorSettings, Hex};
pub use cursor::{CursorSettings, CursorStyle, TrailColor};
pub use edit::{init, save_key, set_key, set_key_in, toml_string};
pub use font::FontSettings;
pub use mouse::{MouseSettings, RightClick};
pub use profiles::Profile;
pub use reload::{Changes, changes};
pub use render::{RenderSettings, RendererChoice};
pub use shell::ShellSettings;
pub use shortcuts::Shortcuts;
pub use template::DEFAULT_CONFIG;
pub use terminal::{BellMode, Osc52Mode, TerminalSettings};
pub use themes::ThemeSettings;
pub use typography::TypographySettings;
pub use window::{TabBarMode, TitleBarMode, WindowSettings};

use serde::Deserialize;
use std::fmt;
use std::path::{Path, PathBuf};

/// All the settings: one field per group.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Config {
    pub shell: ShellSettings,
    pub font: FontSettings,
    pub typography: TypographySettings,
    pub window: WindowSettings,
    pub cursor: CursorSettings,
    pub mouse: MouseSettings,
    pub terminal: TerminalSettings,
    pub render: RenderSettings,
    pub theme: ThemeSettings,
    pub colors: ColorSettings,
    pub shortcuts: Shortcuts,
    /// The `[[profiles]]` of the file.
    pub profiles: Vec<Profile>,
}

/// The two tables of the file.
#[derive(Deserialize, Default)]
#[serde(default)]
struct Tables {
    colors: ColorOverrides,
    keys: Shortcuts,
    profiles: Vec<Profile>,
}

/// Every flat key of the file, from all the groups.
pub fn known_keys() -> impl Iterator<Item = &'static str> {
    [
        ShellSettings::KEYS,
        FontSettings::KEYS,
        TypographySettings::KEYS,
        WindowSettings::KEYS,
        CursorSettings::KEYS,
        MouseSettings::KEYS,
        TerminalSettings::KEYS,
        RenderSettings::KEYS,
        ThemeSettings::KEYS,
    ]
    .into_iter()
    .flatten()
    .copied()
}

impl Config {
    /// Checks the values that have limits.
    pub fn validate(&self) -> Result<(), String> {
        profiles::validate(&self.profiles, &self.shell.default_profile)?;
        self.font.validate()?;
        self.typography.validate()?;
        self.window.validate()?;
        self.cursor.validate()
    }
}

/// Why the config could not be used. The terminal still starts with
/// defaults and prints this message at the top of the screen.
#[derive(Debug)]
pub struct ConfigError {
    pub path: PathBuf,
    pub message: String,
}

impl fmt::Display for ConfigError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}: {}", self.path.display(), self.message)
    }
}

/// The known key that `key` is most likely a typo of.
fn closest<'a>(key: &str, known: &[&'a str]) -> Option<&'a str> {
    let (distance, best) = known
        .iter()
        .map(|k| (edit_distance(key, k), *k))
        .min_by_key(|(d, _)| *d)?;
    (distance <= 2.max(key.len() / 4)).then_some(best)
}

/// Number of single-letter changes between two words.
fn edit_distance(a: &str, b: &str) -> usize {
    let b: Vec<char> = b.chars().collect();
    let mut row: Vec<usize> = (0..=b.len()).collect();
    for (i, ca) in a.chars().enumerate() {
        let mut diagonal = row[0];
        row[0] = i + 1;
        for (j, cb) in b.iter().enumerate() {
            let above = row[j + 1];
            row[j + 1] = (diagonal + usize::from(ca != *cb))
                .min(row[j] + 1)
                .min(above + 1);
            diagonal = above;
        }
    }
    row[b.len()]
}

/// Reads one group out of the file. Keys of other groups are ignored here;
/// `parse` looks for keys nobody owns. Reading the text again for each group
/// (it takes microseconds) keeps the line and column in error messages.
fn group<T: for<'de> Deserialize<'de>>(text: &str) -> Result<T, String> {
    toml::from_str(text).map_err(|e| e.to_string())
}

pub fn parse(text: &str) -> Result<Config, String> {
    parse_in(text, None)
}

/// Like [`parse`], for a config file in the folder `dir`: a `theme` is looked
/// for among the files of `dir\themes` too.
pub fn parse_in(text: &str, dir: Option<&Path>) -> Result<Config, String> {
    let table: toml::Table = text.parse().map_err(|e: toml::de::Error| e.to_string())?;
    let known: Vec<&str> = known_keys().collect();
    for key in table.keys() {
        if !matches!(key.as_str(), "colors" | "keys" | "profiles") && !known.contains(&key.as_str())
        {
            return Err(match closest(key, &known) {
                Some(near) => format!("unknown setting `{key}`, did you mean `{near}`?"),
                None => {
                    format!("unknown setting `{key}` (the template config lists every setting)")
                }
            });
        }
    }
    let tables: Tables = group(text)?;
    let theme: ThemeSettings = group(text)?;
    let base = if theme.name.trim().is_empty() {
        ColorSettings::default()
    } else {
        themes::find(&theme.name, dir)?
    };
    let cfg = Config {
        shell: group(text)?,
        font: group(text)?,
        typography: group(text)?,
        window: group(text)?,
        cursor: group(text)?,
        mouse: group(text)?,
        terminal: group(text)?,
        render: group(text)?,
        theme,
        colors: tables.colors.apply(base),
        shortcuts: tables.keys,
        profiles: tables.profiles,
    };
    cfg.validate()?;
    Ok(cfg)
}

/// `%APPDATA%\mittens\config.toml` on Windows, `~/.config/mittens/config.toml` elsewhere.
pub fn default_path() -> Option<PathBuf> {
    let base = std::env::var_os("APPDATA")
        .map(PathBuf::from)
        .or_else(|| std::env::var_os("XDG_CONFIG_HOME").map(PathBuf::from))
        .or_else(|| std::env::var_os("HOME").map(|h| PathBuf::from(h).join(".config")))?;
    Some(base.join("mittens").join("config.toml"))
}

/// Load the config. Never fails: problems are returned next to the defaults.
pub fn load(path: Option<&Path>) -> (Config, Option<ConfigError>) {
    let Some(path) = path.map(Path::to_path_buf).or_else(default_path) else {
        return (Config::default(), None);
    };
    match std::fs::read_to_string(&path) {
        Ok(text) => match parse_in(&text, path.parent()) {
            Ok(cfg) => (cfg, None),
            Err(message) => (Config::default(), Some(ConfigError { path, message })),
        },
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => {
            // First launch: drop the template so there is something to edit.
            if let Some(dir) = path.parent() {
                let _ = std::fs::create_dir_all(dir);
            }
            let _ = std::fs::write(&path, DEFAULT_CONFIG);
            (Config::default(), None)
        }
        Err(e) => (
            Config::default(),
            Some(ConfigError {
                path,
                message: e.to_string(),
            }),
        ),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn template_matches_defaults() {
        assert_eq!(parse(DEFAULT_CONFIG).unwrap(), Config::default());
    }

    /// Every key of every group is written in the template, so nothing is
    /// left undocumented.
    #[test]
    fn template_mentions_every_key() {
        for key in known_keys() {
            let assignment = format!("\n{key} = ");
            let commented = format!("\n# {key} = ");
            assert!(
                DEFAULT_CONFIG.contains(&assignment) || DEFAULT_CONFIG.contains(&commented),
                "`{key}` is not in the template"
            );
        }
    }

    #[test]
    fn no_key_belongs_to_two_groups() {
        let mut seen = std::collections::BTreeSet::new();
        for key in known_keys() {
            assert!(seen.insert(key), "`{key}` is in two groups");
        }
        assert!(!seen.contains("colors") && !seen.contains("keys"));
    }

    #[test]
    fn fallback_fonts_are_a_list() {
        let cfg = parse("fallback_fonts = [\"Segoe UI Symbol\", \"MS Gothic\"]").unwrap();
        assert_eq!(cfg.font.fallback, ["Segoe UI Symbol", "MS Gothic"]);
        assert!(parse("fallback_fonts = \"Segoe UI Symbol\"").is_err());
    }

    #[test]
    fn empty_file_is_all_defaults() {
        assert_eq!(parse("").unwrap(), Config::default());
    }

    #[test]
    fn partial_file_overrides_only_given_fields() {
        let cfg =
            parse("shell = \"pwsh\"\nfont_size = 14\n[colors]\nbackground = \"#000000\"").unwrap();
        assert_eq!(cfg.shell.program, "pwsh");
        assert_eq!(cfg.font.size, 14.0);
        assert_eq!(cfg.colors.background, Hex { r: 0, g: 0, b: 0 });
        assert_eq!(cfg.colors.foreground, ColorSettings::default().foreground);
        // Everything else is untouched.
        assert_eq!(cfg.window, WindowSettings::default());
        assert_eq!(cfg.cursor, CursorSettings::default());
    }

    #[test]
    fn each_group_reads_its_own_keys() {
        let cfg = parse(
            "msystem = \"MINGW64\"\nfont_family = \"Consolas\"\nline_height = 1.2\n\
             padding = 10\ncursor_style = \"beam\"\ncopy_on_select = true\n\
             scrollback = 500\nrenderer = \"gdi\"",
        )
        .unwrap();
        assert_eq!(cfg.shell.msystem, "MINGW64");
        assert_eq!(cfg.font.family, "Consolas");
        assert_eq!(cfg.typography.line_height, 1.2);
        assert_eq!(cfg.window.padding, 10);
        assert_eq!(cfg.cursor.style, CursorStyle::Beam);
        assert!(cfg.mouse.copy_on_select);
        assert_eq!(cfg.terminal.scrollback, 500);
        assert_eq!(cfg.render.renderer, RendererChoice::Gdi);
    }

    #[test]
    fn bad_values_are_reported() {
        assert!(parse("font_size = 500").unwrap_err().contains("font_size"));
        assert!(
            parse("[colors]\ncursor = \"red\"")
                .unwrap_err()
                .contains("not a color")
        );
        assert!(parse("cursor_style = \"triangle\"").is_err());
        assert!(parse("renderer = \"vulkan\"").is_err());
        assert!(parse("font_size = ").is_err());
    }

    #[test]
    fn unknown_settings_are_named() {
        let err = parse("typo_field = 1").unwrap_err();
        assert!(err.contains("typo_field"), "{err}");
        let err = parse("font_size = 12\n[colors]\nfoo = \"#000000\"").unwrap_err();
        assert!(err.contains("foo"), "{err}");
    }

    #[test]
    fn typos_get_a_suggestion() {
        let err = parse("curser_style = \"beam\"").unwrap_err();
        assert!(err.contains("did you mean `cursor_style`"), "{err}");
        let err = parse("tab_bars = \"never\"").unwrap_err();
        assert!(err.contains("`tab_bar`"), "{err}");
        // Nothing close: no guess.
        let err = parse("completely_different = 1").unwrap_err();
        assert!(!err.contains("did you mean"), "{err}");
        assert_eq!(edit_distance("kitten", "sitting"), 3);
        assert_eq!(edit_distance("", "abc"), 3);
    }

    #[test]
    fn errors_say_where() {
        let err = parse("font_size = 12\nrenderer = \"vulkan\"\n").unwrap_err();
        assert!(err.contains("line 2"), "{err}");
    }

    #[test]
    fn typography_limits() {
        let t = Config::default().typography;
        assert_eq!((t.line_height, t.letter_spacing), (1.0, 0.0));
        let c = parse("line_height = 1.3\nletter_spacing = 1").unwrap();
        assert_eq!(c.typography.letter_spacing, 1.0);
        assert!(parse("line_height = 0.1").is_err());
        assert!(parse("line_height = 9").is_err());
        assert!(parse("letter_spacing = 50").is_err());
    }

    #[test]
    fn title_bar_options() {
        let w = Config::default().window;
        assert_eq!(w.title_bar, TitleBarMode::Hover);
        assert_eq!((w.title_bar_delay, w.title_bar_hide_delay), (350, 600));
        let c = parse("title_bar = \"native\"\ntitle_bar_delay = 0").unwrap();
        assert_eq!(c.window.title_bar, TitleBarMode::Native);
        assert_eq!(c.window.title_bar_delay, 0);
        assert!(parse("title_bar = \"gone\"").is_err());
        assert!(parse("title_bar_delay = 99999").is_err());
    }

    #[test]
    fn cursor_trail_options() {
        let c = Config::default().cursor;
        assert_eq!(c.trail, 3);
        assert_eq!(c.trail_decay, [0.1, 0.4]);
        assert_eq!(c.trail_start_threshold, 2);
        assert_eq!(c.trail_thickness, 2);
        // White unless told otherwise.
        assert_eq!(
            c.trail_color,
            TrailColor::Rgb(Hex {
                r: 255,
                g: 255,
                b: 255
            })
        );
        let c = parse(
            "cursor_trail = 0\ncursor_trail_decay = [0.2, 0.2]\ncursor_trail_color = \"#ff0000\"",
        )
        .unwrap()
        .cursor;
        assert_eq!(c.trail, 0);
        assert_eq!(c.trail_color, TrailColor::Rgb(Hex { r: 255, g: 0, b: 0 }));
        let c = parse("cursor_trail_color = \"Cursor\"\ncursor_trail_thickness = 0")
            .unwrap()
            .cursor;
        assert_eq!(c.trail_color, TrailColor::Cursor);
        assert_eq!(c.trail_thickness, 0);
        assert!(parse("cursor_trail_color = \"red\"").is_err());
        assert!(parse("cursor_trail_decay = [0.4, 0.1]").is_err());
        assert!(parse("cursor_trail_decay = [0.0, 0.4]").is_err());
        assert!(parse("cursor_trail_decay = [0.1]").is_err());
        assert!(parse("cursor_trail = 100000").is_err());
        assert!(parse("cursor_trail = -1").is_err());
    }

    #[test]
    fn mouse_and_clipboard_options() {
        let c = Config::default();
        assert!(!c.mouse.copy_on_select);
        assert_eq!(c.mouse.right_click, RightClick::Paste);
        assert_eq!(c.terminal.osc52, Osc52Mode::Write);
        assert_eq!(c.terminal.bell, BellMode::Flash);
        let c = parse(
            "copy_on_select = true\nright_click = \"none\"\nosc52 = \"read-write\"\nbell = \"both\"",
        )
        .unwrap();
        assert!(c.mouse.copy_on_select);
        assert_eq!(c.mouse.right_click, RightClick::None);
        assert_eq!(c.terminal.osc52, Osc52Mode::ReadWrite);
        assert_eq!(c.terminal.bell, BellMode::Both);
        assert!(parse("osc52 = \"yes\"").is_err());
        assert!(parse("bell = \"loud\"").is_err());
        assert!(parse("right_click = \"menu\"").is_err());
    }

    #[test]
    fn shortcuts_come_from_the_keys_table() {
        let c = parse("[keys]\n\"ctrl+shift+t\" = \"new_tab\"\n\"alt+x\" = \"none\"").unwrap();
        assert_eq!(c.shortcuts.keys["ctrl+shift+t"], "new_tab");
        assert_eq!(c.shortcuts.keys.len(), 2);
        assert!(Config::default().shortcuts.keys.is_empty());
    }

    #[test]
    fn a_theme_sets_the_colors() {
        let c = parse("theme = \"nord\"").unwrap();
        assert_eq!(c.theme.name, "nord");
        assert_eq!(c.colors.background, Hex::parse("#2e3440").unwrap());
        assert_eq!(c.colors.palette[1], Hex::parse("#bf616a").unwrap());
        // No theme: mittens' own colors.
        assert_eq!(parse("").unwrap().colors, ColorSettings::default());
        assert!(
            parse("theme = \"nope\"")
                .unwrap_err()
                .contains("unknown theme")
        );
    }

    #[test]
    fn colors_go_on_top_of_the_theme_one_at_a_time() {
        let c = parse("theme = \"nord\"\n[colors]\ncursor = \"#ff00ff\"\ncolor2 = \"#00ff00\"\n")
            .unwrap();
        assert_eq!(c.colors.cursor, Hex::parse("#ff00ff").unwrap());
        assert_eq!(c.colors.palette[2], Hex::parse("#00ff00").unwrap());
        // The rest is Nord's.
        assert_eq!(c.colors.foreground, Hex::parse("#d8dee9").unwrap());
        assert_eq!(c.colors.palette[1], Hex::parse("#bf616a").unwrap());
        assert!(parse("[colors]\ncolor16 = \"#000000\"").is_err());
    }

    /// The first template listed every color. Those lines are mittens' own
    /// colors, not a choice, so they must not hide a theme picked later.
    #[test]
    fn the_colors_of_an_old_config_do_not_hide_a_theme() {
        let old = "[colors]\nforeground = \"#d8dee9\"\nbackground = \"#14161b\"\n\
                   cursor = \"#f2c66d\"\npalette = [\n\
                   \"#1d2027\", \"#e06c75\", \"#98c379\", \"#e5c07b\", \"#61afef\", \"#c678dd\", \"#56b6c2\", \"#c8ccd4\",\n\
                   \"#5c6370\", \"#ef8189\", \"#a9d48a\", \"#f0d08f\", \"#7cc0f7\", \"#d68ef0\", \"#6fcbd6\", \"#ffffff\"]\n";
        assert_eq!(parse(old).unwrap(), Config::default());
        let c = parse(&format!("theme = \"dracula\"\n{old}")).unwrap();
        assert_eq!(c.colors.background, Hex::parse("#282a36").unwrap());
        assert_eq!(c.colors.palette[2], Hex::parse("#50fa7b").unwrap());
        // A color that is not mittens' own is a choice.
        let c = parse("theme = \"dracula\"\n[colors]\nbackground = \"#000000\"").unwrap();
        assert_eq!(c.colors.background, Hex::parse("#000000").unwrap());
    }

    #[test]
    fn renderer_choice() {
        assert_eq!(
            parse("renderer = \"gdi\"").unwrap().render.renderer,
            RendererChoice::Gdi
        );
        assert_eq!("GPU".parse(), Ok(RendererChoice::Gpu));
        assert!("opengl".parse::<RendererChoice>().is_err());
    }

    #[test]
    fn missing_file_writes_template() {
        let dir = std::env::temp_dir().join(format!("mittens-test-{}", std::process::id()));
        let path = dir.join("config.toml");
        let _ = std::fs::remove_dir_all(&dir);
        let (cfg, err) = load(Some(&path));
        assert!(err.is_none());
        assert_eq!(cfg, Config::default());
        assert_eq!(std::fs::read_to_string(&path).unwrap(), DEFAULT_CONFIG);
        let _ = std::fs::remove_dir_all(&dir);
    }
}
