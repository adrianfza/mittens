//! Picks the renderer: Direct3D 11 when the GPU allows, GDI otherwise.

use super::fonts::Fonts;
use super::gdi::Gdi;
use super::gpu::{Device, Gpu};
use crate::theme::Theme;
use alacritty_terminal::event::EventListener;
use alacritty_terminal::term::Term;
use windows_sys::Win32::Foundation::HWND;
use windows_sys::Win32::Graphics::Gdi::HDC;

/// How many times in a row the GPU may fail before we give up on it.
const MAX_GPU_FAILURES: u32 = 3;

enum Backend {
    Gpu(Box<Gpu>),
    Gdi(Gdi),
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
            backend: Backend::Gdi(Gdi::new()),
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
    #[allow(clippy::too_many_arguments)]
    pub fn draw<T: EventListener>(
        &mut self,
        hdc: HDC,
        w: i32,
        h: i32,
        term: &Term<T>,
        theme: &Theme,
        focused: bool,
    ) {
        let failed = match &mut self.backend {
            Backend::Gdi(gdi) => {
                gdi.draw(&self.fonts, hdc, w, h, term, theme, focused);
                return;
            }
            Backend::Gpu(gpu) => gpu.draw(&self.fonts, w, h, term, theme, focused).is_err(),
        };
        if !failed {
            self.gpu_failures = 0;
            return;
        }
        // The GPU was reset or removed (driver update, sleep, eGPU unplugged):
        // start it over, or fall back to GDI if it keeps failing.
        self.gpu_failures += 1;
        // Drop the old swap chain first: a window can only have one.
        self.backend = Backend::Gdi(Gdi::new());
        if self.gpu_failures < MAX_GPU_FAILURES
            && let Ok(gpu) =
                Device::create(self.hwnd as isize).and_then(|d| Gpu::new(d, self.hwnd, &self.fonts))
        {
            self.backend = Backend::Gpu(Box::new(gpu));
        }
        // Draw this frame with whatever we have now (one retry, no loop).
        match &mut self.backend {
            Backend::Gpu(gpu) => {
                let _ = gpu.draw(&self.fonts, w, h, term, theme, focused);
            }
            Backend::Gdi(gdi) => gdi.draw(&self.fonts, hdc, w, h, term, theme, focused),
        }
    }
}
