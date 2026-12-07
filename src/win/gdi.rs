//! Fallback renderer: draws the grid with GDI into an off-screen bitmap, then
//! copies it to the window in one go (no flicker).
//!
//! Used when Direct3D 11 isn't available (remote desktop on some setups, very
//! old drivers) or when `renderer = "gdi"` is set.

use super::fonts::{Fonts, style_of};
use crate::theme::Theme;
use alacritty_terminal::event::EventListener;
use alacritty_terminal::grid::Dimensions;
use alacritty_terminal::term::cell::Flags;
use alacritty_terminal::term::{RenderableContent, Term};
use alacritty_terminal::vte::ansi::{CursorShape, Rgb};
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

pub struct Gdi {
    mem_dc: HDC,
    bitmap: HBITMAP,
    old_bitmap: HGDIOBJ,
    buf_w: i32,
    buf_h: i32,
    text: Vec<u16>,
    dx: Vec<i32>,
}

impl Gdi {
    pub fn new() -> Self {
        Gdi {
            mem_dc: unsafe { CreateCompatibleDC(null_mut()) },
            bitmap: null_mut(),
            old_bitmap: null_mut(),
            buf_w: 0,
            buf_h: 0,
            text: Vec::with_capacity(512),
            dx: Vec::with_capacity(512),
        }
    }

    fn ensure_buffer(&mut self, window_dc: HDC, w: i32, h: i32) {
        if !self.bitmap.is_null() && w <= self.buf_w && h <= self.buf_h {
            return;
        }
        unsafe {
            if !self.bitmap.is_null() {
                SelectObject(self.mem_dc, self.old_bitmap);
                DeleteObject(self.bitmap);
            }
            // Must be compatible with the window DC; the memory DC would give a 1-bit bitmap.
            self.bitmap = CreateCompatibleBitmap(window_dc, w.max(1), h.max(1));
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

    fn text_out(&mut self, rect: &RECT, font: HFONT, fg: Rgb, bg: Rgb) {
        unsafe {
            SelectObject(self.mem_dc, font);
            SetBkColor(self.mem_dc, colorref(bg));
            SetTextColor(self.mem_dc, colorref(fg));
            ExtTextOutW(
                self.mem_dc,
                rect.left,
                rect.top,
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
        let rect = cell_rect(fonts, run.row, run.start_col, run.next_col - run.start_col);
        if run.blank {
            self.fill(&rect, run.bg);
            self.text.clear();
            self.dx.clear();
        } else {
            self.text_out(&rect, fonts.fonts[run.font], run.fg, run.bg);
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

    /// Render the visible part of `term` and copy it to `window_dc`.
    #[allow(clippy::too_many_arguments)]
    pub fn draw<T: EventListener>(
        &mut self,
        fonts: &Fonts,
        window_dc: HDC,
        w: i32,
        h: i32,
        term: &Term<T>,
        theme: &Theme,
        focused: bool,
    ) {
        self.ensure_buffer(window_dc, w, h);
        let RenderableContent {
            display_iter,
            cursor,
            display_offset,
            colors,
            ..
        } = term.renderable_content();
        let default_bg = theme.background(colors);
        let all = RECT {
            left: 0,
            top: 0,
            right: w,
            bottom: h,
        };
        self.fill(&all, default_bg);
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
            let (fg, bg) = theme.cell_colors(cell.fg, cell.bg, flags, colors);
            let font = style_of(flags);
            let underline = flags.intersects(Flags::ALL_UNDERLINES);
            let strike = flags.contains(Flags::STRIKEOUT);
            let blank = cell.c == ' ' || cell.c == '\0';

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
                if cell.c == '\0' { ' ' } else { cell.c },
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

        self.draw_cursor(
            fonts,
            term,
            cursor.shape,
            cursor.point,
            display_offset,
            theme,
            focused,
        );

        unsafe {
            BitBlt(window_dc, 0, 0, w, h, self.mem_dc, 0, 0, SRCCOPY);
            // Let go of the font so `Fonts` can delete it when the size changes.
            SelectObject(self.mem_dc, GetStockObject(SYSTEM_FONT));
        }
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
        let rect = cell_rect(fonts, row, point.column.0 as i32, width);
        let color = theme.cursor_color(term.colors());
        let thick = fonts.scale(2.0).max(1);
        let shape = if focused {
            shape
        } else {
            CursorShape::HollowBlock
        };

        match shape {
            CursorShape::Block => {
                self.fill(&rect, color);
                if cell.c != ' ' && cell.c != '\0' {
                    self.text.clear();
                    self.dx.clear();
                    self.push_char(cell.c, width * fonts.cell_w);
                    let fg = theme.background(term.colors());
                    self.text_out(&rect, fonts.fonts[style_of(cell.flags)], fg, color);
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

fn cell_rect(fonts: &Fonts, row: i32, col: i32, width: i32) -> RECT {
    let left = fonts.pad + col * fonts.cell_w;
    let top = fonts.pad + row * fonts.cell_h;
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
