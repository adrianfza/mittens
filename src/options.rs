//! The Settings window: its pages and fields, what each field shows, and what it writes to
//! `config.toml`. The window itself is in `win/app/settings.rs`.

pub mod layout;

use crate::config::{Config, OPACITY_LEVELS, themes, toml_string};
use crate::keymap::{Command, Keymap};
use crate::menu::TRAIL_ON;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Page {
    Looks,
    Text,
    Window,
    DropDown,
    Mouse,
    Terminal,
    Keys,
    About,
}

pub const PAGES: [(Page, &str); 8] = [
    (Page::Looks, "Looks"),
    (Page::Text, "Text"),
    (Page::Window, "Window"),
    (Page::DropDown, "Drop-down"),
    (Page::Mouse, "Mouse"),
    (Page::Terminal, "Terminal"),
    (Page::Keys, "Keys"),
    (Page::About, "About"),
];

/// A label and the value it stands for.
pub type Pair = (&'static str, &'static str);

/// What kind of control a field is.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Kind {
    /// A box to tick.
    Check,
    /// One of a few, as round buttons.
    Radio(&'static [Pair]),
    /// One of a drop-down list.
    List(&'static [Pair]),
    /// The drop-down list of color themes.
    Themes,
    /// A box to type in, with suggestions.
    Open(&'static [&'static str]),
    /// The installed fixed-width fonts, or a name you type.
    Fonts,
    /// A line of text.
    Line,
}

/// How what a control holds is written in TOML.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Toml {
    Bool,
    Whole,
    Number,
    Text,
    /// `cursor_trail`: a box in the window, milliseconds in the file.
    Trail,
}

#[derive(Debug, Clone, Copy)]
pub struct Field {
    pub key: &'static str,
    pub page: Page,
    pub label: &'static str,
    pub kind: Kind,
    pub toml: Toml,
}

/// A line of explanation under the fields of a page.
pub const NOTES: [(Page, &str); 3] = [
    (
        Page::Window,
        "With no title bar: right-click in the terminal for the menu,\n\
         Alt+drag moves the window, Ctrl+Shift+, opens this window.",
    ),
    (
        Page::DropDown,
        "It costs nothing unless mittens is started with --dropdown.\n\
         While it is hidden nothing is drawn.",
    ),
    (
        Page::Looks,
        "Transparency fades the whole window, text too. If this window\n\
         cannot change it any more, new windows will.",
    ),
];

const fn field(
    key: &'static str,
    page: Page,
    label: &'static str,
    kind: Kind,
    toml: Toml,
) -> Field {
    Field {
        key,
        page,
        label,
        kind,
        toml,
    }
}

const fn check(key: &'static str, page: Page, label: &'static str) -> Field {
    field(key, page, label, Kind::Check, Toml::Bool)
}

const OPACITY: &[Pair] = &[
    ("Off", "100"),
    ("Low", "95"),
    ("Medium", "88"),
    ("High", "80"),
];
const CURSORS: &[Pair] = &[
    ("Line", "beam"),
    ("Block", "block"),
    ("Underline", "underline"),
];
const FADE: &[Pair] = &[
    ("Not at all", "0.0"),
    ("A little", "0.15"),
    ("Normal", "0.25"),
    ("A lot", "0.45"),
];
const TITLE_BARS: &[Pair] = &[
    ("Hidden until the pointer rests at the top", "hover"),
    ("Windows title bar", "native"),
    ("None at all", "none"),
];
const TAB_BARS: &[Pair] = &[
    ("With 2 or more tabs", "auto"),
    ("Always", "always"),
    ("Never", "never"),
];
const RIGHT_CLICKS: &[Pair] = &[
    ("Opens the menu", "menu"),
    ("Copies or pastes", "paste"),
    ("Does nothing", "none"),
];
const BELLS: &[Pair] = &[
    ("Flash", "flash"),
    ("Sound", "sound"),
    ("Both", "both"),
    ("Nothing", "none"),
];
const CLIPBOARD: &[Pair] = &[
    ("Copy to the clipboard", "write"),
    ("Copy and read it", "read-write"),
    ("Do neither", "off"),
];
const RENDERERS: &[Pair] = &[("Automatic", "auto"), ("GPU", "gpu"), ("GDI", "gdi")];
const SHELLS: &[&str] = &[
    "auto",
    "zsh",
    "bash",
    "fish",
    "gitbash",
    "pwsh",
    "powershell",
    "cmd",
    "wsl",
];

