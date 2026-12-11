// Release builds are GUI apps (no console window flashes up). Debug builds
// keep the console so `eprintln!` debugging works.
#![cfg_attr(all(windows, not(debug_assertions)), windows_subsystem = "windows")]

// The platform-independent parts live in the library (src/lib.rs) so the
// tests in tests/ can use them. The window code in win/ reaches them as
// `crate::config`, `crate::term` and so on through these imports.
#[cfg(windows)]
use mittens::{
    boxdraw, chrome, cli, cmap, config, keymap, keys, layout, menu, mouse, select, session, shell,
    term, theme, titlebar, trail,
};

#[cfg(windows)]
mod win;

fn main() {
    #[cfg(windows)]
    win::run();

    #[cfg(not(windows))]
    {
        eprintln!("mittens is a Windows terminal. Build and run it on Windows (see README.md).");
        std::process::exit(1);
    }
}
