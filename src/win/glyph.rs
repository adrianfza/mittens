//! Turns one character into pixels: the single place that knows how each kind
//! of character is drawn. Both renderers use it.
//!
//! - Box drawing, blocks, braille, powerline: drawn by `boxdraw`, exact to the pixel.
//! - Characters the main font has: drawn by GDI with that font (ClearType).
//! - Everything else (icons, symbols, CJK): drawn by GDI with the fallback
//!   font that has it (see `Fonts::pick`), shrunk if it's too big for its
//!   cells, and lined up on the same baseline as the text.
//!
//! The result is a small bitmap: per-channel coverage (white on black), one
//! cell tall. The GPU renderer copies it into its atlas and GDI blends it
//! into its back buffer.

use super::fonts::Fonts;
use crate::boxdraw;
use alacritty_terminal::event::EventListener;
use alacritty_terminal::grid::Dimensions;
use alacritty_terminal::index::{Column, Point};
use alacritty_terminal::term::Term;
use alacritty_terminal::term::cell::Flags;
use std::ptr::{null, null_mut};
use windows_sys::Win32::Graphics::Gdi as gdi;

/// How many cells the character at `point` is drawn in. Icons from Nerd Fonts
/// are two cells wide when a space follows them (the "icon, space, name"
/// layout of file trees and statuslines) and one cell otherwise, like kitty.
pub fn cells_for<T: EventListener>(term: &Term<T>, point: Point, c: char, width: i32) -> i32 {
    if width != 1 || !boxdraw::is_icon(c) {
        return width;
    }
    let next = point.column.0 + 1;
    if next >= term.grid().columns() {
        return 1;
    }
    let cell = &term.grid()[Point::new(point.line, Column(next))];
    let blank = (cell.c == ' ' || cell.c == '\0')
        && !cell
            .flags
            .intersects(Flags::WIDE_CHAR | Flags::WIDE_CHAR_SPACER);
    if blank { 2 } else { 1 }
}

/// Where a rendered glyph is. Pixels are in the rasterizer's bitmap.
#[derive(Debug, Clone, Copy)]
pub struct Ink {
    /// First column with ink, in the rasterizer's bitmap.
    pub left: i32,
    pub width: i32,
    /// Where that column goes, relative to the cell's left edge (negative if
    /// the glyph hangs out to the left).
    pub x: i32,
    /// The bitmap row that is the top of the cell.
    pub top: i32,
}

pub struct Rasterizer {
    dc: gdi::HDC,
    bitmap: gdi::HBITMAP,
    old: gdi::HGDIOBJ,
    bits: *mut u32,
    /// Bitmap size: room for two cells plus a cell on each side, and half a
    /// cell above and below (icons are measured whole before they're fitted).
    w: i32,
    h: i32,
    /// Where a glyph's origin is drawn.
    margin: i32,
    /// Letter spacing moves text right by this much inside its cell.
    text_dx: i32,
    pad_y: i32,
    cell_w: i32,
    cell_h: i32,
    text: Vec<u16>,
    dx: Vec<i32>,
}

impl Rasterizer {
    pub fn new(fonts: &Fonts) -> Result<Rasterizer, String> {
        let (cell_w, cell_h) = (fonts.cell_w, fonts.cell_h);
        let margin = cell_w;
        let (w, h) = (cell_w * 4, cell_h * 2);
        unsafe {
            let dc = gdi::CreateCompatibleDC(null_mut());
            let mut info: gdi::BITMAPINFO = std::mem::zeroed();
            info.bmiHeader = gdi::BITMAPINFOHEADER {
                biSize: std::mem::size_of::<gdi::BITMAPINFOHEADER>() as u32,
                biWidth: w,
                biHeight: -h, // top-down rows
                biPlanes: 1,
                biBitCount: 32,
                biCompression: gdi::BI_RGB,
                ..std::mem::zeroed()
            };
            let mut bits = null_mut();
            let bitmap =
                gdi::CreateDIBSection(dc, &info, gdi::DIB_RGB_COLORS, &mut bits, null_mut(), 0);
            if bitmap.is_null() || bits.is_null() {
                gdi::DeleteDC(dc);
                return Err("could not create the glyph bitmap".into());
            }
            let old = gdi::SelectObject(dc, bitmap);
            gdi::SetTextColor(dc, 0x00ff_ffff);
            gdi::SetBkMode(dc, gdi::TRANSPARENT as i32);
            // Text is placed by its baseline, so every font lines up with the main one.
            gdi::SetTextAlign(dc, gdi::TA_BASELINE | gdi::TA_LEFT);
            Ok(Rasterizer {
                dc,
                bitmap,
                old,
                bits: bits as *mut u32,
                w,
                h,
                margin,
                text_dx: fonts.text_dx,
                pad_y: cell_h / 2,
                cell_w,
                cell_h,
                text: Vec::with_capacity(8),
                dx: Vec::with_capacity(8),
            })
        }
    }

