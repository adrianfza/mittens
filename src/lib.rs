//! mittens: a fast, kitty-like terminal for Windows.
//!
//! Everything that doesn't need Windows lives here, so it can be tested on any
//! OS (see `tests/`). The window, the shell connection and the renderers are in
//! the binary (`src/win/`).

pub mod boxdraw;
pub mod chrome;
pub mod cli;
pub mod cmap;
pub mod config;
pub mod keymap;
pub mod keys;
pub mod layout;
pub mod shell;
pub mod term;
pub mod theme;
pub mod trail;
