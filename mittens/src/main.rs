// Release builds are GUI apps (no console window flashes up). Debug builds
// keep the console so `eprintln!` debugging works.
#![cfg_attr(all(windows, not(debug_assertions)), windows_subsystem = "windows")]
// On other platforms only the tests use most of this code.
#![cfg_attr(not(windows), allow(dead_code))]

mod boxdraw;
mod chrome;
mod cli;
mod cmap;
mod config;
mod keymap;
mod keys;
mod layout;
mod shell;
mod term;
mod theme;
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