/// Every field, page by page, in the order shown.
pub const FIELDS: &[Field] = &[
    field("theme", Page::Looks, "Theme", Kind::Themes, Toml::Text),
    field(
        "opacity",
        Page::Looks,
        "Transparency",
        Kind::Radio(OPACITY),
        Toml::Whole,
    ),
    check(
        "opaque_when_focused",
        Page::Looks,
        "Solid while you are typing in it",
    ),
    field(
        "cursor_style",
        Page::Looks,
        "Cursor",
        Kind::Radio(CURSORS),
        Toml::Text,
    ),
    field(
        "cursor_trail",
        Page::Looks,
        "Cursor trail (a smear when it jumps)",
        Kind::Check,
        Toml::Trail,
    ),
    field(
        "inactive_pane_dim",
        Page::Looks,
        "Fade the other panes",
        Kind::List(FADE),
        Toml::Number,
    ),
    check("dark_title_bar", Page::Looks, "Dark Windows title bar"),
    field("font_family", Page::Text, "Font", Kind::Fonts, Toml::Text),
    field(
        "font_size",
        Page::Text,
        "Size (points)",
        Kind::Open(&[
            "9.0", "10.0", "11.0", "12.0", "13.0", "14.0", "16.0", "18.0", "20.0",
        ]),
        Toml::Number,
    ),
    field(
        "line_height",
        Page::Text,
        "Line height",
        Kind::Open(&["1.0", "1.1", "1.2", "1.3", "1.5"]),
        Toml::Number,
    ),
    field(
        "letter_spacing",
        Page::Text,
        "Letter spacing (pixels)",
        Kind::Open(&["-1.0", "0.0", "1.0", "2.0"]),
        Toml::Number,
    ),
    check("color_emoji", Page::Text, "Color emoji"),
    field(
        "title_bar",
        Page::Window,
        "Title bar",
        Kind::Radio(TITLE_BARS),
        Toml::Text,
    ),
    field(
        "tab_bar",
        Page::Window,
        "Tab bar",
        Kind::Radio(TAB_BARS),
        Toml::Text,
    ),
    field(
        "padding",
        Page::Window,
        "Space around the text",
        Kind::Open(&["0", "2", "4", "6", "8", "12", "16"]),
        Toml::Whole,
    ),
    field(
        "columns",
        Page::Window,
        "Columns of a new window",
        Kind::Open(&["80", "100", "110", "120", "140"]),
        Toml::Whole,
    ),
    field(
        "rows",
        Page::Window,
        "Rows of a new window",
        Kind::Open(&["24", "30", "36", "40", "50"]),
        Toml::Whole,
    ),
    check("dropdown", Page::DropDown, "Allow the drop-down window"),
    field(
        "dropdown_hotkey",
        Page::DropDown,
        "Key that calls it",
        Kind::Line,
        Toml::Text,
    ),
    field(
        "dropdown_height",
        Page::DropDown,
        "Height (% of the screen)",
        Kind::Open(&["30", "40", "50", "60", "80", "100"]),
        Toml::Whole,
    ),
    field(
        "dropdown_animation",
        Page::DropDown,
        "Slide time (ms, 0 = none)",
        Kind::Open(&["0", "100", "150", "250"]),
        Toml::Whole,
    ),
    field(
        "right_click",
        Page::Mouse,
        "Right click",
        Kind::Radio(RIGHT_CLICKS),
        Toml::Text,
    ),
    check(
        "copy_on_select",
        Page::Mouse,
        "Copy text as soon as you select it",
    ),
    check(
        "smooth_scroll",
        Page::Mouse,
        "Smooth scrolling with a touchpad",
    ),
    field(
        "shell",
        Page::Terminal,
        "Shell for new panes",
        Kind::Open(SHELLS),
        Toml::Text,
    ),
    field(
        "scrollback",
        Page::Terminal,
        "Lines of scrollback",
        Kind::Open(&["1000", "5000", "10000", "50000", "100000"]),
        Toml::Whole,
    ),
    field(
        "bell",
        Page::Terminal,
        "Bell",
        Kind::Radio(BELLS),
        Toml::Text,
    ),
    field(
        "osc52",
        Page::Terminal,
        "Programs may",
        Kind::List(CLIPBOARD),
        Toml::Text,
    ),
    field(
        "renderer",
        Page::Terminal,
        "Renderer (next start)",
        Kind::List(RENDERERS),
        Toml::Text,
    ),
    check(
        "git_branch",
        Page::Terminal,
        "Git branch in the title and tabs",
    ),
    check(
        "git_prompt",
        Page::Terminal,
        "Git branch in the shell prompt",
    ),
    check("kitty_keyboard", Page::Terminal, "Kitty keyboard protocol"),
];

