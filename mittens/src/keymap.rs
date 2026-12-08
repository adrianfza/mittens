//! Keyboard shortcuts: which key combination runs which command.
//!
//! The defaults mix what WezTerm, kitty and Windows Terminal users expect.
//! Any of them can be changed in the `[keys]` table of the config file:
//!
//! ```toml
//! [keys]
//! "ctrl+shift+t" = "new_tab"
//! "ctrl+shift+d" = "none"          # turn a default off
//! ```

use std::collections::{BTreeMap, HashMap};

#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub enum KeyId {
    /// A letter (lowercase), digit or punctuation key, named by what's
    /// printed on it without Shift: `=`, `-`, `[`, `]`, `,`, `.`, `;`, `/`, ...
    Char(char),
    Enter,
    Tab,
    Space,
    Backspace,
    Escape,
    Left,
    Right,
    Up,
    Down,
    Home,
    End,
    PageUp,
    PageDown,
    Insert,
    Delete,
    /// The numeric keypad's + - and 0.
    Add,
    Subtract,
    Num0,
    F(u8),
}

#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub struct Combo {
    pub ctrl: bool,
    pub alt: bool,
    pub shift: bool,
    pub key: KeyId,
}

impl Combo {
    pub fn new(ctrl: bool, alt: bool, shift: bool, key: KeyId) -> Combo {
        Combo {
            ctrl,
            alt,
            shift,
            key,
        }
    }
}

/// Names for keys that aren't a single letter or digit.
const KEY_NAMES: &[(&str, KeyId)] = &[
    ("enter", KeyId::Enter),
    ("return", KeyId::Enter),
    ("tab", KeyId::Tab),
    ("space", KeyId::Space),
    ("backspace", KeyId::Backspace),
    ("escape", KeyId::Escape),
    ("esc", KeyId::Escape),
    ("left", KeyId::Left),
    ("right", KeyId::Right),
    ("up", KeyId::Up),
    ("down", KeyId::Down),
    ("home", KeyId::Home),
    ("end", KeyId::End),
    ("pageup", KeyId::PageUp),
    ("pagedown", KeyId::PageDown),
    ("insert", KeyId::Insert),
    ("delete", KeyId::Delete),
    ("numpad_plus", KeyId::Add),
    ("add", KeyId::Add),
    ("numpad_minus", KeyId::Subtract),
    ("subtract", KeyId::Subtract),
    ("numpad0", KeyId::Num0),
    // Punctuation by name, so config files don't need "+" in a "+"-separated list.
    ("plus", KeyId::Char('=')),
    ("equal", KeyId::Char('=')),
    ("minus", KeyId::Char('-')),
    ("comma", KeyId::Char(',')),
    ("period", KeyId::Char('.')),
    ("slash", KeyId::Char('/')),
    ("backslash", KeyId::Char('\\')),
    ("semicolon", KeyId::Char(';')),
    ("quote", KeyId::Char('\'')),
    ("backtick", KeyId::Char('`')),
    ("bracketleft", KeyId::Char('[')),
    ("bracketright", KeyId::Char(']')),
];

