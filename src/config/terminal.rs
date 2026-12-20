//! How the terminal itself behaves.

use serde::Deserialize;

/// What programs may do with the clipboard (OSC 52).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum Osc52Mode {
    Off,
    Write,
    ReadWrite,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum BellMode {
    None,
    Flash,
    Sound,
    Both,
}

settings! {
    TerminalSettings {
        scrollback: usize, "scrollback", 10_000;
        osc52: Osc52Mode, "osc52", Osc52Mode::Write;
        bell: BellMode, "bell", BellMode::Flash;
        kitty_keyboard: bool, "kitty_keyboard", false;
    }
}
