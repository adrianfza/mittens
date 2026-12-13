//! Fallback renderer: draws the grid with GDI into an off-screen bitmap, then
//! copies it to the window in one go (no flicker).
//!
//! Used when Direct3D 11 isn't available (remote desktop on some setups, very
//! old drivers) or when `renderer = "gdi"` is set.

use super::fonts::{Fonts, style_of};
use super::glyph::{Rasterizer, cells_for};
use super::render::{PaneView, Scene, fade};
use crate::theme::Theme;
use alacritty_terminal::event::EventListener;
use alacritty_terminal::grid::Dimensions;
use alacritty_terminal::term::cell::Flags;
use alacritty_terminal::term::{RenderableContent, Term};
use alacritty_terminal::vte::ansi::{CursorShape, Rgb};
use std::collections::HashMap;
use std::ptr::{null, null_mut};
use windows_sys::Win32::Foundation::{COLORREF, RECT};
use windows_sys::Win32::Graphics::Gdi::*;

fn colorref(c: Rgb) -> COLORREF {
    c.r as u32 | (c.g as u32) << 8 | (c.b as u32) << 16
}

/// One stretch of cells on a row that share colors and style.
struct Run {
    row: i32,
    start_col: i32,
    next_col: i32,
    fg: Rgb,
    bg: Rgb,
    font: usize,
    underline: bool,
    strike: bool,
    blank: bool,
}

/// A character drawn by `glyph` instead of as text (icons, box drawing),
/// waiting until the text is down so it can overhang its neighbors.
struct Special {
    x: i32,
    y: i32,
    c: char,
    style: usize,
    cells: i32,
    fg: Rgb,
}

/// A rendered special glyph: per-channel coverage, `w` x one cell.
struct Cached {
    x: i32,
    w: i32,
    px: Vec<u32>,
}

pub struct Gdi {
    mem_dc: HDC,
    bitmap: HBITMAP,
    old_bitmap: HGDIOBJ,
    /// The back buffer's pixels (a DIB section, so special glyphs can be blended in).
    bits: *mut u32,
    buf_w: i32,
    buf_h: i32,
    text: Vec<u16>,
    dx: Vec<i32>,
    raster: Option<Rasterizer>,
    /// `Fonts::generation` that `raster` and `cache` were made for.
    generation: u32,
    cache: HashMap<(char, u8, u8), Option<Cached>>,
    pending: Vec<Special>,
    /// Where the pane being drawn starts, in pixels.
    origin: (i32, i32),
}

impl Gdi {
    pub fn new() -> Self {
        Gdi {
            mem_dc: unsafe { CreateCompatibleDC(null_mut()) },
            bitmap: null_mut(),
            old_bitmap: null_mut(),
            bits: null_mut(),
            buf_w: 0,
            buf_h: 0,
            text: Vec::with_capacity(512),
            dx: Vec::with_capacity(512),
            raster: None,
            generation: 0,
            cache: HashMap::new(),
            pending: Vec::new(),
            origin: (0, 0),
        }
    }

    fn ensure_buffer(&mut self, window_dc: HDC, w: i32, h: i32) {
        let (w, h) = (w.max(1), h.max(1));
        if !self.bitmap.is_null() && w <= self.buf_w && h <= self.buf_h {
            return;
        }
        unsafe {
            if !self.bitmap.is_null() {
                SelectObject(self.mem_dc, self.old_bitmap);
                DeleteObject(self.bitmap);
            }
            // A DIB section: GDI draws into it like any bitmap, and its pixels
            // are in memory for the glyphs that are blended in by hand.
            let mut info: BITMAPINFO = std::mem::zeroed();
            info.bmiHeader = BITMAPINFOHEADER {
                biSize: std::mem::size_of::<BITMAPINFOHEADER>() as u32,
                biWidth: w,
                biHeight: -h, // top-down rows
                biPlanes: 1,
                biBitCount: 32,
                biCompression: BI_RGB,
                ..std::mem::zeroed()
            };
            let mut bits = null_mut();
            self.bitmap =
                CreateDIBSection(window_dc, &info, DIB_RGB_COLORS, &mut bits, null_mut(), 0);
            self.bits = bits as *mut u32;
            self.old_bitmap = SelectObject(self.mem_dc, self.bitmap);
        }
        self.buf_w = w;
        self.buf_h = h;
    }

