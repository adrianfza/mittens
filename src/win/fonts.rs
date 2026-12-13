//! Fonts and cell metrics, shared by both renderers.
//!
//! GDI picks the font and measures it. The GDI renderer draws with these
//! fonts directly, and the GPU renderer rasterizes glyphs with them into its
//! atlas, so text looks the same with either one.
//!
//! When the main font lacks a character (a file icon, an emoji, a Chinese
//! character), [`Fonts::pick`] says which other font has it. It reads each
//! candidate's character map, so nothing is drawn just to find out.

use crate::boxdraw;
use crate::cmap::{self, Cmap};
use alacritty_terminal::term::cell::Flags;
use std::cell::RefCell;
use std::collections::HashMap;
use std::ffi::c_void;
use std::ptr::null_mut;
use windows_sys::Win32::Foundation::{HANDLE, SIZE};
use windows_sys::Win32::Graphics::Gdi::*;

const FALLBACK_FONTS: [&str; 3] = ["Cascadia Mono", "Cascadia Code", "Consolas"];

/// System fonts looked at, in order, for characters the main font lacks.
const SYSTEM_FALLBACKS: [&str; 12] = [
    "Segoe UI Symbol",
    "Segoe UI Emoji",
    "Segoe UI",
    "Cambria Math",
    "Microsoft YaHei",
    "Yu Gothic",
    "Malgun Gothic",
    "Microsoft JhengHei",
    "MS Gothic",
    "Nirmala UI",
    "Segoe UI Historic",
    "Arial Unicode MS",
];

pub fn wide(s: &str) -> Vec<u16> {
    s.encode_utf16().chain(std::iter::once(0)).collect()
}

/// Index into [`Fonts::fonts`] for a cell's style.
pub fn style_of(flags: Flags) -> usize {
    flags.contains(Flags::BOLD) as usize + 2 * flags.contains(Flags::ITALIC) as usize
}

/// Emoji and pictographs: Segoe UI Emoji is tried before the other symbol fonts.
fn is_emoji(c: char) -> bool {
    matches!(c as u32, 0x1F000..=0x1FAFF | 0x2600..=0x27BF | 0x2B00..=0x2BFF | 0x2300..=0x23FF)
}

fn create_font(height: i32, face: &[u16], bold: bool, italic: bool) -> HFONT {
    unsafe {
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
    }
}

/// A font other than the main one, used for the characters the main one lacks.
struct Face {
    name: String,
    /// The icon font mittens carries itself.
    embedded: bool,
    /// What the font has. `None` until looked up, or if it isn't installed.
    cmap: Option<Cmap>,
    looked_up: bool,
    /// regular, bold, italic, bold italic at the current size (null until used).
    fonts: [HFONT; 4],
}

#[derive(Default)]
struct Fallbacks {
    faces: Vec<Face>,
    /// How many of `faces` came from the config file (they go first).
    configured: usize,
    /// Where the embedded icon font is in `faces`.
    symbols: usize,
    /// The main font's character map; `None` if it can't be read (then it's
    /// assumed to have everything and no fallback happens).
    primary: Option<Cmap>,
    primary_looked_up: bool,
    /// Memo of [`Fonts::pick`]: 0 is the main font, n is `faces[n - 1]`.
    picked: HashMap<char, u8>,
    /// Handle from AddFontMemResourceEx for the embedded font.
    embedded_handle: Option<HANDLE>,
}

pub struct Fonts {
    /// regular, bold, italic, bold italic
    pub fonts: [HFONT; 4],
    /// The font actually in use (after fallbacks).
    pub face: String,
    pub cell_w: i32,
    pub cell_h: i32,
    /// Distance from the top of a cell to the text's baseline.
    pub ascent: i32,
    /// Where text starts inside its cell, past the extra room that line
    /// height and letter spacing add.
    pub text_dx: i32,
    pub text_dy: i32,
    /// Padding around the grid, in pixels.
    pub pad: i32,
    pub dpi: u32,
    pub font_size: f32,
    /// Goes up every time the fonts change, so caches know to clear.
    pub generation: u32,
    /// The font's size in pixels (its em height).
    pub em_px: i32,
    beam_setting: u32,
    family: String,
    padding: u32,
    /// From `[typography]`: a multiple of the font's line height, and extra
    /// pixels (at 96 DPI) between letters.
    line_height: f32,
    letter_spacing: f32,
    /// Memory DC used for measuring.
    dc: HDC,
    fb: RefCell<Fallbacks>,
}

