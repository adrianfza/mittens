//! The right-click menu of the title bar.

use crate::config::{TabBarMode, TitleBarMode, themes};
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
    TabBar(TabBarMode),
    TitleBar(TitleBarMode),
    CursorTrail,
    CopyOnSelect,
    Theme(&'static str),
    NewTabProfile(u8),
    SaveLayout,
    LayoutAtStart,
    Options,
    NewWindow,
    Close,
}

/// What the menu needs to know to draw itself.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct State {
    pub maximized: bool,
    pub tab_bar: TabBarMode,
    pub title_bar: TitleBarMode,
    /// `cursor_trail` is not 0.
    pub trail: bool,
    pub copy_on_select: bool,
    /// `startup_session` is the saved layout.
    pub layout_at_start: bool,
    /// The window is the drop-down one, which has no frame to move or resize.
    pub dropdown: bool,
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
    pub hint: &'static str,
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
        hint: "",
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

fn radio(choice: Choice, label: &str, on: bool) -> Entry {
    with(item(choice, label), |i| {
        i.radio = true;
        i.checked = on;
    })
}

fn toggle(choice: Choice, label: &str, on: bool) -> Entry {
    with(item(choice, label), |i| i.checked = on)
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

/// The entries of the menu, top to bottom.
pub fn build(s: &State) -> Vec<Entry> {
    let mut entries = all_entries(s);
    if s.dropdown {
        entries.retain(|e| !needs_a_frame(e));
        if entries.first() == Some(&Entry::Separator) {
            entries.remove(0);
        }
    }
    entries
}

fn needs_a_frame(entry: &Entry) -> bool {
    match entry {
        Entry::Item(i) => matches!(
            i.choice,
            Choice::Restore | Choice::Move | Choice::Size | Choice::Minimize | Choice::Maximize
        ),
        Entry::Submenu { entries, .. } => items(entries)
            .iter()
            .any(|i| matches!(i.choice, Choice::TitleBar(_))),
        Entry::Separator => false,
    }
}

fn all_entries(s: &State) -> Vec<Entry> {
    use Entry::{Separator, Submenu};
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
        Separator,
        item(Choice::CopyTitle, "Copy Title"),
        Separator,
        Submenu {
            label: "Tab bar".into(),
            entries: vec![
                radio(
                    Choice::TabBar(TabBarMode::Auto),
                    "Auto (with 2 or more tabs)",
                    s.tab_bar == TabBarMode::Auto,
                ),
                radio(
                    Choice::TabBar(TabBarMode::Always),
                    "Always",
                    s.tab_bar == TabBarMode::Always,
                ),
                radio(
                    Choice::TabBar(TabBarMode::Never),
                    "Never",
                    s.tab_bar == TabBarMode::Never,
                ),
            ],
        },
        Submenu {
            label: "Title bar".into(),
            entries: vec![
                radio(
                    Choice::TitleBar(TitleBarMode::Hover),
                    "Hidden, shown when the pointer rests at the top",
                    s.title_bar == TitleBarMode::Hover,
                ),
                radio(
                    Choice::TitleBar(TitleBarMode::Native),
                    "Windows title bar",
                    s.title_bar == TitleBarMode::Native,
                ),
            ],
        },
        toggle(Choice::CursorTrail, "Cursor trail", s.trail),
        toggle(Choice::CopyOnSelect, "Copy on select", s.copy_on_select),
        Submenu {
            label: "Theme".into(),
            entries: theme_entries(s),
        },
        item(Choice::Options, "Options…"),
        Separator,
    ]
    .into_iter()
    .chain(profile_entries(s))
    .chain([
        item(Choice::SaveLayout, "Save Layout"),
        toggle(
            Choice::LayoutAtStart,
            "Open Layout at Start",
            s.layout_at_start,
        ),
        Separator,
        item(Choice::NewWindow, "New Window"),
        with(item(Choice::Close, "Close"), |i| i.hint = "Alt+F4"),
    ])
    .collect()
}

fn profile_entries(s: &State) -> Vec<Entry> {
    if s.profiles.is_empty() {
        return Vec::new();
    }
    let entries = s
        .profiles
        .iter()
        .take(9)
        .enumerate()
        .map(|(i, name)| item(Choice::NewTabProfile(i as u8 + 1), name))
        .collect();
    vec![
        Entry::Submenu {
            label: "New Tab with Profile".into(),
            entries,
        },
        Entry::Separator,
    ]
}