    fn fill(&self, rect: &RECT, color: Rgb) {
        // ExtTextOut with ETO_OPAQUE and no text is the fastest solid fill GDI has.
        unsafe {
            SetBkColor(self.mem_dc, colorref(color));
            ExtTextOutW(self.mem_dc, 0, 0, ETO_OPAQUE, rect, null(), 0, null());
        }
    }

    fn push_char(&mut self, c: char, advance: i32) {
        let mut units = [0u16; 2];
        for (i, u) in c.encode_utf16(&mut units).iter().enumerate() {
            self.text.push(*u);
            self.dx.push(if i == 0 { advance } else { 0 });
        }
    }

    fn text_out(&mut self, rect: &RECT, font: HFONT, fg: Rgb, bg: Rgb, at: (i32, i32)) {
        unsafe {
            SelectObject(self.mem_dc, font);
            SetBkColor(self.mem_dc, colorref(bg));
            SetTextColor(self.mem_dc, colorref(fg));
            ExtTextOutW(
                self.mem_dc,
                rect.left + at.0,
                rect.top + at.1,
                ETO_OPAQUE | ETO_CLIPPED,
                rect,
                self.text.as_ptr(),
                self.text.len() as u32,
                self.dx.as_ptr(),
            );
        }
        self.text.clear();
        self.dx.clear();
    }

    fn flush(&mut self, fonts: &Fonts, run: &Run, default_bg: Rgb) {
        if run.blank && run.bg == default_bg && !run.underline && !run.strike {
            // Nothing visible: the background was already cleared.
            self.text.clear();
            self.dx.clear();
            return;
        }
        let rect = cell_rect(
            fonts,
            self.origin,
            run.row,
            run.start_col,
            run.next_col - run.start_col,
        );
        if run.blank {
            self.fill(&rect, run.bg);
            self.text.clear();
            self.dx.clear();
        } else {
            self.text_out(
                &rect,
                fonts.fonts[run.font],
                run.fg,
                run.bg,
                (fonts.text_dx, fonts.text_dy),
            );
        }
        let thick = fonts.line_thickness();
        if run.underline {
            let y = (rect.top + fonts.ascent + 1).min(rect.bottom - thick);
            let line = RECT {
                top: y,
                bottom: y + thick,
                ..rect
            };
            self.fill(&line, run.fg);
        }
        if run.strike {
            let y = rect.top + fonts.ascent * 5 / 8;
            let line = RECT {
                top: y,
                bottom: y + thick,
                ..rect
            };
            self.fill(&line, run.fg);
        }
    }

    /// Render the scene and copy it to `window_dc`.
    pub fn draw(
        &mut self,
        fonts: &Fonts,
        window_dc: HDC,
        w: i32,
        h: i32,
        scene: &Scene,
        theme: &Theme,
    ) {
        self.ensure_buffer(window_dc, w, h);
        let all = RECT {
            left: 0,
            top: 0,
            right: w,
            bottom: h,
        };
        self.fill(&all, scene.bg);
        for view in &scene.panes {
            self.draw_pane(fonts, view, theme, scene, (w, h));
        }
        for f in scene.fills {
            let [x, y, fw, fh] = f.rect;
            let rect = RECT {
                left: x,
                top: y,
                right: x + fw,
                bottom: y + fh,
            };
            self.fill(&rect, f.color);
        }
        for view in &scene.overlays {
            self.draw_pane(fonts, view, theme, scene, (w, h));
        }
        unsafe {
            BitBlt(window_dc, 0, 0, w, h, self.mem_dc, 0, 0, SRCCOPY);
            // Let go of the font so `Fonts` can delete it when the size changes.
            SelectObject(self.mem_dc, GetStockObject(SYSTEM_FONT));
        }
    }

