//! Mouse and clipboard behavior.

use serde::Deserialize;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum RightClick {
    Paste,
    None,
}

settings! {
    MouseSettings {
        copy_on_select: bool, "copy_on_select", false;
        right_click: RightClick, "right_click", RightClick::Paste;
        smooth_scroll: bool, "smooth_scroll", true;
    }
}