    /// Bytes from one bitmap row to the next.
    pub fn stride(&self) -> u32 {
        self.w as u32 * 4
    }

    /// The first pixel of a rendered glyph (the top-left of its cell-high column).
    pub fn pixels(&self, ink: &Ink) -> *const u32 {
        // SAFETY: render() only returns inks inside the bitmap.
        unsafe { self.bits.add((ink.top * self.w + ink.left) as usize) }
    }

    /// Copies a rendered glyph out: `ink.width` x cell height pixels, as
    /// 0x00RRGGBB coverage.
    pub fn copy_out(&self, ink: &Ink) -> Vec<u32> {
        let mut out = Vec::with_capacity((ink.width * self.cell_h) as usize);
        for y in 0..self.cell_h {
            // SAFETY: rows ink.top.. and columns ink.left.. stay inside the bitmap.
            let row = unsafe {
                std::slice::from_raw_parts(
                    self.bits.add(((ink.top + y) * self.w + ink.left) as usize),
                    ink.width as usize,
                )
            };
            out.extend(row.iter().map(|p| p & 0x00ff_ffff));
        }
        out
    }

    /// Draws `base` (plus combining marks `extra`) filling `cells` cells.
    /// `None` if there is nothing to see (a space, or a glyph without ink).
    pub fn render(
        &mut self,
        fonts: &Fonts,
        base: char,
        extra: &[char],
        style: usize,
        cells: i32,
    ) -> Option<Ink> {
        if extra.is_empty() && boxdraw::is_special(base) {
            return self.render_box(fonts, base, cells);
        }
        let face = if extra.is_empty() {
            fonts.pick(base)
        } else {
            0
        };
        if face == 0 {
            self.render_text(fonts, base, extra, style, cells)
        } else {
            self.render_fallback(fonts, face, base, style, cells)
        }
    }

    fn clear(&mut self) {
        // SAFETY: the bitmap is w * h pixels.
        unsafe { std::ptr::write_bytes(self.bits, 0, (self.w * self.h) as usize) };
    }

    /// Draws white text with its baseline on bitmap row `baseline`.
    fn draw_text(
        &mut self,
        text: &[u16],
        dx: Option<&[i32]>,
        font: gdi::HFONT,
        baseline: i32,
        options: u32,
    ) {
        unsafe {
            gdi::SelectObject(self.dc, font);
            gdi::ExtTextOutW(
                self.dc,
                self.margin + self.text_dx,
                baseline,
                options,
                null(),
                text.as_ptr(),
                text.len() as u32,
                dx.map_or(null(), |d| d.as_ptr()),
            );
            // Let go of the font so `Fonts` can delete it later.
            gdi::SelectObject(self.dc, gdi::GetStockObject(gdi::SYSTEM_FONT));
            gdi::GdiFlush();
        }
    }

    /// The columns and rows (`rows`) that have ink: left, right, top, bottom
    /// (right and bottom exclusive).
    fn scan(&self, rows: std::ops::Range<i32>) -> Option<(i32, i32, i32, i32)> {
        let n = (self.w * self.h) as usize;
        // SAFETY: the DIB section is w*h pixels and lives as long as self.
        let px = unsafe { std::slice::from_raw_parts(self.bits, n) };
        let (mut left, mut right, mut top, mut bottom) = (i32::MAX, -1, i32::MAX, -1);
        for y in rows {
            let row = &px[(y * self.w) as usize..((y + 1) * self.w) as usize];
            let mut any = false;
            for (x, &p) in row.iter().enumerate() {
                if p & 0x00ff_ffff != 0 {
                    left = left.min(x as i32);
                    right = right.max(x as i32);
                    any = true;
                }
            }
            if any {
                top = top.min(y);
                bottom = bottom.max(y);
            }
        }
        (right >= 0).then_some((left, right + 1, top, bottom + 1))
    }

