//! Fonts and cell metrics, shared by both renderers.
//!
//! GDI picks the font and measures it. The GDI renderer draws with these
//! fonts directly, and the GPU renderer rasterizes glyphs with them into its
//! atlas, so text looks the same with either one.

use alacritty_terminal::term::cell::Flags;
use std::ptr::null_mut;
use windows_sys::Win32::Foundation::SIZE;
use windows_sys::Win32::Graphics::Gdi::*;

const FALLBACK_FONTS: [&str; 3] = ["Cascadia Mono", "Cascadia Code", "Consolas"];

pub fn wide(s: &str) -> Vec<u16> {
    s.encode_utf16().chain(std::iter::once(0)).collect()
}

/// Index into [`Fonts::fonts`] for a cell's style.
pub fn style_of(flags: Flags) -> usize {
    flags.contains(Flags::BOLD) as usize + 2 * flags.contains(Flags::ITALIC) as usize
}

pub struct Fonts {
    /// regular, bold, italic, bold italic
    pub fonts: [HFONT; 4],
    /// The font actually in use (after fallbacks).
    pub face: String,
    pub cell_w: i32,
    pub cell_h: i32,
    pub ascent: i32,
    /// Padding around the grid, in pixels.
    pub pad: i32,
    pub dpi: u32,
    pub font_size: f32,
    /// Goes up every time the fonts change, so caches know to clear.
    pub generation: u32,
    family: String,
    padding: u32,
    /// Memory DC used for measuring.
    dc: HDC,
}

impl Fonts {
    pub fn new(family: &str, font_size: f32, padding: u32, dpi: u32) -> Self {
        let mut f = Fonts {
            fonts: [null_mut(); 4],
            face: String::new(),
            cell_w: 8,
            cell_h: 16,
            ascent: 12,
            pad: 0,
            dpi,
            font_size,
            generation: 0,
            family: family.to_string(),
            padding,
            dc: unsafe { CreateCompatibleDC(null_mut()) },
        };
        f.rebuild();
        f
    }

    /// Returns true if anything changed.
    pub fn set_dpi(&mut self, dpi: u32) -> bool {
        if dpi == self.dpi {
            return false;
        }
        self.dpi = dpi;
        self.rebuild();
        true
    }

    /// Returns true if anything changed.
    pub fn set_font_size(&mut self, size: f32) -> bool {
        let size = size.clamp(4.0, 96.0);
        if (size - self.font_size).abs() <= f32::EPSILON {
            return false;
        }
        self.font_size = size;
        self.rebuild();
        true
    }

    /// Logical pixels (at 96 DPI) to real pixels.
    pub fn scale(&self, px: f32) -> i32 {
        (px * self.dpi as f32 / 96.0).round() as i32
    }

    /// Thickness of underlines and strikethrough.
    pub fn line_thickness(&self) -> i32 {
        (self.cell_h / 16).max(1)
    }

    /// How many cells fit in a client area of `w` x `h` pixels.
    pub fn grid_for(&self, w: i32, h: i32) -> (usize, usize) {
        let cols = (w - 2 * self.pad) / self.cell_w;
        let rows = (h - 2 * self.pad) / self.cell_h;
        (cols.max(2) as usize, rows.max(1) as usize)
    }

    /// Client-area size in pixels for a grid of `cols` x `rows`.
    pub fn pixels_for(&self, cols: usize, rows: usize) -> (i32, i32) {
        (
            cols as i32 * self.cell_w + 2 * self.pad,
            rows as i32 * self.cell_h + 2 * self.pad,
        )
    }

    /// Put a stock font back in the DC so ours can be deleted
    /// (GDI refuses to delete an object that is still selected).
    fn deselect(&self) {
        unsafe { SelectObject(self.dc, GetStockObject(SYSTEM_FONT)) };
    }

    fn delete_fonts(&mut self) {
        self.deselect();
        for f in &mut self.fonts {
            if !f.is_null() {
                unsafe { DeleteObject(*f) };
                *f = null_mut();
            }
        }
    }

    fn rebuild(&mut self) {
        self.delete_fonts();
        let height = -((self.font_size * self.dpi as f32 / 72.0).round() as i32);
        let make = |face: &[u16], bold: bool, italic: bool| unsafe {
            CreateFontW(
                height,
                0,
                0,
                0,
                if bold { FW_BOLD } else { FW_NORMAL } as i32,
                italic as u32,
                0,
                0,
                DEFAULT_CHARSET as u32,
                OUT_TT_PRECIS as u32,
                CLIP_DEFAULT_PRECIS as u32,
                CLEARTYPE_QUALITY as u32,
                (FIXED_PITCH | FF_MODERN) as u32,
                face.as_ptr(),
            )
        };

        // Use the configured font if it's installed, otherwise the first fallback that is.
        let wanted = std::iter::once(self.family.as_str()).chain(FALLBACK_FONTS);
        let mut chosen = None;
        for name in wanted {
            let w = wide(name);
            let font = make(&w, false, false);
            let actual = unsafe {
                SelectObject(self.dc, font);
                let mut buf = [0u16; LF_FACESIZE as usize];
                let n = GetTextFaceW(self.dc, buf.len() as i32, buf.as_mut_ptr());
                String::from_utf16_lossy(&buf[..n.max(1) as usize - 1])
            };
            if actual.eq_ignore_ascii_case(name) {
                chosen = Some((w, font, actual));
                break;
            }
            self.deselect();
            unsafe { DeleteObject(font) };
        }
        let (w, regular, actual) = chosen.unwrap_or_else(|| {
            let w = wide("Consolas");
            let f = make(&w, false, false);
            (w, f, "Consolas".to_string())
        });
        self.face = actual;
        self.fonts = [
            regular,
            make(&w, true, false),
            make(&w, false, true),
            make(&w, true, true),
        ];

        unsafe {
            SelectObject(self.dc, self.fonts[0]);
            let mut tm: TEXTMETRICW = std::mem::zeroed();
            GetTextMetricsW(self.dc, &mut tm);
            let mut sz = SIZE { cx: 0, cy: 0 };
            let m = [b'M' as u16];
            GetTextExtentPoint32W(self.dc, m.as_ptr(), 1, &mut sz);
            self.cell_w = sz.cx.max(1);
            self.cell_h = tm.tmHeight.max(1);
            self.ascent = tm.tmAscent;
        }
        self.deselect();
        self.pad = self.scale(self.padding as f32);
        self.generation = self.generation.wrapping_add(1);
    }
}

impl Drop for Fonts {
    fn drop(&mut self) {
        self.delete_fonts();
        unsafe { DeleteDC(self.dc) };
    }
}
