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
    Native,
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
    WindowSettings {
        padding: u32, "padding", 6;
        columns: u16, "columns", 110;
        rows: u16, "rows", 30;
        dark_title_bar: bool, "dark_title_bar", true;
        tab_bar: TabBarMode, "tab_bar", TabBarMode::Auto;
        inactive_pane_dim: f32, "inactive_pane_dim", 0.25;
        title_bar: TitleBarMode, "title_bar", TitleBarMode::Hover;
        title_bar_delay: u32, "title_bar_delay", 100;
        title_bar_hide_delay: u32, "title_bar_hide_delay", 250;
        title_bar_animation: u32, "title_bar_animation", 160;
        dropdown_hotkey: String, "dropdown_hotkey", "win+`".to_string();
        dropdown_height: u32, "dropdown_height", 50;
        dropdown_animation: u32, "dropdown_animation", 150;
    }
}

impl WindowSettings {
    pub fn validate(&self) -> Result<(), String> {
        if self.title_bar_delay > 5_000 || self.title_bar_hide_delay > 5_000 {
            return Err(
                "title_bar_delay and title_bar_hide_delay go up to 5000 milliseconds".into(),
            );
        }
        if self.title_bar_animation > 2_000 {
            return Err("title_bar_animation goes up to 2000 milliseconds".into());
        }
        crate::dropdown::parse_hotkey(&self.dropdown_hotkey)
            .map_err(|e| format!("dropdown_hotkey: {e}"))?;
        if !(20..=100).contains(&self.dropdown_height) {
            return Err("dropdown_height goes from 20 to 100 percent".into());
        }
        if self.dropdown_animation > 2_000 {
            return Err("dropdown_animation goes up to 2000 milliseconds".into());
        }
        Ok(())
    }
}
