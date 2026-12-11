//! Mouse and clipboard behavior.

use serde::Deserialize;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum RightClick {
    Paste,
    None,
}

settings! {
    /// What the mouse buttons do when no program asked for the mouse.
    MouseSettings {
        /// Copy to the clipboard as soon as the mouse button is let go.
        copy_on_select: bool, "copy_on_select", false;
        /// "paste" (copies the selection first, if there is one) or "none".
        right_click: RightClick, "right_click", RightClick::Paste;
    }
}
