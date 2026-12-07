//! Everything Windows-specific: the window, ConPTY, rendering, clipboard.

mod app;
mod fonts;
mod gdi;
mod gpu;
mod pty;
mod render;

pub use app::run;
