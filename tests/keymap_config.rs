//! Shortcuts and the config file, end to end.

use mittens::config::{self, DEFAULT_CONFIG, TabBarMode};
use mittens::keymap::{Combo, Command, KeyId, Keymap, parse_combo, parse_command};
use std::collections::BTreeMap;

fn combo(text: &str) -> Combo {
    parse_combo(text).unwrap_or_else(|e| panic!("{text}: {e}"))
}

#[test]
fn the_config_template_is_valid_and_means_the_defaults() {
    let cfg = config::parse(DEFAULT_CONFIG).expect("the template we write for new users must load");
    assert_eq!(cfg, config::Config::default());
}

#[test]
fn config_mistakes_are_reported_with_a_hint() {
    for (text, hint) in [
        ("fnot_size = 3", "unknown setting `fnot_size`"),
        ("fnot_size = 3", "did you mean `font_size`"),
        ("font_size = \"big\"", "invalid type"),
        ("tab_bar = \"sometimes\"", "sometimes"),
        ("cursor_style = \"blob\"", "blob"),
        ("[colors]\nbackground = \"red\"", "background"),
    ] {
        let err = config::parse(text).expect_err(text);
        assert!(
            err.contains(hint),
            "{text:?} gave {err:?}, wanted a mention of {hint:?}"
        );
    }
}

#[test]
fn partial_configs_fill_in_the_defaults() {
    let cfg = config::parse("font_size = 15\ntab_bar = \"always\"").unwrap();
    assert_eq!(cfg.font.size, 15.0);
    assert_eq!(cfg.window.tab_bar, TabBarMode::Always);
    assert_eq!(
        cfg.terminal.scrollback,
        config::Config::default().terminal.scrollback
    );
}

#[test]
fn a_missing_config_file_gives_the_defaults() {
    let dir = std::env::temp_dir().join(format!("mittens-missing-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    let path = dir.join("config.toml");
    let (cfg, err) = config::load(Some(&path));
    let written = std::fs::read_to_string(&path).ok();
    let _ = std::fs::remove_dir_all(&dir);
    assert_eq!(cfg, config::Config::default());
    assert!(err.is_none());
    assert_eq!(written.as_deref(), Some(config::DEFAULT_CONFIG));
}

#[test]
fn every_default_shortcut_works() {
    let keys = Keymap::defaults();
    for (text, command) in [
        ("ctrl+shift+t", Command::NewTab),
        ("ctrl+shift+d", Command::SplitRight),
        ("ctrl+shift+e", Command::SplitDown),
        ("ctrl+shift+w", Command::ClosePane),
        (
            "ctrl+shift+left",
            Command::Focus(mittens::layout::Dir::Left),
        ),
        (
            "ctrl+shift+alt+up",
            Command::Resize(mittens::layout::Dir::Up),
        ),
        ("ctrl+tab", Command::NextTab),
        ("ctrl+shift+tab", Command::PrevTab),
        ("alt+1", Command::Tab(1)),
        ("alt+9", Command::Tab(9)),
        ("ctrl+shift+v", Command::Paste),
        ("shift+insert", Command::Paste),
        ("ctrl+shift+c", Command::Copy),
        ("ctrl+0", Command::FontReset),
        ("shift+pageup", Command::ScrollPageUp),
        ("ctrl+shift+f", Command::Search),
        ("ctrl+shift+home", Command::ScrollTop),
        ("ctrl+shift+end", Command::ScrollBottom),
    ] {
        assert_eq!(keys.get(combo(text)), Some(command), "{text}");
    }
}

#[test]
fn shortcuts_leave_the_keys_programs_need() {
    let keys = Keymap::defaults();
    for c in 'a'..='z' {
        for (name, combo) in [
            ("plain", Combo::new(false, false, false, KeyId::Char(c))),
            ("ctrl", Combo::new(true, false, false, KeyId::Char(c))),
            ("alt", Combo::new(false, true, false, KeyId::Char(c))),
            ("shift", Combo::new(false, false, true, KeyId::Char(c))),
            ("ctrl+alt", Combo::new(true, true, false, KeyId::Char(c))),
        ] {
            assert_eq!(
                keys.get(combo),
                None,
                "{name}+{c} must stay with the program"
            );
        }
    }
    for key in [
        KeyId::Enter,
        KeyId::Backspace,
        KeyId::Escape,
        KeyId::Space,
        KeyId::Tab,
    ] {
        assert_eq!(
            keys.get(Combo::new(false, false, false, key)),
            None,
            "{key:?}"
        );
        assert_eq!(
            keys.get(Combo::new(true, false, false, key)).is_some(),
            key == KeyId::Tab
        );
    }
}

#[test]
fn users_can_rebind_and_unbind() {
    let mut keys = Keymap::defaults();
    let mut user = BTreeMap::new();
    user.insert("ctrl+shift+t".to_string(), "none".to_string());
    user.insert("ctrl+n".to_string(), "new_tab".to_string());
    user.insert("alt+shift+z".to_string(), "toggle_zoom".to_string());
    let problems = keys.apply(&user);
    assert!(problems.is_empty(), "{problems:?}");
    assert_eq!(keys.get(combo("ctrl+shift+t")), None);
    assert_eq!(keys.get(combo("ctrl+n")), Some(Command::NewTab));
    assert_eq!(keys.get(combo("alt+shift+z")), Some(Command::ToggleZoom));
    assert_eq!(
        keys.get(combo("ctrl+shift+d")),
        Some(Command::SplitRight),
        "others stay"
    );
}

#[test]
fn bad_shortcuts_are_reported_not_fatal() {
    let mut keys = Keymap::defaults();
    let mut user = BTreeMap::new();
    user.insert("ctrl+banana".to_string(), "new_tab".to_string());
    user.insert("ctrl+shift+x".to_string(), "make_coffee".to_string());
    user.insert("".to_string(), "new_tab".to_string());
    let problems = keys.apply(&user);
    assert_eq!(problems.len(), 3, "{problems:?}");
    assert!(problems.iter().any(|p| p.contains("banana")));
    assert!(problems.iter().any(|p| p.contains("make_coffee")));
    assert_eq!(
        keys.get(combo("ctrl+shift+t")),
        Some(Command::NewTab),
        "defaults survive"
    );
}

#[test]
fn spelling_of_combos_is_forgiving() {
    assert_eq!(combo("Ctrl+Shift+T"), combo("shift+ctrl+t"));
    assert_eq!(combo("ctrl+shift+t"), combo("control+shift+t"));
    assert_eq!(combo("ctrl+shift+plus"), combo("ctrl+shift+="));
    assert!(parse_combo("ctrl+shift+").is_err());
    assert!(parse_combo("t+t").is_err());
}

#[test]
fn command_names() {
    assert_eq!(
        parse_command("split_right"),
        Some(Some(Command::SplitRight))
    );
    assert_eq!(parse_command("none"), Some(None));
    assert_eq!(parse_command("tab_3"), Some(Some(Command::Tab(3))));
    assert_eq!(parse_command("nonsense"), None);
}