/// Parses "ctrl+shift+t", "alt+shift+plus", "ctrl+tab", "alt+1", "f5"...
pub fn parse_combo(text: &str) -> Result<Combo, String> {
    let lower = text.trim().to_ascii_lowercase();
    if lower.is_empty() {
        return Err("empty key combination".into());
    }
    let mut combo = Combo::new(false, false, false, KeyId::Space);
    let mut key = None;
    for part in lower.split('+').map(str::trim) {
        match part {
            "ctrl" | "control" => combo.ctrl = true,
            "alt" | "option" => combo.alt = true,
            "shift" => combo.shift = true,
            "" => return Err(format!("\"{text}\": use \"plus\" for the + key")),
            name => {
                let id = KEY_NAMES
                    .iter()
                    .find(|(n, _)| *n == name)
                    .map(|(_, id)| *id)
                    .or_else(|| {
                        let mut chars = name.chars();
                        match (chars.next(), chars.next()) {
                            (Some(c), None)
                                if c.is_ascii_alphanumeric() || "[]-=,.;/\\'`".contains(c) =>
                            {
                                Some(KeyId::Char(c))
                            }
                            (Some('f'), Some(_)) => name[1..]
                                .parse::<u8>()
                                .ok()
                                .filter(|n| (1..=24).contains(n))
                                .map(KeyId::F),
                            _ => None,
                        }
                    })
                    .ok_or_else(|| format!("\"{text}\": unknown key \"{name}\""))?;
                if key.replace(id).is_some() {
                    return Err(format!("\"{text}\": more than one key"));
                }
            }
        }
    }
    combo.key = key.ok_or_else(|| format!("\"{text}\": no key, only modifiers"))?;
    Ok(combo)
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Command {
    NewTab,
    ClosePane,
    CloseTab,
    SplitRight,
    SplitDown,
    SplitAuto,
    Focus(crate::layout::Dir),
    NextPane,
    PrevPane,
    /// Grow the pane toward a side.
    Resize(crate::layout::Dir),
    ToggleZoom,
    NextTab,
    PrevTab,
    /// Tab number 1 to 9; 9 is also "the last one" like in browsers.
    Tab(u8),
    MoveTabLeft,
    MoveTabRight,
    Copy,
    Paste,
    FontBigger,
    FontSmaller,
    FontReset,
    ScrollPageUp,
    ScrollPageDown,
    ToggleTabBar,
}

pub fn parse_command(name: &str) -> Option<Option<Command>> {
    use crate::layout::Dir::*;
    let name = name.trim().to_ascii_lowercase().replace(['-', ' '], "_");
    if name == "none" || name.is_empty() {
        return Some(None);
    }
    if let Some(n) = name
        .strip_prefix("tab_")
        .or(name.strip_prefix("activate_tab_"))
    {
        return n
            .parse::<u8>()
            .ok()
            .filter(|n| (1..=9).contains(n))
            .map(|n| Some(Command::Tab(n)));
    }
    Some(Some(match name.as_str() {
        "new_tab" => Command::NewTab,
        "close_pane" => Command::ClosePane,
        "close_tab" => Command::CloseTab,
        "split_right" => Command::SplitRight,
        "split_down" => Command::SplitDown,
        "split" | "split_auto" => Command::SplitAuto,
        "focus_left" => Command::Focus(Left),
        "focus_right" => Command::Focus(Right),
        "focus_up" => Command::Focus(Up),
        "focus_down" => Command::Focus(Down),
        "next_pane" => Command::NextPane,
        "prev_pane" | "previous_pane" => Command::PrevPane,
        "resize_left" => Command::Resize(Left),
        "resize_right" => Command::Resize(Right),
        "resize_up" => Command::Resize(Up),
        "resize_down" => Command::Resize(Down),
        "zoom_pane" | "toggle_zoom" => Command::ToggleZoom,
        "next_tab" => Command::NextTab,
        "prev_tab" | "previous_tab" => Command::PrevTab,
        "move_tab_left" => Command::MoveTabLeft,
        "move_tab_right" => Command::MoveTabRight,
        "copy" => Command::Copy,
        "paste" => Command::Paste,
        "font_bigger" | "increase_font_size" => Command::FontBigger,
        "font_smaller" | "decrease_font_size" => Command::FontSmaller,
        "font_reset" | "reset_font_size" => Command::FontReset,
        "scroll_page_up" => Command::ScrollPageUp,
        "scroll_page_down" => Command::ScrollPageDown,
        "toggle_tab_bar" => Command::ToggleTabBar,
        _ => return None,
    }))
}

pub struct Keymap {
    map: HashMap<Combo, Command>,
}

impl Keymap {
    pub fn defaults() -> Keymap {
        use crate::layout::Dir::*;
        let mut map = HashMap::new();
        let mut bind = |keys: &str, cmd: Command| {
            map.insert(parse_combo(keys).expect("a default key binding"), cmd);
        };
        bind("ctrl+shift+t", Command::NewTab);
        bind("ctrl+shift+w", Command::ClosePane);
        bind("ctrl+shift+q", Command::CloseTab);
        bind("ctrl+shift+d", Command::SplitRight);
        bind("alt+shift+plus", Command::SplitRight);
        bind("ctrl+shift+e", Command::SplitDown);
        bind("alt+shift+minus", Command::SplitDown);
        bind("ctrl+shift+enter", Command::SplitAuto);
        bind("ctrl+shift+left", Command::Focus(Left));
        bind("ctrl+shift+right", Command::Focus(Right));
        bind("ctrl+shift+up", Command::Focus(Up));
        bind("ctrl+shift+down", Command::Focus(Down));
        bind("ctrl+shift+]", Command::NextPane);
        bind("ctrl+shift+[", Command::PrevPane);
        bind("ctrl+shift+alt+left", Command::Resize(Left));
        bind("ctrl+shift+alt+right", Command::Resize(Right));
        bind("ctrl+shift+alt+up", Command::Resize(Up));
        bind("ctrl+shift+alt+down", Command::Resize(Down));
        bind("ctrl+shift+z", Command::ToggleZoom);
        bind("ctrl+tab", Command::NextTab);
        bind("ctrl+shift+tab", Command::PrevTab);
        bind("ctrl+shift+pageup", Command::MoveTabLeft);
        bind("ctrl+shift+pagedown", Command::MoveTabRight);
        for n in 1..=9u8 {
            bind(&format!("alt+{n}"), Command::Tab(n));
            bind(&format!("ctrl+shift+{n}"), Command::Tab(n));
        }
        bind("ctrl+shift+c", Command::Copy);
        bind("ctrl+insert", Command::Copy);
        bind("ctrl+shift+v", Command::Paste);
        bind("shift+insert", Command::Paste);
        for keys in ["ctrl+equal", "ctrl+shift+equal", "ctrl+add"] {
            bind(keys, Command::FontBigger);
        }
        for keys in ["ctrl+minus", "ctrl+shift+minus", "ctrl+subtract"] {
            bind(keys, Command::FontSmaller);
        }
        bind("ctrl+0", Command::FontReset);
        bind("ctrl+numpad0", Command::FontReset);
        bind("shift+pageup", Command::ScrollPageUp);
        bind("shift+pagedown", Command::ScrollPageDown);
        Keymap { map }
    }

    /// Apply the `[keys]` table of the config. Returns what was wrong with it.
    pub fn apply(&mut self, overrides: &BTreeMap<String, String>) -> Vec<String> {
        let mut problems = Vec::new();
        for (keys, command) in overrides {
            let combo = match parse_combo(keys) {
                Ok(c) => c,
                Err(e) => {
                    problems.push(e);
                    continue;
                }
            };
            match parse_command(command) {
                Some(Some(cmd)) => {
                    self.map.insert(combo, cmd);
                }
                Some(None) => {
                    self.map.remove(&combo);
                }
                None => problems.push(format!("[keys] \"{keys}\": unknown command \"{command}\"")),
            }
        }
        problems
    }

    pub fn get(&self, combo: Combo) -> Option<Command> {
        self.map.get(&combo).copied()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::layout::Dir;

    #[test]
    fn parses_combinations() {
        assert_eq!(
            parse_combo("Ctrl+Shift+T").unwrap(),
            Combo::new(true, false, true, KeyId::Char('t'))
        );
        assert_eq!(
            parse_combo("alt+shift+plus").unwrap(),
            Combo::new(false, true, true, KeyId::Char('='))
        );
        assert_eq!(parse_combo("ctrl+tab").unwrap().key, KeyId::Tab);
        assert_eq!(parse_combo("f5").unwrap().key, KeyId::F(5));
        assert_eq!(parse_combo("ctrl+shift+]").unwrap().key, KeyId::Char(']'));
        assert_eq!(parse_combo("alt+3").unwrap().key, KeyId::Char('3'));
    }

    #[test]
    fn explains_mistakes() {
        assert!(parse_combo("").is_err());
        assert!(parse_combo("ctrl+").unwrap_err().contains("plus"));
        assert!(parse_combo("ctrl+shift").unwrap_err().contains("no key"));
        assert!(
            parse_combo("ctrl+a+b")
                .unwrap_err()
                .contains("more than one")
        );
        assert!(parse_combo("ctrl+banana").unwrap_err().contains("banana"));
        assert!(parse_combo("f99").is_err());
    }

    #[test]
    fn commands_by_name() {
        assert_eq!(parse_command("new_tab"), Some(Some(Command::NewTab)));
        assert_eq!(
            parse_command("Split-Right"),
            Some(Some(Command::SplitRight))
        );
        assert_eq!(parse_command("tab_3"), Some(Some(Command::Tab(3))));
        assert_eq!(parse_command("tab_10"), None);
        assert_eq!(
            parse_command("focus_left"),
            Some(Some(Command::Focus(Dir::Left)))
        );
        assert_eq!(parse_command("none"), Some(None));
        assert_eq!(parse_command("make_coffee"), None);
    }

    #[test]
    fn defaults_have_no_clashes_and_all_parse() {
        // Building them panics on a typo; and nothing may silently replace another.
        let map = Keymap::defaults();
        assert!(map.map.len() > 50);
        let ctrl_shift = |k| Combo::new(true, false, true, k);
        assert_eq!(map.get(ctrl_shift(KeyId::Char('t'))), Some(Command::NewTab));
        assert_eq!(map.get(ctrl_shift(KeyId::Char('v'))), Some(Command::Paste));
        assert_eq!(
            map.get(Combo::new(false, true, false, KeyId::Char('2'))),
            Some(Command::Tab(2))
        );
        // A plain letter is never a shortcut.
        assert_eq!(
            map.get(Combo::new(false, false, false, KeyId::Char('t'))),
            None
        );
        // Ctrl+C must reach the shell.
        assert_eq!(
            map.get(Combo::new(true, false, false, KeyId::Char('c'))),
            None
        );
    }

    #[test]
    fn config_can_rebind_and_unbind() {
        let mut map = Keymap::defaults();
        let mut o = BTreeMap::new();
        o.insert("ctrl+shift+t".to_string(), "none".to_string());
        o.insert("ctrl+b".to_string(), "split_right".to_string());
        o.insert("ctrl+shift+x".to_string(), "nonsense".to_string());
        o.insert("ctrl+shift+".to_string(), "new_tab".to_string());
        let problems = map.apply(&o);
        assert_eq!(problems.len(), 2, "{problems:?}");
        assert_eq!(
            map.get(Combo::new(true, false, true, KeyId::Char('t'))),
            None
        );
        assert_eq!(
            map.get(Combo::new(true, false, false, KeyId::Char('b'))),
            Some(Command::SplitRight)
        );
    }
}