impl Fonts {
    pub fn new(
        family: &str,
        font_size: f32,
        padding: u32,
        dpi: u32,
        (line_height, letter_spacing): (f32, f32),
    ) -> Self {
        let mut f = Fonts {
            fonts: [null_mut(); 4],
            face: String::new(),
            cell_w: 8,
            cell_h: 16,
            ascent: 12,
            text_dx: 0,
            text_dy: 0,
            pad: 0,
            dpi,
            font_size,
            generation: 0,
            em_px: 16,
            beam_setting: 0,
            family: family.to_string(),
            padding,
            line_height,
            letter_spacing,
            dc: unsafe { CreateCompatibleDC(null_mut()) },
            fb: RefCell::new(Fallbacks::default()),
        };
        f.set_fallbacks(&[]);
        f.rebuild();
        f
    }

    /// Fonts to try, in order, before the built-in fallbacks.
    pub fn set_fallbacks(&mut self, configured: &[String]) {
        let fb = self.fb.get_mut();
        for face in &fb.faces {
            for f in face.fonts {
                if !f.is_null() {
                    unsafe { DeleteObject(f) };
                }
            }
        }
        let new = |name: &str, embedded: bool| Face {
            name: name.to_string(),
            embedded,
            cmap: None,
            looked_up: false,
            fonts: [null_mut(); 4],
        };
        fb.faces = configured.iter().map(|n| new(n, false)).collect();
        fb.configured = fb.faces.len();
        fb.symbols = fb.faces.len();
        fb.faces.push(new(cmap::SYMBOLS_FAMILY, true));
        fb.faces
            .extend(SYSTEM_FALLBACKS.iter().map(|n| new(n, false)));
        fb.picked.clear();
        self.generation = self.generation.wrapping_add(1);
    }