fn number(v: f32) -> String {
    format!("{v:?}")
}

impl Field {
    /// What the control shows for `cfg`: "true"/"false" for a box, else the value as text.
    pub fn current(&self, cfg: &Config) -> String {
        match self.key {
            "theme" => cfg.theme.name.clone(),
            "opacity" => cfg.window.opacity.to_string(),
            "opaque_when_focused" => cfg.window.opaque_when_focused.to_string(),
            "cursor_style" => cfg.cursor.style.name().into(),
            "cursor_trail" => (cfg.cursor.trail > 0).to_string(),
            "inactive_pane_dim" => number(cfg.window.inactive_pane_dim),
            "dark_title_bar" => cfg.window.dark_title_bar.to_string(),
            "font_family" => cfg.font.family.clone(),
            "font_size" => number(cfg.font.size),
            "line_height" => number(cfg.typography.line_height),
            "letter_spacing" => number(cfg.typography.letter_spacing),
            "color_emoji" => cfg.font.color_emoji.to_string(),
            "title_bar" => cfg.window.title_bar.name().into(),
            "tab_bar" => cfg.window.tab_bar.name().into(),
            "padding" => cfg.window.padding.to_string(),
            "columns" => cfg.window.columns.to_string(),
            "rows" => cfg.window.rows.to_string(),
            "dropdown" => cfg.window.dropdown.to_string(),
            "dropdown_hotkey" => cfg.window.dropdown_hotkey.clone(),
            "dropdown_height" => cfg.window.dropdown_height.to_string(),
            "dropdown_animation" => cfg.window.dropdown_animation.to_string(),
            "right_click" => cfg.mouse.right_click.name().into(),
            "copy_on_select" => cfg.mouse.copy_on_select.to_string(),
            "smooth_scroll" => cfg.mouse.smooth_scroll.to_string(),
            "shell" => cfg.shell.program.clone(),
            "scrollback" => cfg.terminal.scrollback.to_string(),
            "bell" => cfg.terminal.bell.name().into(),
            "osc52" => cfg.terminal.osc52.name().into(),
            "renderer" => cfg.render.renderer.name().into(),
            "git_branch" => cfg.shell.git_branch.to_string(),
            "git_prompt" => cfg.shell.git_prompt.to_string(),
            "kitty_keyboard" => cfg.terminal.kitty_keyboard.to_string(),
            other => unreachable!("no field for `{other}`"),
        }
    }

    /// The choices of a list, a row of round buttons or a box with suggestions: label and value.
    /// A value you set yourself that is not among them is added to a list, so it stays picked.
    pub fn choices(&self, current: &str) -> Vec<(String, String)> {
        let owned = |pairs: &[Pair]| -> Vec<(String, String)> {
            pairs
                .iter()
                .map(|(l, v)| (l.to_string(), v.to_string()))
                .collect()
        };
        let mut out = match self.kind {
            Kind::Radio(pairs) => return owned(pairs),
            Kind::List(pairs) => owned(pairs),
            Kind::Themes => std::iter::once(("mittens (default)".into(), String::new()))
                .chain(themes::names().map(|n| (n.to_string(), n.to_string())))
                .collect(),
            Kind::Open(values) => {
                return values
                    .iter()
                    .map(|v| (v.to_string(), v.to_string()))
                    .collect();
            }
            Kind::Check | Kind::Fonts | Kind::Line => return Vec::new(),
        };
        if !out.iter().any(|(_, v)| v == current) {
            out.push((current.to_string(), current.to_string()));
        }
        out
    }

