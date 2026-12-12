//! Live reload: what a freshly read config file changes in a running window.
//!
//! mittens looks at the config file about once a second; when it was saved it
//! reads it again and compares the new settings with the ones in use. The
//! window then applies exactly what differs (`win/app/reload.rs`). A file with
//! a mistake in it changes nothing: the running settings stay, and the mistake
//! is shown in the window.
//!
//! This module only decides *what* changed, so it is tested without a window.

use super::Config;

/// What differs between two configs, grouped by what has to be redone.
#[derive(Debug, Default, Clone, PartialEq, Eq)]
pub struct Changes {
    /// The colors (theme and `[colors]`).
    pub colors: bool,
    /// The font, its size or spacing, or the padding: the grid is recomputed.
    pub font: bool,
    /// The cursor's shape or its trail.
    pub cursor: bool,
    /// Tab bar, dimming, dark title bar, or the title bar's delays.
    pub window: bool,
    /// The title bar switched between hidden and native.
    pub frame: bool,
    /// The shortcuts.
    pub keys: bool,
    /// Which shell new panes run (`shell`, `shell_args`, profiles...).
    pub shell: bool,
    /// Scrollback or the clipboard access of programs.
    pub terminal: bool,
    /// Settings that only count when mittens starts, by name.
    pub restart: Vec<&'static str>,
}

impl Changes {
    /// Nothing differs.
    pub fn none(&self) -> bool {
        *self == Changes::default()
    }
}

/// What applying `new` in place of `old` changes.
pub fn changes(old: &Config, new: &Config) -> Changes {
    let mut c = Changes {
        colors: old.colors != new.colors,
        font: old.font != new.font
            || old.typography != new.typography
            || old.window.padding != new.window.padding,
        cursor: old.cursor != new.cursor,
        window: old.window.tab_bar != new.window.tab_bar
            || old.window.dark_title_bar != new.window.dark_title_bar
            || old.window.inactive_pane_dim != new.window.inactive_pane_dim
            || old.window.title_bar_delay != new.window.title_bar_delay
            || old.window.title_bar_hide_delay != new.window.title_bar_hide_delay,
        frame: old.window.title_bar != new.window.title_bar,
        keys: old.shortcuts != new.shortcuts,
        shell: old.shell != new.shell || old.profiles != new.profiles,
        terminal: old.terminal != new.terminal,
        restart: Vec::new(),
    };
    if old.render.renderer != new.render.renderer {
        c.restart.push("renderer");
    }
    if old.window.columns != new.window.columns {
        c.restart.push("columns");
    }
    if old.window.rows != new.window.rows {
        c.restart.push("rows");
    }
    c
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::config::parse;

    fn cfg(text: &str) -> Config {
        parse(text).unwrap()
    }

    #[test]
    fn the_same_file_changes_nothing() {
        let a = cfg("font_size = 13\ntheme = \"nord\"");
        assert!(changes(&a, &a.clone()).none());
        // Comments and order don't count.
        let b = cfg("# hi\ntheme = \"nord\"\nfont_size = 13");
        assert!(changes(&a, &b).none());
    }

    #[test]
    fn each_setting_lands_in_its_group() {
        let base = Config::default();
        let check = |text: &str, f: fn(&Changes) -> bool| {
            let c = changes(&base, &cfg(text));
            assert!(f(&c), "{text}: {c:?}");
            assert!(!c.none());
        };
        check("theme = \"nord\"", |c| c.colors);
        check("[colors]\ncursor = \"#ff00ff\"", |c| c.colors);
        check("font_size = 15", |c| c.font);
        check("font_family = \"Consolas\"", |c| c.font);
        check("line_height = 1.2", |c| c.font);
        check("padding = 12", |c| c.font);
        check("cursor_trail = 0", |c| c.cursor);
        check("tab_bar = \"always\"", |c| c.window);
        check("title_bar = \"native\"", |c| c.frame);
        check("[keys]\n\"ctrl+shift+n\" = \"new_tab\"", |c| c.keys);
        check("shell = \"cmd\"", |c| c.shell);
        check("[[profiles]]\nname = \"a\"\nshell = \"cmd\"", |c| c.shell);
        check("scrollback = 500", |c| c.terminal);
    }

    #[test]
    fn some_settings_only_count_at_the_next_start() {
        let base = Config::default();
        let c = changes(&base, &cfg("renderer = \"gdi\"\ncolumns = 100\nrows = 40"));
        assert_eq!(c.restart, vec!["renderer", "columns", "rows"]);
        // Nothing else moved, so the window has nothing to redo.
        assert!(!c.colors && !c.font && !c.window && !c.shell);
    }

    #[test]
    fn a_change_is_not_blamed_on_other_groups() {
        let c = changes(&Config::default(), &cfg("theme = \"dracula\""));
        assert!(c.colors && !c.font && !c.cursor && !c.window && !c.keys && !c.shell);
        assert!(c.restart.is_empty());
    }
}