/// The line of `config.toml` an entry changes: its key and the new value as TOML text.
pub fn setting(choice: Choice, s: &State) -> Option<(&'static str, String)> {
    match choice {
        Choice::TabBar(m) => Some(("tab_bar", format!("\"{}\"", m.name()))),
        Choice::TitleBar(m) => Some(("title_bar", format!("\"{}\"", m.name()))),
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
    use crate::config::{Config, parse};

    fn state() -> State {
        State {
            maximized: false,
            tab_bar: TabBarMode::Auto,
            title_bar: TitleBarMode::Hover,
            trail: true,
            copy_on_select: false,
            layout_at_start: false,
            dropdown: false,
            theme: "",
            profiles: vec![],
        }
    }

    fn find(entries: &[Entry], c: Choice) -> &Item {
        items(entries).into_iter().find(|i| i.choice == c).unwrap()
    }

    #[test]
    fn restore_is_only_for_a_maximized_window() {
        let normal = build(&state());
        assert!(!find(&normal, Choice::Restore).enabled);
        assert!(find(&normal, Choice::Maximize).enabled);
        assert!(find(&normal, Choice::Move).enabled && find(&normal, Choice::Size).enabled);

        let big = build(&State {
            maximized: true,
            ..state()
        });
        assert!(find(&big, Choice::Restore).enabled);
        assert!(!find(&big, Choice::Maximize).enabled);
        assert!(!find(&big, Choice::Move).enabled && !find(&big, Choice::Size).enabled);
        assert!(find(&big, Choice::Minimize).enabled);
    }

    #[test]
    fn the_drop_down_window_has_no_frame_entries() {
        let menu = build(&State {
            dropdown: true,
            ..state()
        });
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

    #[test]
    fn the_current_settings_are_ticked() {
        let menu = build(&State {
            tab_bar: TabBarMode::Always,
            title_bar: TitleBarMode::Native,
            trail: false,
            copy_on_select: true,
            ..state()
        });
        assert!(find(&menu, Choice::TabBar(TabBarMode::Always)).checked);
        assert!(!find(&menu, Choice::TabBar(TabBarMode::Auto)).checked);
        assert!(find(&menu, Choice::TitleBar(TitleBarMode::Native)).checked);
        assert!(!find(&menu, Choice::TitleBar(TitleBarMode::Hover)).checked);
        assert!(!find(&menu, Choice::CursorTrail).checked);
        assert!(find(&menu, Choice::CopyOnSelect).checked);
        assert!(find(&menu, Choice::TabBar(TabBarMode::Never)).radio);
        assert!(!find(&menu, Choice::CursorTrail).radio);
    }

    #[test]
    fn every_choice_is_in_the_menu_once() {
        let menu = build(&state());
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
            Choice::SaveLayout,
            Choice::LayoutAtStart,
            Choice::Options,
            Choice::NewWindow,
            Choice::Close,
        ] {
            assert!(seen.contains(&c), "{c:?} is missing");
        }
        assert!(all.iter().all(|i| !i.label.is_empty()));
    }

    #[test]
    fn the_settings_they_write_load_back_the_same() {
        for tab_bar in [TabBarMode::Auto, TabBarMode::Always, TabBarMode::Never] {
            let (k, v) = setting(Choice::TabBar(tab_bar), &state()).unwrap();
            let cfg = parse(&format!("{k} = {v}")).unwrap();
            assert_eq!(cfg.window.tab_bar, tab_bar);
        }
        for title_bar in [TitleBarMode::Hover, TitleBarMode::Native] {
            let (k, v) = setting(Choice::TitleBar(title_bar), &state()).unwrap();
            let cfg = parse(&format!("{k} = {v}")).unwrap();
            assert_eq!(cfg.window.title_bar, title_bar);
        }
    }

    #[test]
    fn every_bundled_theme_can_be_picked_and_loads_back() {
        let menu = build(&state());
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
        let none = build(&state());
        assert!(
            items(&none)
                .iter()
                .all(|i| !matches!(i.choice, Choice::NewTabProfile(_)))
        );
        let many: Vec<String> = (1..=12).map(|i| format!("p{i}")).collect();
        let menu = build(&State {
            profiles: many,
            ..state()
        });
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
        assert_eq!(setting(Choice::NewTabProfile(1), &state()), None);
        let all = items(&menu);
        assert_eq!(all[all.len() - 2].choice, Choice::NewWindow);
        assert_eq!(all[all.len() - 1].choice, Choice::Close);
    }

    #[test]
    fn the_current_theme_is_the_one_dot() {
        let menu = build(&State {
            theme: "nord",
            ..state()
        });
        let on: Vec<_> = items(&menu)
            .into_iter()
            .filter(|i| matches!(i.choice, Choice::Theme(_)) && i.checked)
            .collect();
        assert_eq!(on.len(), 1);
        assert_eq!(on[0].choice, Choice::Theme("nord"));
        let menu = build(&State {
            theme: "my-own-thing",
            ..state()
        });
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
    }

    #[test]
    fn the_layout_switch_writes_the_saved_file_or_nothing() {
        let off = state();
        assert!(!find(&build(&off), Choice::LayoutAtStart).checked);
        let (k, v) = setting(Choice::LayoutAtStart, &off).unwrap();
        let cfg = parse(&format!("{k} = {v}")).unwrap();
        assert_eq!(cfg.shell.startup_session, FILE_NAME);
        let on = State {
            layout_at_start: true,
            ..off
        };
        assert!(find(&build(&on), Choice::LayoutAtStart).checked);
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
            Choice::SaveLayout,
            Choice::Options,
            Choice::NewWindow,
            Choice::Close,
        ] {
            assert_eq!(setting(c, &s), None, "{c:?}");
        }
    }
}
