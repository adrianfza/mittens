//! Fallback renderer: draws the grid with GDI into an off-screen bitmap, then copies it to the
//! window in one go (no flicker).

use super::fonts::{Fonts, style_of};
use super::glyph::{Rasterizer, cells_for, emoji_face};
use super::render::{PaneView, Scene, fade};
use crate::color_font;
use crate::padding;
use crate::scroll;
use crate::theme::Theme;
use crate::underline::{self, Metrics, Style};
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

fn rect_of([x, y, w, h]: [i32; 4]) -> RECT {
    RECT {
        left: x,
        top: y,
        right: x + w,
        bottom: y + h,
    }
}

struct Run {
    row: i32,
    start_col: i32,
    next_col: i32,
    fg: Rgb,
    bg: Rgb,
    font: usize,
    underline: Option<(Style, Rgb)>,
    strike: bool,
    blank: bool,
}

struct Special {
    x: i32,
    y: i32,
    c: char,
    style: usize,
    cells: i32,
    fg: Rgb,
    emoji: Option<usize>,
    dim: f32,
}

struct Cached {
    x: i32,
    w: i32,
    px: Vec<u32>,
    color: bool,
}

pub struct Gdi {
    mem_dc: HDC,
    bitmap: HBITMAP,
    old_bitmap: HGDIOBJ,
    bits: *mut u32,
    buf_w: i32,
    buf_h: i32,
    text: Vec<u16>,
    dx: Vec<i32>,
    raster: Option<Rasterizer>,
    generation: u32,
    cache: HashMap<(char, u8, u8, bool), Option<Cached>>,
    pending: Vec<Special>,
    origin: (i32, i32),
    clip: [i32; 4],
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
            clip: [0; 4],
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
            let mut info: BITMAPINFO = std::mem::zeroed();
            info.bmiHeader = BITMAPINFOHEADER {
                biSize: std::mem::size_of::<BITMAPINFOHEADER>() as u32,
                biWidth: w,
                biHeight: -h,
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
        if run.blank && run.bg == default_bg && run.underline.is_none() && !run.strike {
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
        if let Some((style, color)) = run.underline {
            let metrics = Metrics {
                cell_w: fonts.cell_w,
                cell_h: fonts.cell_h,
                ascent: fonts.ascent,
                thick,
            };
            let width = rect.right - rect.left;
            for bar in underline::bars(style, rect.left, rect.top, width, metrics) {
                let line = RECT {
                    left: bar.x,
                    top: bar.y,
                    right: bar.x + bar.w,
                    bottom: bar.y + bar.h,
                };
                self.fill(&line, color);
            }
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
    pub fn draw(&mut self, fonts: &Fonts, window_dc: HDC, w: i32, h: i32, scene: &Scene) {
        self.ensure_buffer(window_dc, w, h);
        let all = RECT {
            left: 0,
            top: 0,
            right: w,
            bottom: h,
        };
        self.fill(&all, scene.bg);
        for view in &scene.panes {
            self.draw_pane(fonts, view, scene, (w, h));
        }
        for f in scene.fills {
            self.fill(&rect_of(f.rect), f.color);
        }
        for view in &scene.overlays {
            self.draw_pane(fonts, view, scene, (w, h));
        }
        for f in scene.top {
            self.fill(&rect_of(f.rect), f.color);
        }
        unsafe {
            BitBlt(window_dc, 0, 0, w, h, self.mem_dc, 0, 0, SRCCOPY);
            SelectObject(self.mem_dc, GetStockObject(SYSTEM_FONT));
        }
    }

    fn draw_pane(&mut self, fonts: &Fonts, view: &PaneView, scene: &Scene, (w, h): (i32, i32)) {
        let window_bg = scene.bg;
        let theme = view.theme;
        let term = view.term;
        let focused = view.focused;
        let cut = view.cut;
        self.origin = (view.origin.0, view.origin.1 - cut);
        self.clip = [0, 0, w, h];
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
            let (cols, rows) = (
                term.grid().columns() as i32,
                term.grid().screen_lines() as i32,
            );
            let [x, y, w, h] = view.bounds.unwrap_or([
                view.origin.0,
                view.origin.1,
                cols * fonts.cell_w,
                rows * fonts.cell_h,
            ]);
            self.fill(&rect_of([x, y, w, h]), default_bg);
        }
        if let Some(bounds) = view.bounds {
            let edges = padding::edges(view.margin.unwrap_or(term), theme, cut);
            let cell = (fonts.cell_w, fonts.cell_h);
            for f in padding::strips(bounds, view.origin, cell, &edges, default_bg) {
                self.fill(&rect_of(f.rect), f.color);
            }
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
        let saved = (cut > 0).then(|| {
            let (ox, oy) = view.origin;
            let right = ox + term.grid().columns() as i32 * fonts.cell_w;
            let bottom = oy + term.grid().screen_lines() as i32 * fonts.cell_h;
            self.clip = [ox.max(0), oy.max(0), right.min(w), bottom.min(h)];
            unsafe {
                let saved = SaveDC(self.mem_dc);
                IntersectClipRect(self.mem_dc, ox, oy, right, bottom);
                saved
            }
        });

        let mut run: Option<Run> = None;
        for indexed in display_iter.chain(scroll::line_below(term, cut)) {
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
            let selected =
                selection.is_some_and(|s| s.contains_cell(&indexed, cursor.point, cursor.shape));
            let shown = if selected {
                flags ^ Flags::INVERSE
            } else {
                flags
            };
            let (fg, bg) = theme.cell_colors(cell.fg, cell.bg, shown, colors);
            let (fg, bg) = view.marked(indexed.point, fg, bg);
            let fg = fade(fg, bg, view.dim);
            let font = style_of(flags);
            let underline = Style::of(flags).map(|style| {
                let color = cell
                    .underline_color()
                    .map(|c| fade(theme.resolve(c, colors), bg, view.dim))
                    .unwrap_or(fg);
                (style, color)
            });
            let strike = flags.contains(Flags::STRIKEOUT);
            let extra = cell.zerowidth().unwrap_or(&[]);
            let emoji = emoji_face(fonts, cell.c, width, extra);
            let special =
                emoji.is_some() || (cell.c > ' ' && extra.is_empty() && fonts.is_special(cell.c));
            if special {
                self.pending.push(Special {
                    x: self.origin.0 + col * fonts.cell_w,
                    y: self.origin.1 + row * fonts.cell_h,
                    c: cell.c,
                    style: font,
                    cells: cells_for(term, indexed.point, cell.c, width, emoji.is_some()),
                    fg,
                    emoji,
                    dim: view.dim,
                });
            }
            let blank = cell.c == ' ' || cell.c == '\0' || special;

            let continues = run.as_ref().is_some_and(|r| {
                r.row == row
                    && r.next_col == col
                    && r.bg == bg
                    && r.underline == underline
                    && r.strike == strike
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
            if !special {
                for &c in extra {
                    self.push_char(c, 0);
                }
            }
            r.next_col = col + width;
        }
        if let Some(r) = run.take() {
            self.flush(fonts, &r, default_bg);
        }
        self.draw_specials(fonts);

        let rows = term.grid().screen_lines() as i32 + i32::from(cut > 0);
        let row = cursor.point.line.0 + display_offset as i32;
        if (0..rows).contains(&row) {
            self.draw_cursor(
                fonts,
                term,
                cursor.shape,
                (cursor.point, row),
                theme,
                (focused, view.dim),
            );
        }
        if let Some(saved) = saved {
            unsafe { RestoreDC(self.mem_dc, saved) };
        }
    }

    fn draw_specials(&mut self, fonts: &Fonts) {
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
        unsafe { GdiFlush() };
        let pending = std::mem::take(&mut self.pending);
        for sp in &pending {
            let key = (sp.c, sp.style as u8, sp.cells as u8, sp.emoji.is_some());
            if !self.cache.contains_key(&key) {
                let rendered = self.raster.as_mut().and_then(|r| {
                    let colored = sp.emoji.and_then(|face| {
                        let layers = fonts.color_layers(face, sp.c)?;
                        r.render_color(fonts, face, &layers, sp.cells)
                    });
                    if let Some(ink) = colored {
                        return Some(Cached {
                            x: ink.x,
                            w: ink.width,
                            px: ink.pixels,
                            color: true,
                        });
                    }
                    let ink = r.render(fonts, sp.c, &[], sp.style, sp.cells)?;
                    Some(Cached {
                        x: ink.x,
                        w: ink.width,
                        px: r.copy_out(&ink),
                        color: false,
                    })
                });
                self.cache.insert(key, rendered);
            }
            if let Some(Some(g)) = self.cache.get(&key) {
                let paint = if g.color {
                    Paint::Picture(((1.0 - sp.dim.clamp(0.0, 1.0)) * 255.0).round() as u32)
                } else {
                    Paint::Text(sp.fg)
                };
                blend(
                    self.bits,
                    self.buf_w,
                    self.clip,
                    (sp.x + g.x, sp.y),
                    (g.w, fonts.cell_h),
                    &g.px,
                    paint,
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
        (point, row): (alacritty_terminal::index::Point, i32),
        theme: &Theme,
        (focused, dim): (bool, f32),
    ) {
        if shape == CursorShape::Hidden {
            return;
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
                let extra = cell.zerowidth().unwrap_or(&[]);
                let emoji = emoji_face(fonts, cell.c, width, extra);
                if emoji.is_some() || (cell.c > ' ' && extra.is_empty() && fonts.is_special(cell.c))
                {
                    self.pending.push(Special {
                        x: rect.left,
                        y: rect.top,
                        c: cell.c,
                        style: style_of(cell.flags),
                        cells: cells_for(term, point, cell.c, width, emoji.is_some()),
                        fg: theme.background(term.colors()),
                        emoji,
                        dim,
                    });
                    self.draw_specials(fonts);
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

/// How [`blend`] reads a glyph's pixels.
#[derive(Clone, Copy)]
enum Paint {
    /// Coverage per color channel, painted in this color.
    Text(Rgb),
    /// A color picture, shown at this opacity (0 to 255).
    Picture(u32),
}

fn blend(
    bits: *mut u32,
    stride: i32,
    [left, top, right, bottom]: [i32; 4],
    at: (i32, i32),
    size: (i32, i32),
    pixels: &[u32],
    paint: Paint,
) {
    let mix = |d: u32, f: u32, c: u32| (d * (255 - c) + f * c + 127) / 255;
    for row in 0..size.1 {
        let y = at.1 + row;
        if y < top || y >= bottom {
            continue;
        }
        for col in 0..size.0 {
            let x = at.0 + col;
            let cov = pixels[(row * size.0 + col) as usize];
            if x < left || x >= right || cov == 0 {
                continue;
            }
            // SAFETY: (x, y) is inside the visible area, which the buffer covers.
            let dst = unsafe { &mut *bits.add((y * stride + x) as usize) };
            let d = *dst;
            *dst = match paint {
                Paint::Picture(opacity) => color_font::over(d, cov, opacity),
                Paint::Text(fg) => {
                    mix((d >> 16) & 255, fg.r as u32, (cov >> 16) & 255) << 16
                        | mix((d >> 8) & 255, fg.g as u32, (cov >> 8) & 255) << 8
                        | mix(d & 255, fg.b as u32, cov & 255)
                }
            };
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
