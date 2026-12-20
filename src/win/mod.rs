//! Everything Windows-specific: the window, ConPTY, rendering, clipboard.

mod app;
mod fonts;
mod gdi;
mod glyph;
mod gpu;
mod procdir;
mod pty;
mod render;
mod tabs;

pub use app::run;
