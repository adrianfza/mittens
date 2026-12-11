//! Keyboard shortcuts: the `[keys]` table.
//!
//! This is only what the user wrote. The defaults, the key names and the
//! commands are in `crate::keymap`, which combines them into the `Keymap`
//! the window uses.

use serde::Deserialize;
use std::collections::BTreeMap;

#[derive(Debug, Clone, Default, PartialEq, Deserialize)]
#[serde(transparent)]
pub struct Shortcuts {
    /// `"ctrl+shift+t" = "new_tab"`; the value "none" turns a default off.
    pub keys: BTreeMap<String, String>,
}
