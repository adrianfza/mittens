//! mittens: a fast, kitty-like terminal for Windows.
//!
//! Everything that doesn't need Windows lives here, so it can be tested on any
//! OS (see `tests/`). The window, the shell connection and the renderers are in
//! the binary (`src/win/`).
//!
//! The library is the backend, the binary is the window:
//!
//! - [`config`]: settings in groups, and [`keymap`]: shortcuts
//! - [`session`]: tabs and panes; [`layout`]: how panes are split
//! - [`term`]: the terminal emulation (VT parsing, screen, scrollback)
//! - [`select`], [`mouse`], [`keys`]: selection, and what to send for mouse and keys
//! - [`theme`], [`trail`], [`chrome`], [`boxdraw`], [`cmap`]: how things look
//! - [`titlebar`], [`menu`]: the hidden title bar and its right-click menu
//! - [`shell`], [`cli`]: which shell to start, and the command line

pub mod boxdraw;
pub mod chrome;
pub mod cli;
pub mod cmap;
pub mod config;
pub mod keymap;
pub mod keys;
pub mod layout;
pub mod menu;
pub mod mouse;
pub mod select;
pub mod session;
pub mod shell;
pub mod term;
pub mod theme;
pub mod titlebar;
pub mod trail;
