//! Picks the renderer: Direct3D 11 when the GPU allows, GDI otherwise.

use super::fonts::Fonts;
use super::gdi::Gdi;
use super::gpu::{Device, Gpu};
use crate::chrome::Fill;
use crate::search::{self, Search};
use crate::term::Listener;
use crate::theme::{Theme, mix};
use alacritty_terminal::index::Point;
use alacritty_terminal::term::Term;
use alacritty_terminal::vte::ansi::Rgb;
use windows_sys::Win32::Foundation::HWND;
use windows_sys::Win32::Graphics::Gdi::HDC;

/// One terminal on screen: a pane, the divider layer or the tab bar.
pub struct PaneView<'a> {
    pub term: &'a Term<Listener>,
    /// Top-left corner of its first cell, in window pixels.
    pub origin: (i32, i32),
    pub bounds: Option<[i32; 4]>,
    /// Only the focused pane shows a filled cursor.
    pub focused: bool,
    /// 0 draws text as is, 1 hides it in the background (inactive panes).
    pub dim: f32,
    /// A real pane, where the cursor trail may be drawn (not the tab bar or the lines between
    /// panes).
    pub trail: bool,
    pub marks: Option<&'a Search>,
    /// Pixels the rows are shifted up by, when the view is between two lines.
    pub cut: i32,
    /// The cells whose colors spill into the margin, when they are not the ones drawn.
    pub margin: Option<&'a Term<Listener>>,
    pub theme: &'a Theme,
}

impl PaneView<'_> {
    pub fn marked(&self, point: Point, fg: Rgb, bg: Rgb) -> (Rgb, Rgb) {
        match self.marks.and_then(|s| s.mark_at(point)) {
            Some(mark) => search::mark_colors(self.theme, mark, fg, bg),
            None => (fg, bg),
        }
    }
}

/// The cursor trail of this frame, as filled rectangles `[x, y, w, h]`.
pub struct TrailShape {
    pub rects: Vec<[i32; 4]>,
    pub color: Rgb,
}

/// Everything one frame shows.
pub struct Scene<'a> {
    /// The window color, behind and between the panes.
    pub bg: Rgb,
    /// Drawn in order, later ones on top.
    pub panes: Vec<PaneView<'a>>,
    pub fills: &'a [Fill],
    pub top: &'a [Fill],
    pub overlays: Vec<PaneView<'a>>,
    /// Drawn over the backgrounds and under the text.
    pub trail: Option<TrailShape>,
}

/// Move `fg` toward `bg` by `dim` (0 = unchanged, 1 = invisible).
pub fn fade(fg: Rgb, bg: Rgb, dim: f32) -> Rgb {
    if dim <= 0.0 { fg } else { mix(fg, bg, dim) }
}

const MAX_GPU_FAILURES: u32 = 3;

enum Backend {
    Gpu(Box<Gpu>),
    Gdi(Box<Gdi>),
}

pub struct Renderer {
    pub fonts: Fonts,
    backend: Backend,
    hwnd: HWND,
    gpu_failures: u32,
    adapter: String,
    layered: bool,
    used_flip: bool,
}

impl Renderer {
    /// Starts out drawing with GDI, which is ready instantly.
    pub fn new(fonts: Fonts, hwnd: HWND, layered: bool) -> Renderer {
        Renderer {
            fonts,
            backend: Backend::Gdi(Box::new(Gdi::new())),
            hwnd,
            gpu_failures: 0,
            adapter: String::new(),
            layered,
            used_flip: false,
        }
    }

    /// The window has become see-through: draw into it in the way Windows can blend.
    pub fn set_layered(&mut self) {
        self.layered = true;
    }

    /// Whether Direct3D has drawn into the window the fast way, which rules out transparency.
    pub fn used_flip(&self) -> bool {
        self.used_flip
    }

    /// Switch to the GPU.
    pub fn use_gpu(&mut self, device: Result<Device, String>) -> Result<(), String> {
        let device = device?;
        let adapter = device.adapter.clone();
        self.used_flip |= !self.layered;
        let gpu = Gpu::new(device, self.hwnd, &self.fonts, self.layered)?;
        self.backend = Backend::Gpu(Box::new(gpu));
        self.adapter = adapter;
        Ok(())
    }

    /// "gpu (card name)" or "gdi", for `--bench`.
    pub fn describe(&self) -> String {
        match self.backend {
            Backend::Gpu(_) if !self.adapter.is_empty() => format!("gpu ({})", self.adapter),
            Backend::Gpu(_) => "gpu".into(),
            Backend::Gdi(_) => "gdi".into(),
        }
    }

    /// Draw a frame.
    pub fn draw(&mut self, hdc: HDC, w: i32, h: i32, scene: &Scene) {
        let failed = match &mut self.backend {
            Backend::Gdi(gdi) => {
                gdi.draw(&self.fonts, hdc, w, h, scene);
                return;
            }
            Backend::Gpu(gpu) => gpu.draw(&self.fonts, w, h, scene).is_err(),
        };
        if !failed {
            self.gpu_failures = 0;
            return;
        }
        // The GPU was reset or removed (driver update, sleep, eGPU unplugged):
        // start it over, or fall back to GDI if it keeps failing.
        self.gpu_failures += 1;
        self.backend = Backend::Gdi(Box::new(Gdi::new()));
        if self.gpu_failures < MAX_GPU_FAILURES
            && let Ok(gpu) = Device::create(self.hwnd as isize)
                .and_then(|d| Gpu::new(d, self.hwnd, &self.fonts, self.layered))
        {
            self.backend = Backend::Gpu(Box::new(gpu));
        }
        match &mut self.backend {
            Backend::Gpu(gpu) => {
                let _ = gpu.draw(&self.fonts, w, h, scene);
            }
            Backend::Gdi(gdi) => gdi.draw(&self.fonts, hdc, w, h, scene),
        }
    }
}
