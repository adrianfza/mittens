#![cfg_attr(all(windows, not(debug_assertions)), windows_subsystem = "windows")]

#[cfg(windows)]
use mittens::{
    boxdraw, chrome, cli, cmap, color_font, config, cwd, dialog, dropdown, explorer, hints, ime,
    keymap, keys, kitty_keys, layout, layout_file, menu, mouse, options, padding, resource, scroll,
    search, select, session, shell, term, theme, titlebar, trail, underline,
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
