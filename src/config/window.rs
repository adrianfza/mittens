//! The window: size, borders, tab bar, title bar.

use serde::Deserialize;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum TabBarMode {
    Auto,
    Always,
    Never,
}

/// What the strip at the top of the window does.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum TitleBarMode {
    /// The usual Windows title bar.
    Native,
    /// Hidden until the pointer rests at the top edge, like in Zen.
    Hover,
}

impl TabBarMode {
    /// The word used in `config.toml`.
    pub fn name(self) -> &'static str {
        match self {
            TabBarMode::Auto => "auto",
            TabBarMode::Always => "always",
            TabBarMode::Never => "never",
        }
    }
}

impl TitleBarMode {
    /// The word used in `config.toml`.
    pub fn name(self) -> &'static str {
        match self {
            TitleBarMode::Native => "native",
            TitleBarMode::Hover => "hover",
        }
    }
}

settings! {
    /// The window and what is drawn around the terminal.
    WindowSettings {
        /// Pixels around the text.
        padding: u32, "padding", 6;
        /// Starting size, in cells.
        columns: u16, "columns", 110;
        rows: u16, "rows", 30;
        dark_title_bar: bool, "dark_title_bar", true;
        tab_bar: TabBarMode, "tab_bar", TabBarMode::Auto;
        /// How much text in panes you are not typing in fades (0 to 1).
        inactive_pane_dim: f32, "inactive_pane_dim", 0.25;
        title_bar: TitleBarMode, "title_bar", TitleBarMode::Hover;
        /// Milliseconds the pointer must rest at the top edge before the
        /// title bar slides in, so moving past it does nothing.
        title_bar_delay: u32, "title_bar_delay", 350;
        /// Milliseconds after the pointer leaves before the title bar hides.
        title_bar_hide_delay: u32, "title_bar_hide_delay", 600;
    }
}

impl WindowSettings {
    pub fn validate(&self) -> Result<(), String> {
        if self.title_bar_delay > 5_000 || self.title_bar_hide_delay > 5_000 {
            return Err(
                "title_bar_delay and title_bar_hide_delay go up to 5000 milliseconds".into(),
            );
        }
        Ok(())
    }
}