    /// What a control holds, as the value to write in the file.
    pub fn value(&self, held: &str) -> Result<String, String> {
        let held = held.trim();
        let wrong = |what: &str| format!("{}: type {what}", self.label);
        match self.toml {
            Toml::Bool => Ok((held == "true").to_string()),
            Toml::Trail => Ok(if held == "true" { TRAIL_ON } else { 0 }.to_string()),
            Toml::Text => Ok(toml_string(held)),
            Toml::Whole => held
                .parse::<u32>()
                .map(|n| n.to_string())
                .map_err(|_| wrong("a whole number")),
            Toml::Number => held
                .replace(',', ".")
                .parse::<f32>()
                .ok()
                .filter(|n| n.is_finite())
                .map(number)
                .ok_or_else(|| wrong("a number")),
        }
    }
}

/// What every field shows for `cfg`, in the order of [`FIELDS`].
pub fn read(cfg: &Config) -> Vec<String> {
    FIELDS.iter().map(|f| f.current(cfg)).collect()
}

/// The settings to write: the fields that differ from what was shown, so nothing else in the file
/// is touched. On a value that can't be written, the field's position and why.
pub fn changes(
    shown: &[String],
    held: &[String],
) -> Result<Vec<(&'static str, String)>, (usize, String)> {
    let mut out = Vec::new();
    for (i, field) in FIELDS.iter().enumerate() {
        if shown[i].trim() != held[i].trim() {
            out.push((field.key, field.value(&held[i]).map_err(|e| (i, e))?));
        }
    }
    Ok(out)
}

const LISTED: &[(Command, &str)] = &[
    (Command::Copy, "Copy"),
    (Command::Paste, "Paste"),
    (Command::Search, "Find"),
    (Command::Hints, "Open a link with the keyboard"),
    (Command::NewTab, "New tab"),
    (Command::CloseTab, "Close tab"),
    (Command::NextTab, "Next tab"),
    (Command::PrevTab, "Previous tab"),
    (Command::SplitRight, "Split right"),
    (Command::SplitDown, "Split down"),
    (Command::SplitAuto, "Split the longer way"),
    (Command::ClosePane, "Close pane"),
    (Command::ToggleZoom, "Zoom a pane"),
    (Command::FontBigger, "Bigger text"),
    (Command::FontSmaller, "Smaller text"),
    (Command::FontReset, "Usual text size"),
    (Command::Menu, "Menu"),
    (Command::Settings, "Settings"),
    (Command::ToggleTitleBar, "Title bar on or off"),
    (Command::ToggleTabBar, "Tab bar on or off"),
    (Command::SaveLayout, "Save the layout"),
];

/// The lines of the Keys page: the shortcut, a tab, what it does.
pub fn shortcuts(keys: &Keymap) -> Vec<String> {
    LISTED
        .iter()
        .map(|&(command, what)| {
            let label = keys.label(command);
            let label = if label.is_empty() { "—" } else { &label };
            format!("{label}\t{what}")
        })
        .collect()
}

/// The levels of the menu and of the window are the same.
const _: () = assert!(OPACITY.len() == OPACITY_LEVELS.len());

#[cfg(test)]
mod tests {
    use super::*;
    use crate::config::{DEFAULT_CONFIG, known_keys, parse, set_key};

    fn position(key: &str) -> usize {
        FIELDS.iter().position(|f| f.key == key).unwrap()
    }

    #[test]
    fn every_field_is_a_real_setting_and_shows_its_default() {
        let known: Vec<&str> = known_keys().collect();
        let mut seen = Vec::new();
        for f in FIELDS {
            assert!(known.contains(&f.key), "{}", f.key);
            assert!(!seen.contains(&f.key), "{} twice", f.key);
            seen.push(f.key);
            f.current(&Config::default());
        }
    }