    fn draw_pane(
        &mut self,
        fonts: &Fonts,
        view: &PaneView,
        theme: &Theme,
        scene: &Scene,
        (w, h): (i32, i32),
    ) {
        let window_bg = scene.bg;
        let term = view.term;
        let focused = view.focused;
        self.origin = view.origin;
        let RenderableContent {
            display_iter,
            cursor,
            display_offset,
            colors,
            selection,
            ..
        } = term.renderable_content();
        let default_bg = theme.background(colors);
        if default_bg != window_bg {
            // This program changed its background color: paint the whole pane with it.
            let (cols, rows) = (
                term.grid().columns() as i32,
                term.grid().screen_lines() as i32,
            );
            let rect = RECT {
                left: view.origin.0,
                top: view.origin.1,
                right: view.origin.0 + cols * fonts.cell_w,
                bottom: view.origin.1 + rows * fonts.cell_h,
            };
            self.fill(&rect, default_bg);
        }
        // The cursor trail: over the background, under the text. Clipped to
        // this pane, so a neighbor drawn later can't paint over it.
        if view.trail
            && let Some(trail) = &scene.trail
        {
            let (cols, rows) = (
                term.grid().columns() as i32,
                term.grid().screen_lines() as i32,
            );
            let (left, top) = view.origin;
            let (right, bottom) = (left + cols * fonts.cell_w, top + rows * fonts.cell_h);
            for &[x, y, w, h] in &trail.rects {
                let rect = RECT {
                    left: x.max(left),
                    top: y.max(top),
                    right: (x + w).min(right),
                    bottom: (y + h).min(bottom),
                };
                if rect.left < rect.right && rect.top < rect.bottom {
                    self.fill(&rect, trail.color);
                }
            }
        }
        unsafe { SetBkMode(self.mem_dc, OPAQUE as i32) };

        let mut run: Option<Run> = None;
        for indexed in display_iter {
            let cell = indexed.cell;
            let flags = cell.flags;
            if flags.intersects(Flags::WIDE_CHAR_SPACER | Flags::LEADING_WIDE_CHAR_SPACER) {
                continue;
            }
            let row = indexed.point.line.0 + display_offset as i32;
            let col = indexed.point.column.0 as i32;
            let width = if flags.contains(Flags::WIDE_CHAR) {
                2
            } else {
                1
            };
            // Selected text is shown in reverse video.
            let selected =
                selection.is_some_and(|s| s.contains_cell(&indexed, cursor.point, cursor.shape));
            let shown = if selected {
                flags ^ Flags::INVERSE
            } else {
                flags
            };
            let (fg, bg) = theme.cell_colors(cell.fg, cell.bg, shown, colors);
            let fg = fade(fg, bg, view.dim);
            let font = style_of(flags);
            let underline = flags.intersects(Flags::ALL_UNDERLINES);
            let strike = flags.contains(Flags::STRIKEOUT);
            let special = cell.c > ' ' && cell.zerowidth().is_none() && fonts.is_special(cell.c);
            if special {
                self.pending.push(Special {
                    x: view.origin.0 + col * fonts.cell_w,
                    y: view.origin.1 + row * fonts.cell_h,
                    c: cell.c,
                    style: font,
                    cells: cells_for(term, indexed.point, cell.c, width),
                    fg,
                });
            }
            // Special cells only get their background and lines here; the
            // glyph itself is blended in afterwards.
            let blank = cell.c == ' ' || cell.c == '\0' || special;

            let continues = run.as_ref().is_some_and(|r| {
                r.row == row
                    && r.next_col == col
                    && r.bg == bg
                    && r.underline == underline
                    && r.strike == strike
                    // Blank cells don't care about text color or font.
                    && (blank || r.blank || (r.fg == fg && r.font == font))
            });
            if !continues {
                if let Some(r) = run.take() {
                    self.flush(fonts, &r, default_bg);
                }
                run = Some(Run {
                    row,
                    start_col: col,
                    next_col: col,
                    fg,
                    bg,
                    font,
                    underline,
                    strike,
                    blank: true,
                });
            }
            let r = run.as_mut().unwrap();
            if !blank && r.blank {
                // First visible glyph decides the run's text color and font.
                r.fg = fg;
                r.font = font;
                r.blank = false;
            }
            self.push_char(
                if cell.c == '\0' || special {
                    ' '
                } else {
                    cell.c
                },
                width * fonts.cell_w,
            );
            if let Some(extra) = cell.zerowidth() {
                for &c in extra {
                    self.push_char(c, 0);
                }
            }
            r.next_col = col + width;
        }
        if let Some(r) = run.take() {
            self.flush(fonts, &r, default_bg);
        }
        self.draw_specials(fonts, w, h);

        self.draw_cursor(
            fonts,
            term,
            cursor.shape,
            cursor.point,
            display_offset,
            theme,
            focused,
        );
    }

