//! User configuration, loaded from `%APPDATA%\mittens\config.toml`.
//!
//! Every field has a default, so an empty file (or no file) is valid.
//! On first launch the commented template below is written to disk so the
//! user has something to edit.

use serde::Deserialize;
use std::fmt;
use std::path::{Path, PathBuf};

/// The file written on first launch. It must parse to `Config::default()`
/// (there is a test for that).
pub const DEFAULT_CONFIG: &str = r##"# mittens terminal config
# Changes apply the next time you open mittens.

# Which shell to start: "auto", "zsh", "bash", "fish", "gitbash",
# "pwsh", "powershell", "cmd", "wsl", or a full path to an .exe.
# "auto" picks the first one installed, in that order.
shell = "auto"

# Extra arguments for the shell (leave commented to use sensible defaults).
# shell_args = ["--login", "-i"]

# Where MSYS2 is installed (zsh, bash, fish and pacman come from here).
msys2_root = 'C:\msys64'

# MSYS2 environment: UCRT64 (recommended), MINGW64, CLANG64 or MSYS.
msystem = "UCRT64"

font_family = "Cascadia Mono"
# Fonts tried, in order, for characters font_family doesn't have. Icons
# (Nerd Font) and symbols already work: mittens carries its own icon font and
# also looks in Segoe UI Symbol, Segoe UI Emoji and the CJK fonts of Windows.
# fallback_fonts = ["Cascadia Code NF"]
font_size = 12.0        # points
padding = 6             # pixels around the text
columns = 110           # starting window size, in cells
rows = 30
scrollback = 10000      # lines kept above the screen

# "block", "beam" or "underline"
cursor_style = "block"

# Cursor trail, the smear kitty has: when the cursor jumps, a trail stretches
# from where it was to where it is. This is how long (milliseconds) the cursor
# must have stayed in place before a jump gets a trail, so typing doesn't
# smear. 0 turns the trail off.
cursor_trail = 3
# Seconds the front and the back of the trail take to catch up with the cursor.
cursor_trail_decay = [0.1, 0.4]
# Jumps shorter than this many cells get no trail.
cursor_trail_start_threshold = 2
# Color of the trail. Leave it out to use the cursor color.
# cursor_trail_color = "#ff8800"

dark_title_bar = true

# The tab bar at the top: "auto" shows it when there are two or more tabs.
# "always" or "never" to force it.
tab_bar = "auto"

# How much text in panes you are not typing in fades toward the background,
# from 0 (no fade) to 1 (invisible).
inactive_pane_dim = 0.25

# "auto" draws with the GPU (Direct3D 11) and falls back to GDI if that fails.
# "gpu" or "gdi" forces one.
renderer = "auto"

[colors]
foreground = "#d8dee9"
background = "#14161b"
cursor     = "#f2c66d"
# black, red, green, yellow, blue, magenta, cyan, white,
# then the bright versions of the same eight
palette = [
  "#1d2027", "#e06c75", "#98c379", "#e5c07b", "#61afef", "#c678dd", "#56b6c2", "#c8ccd4",
  "#5c6370", "#ef8189", "#a9d48a", "#f0d08f", "#7cc0f7", "#d68ef0", "#6fcbd6", "#ffffff",
]

# Keyboard shortcuts. Only the ones you want to change need to be here;
# "none" turns a default off. Defaults:
#   ctrl+shift+t new tab           ctrl+shift+w close pane   ctrl+shift+q close tab
#   ctrl+shift+d split right       ctrl+shift+e split down   ctrl+shift+enter split the longer way
#   ctrl+shift+arrows move focus   ctrl+shift+alt+arrows resize pane
#   ctrl+shift+z zoom pane         ctrl+tab / ctrl+shift+tab switch tab   alt+1..9 go to tab
# Commands: new_tab close_pane close_tab split_right split_down split_auto
#   focus_left/right/up/down next_pane prev_pane resize_left/right/up/down
#   toggle_zoom next_tab prev_tab tab_1..tab_9 move_tab_left move_tab_right
#   copy paste font_bigger font_smaller font_reset scroll_page_up scroll_page_down
#   toggle_tab_bar
[keys]
# "ctrl+shift+t" = "new_tab"
"##;