    #[test]
    fn writing_what_is_shown_changes_nothing_in_the_loaded_settings() {
        let defaults = Config::default();
        for f in FIELDS {
            let value = f.value(&f.current(&defaults)).unwrap();
            let text = set_key(DEFAULT_CONFIG, f.key, &value)
                .unwrap_or_else(|e| panic!("{} = {value}: {e}", f.key));
            assert_eq!(parse(&text).unwrap(), defaults, "{} = {value}", f.key);
        }
    }

    #[test]
    fn every_choice_of_every_field_is_accepted() {
        for f in FIELDS {
            for (label, value) in f.choices(&f.current(&Config::default())) {
                let written = f.value(&value).unwrap();
                let text = format!("{} = {written}", f.key);
                assert!(parse(&text).is_ok(), "{label}: {text}");
            }
            for held in ["true", "false"] {
                if f.kind == Kind::Check {
                    let text = format!("{} = {}", f.key, f.value(held).unwrap());
                    assert!(parse(&text).is_ok(), "{text}");
                }
            }
        }
    }

    #[test]
    fn levels_match_the_menu() {
        for (pair, (name, percent)) in OPACITY.iter().zip(OPACITY_LEVELS) {
            assert_eq!(*pair, (name, percent.to_string().as_str()));
        }
    }

    #[test]
    fn only_what_you_changed_is_written() {
        let shown = read(&Config::default());
        assert_eq!(changes(&shown, &shown).unwrap(), []);
        let mut held = shown.clone();
        held[position("opacity")] = "80".into();
        held[position("font_size")] = " 14 ".into();
        held[position("letter_spacing")] = "1,5".into();
        held[position("cursor_trail")] = "false".into();
        held[position("theme")] = "nord".into();
        assert_eq!(
            changes(&shown, &held).unwrap(),
            [
                ("theme", "\"nord\"".to_string()),
                ("opacity", "80".to_string()),
                ("cursor_trail", "0".to_string()),
                ("font_size", "14.0".to_string()),
                ("letter_spacing", "1.5".to_string()),
            ]
        );
    }

    #[test]
    fn a_word_where_a_number_belongs_names_the_field() {
        let shown = read(&Config::default());
        for (key, typed) in [
            ("padding", "wide"),
            ("padding", "-1"),
            ("padding", "2.5"),
            ("font_size", "big"),
            ("font_size", "inf"),
        ] {
            let mut held = shown.clone();
            held[position(key)] = typed.into();
            let (i, message) = changes(&shown, &held).unwrap_err();
            assert_eq!(FIELDS[i].key, key);
            assert!(message.starts_with(FIELDS[i].label), "{message}");
        }
    }

    #[test]
    fn a_value_of_your_own_stays_in_its_list() {
        let theme = &FIELDS[position("theme")];
        assert!(theme.choices("mine").iter().any(|(_, v)| v == "mine"));
        assert_eq!(
            theme
                .choices("nord")
                .iter()
                .filter(|(_, v)| v == "nord")
                .count(),
            1
        );
        let fade = &FIELDS[position("inactive_pane_dim")];
        assert_eq!(fade.choices("0.3").len(), FADE.len() + 1);
    }

    #[test]
    fn every_page_but_the_two_read_only_ones_has_fields() {
        for (page, name) in PAGES {
            let fields = FIELDS.iter().filter(|f| f.page == page).count();
            assert_eq!(
                fields == 0,
                matches!(page, Page::Keys | Page::About),
                "{name}"
            );
        }
    }

    #[test]
    fn the_keys_page_follows_your_shortcuts() {
        let mut keys = Keymap::defaults();
        assert!(shortcuts(&keys).contains(&"Ctrl+Shift+T\tNew tab".to_string()));
        let own = [("ctrl+shift+t".to_string(), "none".to_string())].into();
        assert!(keys.apply(&own).is_empty());
        assert!(shortcuts(&keys).contains(&"—\tNew tab".to_string()));
    }
}
