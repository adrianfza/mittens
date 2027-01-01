//! The right-click menus: the terminal's and the title bar's.

use crate::config::{CursorStyle, OPACITY_LEVELS, TabBarMode, TitleBarMode, themes};
use crate::keymap::{Command, Keymap};
use crate::layout_file::FILE_NAME;

/// What an entry does.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Choice {
    Restore,
    Move,
    Size,
    Minimize,
    Maximize,
    CopyTitle,
    /// The same as pressing the command's shortcut.
    Run(Command),
    TabBar(TabBarMode),
    TitleBar(TitleBarMode),
    Opacity(u32),
    OpaqueWhenFocused,
    Cursor(CursorStyle),
    CursorTrail,
    CopyOnSelect,
    Theme(&'static str),
    NewTabProfile(u8),
    SaveLayout,
    LayoutAtStart,
    OpenConfig,
    NewWindow,
    Close,
}

/// What a menu needs to know to draw itself.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct State {
    pub maximized: bool,
    pub tab_bar: TabBarMode,
    pub title_bar: TitleBarMode,
    pub opacity: u32,
    pub opaque_when_focused: bool,
    pub cursor: CursorStyle,
    /// `cursor_trail` is not 0.
    pub trail: bool,
    pub copy_on_select: bool,
    /// `startup_session` is the saved layout.
    pub layout_at_start: bool,
    /// The window is the drop-down one, which has no frame to move or resize.
    pub dropdown: bool,
    /// Text is selected in the active pane.
    pub selection: bool,
    /// The bundled theme in use ("" for mittens' own colors or one of your own themes: none of the
    /// entries is ticked then).
    pub theme: &'static str,
    /// The names of the `[[profiles]]`, in file order.
    pub profiles: Vec<String>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Item {
    pub choice: Choice,
    pub label: String,
    /// Shortcut shown at the right ("Alt+F4"), or "".
    pub hint: String,
    pub checked: bool,
    /// Drawn as a round dot instead of a tick (one of a set).
    pub radio: bool,
    pub enabled: bool,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Entry {
    Item(Item),
    Separator,
    Submenu { label: String, entries: Vec<Entry> },
}

/// What `trail` is set to when the menu turns it on (the default).
pub const TRAIL_ON: u32 = 3;

fn item(choice: Choice, label: &str) -> Entry {
    Entry::Item(Item {
        choice,
        label: label.to_string(),
        hint: String::new(),
        checked: false,
        radio: false,
        enabled: true,
    })
}

fn with(entry: Entry, f: impl FnOnce(&mut Item)) -> Entry {
    match entry {
        Entry::Item(mut i) => {
            f(&mut i);
            Entry::Item(i)
        }
        other => other,
    }
}

fn run(command: Command, label: &str, keys: &Keymap) -> Entry {
    with(item(Choice::Run(command), label), |i| {
        i.hint = keys.label(command)
    })
}

fn radio(choice: Choice, label: &str, on: bool) -> Entry {
    with(item(choice, label), |i| {
        i.radio = true;
        i.checked = on;
    })
}

fn toggle(choice: Choice, label: &str, on: bool) -> Entry {
    with(item(choice, label), |i| i.checked = on)
}

fn submenu(label: &str, entries: Vec<Entry>) -> Entry {
    Entry::Submenu {
        label: label.to_string(),
        entries,
    }
}

fn theme_entries(s: &State) -> Vec<Entry> {
    let mut out = vec![radio(
        Choice::Theme(""),
        "mittens (default)",
        s.theme.is_empty(),
    )];
    for light in [false, true] {
        out.push(Entry::Separator);
        for t in themes::BUILTIN.iter().filter(|t| t.light == light) {
            out.push(radio(Choice::Theme(t.name), t.name, s.theme == t.name));
        }
    }
    out
}

fn transparency_entries(s: &State) -> Vec<Entry> {
    let mut out: Vec<Entry> = OPACITY_LEVELS
        .iter()
        .map(|&(name, percent)| radio(Choice::Opacity(percent), name, s.opacity == percent))
        .collect();
    out.push(Entry::Separator);
    out.push(toggle(
        Choice::OpaqueWhenFocused,
        "Solid while typing in it",
        s.opaque_when_focused,
    ));
    out
}

fn cursor_entries(s: &State) -> Vec<Entry> {
    let shape = |style: CursorStyle, label| radio(Choice::Cursor(style), label, s.cursor == style);
    vec![
        shape(CursorStyle::Beam, "Line"),
        shape(CursorStyle::Block, "Block"),
        shape(CursorStyle::Underline, "Underline"),
        Entry::Separator,
        toggle(Choice::CursorTrail, "Trail when it jumps", s.trail),
    ]
}

fn tab_bar_entries(s: &State) -> Vec<Entry> {
    let mode = |m: TabBarMode, label| radio(Choice::TabBar(m), label, s.tab_bar == m);
    vec![
        mode(TabBarMode::Auto, "Auto (with 2 or more tabs)"),
        mode(TabBarMode::Always, "Always"),
        mode(TabBarMode::Never, "Never"),
    ]
}

fn title_bar_entries(s: &State) -> Vec<Entry> {
    let mode = |m: TitleBarMode, label| radio(Choice::TitleBar(m), label, s.title_bar == m);
    vec![
        mode(
            TitleBarMode::Hover,
            "Hidden, shown when the pointer rests at the top",
        ),
        mode(TitleBarMode::Native, "Windows title bar"),
        mode(TitleBarMode::None, "No title bar"),
    ]
}

/// The part both menus share: the settings people change most, and the way to all the others.
fn settings_entries(s: &State, keys: &Keymap) -> Vec<Entry> {
    let mut out = vec![
        submenu("Theme", theme_entries(s)),
        submenu("Transparency", transparency_entries(s)),
        submenu("Cursor", cursor_entries(s)),
        submenu("Tab bar", tab_bar_entries(s)),
    ];
    if !s.dropdown {
        out.push(submenu("Title bar", title_bar_entries(s)));
    }
    out.push(toggle(
        Choice::CopyOnSelect,
        "Copy on select",
        s.copy_on_select,
    ));
    out.push(run(Command::Settings, "Settings…", keys));
    out.push(item(Choice::OpenConfig, "Open config file"));
    out
}

fn frame_entries(s: &State) -> Vec<Entry> {
    if s.dropdown {
        return Vec::new();
    }
    vec![
        with(item(Choice::Restore, "Restore"), |i| {
            i.enabled = s.maximized
        }),
        with(item(Choice::Move, "Move"), |i| i.enabled = !s.maximized),
        with(item(Choice::Size, "Size"), |i| i.enabled = !s.maximized),
        item(Choice::Minimize, "Minimize"),
        with(item(Choice::Maximize, "Maximize"), |i| {
            i.enabled = !s.maximized
        }),
        Entry::Separator,
    ]
}

fn layout_entries(s: &State) -> [Entry; 2] {
    [
        item(Choice::SaveLayout, "Save Layout"),
        toggle(
            Choice::LayoutAtStart,
            "Open Layout at Start",
            s.layout_at_start,
        ),
    ]
}

fn profile_entry(s: &State) -> Option<Entry> {
    if s.profiles.is_empty() {
        return None;
    }
    let entries = s
        .profiles
        .iter()
        .take(9)
        .enumerate()
        .map(|(i, name)| item(Choice::NewTabProfile(i as u8 + 1), name))
        .collect();
    Some(submenu("New Tab with Profile", entries))
}

fn closing_entries(close: &str) -> [Entry; 2] {
    [
        item(Choice::NewWindow, "New Window"),
        with(item(Choice::Close, close), |i| i.hint = "Alt+F4".into()),
    ]
}

/// The menu of a right click in the terminal, top to bottom.
pub fn terminal(s: &State, keys: &Keymap) -> Vec<Entry> {
    let mut out = vec![
        with(run(Command::Copy, "Copy", keys), |i| {
            i.enabled = s.selection
        }),
        run(Command::Paste, "Paste", keys),
        run(Command::SelectAll, "Select All", keys),
        run(Command::Search, "Find…", keys),
        Entry::Separator,
        run(Command::NewTab, "New Tab", keys),
        run(Command::SplitRight, "Split Right", keys),
        run(Command::SplitDown, "Split Down", keys),
        run(Command::ClosePane, "Close Pane", keys),
    ];
    out.extend(profile_entry(s));
    out.push(Entry::Separator);
    out.extend(settings_entries(s, keys));
    out.push(Entry::Separator);
    let mut window = frame_entries(s);
    window.push(item(Choice::CopyTitle, "Copy Title"));
    window.extend(layout_entries(s));
    out.push(submenu("Window", window));
    out.extend(closing_entries("Close Window"));
    out
}

/// The menu of a right click on the title bar, top to bottom.
pub fn title(s: &State, keys: &Keymap) -> Vec<Entry> {
    let mut out = frame_entries(s);
    out.push(item(Choice::CopyTitle, "Copy Title"));
    out.push(Entry::Separator);
    out.extend(settings_entries(s, keys));
    out.push(Entry::Separator);
    if let Some(profiles) = profile_entry(s) {
        out.push(profiles);
        out.push(Entry::Separator);
    }
    out.extend(layout_entries(s));
    out.push(Entry::Separator);
    out.extend(closing_entries("Close"));
    out
}

/// The line of `config.toml` an entry changes: its key and the new value as TOML text.
pub fn setting(choice: Choice, s: &State) -> Option<(&'static str, String)> {
    match choice {
        Choice::TabBar(m) => Some(("tab_bar", format!("\"{}\"", m.name()))),
        Choice::TitleBar(m) => Some(("title_bar", format!("\"{}\"", m.name()))),
        Choice::Opacity(percent) => Some(("opacity", percent.to_string())),
        Choice::OpaqueWhenFocused => {
            Some(("opaque_when_focused", (!s.opaque_when_focused).to_string()))
        }
        Choice::Cursor(style) => Some(("cursor_style", format!("\"{}\"", style.name()))),
        Choice::CursorTrail => Some((
            "cursor_trail",
            if s.trail { 0 } else { TRAIL_ON }.to_string(),
        )),
        Choice::CopyOnSelect => Some(("copy_on_select", (!s.copy_on_select).to_string())),
        Choice::LayoutAtStart => {
            let file = if s.layout_at_start { "" } else { FILE_NAME };
            Some(("startup_session", format!("\"{file}\"")))
        }
        Choice::Theme(name) => Some(("theme", format!("\"{name}\""))),
        _ => None,
    }
}

/// Every entry that does something, in menu order (submenus opened up).
pub fn items(entries: &[Entry]) -> Vec<&Item> {
    let mut out = Vec::new();
    for e in entries {
        match e {
            Entry::Item(i) => out.push(i),
            Entry::Submenu { entries, .. } => out.extend(items(entries)),
            Entry::Separator => {}
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::config::{Config, RightClick, parse};

    fn state() -> State {
        State {
            maximized: false,
            tab_bar: TabBarMode::Auto,
            title_bar: TitleBarMode::Hover,
            opacity: 100,
            opaque_when_focused: false,
            cursor: CursorStyle::Beam,
            trail: true,
            copy_on_select: false,
            layout_at_start: false,
            dropdown: false,
            selection: false,
            theme: "",
            profiles: vec![],
        }
    }

    fn keys() -> Keymap {
        Keymap::defaults()
    }

    fn both(s: &State) -> [Vec<Entry>; 2] {
        [terminal(s, &keys()), title(s, &keys())]
    }

    fn find(entries: &[Entry], c: Choice) -> &Item {
        items(entries).into_iter().find(|i| i.choice == c).unwrap()
    }

    fn has(entries: &[Entry], c: Choice) -> bool {
        items(entries).iter().any(|i| i.choice == c)
    }

    #[test]
    fn restore_is_only_for_a_maximized_window() {
        for normal in both(&state()) {
            assert!(!find(&normal, Choice::Restore).enabled);
            assert!(find(&normal, Choice::Maximize).enabled);
            assert!(find(&normal, Choice::Move).enabled && find(&normal, Choice::Size).enabled);
        }
        for big in both(&State {
            maximized: true,
            ..state()
        }) {
            assert!(find(&big, Choice::Restore).enabled);
            assert!(!find(&big, Choice::Maximize).enabled);
            assert!(!find(&big, Choice::Move).enabled && !find(&big, Choice::Size).enabled);
            assert!(find(&big, Choice::Minimize).enabled);
        }
    }

    #[test]
    fn the_drop_down_window_has_no_frame_entries() {
        for menu in both(&State {
            dropdown: true,
            ..state()
        }) {
            assert!(items(&menu).iter().all(|i| !matches!(
                i.choice,
                Choice::Restore
                    | Choice::Move
                    | Choice::Size
                    | Choice::Minimize
                    | Choice::Maximize
                    | Choice::TitleBar(_)
            )));
            assert_ne!(menu.first(), Some(&Entry::Separator));
            assert!(find(&menu, Choice::CopyTitle).enabled);
            assert!(find(&menu, Choice::Close).enabled);
        }
    }

    #[test]
    fn the_terminal_menu_edits_and_splits_with_the_usual_shortcuts() {
        let menu = terminal(&state(), &keys());
        let first: Vec<_> = menu
            .iter()
            .take(4)
            .map(|e| match e {
                Entry::Item(i) => (i.label.as_str(), i.hint.as_str()),
                _ => ("", ""),
            })
            .collect();
        assert_eq!(
            first,
            [
                ("Copy", "Ctrl+Shift+C"),
                ("Paste", "Ctrl+Shift+V"),
                ("Select All", "Ctrl+Shift+A"),
                ("Find…", "Ctrl+Shift+F"),
            ]
        );
        assert!(!find(&menu, Choice::Run(Command::Copy)).enabled);
        let selected = terminal(
            &State {
                selection: true,
                ..state()
            },
            &keys(),
        );
        assert!(find(&selected, Choice::Run(Command::Copy)).enabled);
        for command in [
            Command::NewTab,
            Command::SplitRight,
            Command::SplitDown,
            Command::ClosePane,
        ] {
            assert!(!find(&menu, Choice::Run(command)).hint.is_empty());
        }
        assert!(!has(&title(&state(), &keys()), Choice::Run(Command::Paste)));
    }

    #[test]
    fn every_menu_leads_to_the_settings() {
        for menu in both(&State {
            dropdown: true,
            ..state()
        })
        .into_iter()
        .chain(both(&state()))
        {
            let settings = find(&menu, Choice::Run(Command::Settings));
            assert_eq!(settings.hint, "Ctrl+Shift+,");
            assert!(settings.enabled);
            assert!(find(&menu, Choice::OpenConfig).enabled);
        }
    }

    #[test]
    fn the_current_settings_are_ticked() {
        for menu in both(&State {
            tab_bar: TabBarMode::Always,
            title_bar: TitleBarMode::None,
            opacity: 88,
            opaque_when_focused: true,
            cursor: CursorStyle::Block,
            trail: false,
            copy_on_select: true,
            ..state()
        }) {
            assert!(find(&menu, Choice::TabBar(TabBarMode::Always)).checked);
            assert!(!find(&menu, Choice::TabBar(TabBarMode::Auto)).checked);
            assert!(find(&menu, Choice::TitleBar(TitleBarMode::None)).checked);
            assert!(!find(&menu, Choice::TitleBar(TitleBarMode::Hover)).checked);
            assert!(find(&menu, Choice::Opacity(88)).checked);
            assert!(!find(&menu, Choice::Opacity(100)).checked);
            assert!(find(&menu, Choice::OpaqueWhenFocused).checked);
            assert!(find(&menu, Choice::Cursor(CursorStyle::Block)).checked);
            assert!(!find(&menu, Choice::Cursor(CursorStyle::Beam)).checked);
            assert!(!find(&menu, Choice::CursorTrail).checked);
            assert!(find(&menu, Choice::CopyOnSelect).checked);
            assert!(find(&menu, Choice::TabBar(TabBarMode::Never)).radio);
            assert!(!find(&menu, Choice::CursorTrail).radio);
        }
    }

    #[test]
    fn no_choice_is_in_a_menu_twice() {
        for menu in both(&state()) {
            let all = items(&menu);
            let mut seen = Vec::new();
            for i in &all {
                assert!(!seen.contains(&i.choice), "{:?} twice", i.choice);
                seen.push(i.choice);
            }
            for c in [
                Choice::Restore,
                Choice::Move,
                Choice::Size,
                Choice::Minimize,
                Choice::Maximize,
                Choice::CopyTitle,
                Choice::CursorTrail,
                Choice::CopyOnSelect,
                Choice::OpaqueWhenFocused,
                Choice::SaveLayout,
                Choice::LayoutAtStart,
                Choice::OpenConfig,
                Choice::NewWindow,
                Choice::Close,
            ] {
                assert!(seen.contains(&c), "{c:?} is missing");
            }
            assert!(all.iter().all(|i| !i.label.is_empty()));
        }
    }

    #[test]
    fn the_settings_they_write_load_back_the_same() {
        let written = |choice| {
            let (k, v) = setting(choice, &state()).unwrap();
            parse(&format!("{k} = {v}")).unwrap()
        };
        for tab_bar in [TabBarMode::Auto, TabBarMode::Always, TabBarMode::Never] {
            assert_eq!(written(Choice::TabBar(tab_bar)).window.tab_bar, tab_bar);
        }
        for title_bar in [
            TitleBarMode::Hover,
            TitleBarMode::Native,
            TitleBarMode::None,
        ] {
            assert_eq!(
                written(Choice::TitleBar(title_bar)).window.title_bar,
                title_bar
            );
        }
        for (_, percent) in OPACITY_LEVELS {
            assert_eq!(written(Choice::Opacity(percent)).window.opacity, percent);
        }
        for style in [
            CursorStyle::Block,
            CursorStyle::Beam,
            CursorStyle::Underline,
        ] {
            assert_eq!(written(Choice::Cursor(style)).cursor.style, style);
        }
        assert!(
            written(Choice::OpaqueWhenFocused)
                .window
                .opaque_when_focused
        );
        assert_eq!(Config::default().mouse.right_click, RightClick::Menu);
    }

    #[test]
    fn every_bundled_theme_can_be_picked_and_loads_back() {
        let menu = terminal(&state(), &keys());
        let picked = |name: &str| {
            items(&menu)
                .into_iter()
                .any(|i| i.choice == Choice::Theme(name_static(name)))
        };
        fn name_static(n: &str) -> &'static str {
            themes::names().find(|x| *x == n).unwrap_or("")
        }
        assert!(picked(""));
        for name in themes::names() {
            assert!(picked(name), "{name} is not in the menu");
            let (k, v) = setting(Choice::Theme(name_static(name)), &state()).unwrap();
            let cfg = parse(&format!("{k} = {v}")).unwrap();
            assert_eq!(cfg.colors, themes::builtin(name).unwrap().colors());
        }
        let (k, v) = setting(Choice::Theme(""), &state()).unwrap();
        assert_eq!(
            parse(&format!("{k} = {v}")).unwrap().colors,
            Config::default().colors
        );
    }

    #[test]
    fn profiles_get_a_submenu_only_when_there_are_some() {
        for none in both(&state()) {
            assert!(
                items(&none)
                    .iter()
                    .all(|i| !matches!(i.choice, Choice::NewTabProfile(_)))
            );
        }
        let many: Vec<String> = (1..=12).map(|i| format!("p{i}")).collect();
        for menu in both(&State {
            profiles: many,
            ..state()
        }) {
            let picks: Vec<_> = items(&menu)
                .into_iter()
                .filter_map(|i| match i.choice {
                    Choice::NewTabProfile(n) => Some((n, i.label.clone())),
                    _ => None,
                })
                .collect();
            assert_eq!(picks.len(), 9);
            assert_eq!(picks[0], (1, "p1".to_string()));
            assert_eq!(picks[8], (9, "p9".to_string()));
            let all = items(&menu);
            assert_eq!(all[all.len() - 2].choice, Choice::NewWindow);
            assert_eq!(all[all.len() - 1].choice, Choice::Close);
        }
        assert_eq!(setting(Choice::NewTabProfile(1), &state()), None);
    }

    #[test]
    fn the_current_theme_is_the_one_dot() {
        let menu = terminal(
            &State {
                theme: "nord",
                ..state()
            },
            &keys(),
        );
        let on: Vec<_> = items(&menu)
            .into_iter()
            .filter(|i| matches!(i.choice, Choice::Theme(_)) && i.checked)
            .collect();
        assert_eq!(on.len(), 1);
        assert_eq!(on[0].choice, Choice::Theme("nord"));
        let menu = terminal(
            &State {
                theme: "my-own-thing",
                ..state()
            },
            &keys(),
        );
        assert!(
            items(&menu)
                .iter()
                .all(|i| !matches!(i.choice, Choice::Theme(_)) || !i.checked)
        );
    }

    #[test]
    fn switches_flip_the_current_value() {
        let on = state();
        let off = State {
            trail: false,
            copy_on_select: true,
            opaque_when_focused: true,
            ..on.clone()
        };
        let (k, v) = setting(Choice::CursorTrail, &on).unwrap();
        assert_eq!(parse(&format!("{k} = {v}")).unwrap().cursor.trail, 0);
        let (k, v) = setting(Choice::CursorTrail, &off).unwrap();
        assert_eq!(
            parse(&format!("{k} = {v}")).unwrap().cursor.trail,
            Config::default().cursor.trail
        );
        let (k, v) = setting(Choice::CopyOnSelect, &on).unwrap();
        assert!(parse(&format!("{k} = {v}")).unwrap().mouse.copy_on_select);
        let (k, v) = setting(Choice::CopyOnSelect, &off).unwrap();
        assert!(!parse(&format!("{k} = {v}")).unwrap().mouse.copy_on_select);
        let (k, v) = setting(Choice::OpaqueWhenFocused, &off).unwrap();
        assert!(
            !parse(&format!("{k} = {v}"))
                .unwrap()
                .window
                .opaque_when_focused
        );
    }

    #[test]
    fn the_layout_switch_writes_the_saved_file_or_nothing() {
        let off = state();
        assert!(!find(&title(&off, &keys()), Choice::LayoutAtStart).checked);
        let (k, v) = setting(Choice::LayoutAtStart, &off).unwrap();
        let cfg = parse(&format!("{k} = {v}")).unwrap();
        assert_eq!(cfg.shell.startup_session, FILE_NAME);
        let on = State {
            layout_at_start: true,
            ..off
        };
        assert!(find(&title(&on, &keys()), Choice::LayoutAtStart).checked);
        let (k, v) = setting(Choice::LayoutAtStart, &on).unwrap();
        let cfg = parse(&format!("{k} = {v}")).unwrap();
        assert_eq!(cfg.shell.startup_session, "");
    }

    #[test]
    fn only_settings_have_a_setting() {
        let s = state();
        for c in [
            Choice::Restore,
            Choice::Move,
            Choice::Size,
            Choice::Minimize,
            Choice::Maximize,
            Choice::CopyTitle,
            Choice::Run(Command::Paste),
            Choice::SaveLayout,
            Choice::OpenConfig,
            Choice::NewWindow,
            Choice::Close,
        ] {
            assert_eq!(setting(c, &s), None, "{c:?}");
        }
    }
}
