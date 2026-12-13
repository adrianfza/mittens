//! Keyboard shortcuts: the `[keys]` table.

use serde::Deserialize;
use std::collections::BTreeMap;

#[derive(Debug, Clone, Default, PartialEq, Deserialize)]
#[serde(transparent)]
pub struct Shortcuts {
    /// `"ctrl+shift+t" = "new_tab"`; the value "none" turns a default off.
    pub keys: BTreeMap<String, String>,
}