    /// A character the main font has.
    fn render_text(
        &mut self,
        fonts: &Fonts,
        base: char,
        extra: &[char],
        style: usize,
        cells: i32,
    ) -> Option<Ink> {
        self.text.clear();
        self.dx.clear();
        for (i, c) in std::iter::once(base)
            .chain(extra.iter().copied())
            .enumerate()
        {
            let mut units = [0u16; 2];
            for (j, u) in c.encode_utf16(&mut units).iter().enumerate() {
                self.text.push(*u);
                // The first character takes the cell's width; combining marks take none.
                self.dx.push(if i == 0 && j == 0 {
                    cells * fonts.cell_w
                } else {
                    0
                });
            }
        }
        self.clear();
        let (text, dx) = (std::mem::take(&mut self.text), std::mem::take(&mut self.dx));
        self.draw_text(
            &text,
            Some(&dx),
            fonts.fonts[style],
            self.pad_y + fonts.ascent,
            0,
        );
        (self.text, self.dx) = (text, dx);
        let (left, right, _, _) = self.scan(self.pad_y..self.pad_y + self.cell_h)?;
        Some(Ink {
            left,
            width: right - left,
            x: left - self.margin,
            top: self.pad_y,
        })
    }

    /// Box drawing and friends, from `boxdraw`.
    fn render_box(&mut self, fonts: &Fonts, c: char, cells: i32) -> Option<Ink> {
        let mask = boxdraw::draw(
            c,
            (cells * self.cell_w) as usize,
            self.cell_h as usize,
            fonts.box_thickness() as usize,
        )?;
        self.clear();
        for y in 0..mask.h {
            let dst = (self.pad_y as usize + y) * self.w as usize + self.margin as usize;
            for x in 0..mask.w {
                let v = mask.data[y * mask.w + x] as u32;
                // SAFETY: the mask is at most two cells wide and one cell high,
                // and the bitmap has room for that around (margin, pad_y).
                unsafe { *self.bits.add(dst + x) = v * 0x0001_0101 };
            }
        }
        let (left, right, _, _) = self.scan(self.pad_y..self.pad_y + self.cell_h)?;
        Some(Ink {
            left,
            width: right - left,
            x: left - self.margin,
            top: self.pad_y,
        })
    }

    /// A character from a fallback font: drawn on the main font's baseline,
    /// and shrunk (never enlarged) if it doesn't fit its `cells` cells.
    fn render_fallback(
        &mut self,
        fonts: &Fonts,
        face: usize,
        c: char,
        style: usize,
        cells: i32,
    ) -> Option<Ink> {
        let (target_w, target_h) = (cells * self.cell_w, self.cell_h);
        // By glyph number when we know it, so characters above U+FFFF work.
        let mut units = [0u16; 2];
        let (text, options): (&[u16], u32) = match fonts.fallback_glyph(face, c) {
            Some(glyph) => {
                units[0] = glyph;
                (&units[..1], gdi::ETO_GLYPH_INDEX)
            }
            None => {
                let n = c.encode_utf16(&mut units).len();
                (&units[..n], 0)
            }
        };
        let base = self.pad_y + fonts.ascent;

        let mut em = fonts.em_px;
        self.clear();
        fonts.with_fallback_font(face, style, em, |f| {
            self.draw_text(text, None, f, base, options)
        });
        let (mut l, mut r, mut t, mut b) = self.scan(0..self.h)?;
        let center = (t + b) as f32 / 2.0;
        for _ in 0..3 {
            let (iw, ih) = (r - l, b - t);
            if (iw <= target_w && ih <= target_h) || em <= 4 {
                break;
            }
            let fit = (target_w as f32 / iw as f32).min(target_h as f32 / ih as f32);
            let smaller = ((em as f32 * fit).floor() as i32).clamp(4, em - 1);
            // Shrink around the middle of the glyph, so it stays where the
            // full-size one would have been.
            let k = smaller as f32 / fonts.em_px as f32;
            let baseline = (base as f32 + (center - base as f32) * (1.0 - k)).round() as i32;
            em = smaller;
            self.clear();
            fonts.with_fallback_font(face, style, em, |f| {
                self.draw_text(text, None, f, baseline, options)
            });
            (l, r, t, b) = self.scan(0..self.h)?;
        }
        // Icons keep the position their font gave them (they're made to sit
        // in a cell, or to hang over into the space after it). Anything else
        // is centered in its cells.
        let x = if em != fonts.em_px || !boxdraw::is_icon(c) {
            (target_w - (r - l)) / 2
        } else {
            l - self.margin
        };
        // Keep the whole glyph inside the cell's rows if it only just pokes out.
        let mut top = self.pad_y;
        if t < top {
            top = t;
        } else if b > top + self.cell_h {
            top = b - self.cell_h;
        }
        Some(Ink {
            left: l,
            width: r - l,
            x,
            top,
        })
    }
}

impl Drop for Rasterizer {
    fn drop(&mut self) {
        unsafe {
            gdi::SelectObject(self.dc, self.old);
            gdi::DeleteObject(self.bitmap);
            gdi::DeleteDC(self.dc);
        }
    }
}