    /// Draws the waiting special glyphs into the back buffer (`w` x `h` visible).
    fn draw_specials(&mut self, fonts: &Fonts, w: i32, h: i32) {
        if self.pending.is_empty() || self.bits.is_null() {
            self.pending.clear();
            return;
        }
        if self.generation != fonts.generation || self.raster.is_none() {
            self.generation = fonts.generation;
            self.cache.clear();
            self.raster = Rasterizer::new(fonts).ok();
        }
        if self.cache.len() > 8192 {
            self.cache.clear();
        }
        // Everything GDI drew so far has to be in memory before we touch it.
        unsafe { GdiFlush() };
        let pending = std::mem::take(&mut self.pending);
        for sp in &pending {
            let key = (sp.c, sp.style as u8, sp.cells as u8);
            if !self.cache.contains_key(&key) {
                let rendered = self.raster.as_mut().and_then(|r| {
                    let ink = r.render(fonts, sp.c, &[], sp.style, sp.cells)?;
                    Some(Cached {
                        x: ink.x,
                        w: ink.width,
                        px: r.copy_out(&ink),
                    })
                });
                self.cache.insert(key, rendered);
            }
            if let Some(Some(g)) = self.cache.get(&key) {
                blend(
                    self.bits,
                    self.buf_w,
                    (w, h),
                    (sp.x + g.x, sp.y),
                    (g.w, fonts.cell_h),
                    &g.px,
                    sp.fg,
                );
            }
        }
        self.pending = pending;
        self.pending.clear();
    }