    /// Change family, size, padding and spacing together (a config reload).
    /// Returns true if anything changed.
    pub fn configure(
        &mut self,
        family: &str,
        size: f32,
        padding: u32,
        (line_height, letter_spacing): (f32, f32),
    ) -> bool {
        let size = size.clamp(4.0, 96.0);
        if family == self.family
            && padding == self.padding
            && (size - self.font_size).abs() <= f32::EPSILON
            && (line_height - self.line_height).abs() <= f32::EPSILON
            && (letter_spacing - self.letter_spacing).abs() <= f32::EPSILON
        {
            return false;
        }
        self.family = family.to_string();
        self.padding = padding;
        self.font_size = size;
        self.line_height = line_height;
        self.letter_spacing = letter_spacing;
        self.rebuild();
        true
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

    pub fn set_beam(&mut self, pixels: u32) {
        self.beam_setting = pixels;
    }

    pub fn beam(&self) -> i32 {
        match self.beam_setting {
            0 => (self.cell_w / 2).max(2),
            px => self.scale(px as f32).max(1),
        }
    }

    pub fn scale(&self, px: f32) -> i32 {
        (px * self.dpi as f32 / 96.0).round() as i32
    }

    /// Thickness of underlines and strikethrough.
    pub fn line_thickness(&self) -> i32 {
        (self.cell_h / 16).max(1)
    }

    /// Thickness of a light box-drawing line: about what a font draws (7% of
    /// the font size), never thinner than a pixel.
    pub fn box_thickness(&self) -> i32 {
        ((self.em_px as f32 * 0.07).round() as i32).max(1)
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

    /// Whether `c` is drawn by something other than the main font's text:
    /// mittens' own box drawing, or a fallback font.
    pub fn is_special(&self, c: char) -> bool {
        boxdraw::is_special(c) || self.pick(c) != 0
    }

    /// Which font draws `c`: 0 for the main font, or `n` for fallback font
    /// number `n` (see [`Fonts::with_fallback_font`]).
    pub fn pick(&self, c: char) -> usize {
        // Every font people use covers Latin, Greek and Cyrillic's first block.
        if (c as u32) < 0x250 {
            return 0;
        }
        let mut fb = self.fb.borrow_mut();
        if let Some(&i) = fb.picked.get(&c) {
            return i as usize;
        }
        let i = self.choose(&mut fb, c);
        fb.picked.insert(c, i as u8);
        i
    }

    fn choose(&self, fb: &mut Fallbacks, c: char) -> usize {
        if !fb.primary_looked_up {
            fb.primary_looked_up = true;
            fb.primary = self.read_cmap(self.fonts[0]);
        }
        match &fb.primary {
            Some(p) if !p.has(c) => {}
            _ => return 0,
        }
        // The order to try: your fonts, then (for icons) the embedded icon
        // font, then Windows' symbol and CJK fonts (emoji font first for
        // emoji), then the embedded font for everything else it knows.
        let mut order: Vec<usize> = (0..fb.configured).collect();
        let icon = boxdraw::is_icon(c);
        if icon {
            order.push(fb.symbols);
        }
        let rest = fb.symbols + 1..fb.faces.len();
        if is_emoji(c)
            && let Some(i) = rest.clone().find(|&i| fb.faces[i].name == "Segoe UI Emoji")
        {
            order.push(i);
        }
        order.extend(rest);
        if !icon {
            order.push(fb.symbols);
        }
        for i in order {
            self.load_face(fb, i);
            if fb.faces[i].cmap.as_ref().is_some_and(|m| m.has(c)) {
                return i + 1;
            }
        }
        0
    }

    /// The character map of `font`, selected into the measuring DC for the read.
    fn read_cmap(&self, font: HFONT) -> Option<Cmap> {
        const TAG: u32 = u32::from_le_bytes(*b"cmap");
        unsafe {
            SelectObject(self.dc, font);
            let size = GetFontData(self.dc, TAG, 0, null_mut(), 0);
            let cmap = if size == 0 || size == u32::MAX {
                None
            } else {
                let mut data = vec![0u8; size as usize];
                let got = GetFontData(self.dc, TAG, 0, data.as_mut_ptr() as *mut c_void, size);
                if got == size {
                    Cmap::parse(&data)
                } else {
                    None
                }
            };
            self.deselect();
            cmap
        }
    }

    /// Looks up what fallback font `i` has (once), if the font is installed.
    fn load_face(&self, fb: &mut Fallbacks, i: usize) {
        if fb.faces[i].looked_up {
            return;
        }
        fb.faces[i].looked_up = true;
        if fb.faces[i].embedded {
            // Private to this process: nothing is installed on the system.
            let mut count = 0u32;
            let handle = unsafe {
                AddFontMemResourceEx(
                    cmap::SYMBOLS_FONT.as_ptr() as *const c_void,
                    cmap::SYMBOLS_FONT.len() as u32,
                    std::ptr::null(),
                    &raw mut count,
                )
            };
            if handle.is_null() || count == 0 {
                return;
            }
            fb.embedded_handle = Some(handle);
            fb.faces[i].cmap = cmap::find_table(cmap::SYMBOLS_FONT, b"cmap").and_then(Cmap::parse);
            return;
        }
        let name = wide(&fb.faces[i].name);
        let font = create_font(-self.em_px, &name, false, false);
        let installed = unsafe {
            SelectObject(self.dc, font);
            let mut buf = [0u16; LF_FACESIZE as usize];
            let n = GetTextFaceW(self.dc, buf.len() as i32, buf.as_mut_ptr());
            String::from_utf16_lossy(&buf[..n.max(1) as usize - 1])
        };
        self.deselect();
        if installed.eq_ignore_ascii_case(&fb.faces[i].name) {
            fb.faces[i].cmap = self.read_cmap(font);
        }
        unsafe { DeleteObject(font) };
    }

    /// The glyph number `c` has in fallback font number `face`. Drawing by
    /// glyph number works for every character, including those above U+FFFF
    /// (Material Design icons, emoji), which text drawing can mangle.
    pub fn fallback_glyph(&self, face: usize, c: char) -> Option<u16> {
        self.fb
            .borrow()
            .faces
            .get(face - 1)?
            .cmap
            .as_ref()?
            .glyph(c)
    }

    /// Runs `f` with fallback font number `face` (from [`Fonts::pick`]) at
    /// `em_px` pixels. Fonts at the normal size are kept; others are made for
    /// the call and deleted after.
    pub fn with_fallback_font<R>(
        &self,
        face: usize,
        style: usize,
        em_px: i32,
        f: impl FnOnce(HFONT) -> R,
    ) -> R {
        let mut fb = self.fb.borrow_mut();
        let face = &mut fb.faces[face - 1];
        let name = wide(&face.name);
        // The icon font has no bold or italic: asking for them only smears it.
        let style = if face.embedded { 0 } else { style };
        let (bold, italic) = (style & 1 != 0, style & 2 != 0);
        if em_px == self.em_px {
            if face.fonts[style].is_null() {
                face.fonts[style] = create_font(-em_px, &name, bold, italic);
            }
            f(face.fonts[style])
        } else {
            let font = create_font(-em_px, &name, bold, italic);
            let r = f(font);
            unsafe { DeleteObject(font) };
            r
        }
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
        for face in &mut self.fb.get_mut().faces {
            for f in &mut face.fonts {
                if !f.is_null() {
                    unsafe { DeleteObject(*f) };
                    *f = null_mut();
                }
            }
        }
    }

    fn rebuild(&mut self) {
        self.delete_fonts();
        self.em_px = (self.font_size * self.dpi as f32 / 72.0).round() as i32;
        let height = -self.em_px;

        // Use the configured font if it's installed, otherwise the first fallback that is.
        let wanted = std::iter::once(self.family.as_str()).chain(FALLBACK_FONTS);
        let mut chosen = None;
        for name in wanted {
            let w = wide(name);
            let font = create_font(height, &w, false, false);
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
            let f = create_font(height, &w, false, false);
            (w, f, "Consolas".to_string())
        });
        self.face = actual;
        self.fonts = [
            regular,
            create_font(height, &w, true, false),
            create_font(height, &w, false, true),
            create_font(height, &w, true, true),
        ];

        unsafe {
            SelectObject(self.dc, self.fonts[0]);
            let mut tm: TEXTMETRICW = std::mem::zeroed();
            GetTextMetricsW(self.dc, &mut tm);
            let mut sz = SIZE { cx: 0, cy: 0 };
            let m = [b'M' as u16];
            GetTextExtentPoint32W(self.dc, m.as_ptr(), 1, &mut sz);
            // Extra line height and letter spacing make the cell bigger; the
            // text stays in the middle of the extra room.
            let extra_h = (tm.tmHeight as f32 * (self.line_height - 1.0)).round() as i32;
            let spacing = self.scale(self.letter_spacing);
            self.cell_w = (sz.cx + spacing).max(1);
            self.cell_h = (tm.tmHeight + extra_h).max(1);
            self.text_dx = spacing / 2;
            self.text_dy = extra_h / 2;
            self.ascent = tm.tmAscent + self.text_dy;
        }
        self.deselect();
        self.pad = self.scale(self.padding as f32);
        // The main font's character map doesn't change with its size, but
        // it's cheap to read again and this keeps it simple.
        let fb = self.fb.get_mut();
        fb.primary_looked_up = false;
        fb.picked.clear();
        self.generation = self.generation.wrapping_add(1);
    }
}

impl Drop for Fonts {
    fn drop(&mut self) {
        self.delete_fonts();
        if let Some(h) = self.fb.get_mut().embedded_handle.take() {
            unsafe { RemoveFontMemResourceEx(h) };
        }
        unsafe { DeleteDC(self.dc) };
    }
}
