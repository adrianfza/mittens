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
    None,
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
            TitleBarMode::None => "none",
        }
    }
}

/// The most see-through the window can be made, in percent.
pub const MIN_OPACITY: u32 = 20;

/// The transparency choices of the menu and the Settings window: name and `opacity`.
pub const OPACITY_LEVELS: [(&str, u32); 4] =
    [("Off", 100), ("Low", 95), ("Medium", 88), ("High", 80)];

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
        opacity: u32, "opacity", 100;
        opaque_when_focused: bool, "opaque_when_focused", false;
        dropdown: bool, "dropdown", true;
        dropdown_hotkey: String, "dropdown_hotkey", "win+`".to_string();
        dropdown_height: u32, "dropdown_height", 50;
        dropdown_animation: u32, "dropdown_animation", 150;
    }
}

impl WindowSettings {
    /// How opaque the window is now, from 0 (gone) to 255 (solid).
    pub fn alpha(&self, focused: bool) -> u8 {
        if focused && self.opaque_when_focused {
            return 255;
        }
        (self.opacity.clamp(MIN_OPACITY, 100) * 255 / 100) as u8
    }

    pub fn validate(&self) -> Result<(), String> {
        if self.title_bar_delay > 5_000 || self.title_bar_hide_delay > 5_000 {
            return Err(
                "title_bar_delay and title_bar_hide_delay go up to 5000 milliseconds".into(),
            );
        }
        if self.title_bar_animation > 2_000 {
            return Err("title_bar_animation goes up to 2000 milliseconds".into());
        }
        if !(MIN_OPACITY..=100).contains(&self.opacity) {
            return Err(format!("opacity goes from {MIN_OPACITY} to 100 percent"));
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

#[cfg(test)]
mod tests {
    use super::*;
    use crate::config::parse;

    fn window(text: &str) -> WindowSettings {
        parse(text).unwrap().window
    }

    #[test]
    fn opacity_becomes_alpha_and_focus_can_make_it_solid() {
        assert_eq!(window("").alpha(true), 255);
        assert_eq!(window("opacity = 80").alpha(true), 204);
        assert_eq!(window("opacity = 80").alpha(false), 204);
        let focused_solid = window("opacity = 80\nopaque_when_focused = true");
        assert_eq!(focused_solid.alpha(true), 255);
        assert_eq!(focused_solid.alpha(false), 204);
        assert_eq!(window("opacity = 20").alpha(false), 51);
    }

    #[test]
    fn opacity_has_limits() {
        for bad in [
            "opacity = 19",
            "opacity = 101",
            "opacity = -1",
            "opacity = 0.5",
        ] {
            assert!(parse(bad).is_err(), "{bad}");
        }
    }

    #[test]
    fn every_title_bar_mode_loads_back_from_its_name() {
        for mode in [
            TitleBarMode::Hover,
            TitleBarMode::Native,
            TitleBarMode::None,
        ] {
            let text = format!("title_bar = \"{}\"", mode.name());
            assert_eq!(window(&text).title_bar, mode);
        }
    }
}