#[derive(Debug, Clone, PartialEq, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct Config {
    pub shell: String,
    pub shell_args: Option<Vec<String>>,
    pub msys2_root: PathBuf,
    pub msystem: String,
    pub font_family: String,
    pub fallback_fonts: Vec<String>,
    pub font_size: f32,
    pub padding: u32,
    pub columns: u16,
    pub rows: u16,
    pub scrollback: usize,
    pub cursor_style: CursorStyle,
    pub cursor_trail: u32,
    pub cursor_trail_decay: [f32; 2],
    pub cursor_trail_start_threshold: u32,
    pub cursor_trail_color: Option<Hex>,
    pub dark_title_bar: bool,
    pub tab_bar: TabBarMode,
    pub inactive_pane_dim: f32,
    pub renderer: RendererChoice,
    pub colors: ColorsConfig,
    pub keys: std::collections::BTreeMap<String, String>,
}

impl Default for Config {
    fn default() -> Self {
        Self {
            shell: "auto".into(),
            shell_args: None,
            msys2_root: PathBuf::from(r"C:\msys64"),
            msystem: "UCRT64".into(),
            font_family: "Cascadia Mono".into(),
            fallback_fonts: Vec::new(),
            font_size: 12.0,
            padding: 6,
            columns: 110,
            rows: 30,
            scrollback: 10_000,
            cursor_style: CursorStyle::Block,
            cursor_trail: 3,
            cursor_trail_decay: [0.1, 0.4],
            cursor_trail_start_threshold: 2,
            cursor_trail_color: None,
            dark_title_bar: true,
            tab_bar: TabBarMode::Auto,
            inactive_pane_dim: 0.25,
            renderer: RendererChoice::Auto,
            colors: ColorsConfig::default(),
            keys: Default::default(),
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum CursorStyle {
    Block,
    Beam,
    Underline,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum TabBarMode {
    Auto,
    Always,
    Never,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum RendererChoice {
    Auto,
    Gpu,
    Gdi,
}

impl std::str::FromStr for RendererChoice {
    type Err = String;
    fn from_str(s: &str) -> Result<Self, String> {
        match s.trim().to_ascii_lowercase().as_str() {
            "auto" => Ok(Self::Auto),
            "gpu" => Ok(Self::Gpu),
            "gdi" => Ok(Self::Gdi),
            other => Err(format!(
                "unknown renderer \"{other}\" (use auto, gpu or gdi)"
            )),
        }
    }
}

#[derive(Debug, Clone, PartialEq, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct ColorsConfig {
    pub foreground: Hex,
    pub background: Hex,
    pub cursor: Hex,
    pub palette: [Hex; 16],
}

impl Default for ColorsConfig {
    fn default() -> Self {
        let p = |s: &str| Hex::parse(s).expect("built-in color");
        Self {
            foreground: p("#d8dee9"),
            background: p("#14161b"),
            cursor: p("#f2c66d"),
            palette: [
                p("#1d2027"),
                p("#e06c75"),
                p("#98c379"),
                p("#e5c07b"),
                p("#61afef"),
                p("#c678dd"),
                p("#56b6c2"),
                p("#c8ccd4"),
                p("#5c6370"),
                p("#ef8189"),
                p("#a9d48a"),
                p("#f0d08f"),
                p("#7cc0f7"),
                p("#d68ef0"),
                p("#6fcbd6"),
                p("#ffffff"),
            ],
        }
    }
}

/// A `#rrggbb` color from the config file.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize)]
#[serde(try_from = "String")]
pub struct Hex {
    pub r: u8,
    pub g: u8,
    pub b: u8,
}

impl Hex {
    pub fn parse(s: &str) -> Result<Self, String> {
        let digits = s.strip_prefix('#').unwrap_or(s);
        if digits.len() != 6 || !digits.chars().all(|c| c.is_ascii_hexdigit()) {
            return Err(format!("\"{s}\" is not a color like \"#1e1e2e\""));
        }
        let byte = |i: usize| u8::from_str_radix(&digits[i..i + 2], 16).unwrap();
        Ok(Self {
            r: byte(0),
            g: byte(2),
            b: byte(4),
        })
    }
}

impl TryFrom<String> for Hex {
    type Error = String;
    fn try_from(s: String) -> Result<Self, String> {
        Hex::parse(&s)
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

pub fn parse(text: &str) -> Result<Config, String> {
    let cfg: Config = toml::from_str(text).map_err(|e| e.to_string())?;
    if !(4.0..=96.0).contains(&cfg.font_size) {
        return Err(format!(
            "font_size {} is out of range (4 to 96)",
            cfg.font_size
        ));
    }
    let [fast, slow] = cfg.cursor_trail_decay;
    if !(fast > 0.0 && slow >= fast && slow <= 10.0) {
        return Err(format!(
            "cursor_trail_decay [{fast}, {slow}] needs two times in seconds, \
             the second at least as long as the first (like [0.1, 0.4])"
        ));
    }
    if cfg.cursor_trail > 10_000 {
        return Err(format!(
            "cursor_trail {} is out of range (0 to 10000 milliseconds)",
            cfg.cursor_trail
        ));
    }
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
        Ok(text) => match parse(&text) {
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

    #[test]
    fn fallback_fonts_are_a_list() {
        let cfg = parse("fallback_fonts = [\"Segoe UI Symbol\", \"MS Gothic\"]").unwrap();
        assert_eq!(cfg.fallback_fonts, ["Segoe UI Symbol", "MS Gothic"]);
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
        assert_eq!(cfg.shell, "pwsh");
        assert_eq!(cfg.font_size, 14.0);
        assert_eq!(cfg.colors.background, Hex { r: 0, g: 0, b: 0 });
        assert_eq!(cfg.colors.foreground, ColorsConfig::default().foreground);
    }

    #[test]
    fn bad_values_are_reported() {
        assert!(parse("font_size = 500").unwrap_err().contains("font_size"));
        assert!(
            parse("[colors]\ncursor = \"red\"")
                .unwrap_err()
                .contains("not a color")
        );
        assert!(parse("typo_field = 1").is_err());
        assert!(parse("cursor_style = \"triangle\"").is_err());
        assert!(parse("renderer = \"vulkan\"").is_err());
    }

    #[test]
    fn cursor_trail_options() {
        let c = Config::default();
        assert_eq!(c.cursor_trail, 3);
        assert_eq!(c.cursor_trail_decay, [0.1, 0.4]);
        assert_eq!(c.cursor_trail_start_threshold, 2);
        assert_eq!(c.cursor_trail_color, None);
        let c = parse(
            "cursor_trail = 0\ncursor_trail_decay = [0.2, 0.2]\ncursor_trail_color = \"#ff0000\"",
        )
        .unwrap();
        assert_eq!(c.cursor_trail, 0);
        assert_eq!(c.cursor_trail_color, Some(Hex { r: 255, g: 0, b: 0 }));
        assert!(parse("cursor_trail_decay = [0.4, 0.1]").is_err());
        assert!(parse("cursor_trail_decay = [0.0, 0.4]").is_err());
        assert!(parse("cursor_trail_decay = [0.1]").is_err());
        assert!(parse("cursor_trail = 100000").is_err());
        assert!(parse("cursor_trail = -1").is_err());
    }

    #[test]
    fn renderer_choice() {
        assert_eq!(
            parse("renderer = \"gdi\"").unwrap().renderer,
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
