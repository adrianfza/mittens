//! Mouse and clipboard behavior.

use serde::Deserialize;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum RightClick {
    Menu,
    Paste,
    None,
}

impl RightClick {
    /// The word used in `config.toml`.
    pub fn name(self) -> &'static str {
        match self {
            RightClick::Menu => "menu",
            RightClick::Paste => "paste",
            RightClick::None => "none",
        }
    }
}

settings! {
    MouseSettings {
        copy_on_select: bool, "copy_on_select", false;
        right_click: RightClick, "right_click", RightClick::Menu;
        smooth_scroll: bool, "smooth_scroll", true;
    }
}
