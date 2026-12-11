//! Picks the renderer: Direct3D 11 when the GPU allows, GDI otherwise.

use super::fonts::Fonts;
use super::gdi::Gdi;
use super::gpu::{Device, Gpu};
use crate::term::Listener;
use crate::theme::{Theme, mix};
use alacritty_terminal::term::Term;
use alacritty_terminal::vte::ansi::Rgb;
use windows_sys::Win32::Foundation::HWND;
use windows_sys::Win32::Graphics::Gdi::HDC;

/// One terminal on screen: a pane, the divider layer or the tab bar.
pub struct PaneView<'a> {
    pub term: &'a Term<Listener>,
    /// Top-left corner of its first cell, in window pixels.
    pub origin: (i32, i32),
    /// Only the focused pane shows a filled cursor.
    pub focused: bool,
    /// 0 draws text as is, 1 hides it in the background (inactive panes).
    pub dim: f32,
    /// A real pane, where the cursor trail may be drawn (not the tab bar or
    /// the lines between panes).
    pub trail: bool,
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
    /// Drawn after everything else, text included, so that what is under
    /// them can't show through (the title bar). Same order rule as `panes`.
    pub overlays: Vec<PaneView<'a>>,
    /// Drawn over the backgrounds and under the text.
    pub trail: Option<TrailShape>,
}

/// Move `fg` toward `bg` by `dim` (0 = unchanged, 1 = invisible).
pub fn fade(fg: Rgb, bg: Rgb, dim: f32) -> Rgb {
    if dim <= 0.0 { fg } else { mix(fg, bg, dim) }
}

/// How many times in a row the GPU may fail before we give up on it.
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
    /// The graphics card in use (empty with GDI or when unknown).
    adapter: String,
}

impl Renderer {
    /// Starts out drawing with GDI, which is ready instantly. The GPU takes
    /// over in [`Renderer::use_gpu`] once its device has been created on a
    /// helper thread, so the window never waits for the graphics driver.
    pub fn new(fonts: Fonts, hwnd: HWND) -> Renderer {
        Renderer {
            fonts,
            backend: Backend::Gdi(Box::new(Gdi::new())),
            hwnd,
            gpu_failures: 0,
            adapter: String::new(),
        }
    }

    /// Switch to the GPU. On error, keeps drawing with GDI and says why.
    pub fn use_gpu(&mut self, device: Result<Device, String>) -> Result<(), String> {
        let device = device?;
        let adapter = device.adapter.clone();
        let gpu = Gpu::new(device, self.hwnd, &self.fonts)?;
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

    /// Draw a frame. `hdc` is the window DC from BeginPaint (only GDI uses it).
    pub fn draw(&mut self, hdc: HDC, w: i32, h: i32, scene: &Scene, theme: &Theme) {
        let failed = match &mut self.backend {
            Backend::Gdi(gdi) => {
                gdi.draw(&self.fonts, hdc, w, h, scene, theme);
                return;
            }
            Backend::Gpu(gpu) => gpu.draw(&self.fonts, w, h, scene, theme).is_err(),
        };
        if !failed {
            self.gpu_failures = 0;
            return;
        }
        // The GPU was reset or removed (driver update, sleep, eGPU unplugged):
        // start it over, or fall back to GDI if it keeps failing.
        self.gpu_failures += 1;
        // Drop the old swap chain first: a window can only have one.
        self.backend = Backend::Gdi(Box::new(Gdi::new()));
        if self.gpu_failures < MAX_GPU_FAILURES
            && let Ok(gpu) =
                Device::create(self.hwnd as isize).and_then(|d| Gpu::new(d, self.hwnd, &self.fonts))
        {
            self.backend = Backend::Gpu(Box::new(gpu));
        }
        // Draw this frame with whatever we have now (one retry, no loop).
        match &mut self.backend {
            Backend::Gpu(gpu) => {
                let _ = gpu.draw(&self.fonts, w, h, scene, theme);
            }
            Backend::Gdi(gdi) => gdi.draw(&self.fonts, hdc, w, h, scene, theme),
        }
    }
}