    #[allow(clippy::too_many_arguments)]
    fn draw_cursor<T: EventListener>(
        &mut self,
        fonts: &Fonts,
        term: &Term<T>,
        shape: CursorShape,
        point: alacritty_terminal::index::Point,
        display_offset: usize,
        theme: &Theme,
        focused: bool,
    ) {
        if shape == CursorShape::Hidden {
            return;
        }
        let row = point.line.0 + display_offset as i32;
        if row < 0 || row >= term.grid().screen_lines() as i32 {
            return; // scrolled out of view
        }
        let cell = &term.grid()[point];
        let width = if cell.flags.contains(Flags::WIDE_CHAR) {
            2
        } else {
            1
        };
        let rect = cell_rect(fonts, self.origin, row, point.column.0 as i32, width);
        let color = theme.cursor_color(term.colors());
        let thick = fonts.beam();
        let shape = if focused {
            shape
        } else {
            CursorShape::HollowBlock
        };

        match shape {
            CursorShape::Block => {
                self.fill(&rect, color);
                if cell.c > ' ' && cell.zerowidth().is_none() && fonts.is_special(cell.c) {
                    self.pending.push(Special {
                        x: rect.left,
                        y: rect.top,
                        c: cell.c,
                        style: style_of(cell.flags),
                        cells: cells_for(term, point, cell.c, width),
                        fg: theme.background(term.colors()),
                    });
                    self.draw_specials(fonts, self.buf_w, self.buf_h);
                } else if cell.c != ' ' && cell.c != '\0' {
                    self.text.clear();
                    self.dx.clear();
                    self.push_char(cell.c, width * fonts.cell_w);
                    let fg = theme.background(term.colors());
                    self.text_out(
                        &rect,
                        fonts.fonts[style_of(cell.flags)],
                        fg,
                        color,
                        (fonts.text_dx, fonts.text_dy),
                    );
                }
            }
            CursorShape::Beam => self.fill(
                &RECT {
                    right: rect.left + thick,
                    ..rect
                },
                color,
            ),
            CursorShape::Underline => self.fill(
                &RECT {
                    top: rect.bottom - thick,
                    ..rect
                },
                color,
            ),
            CursorShape::HollowBlock | CursorShape::Hidden => {
                let t = fonts.scale(1.0).max(1);
                for edge in [
                    RECT {
                        bottom: rect.top + t,
                        ..rect
                    },
                    RECT {
                        top: rect.bottom - t,
                        ..rect
                    },
                    RECT {
                        right: rect.left + t,
                        ..rect
                    },
                    RECT {
                        left: rect.right - t,
                        ..rect
                    },
                ] {
                    self.fill(&edge, color);
                }
            }
        }
    }
}

/// Blend `fg` into the back buffer through a glyph's per-channel coverage
/// (the same as ClearType does, so these glyphs match the text around them).
/// `clip` is the visible size, `at` where the glyph's top-left goes, `size`
/// the glyph bitmap's size.
fn blend(
    bits: *mut u32,
    stride: i32,
    clip: (i32, i32),
    at: (i32, i32),
    size: (i32, i32),
    coverage: &[u32],
    fg: Rgb,
) {
    let (fr, fgr, fb) = (fg.r as u32, fg.g as u32, fg.b as u32);
    let mix = |d: u32, f: u32, c: u32| (d * (255 - c) + f * c + 127) / 255;
    for row in 0..size.1 {
        let y = at.1 + row;
        if y < 0 || y >= clip.1 {
            continue;
        }
        for col in 0..size.0 {
            let x = at.0 + col;
            let cov = coverage[(row * size.0 + col) as usize];
            if x < 0 || x >= clip.0 || cov == 0 {
                continue;
            }
            // SAFETY: (x, y) is inside the visible area, which the buffer covers.
            let dst = unsafe { &mut *bits.add((y * stride + x) as usize) };
            let d = *dst;
            *dst = mix((d >> 16) & 255, fr, (cov >> 16) & 255) << 16
                | mix((d >> 8) & 255, fgr, (cov >> 8) & 255) << 8
                | mix(d & 255, fb, cov & 255);
        }
    }
}

fn cell_rect(fonts: &Fonts, origin: (i32, i32), row: i32, col: i32, width: i32) -> RECT {
    let left = origin.0 + col * fonts.cell_w;
    let top = origin.1 + row * fonts.cell_h;
    RECT {
        left,
        top,
        right: left + width * fonts.cell_w,
        bottom: top + fonts.cell_h,
    }
}

impl Drop for Gdi {
    fn drop(&mut self) {
        unsafe {
            if !self.bitmap.is_null() {
                SelectObject(self.mem_dc, self.old_bitmap);
                DeleteObject(self.bitmap);
            }
            SelectObject(self.mem_dc, GetStockObject(SYSTEM_FONT));
            DeleteDC(self.mem_dc);
        }
    }
}
