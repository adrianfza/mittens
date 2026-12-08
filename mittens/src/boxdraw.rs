//! Box drawing, block elements, braille, sextants and powerline separators,
//! drawn to fill the cell exactly instead of taken from a font.
//!
//! Fonts draw these slightly too short or too thin for the cell (their
//! line height rarely matches ours), which leaves gaps between rows in nvim's
//! window borders, tree guides and statusline arrows. Like kitty, WezTerm and
//! Windows Terminal, mittens draws them itself, so a line in one cell meets
//! the line in the next cell pixel for pixel.

/// A coverage mask, one byte per pixel (0 = empty, 255 = full), row by row.
#[derive(Debug, Clone, PartialEq)]
pub struct Mask {
    pub w: usize,
    pub h: usize,
    pub data: Vec<u8>,
}

/// Whether mittens draws `c` itself.
pub fn is_special(c: char) -> bool {
    matches!(c as u32,
        0x2500..=0x259F     // box drawing, block elements
        | 0x2800..=0x28FF   // braille
        | 0xE0B0..=0xE0BF   // powerline separators
        | 0x1FB00..=0x1FB3B // sextants
    )
}

/// Private-use icons (Nerd Fonts). Like kitty, when one is followed by a
/// space it's drawn two cells wide, which is how nvim-tree, lualine and
/// friends lay them out ("icon space name").
pub fn is_icon(c: char) -> bool {
    matches!(c as u32, 0xE000..=0xF8FF | 0xF0000..=0xFFFFD | 0x100000..=0x10FFFD) && !is_special(c)
}

/// Draws `c` into a `w` x `h` cell. `light` is the thickness of a light line
/// in pixels. `None` if `c` isn't one of ours.
pub fn draw(c: char, w: usize, h: usize, light: usize) -> Option<Mask> {
    if !is_special(c) || w == 0 || h == 0 {
        return None;
    }
    let mut cv = Canvas::new(w, h, light.max(1) as i32);
    let u = c as u32;
    match u {
        0x2500..=0x257F => cv.box_char(u),
        0x2580..=0x259F => cv.block(u),
        0x2800..=0x28FF => cv.braille((u - 0x2800) as u8),
        0xE0B0..=0xE0BF => cv.powerline(u),
        0x1FB00..=0x1FB3B => cv.sextant(u),
        _ => return None,
    }
    Some(Mask {
        w,
        h,
        data: cv.data,
    })
}

/// Arms of each box-drawing character (U+2500 to U+257F), one hex digit per
/// direction: up, right, down, left. 0 none, 1 light, 2 heavy, 3 double.
/// `X` marks the ones drawn some other way (dashes, arcs, diagonals).
const X: u16 = 0xFFFF;
#[rustfmt::skip]
const ARMS: [u16; 128] = [
    // 2500  ─       ━       │       ┃       ┄  ┅  ┆  ┇  ┈  ┉  ┊  ┋
    0x0101, 0x0202, 0x1010, 0x2020, X, X, X, X, X, X, X, X,
    // 250C  ┌       ┍       ┎       ┏       ┐       ┑       ┒       ┓
    0x0110, 0x0210, 0x0120, 0x0220, 0x0011, 0x0012, 0x0021, 0x0022,
    // 2514  └       ┕       ┖       ┗       ┘       ┙       ┚       ┛
    0x1100, 0x1200, 0x2100, 0x2200, 0x1001, 0x1002, 0x2001, 0x2002,
    // 251C  ├       ┝       ┞       ┟       ┠       ┡       ┢       ┣
    0x1110, 0x1210, 0x2110, 0x1120, 0x2120, 0x2210, 0x1220, 0x2220,
    // 2524  ┤       ┥       ┦       ┧       ┨       ┩       ┪       ┫
    0x1011, 0x1012, 0x2011, 0x1021, 0x2021, 0x2012, 0x1022, 0x2022,
    // 252C  ┬       ┭       ┮       ┯       ┰       ┱       ┲       ┳
    0x0111, 0x0112, 0x0211, 0x0212, 0x0121, 0x0122, 0x0221, 0x0222,
    // 2534  ┴       ┵       ┶       ┷       ┸       ┹       ┺       ┻
    0x1101, 0x1102, 0x1201, 0x1202, 0x2101, 0x2102, 0x2201, 0x2202,
    // 253C  ┼       ┽       ┾       ┿       ╀       ╁       ╂       ╃
    0x1111, 0x1112, 0x1211, 0x1212, 0x2111, 0x1121, 0x2121, 0x2112,
    // 2544  ╄       ╅       ╆       ╇       ╈       ╉       ╊       ╋
    0x2211, 0x1122, 0x1221, 0x2212, 0x1222, 0x2122, 0x2221, 0x2222,
    // 254C  ╌  ╍  ╎  ╏
    X, X, X, X,
    // 2550  ═       ║       ╒       ╓       ╔       ╕       ╖       ╗
    0x0303, 0x3030, 0x0310, 0x0130, 0x0330, 0x0013, 0x0031, 0x0033,
    // 2558  ╘       ╙       ╚       ╛       ╜       ╝       ╞       ╟
    0x1300, 0x3100, 0x3300, 0x1003, 0x3001, 0x3003, 0x1310, 0x3130,
    // 2560  ╠       ╡       ╢       ╣       ╤       ╥       ╦       ╧
    0x3330, 0x1013, 0x3031, 0x3033, 0x0313, 0x0131, 0x0333, 0x1303,
    // 2568  ╨       ╩       ╪       ╫       ╬
    0x3101, 0x3303, 0x1313, 0x3131, 0x3333,
    // 256D  ╭  ╮  ╯  ╰  ╱  ╲  ╳
    X, X, X, X, X, X, X,
    // 2574  ╴       ╵       ╶       ╷       ╸       ╹       ╺       ╻
    0x0001, 0x1000, 0x0100, 0x0010, 0x0002, 0x2000, 0x0200, 0x0020,
    // 257C  ╼       ╽       ╾       ╿
    0x0201, 0x1020, 0x0102, 0x2010,
];

/// (start, end) of a stroke `t` thick centered on `c`. Every cell computes
/// this the same way, so strokes line up across cells.
fn band(c: i32, t: i32) -> (i32, i32) {
    (c - t / 2, c - t / 2 + t)
}

/// `k` eighths of `n`, rounded.
fn eighths(n: i32, k: i32) -> i32 {
    (n * k + 4) / 8
}

struct Canvas {
    w: i32,
    h: i32,
    light: i32,
    data: Vec<u8>,
}

impl Canvas {
    fn new(w: usize, h: usize, light: i32) -> Canvas {
        Canvas {
            w: w as i32,
            h: h as i32,
            light,
            data: vec![0; w * h],
        }
    }

    fn heavy(&self) -> i32 {
        self.light * 2
    }

    /// Fill x0..x1, y0..y1 (clipped) with `v`.
    fn fill(&mut self, x0: i32, y0: i32, x1: i32, y1: i32, v: u8) {
        let (x0, x1) = (x0.clamp(0, self.w), x1.clamp(0, self.w));
        let (y0, y1) = (y0.clamp(0, self.h), y1.clamp(0, self.h));
        for y in y0..y1 {
            let row = (y * self.w) as usize;
            for x in x0..x1 {
                let p = &mut self.data[row + x as usize];
                *p = (*p).max(v);
            }
        }
    }

    fn rect(&mut self, x0: i32, y0: i32, x1: i32, y1: i32) {
        self.fill(x0, y0, x1, y1, 255);
    }

    /// Antialiased shape from a distance function: pixels within `half`
    /// of the shape are covered.
    fn stroke(&mut self, half: f32, dist: impl Fn(f32, f32) -> f32) {
        for y in 0..self.h {
            for x in 0..self.w {
                let d = dist(x as f32 + 0.5, y as f32 + 0.5);
                let cover = (half + 0.5 - d).clamp(0.0, 1.0);
                let p = &mut self.data[(y * self.w + x) as usize];
                *p = (*p).max((cover * 255.0).round() as u8);
            }
        }
    }

    /// Antialiased filled shape: 4x4 samples per pixel.
    fn shape(&mut self, inside: impl Fn(f32, f32) -> bool) {
        const N: i32 = 4;
        for y in 0..self.h {
            for x in 0..self.w {
                let mut hits = 0;
                for sy in 0..N {
                    for sx in 0..N {
                        let px = x as f32 + (sx as f32 + 0.5) / N as f32;
                        let py = y as f32 + (sy as f32 + 0.5) / N as f32;
                        hits += inside(px, py) as i32;
                    }
                }
                let p = &mut self.data[(y * self.w + x) as usize];
                *p = (*p).max((hits * 255 / (N * N)) as u8);
            }
        }
    }

    fn thickness(&self, weight: u16) -> i32 {
        match weight {
            0 => 0,
            2 => self.heavy(),
            _ => self.light,
        }
    }

    fn box_char(&mut self, u: u32) {
        let (w, h, t) = (self.w, self.h, self.light);
        match u {
            // Dashed lines: (dashes, horizontal, heavy).
            0x2504..=0x250B | 0x254C..=0x254F => {
                let (n, i) = if u >= 0x254C {
                    (2, u - 0x254C)
                } else if u >= 0x2508 {
                    (4, u - 0x2508)
                } else {
                    (3, u - 0x2504)
                };
                let horizontal = i < 2;
                let thick = if i % 2 == 1 { self.heavy() } else { t };
                self.dashes(n, horizontal, thick);
            }
            0x256D..=0x2570 => {
                // Arcs: which way the two arms go.
                let (sx, sy) = match u {
                    0x256D => (1.0, 1.0),   // ╭ down and right
                    0x256E => (-1.0, 1.0),  // ╮ down and left
                    0x256F => (-1.0, -1.0), // ╯ up and left
                    _ => (1.0, -1.0),       // ╰ up and right
                };
                self.arc(sx, sy);
            }
            0x2571..=0x2573 => {
                let (wf, hf) = (w as f32, h as f32);
                let half = t as f32 / 2.0;
                if u != 0x2572 {
                    self.stroke(half, |x, y| line_dist(x, y, wf, 0.0, 0.0, hf));
                }
                if u != 0x2571 {
                    self.stroke(half, |x, y| line_dist(x, y, 0.0, 0.0, wf, hf));
                }
            }
            _ => {
                let arms = ARMS[(u - 0x2500) as usize];
                if arms != X {
                    self.lines(arms >> 12, (arms >> 8) & 0xF, (arms >> 4) & 0xF, arms & 0xF);
                }
            }
        }
    }

    /// Straight lines from the center to the edges. Weights: 0 none,
    /// 1 light, 2 heavy, 3 double. Each arm stops exactly where it meets
    /// the lines across it, so corners and junctions are clean.
    fn lines(&mut self, u: u16, r: u16, d: u16, l: u16) {
        let (w, h, t) = (self.w, self.h, self.light);
        let (xc, yc) = (w / 2, h / 2);
        // Double lines: two light strokes, one light thickness apart.
        let gap = t;
        let (vl, vr) = (band(xc - gap, t), band(xc + gap, t));
        let (hu, hd) = (band(yc - gap, t), band(yc + gap, t));
        let single = |a: u16, b: u16| -> i32 {
            [a, b]
                .iter()
                .filter(|&&x| x == 1 || x == 2)
                .map(|&x| self.thickness(x))
                .max()
                .unwrap_or(0)
        };
        let vertical_double = u == 3 || d == 3;
        let horizontal_double = l == 3 || r == 3;
        let (tu, tr, td, tl) = (
            self.thickness(u),
            self.thickness(r),
            self.thickness(d),
            self.thickness(l),
        );
        // The single stroke(s) across the center, when there's no double.
        let v_band = band(xc, single(u, d).max(1));
        let h_band = band(yc, single(l, r).max(1));

        // Left and right arms.
        if l != 0 {
            if l == 3 {
                for (stroke, same) in [(hu, u), (hd, d)] {
                    let end = if vertical_double {
                        if same != 0 {
                            vl.1
                        } else if r != 0 {
                            xc + 1
                        } else {
                            vr.1
                        }
                    } else if u != 0 || d != 0 {
                        if r != 0 { xc + 1 } else { v_band.1 }
                    } else {
                        xc + 1
                    };
                    self.rect(0, stroke.0, end, stroke.1);
                }
            } else {
                let end = if vertical_double {
                    if r != 0 || !(u != 0 && d != 0) {
                        vr.1
                    } else {
                        vl.1
                    }
                } else if u != 0 || d != 0 {
                    v_band.1
                } else {
                    band(xc, tl.max(tr)).1
                };
                let b = band(yc, tl);
                self.rect(0, b.0, end, b.1);
            }
        }
        if r != 0 {
            if r == 3 {
                for (stroke, same) in [(hu, u), (hd, d)] {
                    let start = if vertical_double {
                        if same != 0 {
                            vr.0
                        } else if l != 0 {
                            xc
                        } else {
                            vl.0
                        }
                    } else if u != 0 || d != 0 {
                        if l != 0 { xc } else { v_band.0 }
                    } else {
                        xc
                    };
                    self.rect(start, stroke.0, w, stroke.1);
                }
            } else {
                let start = if vertical_double {
                    if l != 0 || !(u != 0 && d != 0) {
                        vl.0
                    } else {
                        vr.0
                    }
                } else if u != 0 || d != 0 {
                    v_band.0
                } else {
                    band(xc, tl.max(tr)).0
                };
                let b = band(yc, tr);
                self.rect(start, b.0, w, b.1);
            }
        }
        // Up and down arms.
        if u != 0 {
            if u == 3 {
                for (stroke, same) in [(vl, l), (vr, r)] {
                    let end = if horizontal_double {
                        if same != 0 {
                            hu.1
                        } else if d != 0 {
                            yc + 1
                        } else {
                            hd.1
                        }
                    } else if l != 0 || r != 0 {
                        if d != 0 { yc + 1 } else { h_band.1 }
                    } else {
                        yc + 1
                    };
                    self.rect(stroke.0, 0, stroke.1, end);
                }
            } else {
                let end = if horizontal_double {
                    if d != 0 || !(l != 0 && r != 0) {
                        hd.1
                    } else {
                        hu.1
                    }
                } else if l != 0 || r != 0 {
                    h_band.1
                } else {
                    band(yc, tu.max(td)).1
                };
                let b = band(xc, tu);
                self.rect(b.0, 0, b.1, end);
            }
        }
        if d != 0 {
            if d == 3 {
                for (stroke, same) in [(vl, l), (vr, r)] {
                    let start = if horizontal_double {
                        if same != 0 {
                            hd.0
                        } else if u != 0 {
                            yc
                        } else {
                            hu.0
                        }
                    } else if l != 0 || r != 0 {
                        if u != 0 { yc } else { h_band.0 }
                    } else {
                        yc
                    };
                    self.rect(stroke.0, start, stroke.1, h);
                }
            } else {
                let start = if horizontal_double {
                    if u != 0 || !(l != 0 && r != 0) {
                        hu.0
                    } else {
                        hd.0
                    }
                } else if l != 0 || r != 0 {
                    h_band.0
                } else {
                    band(yc, tu.max(td)).0
                };
                let b = band(xc, td);
                self.rect(b.0, start, b.1, h);
            }
        }
    }

    /// `n` dashes along the center line. Each dash sits in the middle of
    /// its 1/n of the cell, so dashes are evenly spaced across cells too.
    fn dashes(&mut self, n: i32, horizontal: bool, thick: i32) {
        let len = if horizontal { self.w } else { self.h };
        let across = band(if horizontal { self.h } else { self.w } / 2, thick);
        for i in 0..n {
            let (a, b) = (i * len / n, (i + 1) * len / n);
            let gap = ((b - a) / 3).max(1);
            let (a, b) = (a + gap / 2, b - (gap - gap / 2));
            if horizontal {
                self.rect(a, across.0, b, across.1);
            } else {
                self.rect(across.0, a, across.1, b);
            }
        }
    }

    /// A rounded corner: a quarter circle joining a vertical arm (going
    /// `sy`: 1 down, -1 up) and a horizontal arm (`sx`: 1 right, -1 left),
    /// both on the same center lines as the straight box characters.
    fn arc(&mut self, sx: f32, sy: f32) {
        let t = self.light;
        let (w, h) = (self.w as f32, self.h as f32);
        let bx = band(self.w / 2, t);
        let by = band(self.h / 2, t);
        let cx = (bx.0 + bx.1) as f32 / 2.0;
        let cy = (by.0 + by.1) as f32 / 2.0;
        let rx = if sx > 0.0 { w - cx } else { cx };
        let ry = if sy > 0.0 { h - cy } else { cy };
        // One pixel short of the cell's half size, so a straight stretch
        // reaches each edge and meets the neighboring line exactly.
        let r = (rx.min(ry) - 1.0).max(1.0);
        let (ox, oy) = (cx + sx * r, cy + sy * r); // circle center
        let half = t as f32 / 2.0;
        self.stroke(half, |x, y| {
            let mut best = f32::MAX;
            // Horizontal arm: from the end of the arc to the edge.
            if (x - ox) * sx >= 0.0 {
                best = best.min((y - cy).abs());
            }
            // Vertical arm.
            if (y - oy) * sy >= 0.0 {
                best = best.min((x - cx).abs());
            }
            // The arc, in the quarter facing the corner.
            if (x - ox) * sx <= 0.0 && (y - oy) * sy <= 0.0 {
                let dist = ((x - ox).powi(2) + (y - oy).powi(2)).sqrt();
                best = best.min((dist - r).abs());
            }
            best
        });
    }

    fn block(&mut self, u: u32) {
        let (w, h) = (self.w, self.h);
        let mx = eighths(w, 4);
        let my = h - eighths(h, 4);
        match u {
            0x2580 => self.rect(0, 0, w, my), // ▀
            0x2581..=0x2588 => {
                let k = (u - 0x2580) as i32; // ▁ to █: lower k/8
                self.rect(0, h - eighths(h, k), w, h);
            }
            0x2589..=0x258F => {
                let k = (0x2590 - u) as i32; // ▉ to ▏: left k/8
                self.rect(0, 0, eighths(w, k), h);
            }
            0x2590 => self.rect(mx, 0, w, h), // ▐
            0x2591..=0x2593 => {
                let v = [64, 128, 191][(u - 0x2591) as usize]; // ░ ▒ ▓
                self.fill(0, 0, w, h, v);
            }
            0x2594 => self.rect(0, 0, w, eighths(h, 1)), // ▔
            0x2595 => self.rect(w - eighths(w, 1), 0, w, h), // ▕
            _ => {
                // Quadrants: upper left, upper right, lower left, lower right.
                let q: u8 = match u {
                    0x2596 => 0b0010,
                    0x2597 => 0b0001,
                    0x2598 => 0b1000,
                    0x2599 => 0b1011,
                    0x259A => 0b1001,
                    0x259B => 0b1110,
                    0x259C => 0b1101,
                    0x259D => 0b0100,
                    0x259E => 0b0110,
                    _ => 0b0111, // 259F
                };
                if q & 0b1000 != 0 {
                    self.rect(0, 0, mx, my);
                }
                if q & 0b0100 != 0 {
                    self.rect(mx, 0, w, my);
                }
                if q & 0b0010 != 0 {
                    self.rect(0, my, mx, h);
                }
                if q & 0b0001 != 0 {
                    self.rect(mx, my, w, h);
                }
            }
        }
    }

    /// Braille: 2 columns x 4 rows of round dots.
    fn braille(&mut self, bits: u8) {
        // Bit order: dots 1-3 down the left, 4-6 down the right, then 7, 8.
        const DOTS: [(i32, i32); 8] = [
            (0, 0),
            (0, 1),
            (0, 2),
            (1, 0),
            (1, 1),
            (1, 2),
            (0, 3),
            (1, 3),
        ];
        let (w, h) = (self.w as f32, self.h as f32);
        let r = (w / 4.0).min(h / 8.0) * 0.72;
        for (i, &(col, row)) in DOTS.iter().enumerate() {
            if bits & (1 << i) == 0 {
                continue;
            }
            let x = w * (col as f32 * 2.0 + 1.0) / 4.0;
            let y = h * (row as f32 * 2.0 + 1.0) / 8.0;
            self.stroke(r, |px, py| ((px - x).powi(2) + (py - y).powi(2)).sqrt());
        }
    }

    /// Sextants (U+1FB00 to U+1FB3B): 2 columns x 3 rows of blocks.
    fn sextant(&mut self, u: u32) {
        // The 64 patterns minus empty, full, left half and right half
        // (those four already exist elsewhere), in order.
        let mut n = (u - 0x1FB00) as u8 + 1;
        if n >= 21 {
            n += 1;
        }
        if n >= 42 {
            n += 1;
        }
        let (w, h) = (self.w, self.h);
        let mx = eighths(w, 4);
        let ys = [0, (h + 1) / 3, h - (h + 1) / 3, h];
        for row in 0..3 {
            if n & (1 << (row * 2)) != 0 {
                self.rect(0, ys[row], mx, ys[row + 1]);
            }
            if n & (2 << (row * 2)) != 0 {
                self.rect(mx, ys[row], w, ys[row + 1]);
            }
        }
    }

    fn powerline(&mut self, u: u32) {
        let (w, h) = (self.w as f32, self.h as f32);
        let half = self.light as f32 / 2.0;
        let mid = h / 2.0;
        match u {
            // Solid arrows.
            0xE0B0 => self.shape(|x, y| x <= w * (1.0 - (y - mid).abs() / mid)),
            0xE0B2 => self.shape(|x, y| w - x <= w * (1.0 - (y - mid).abs() / mid)),
            // Thin arrows.
            0xE0B1 => self.stroke(half, |x, y| {
                line_dist(x, y, 0.0, 0.0, w, mid).min(line_dist(x, y, w, mid, 0.0, h))
            }),
            0xE0B3 => self.stroke(half, |x, y| {
                line_dist(x, y, w, 0.0, 0.0, mid).min(line_dist(x, y, 0.0, mid, w, h))
            }),
            // Half circles (solid, then outline), right and left.
            0xE0B4 => self.shape(|x, y| (x / w).powi(2) + ((y - mid) / mid).powi(2) <= 1.0),
            0xE0B6 => self.shape(|x, y| ((w - x) / w).powi(2) + ((y - mid) / mid).powi(2) <= 1.0),
            0xE0B5 => self.stroke(half, |x, y| ellipse_dist(x, y - mid, w - half, mid - half)),
            0xE0B7 => self.stroke(half, |x, y| {
                ellipse_dist(w - x, y - mid, w - half, mid - half)
            }),
            // Triangles filling half the cell, and the diagonals between them.
            0xE0B8 => self.shape(|x, y| y / h >= x / w), // lower left
            0xE0BA => self.shape(|x, y| y / h >= 1.0 - x / w), // lower right
            0xE0BC => self.shape(|x, y| y / h <= 1.0 - x / w), // upper left
            0xE0BE => self.shape(|x, y| y / h <= x / w), // upper right
            0xE0B9 | 0xE0BF => self.stroke(half, |x, y| line_dist(x, y, 0.0, 0.0, w, h)),
            _ => self.stroke(half, |x, y| line_dist(x, y, w, 0.0, 0.0, h)), // E0BB, E0BD
        }
    }
}

/// Distance from (x, y) to the segment (x0, y0)-(x1, y1).
fn line_dist(x: f32, y: f32, x0: f32, y0: f32, x1: f32, y1: f32) -> f32 {
    let (dx, dy) = (x1 - x0, y1 - y0);
    let len2 = dx * dx + dy * dy;
    let k = if len2 > 0.0 {
        (((x - x0) * dx + (y - y0) * dy) / len2).clamp(0.0, 1.0)
    } else {
        0.0
    };
    ((x - x0 - k * dx).powi(2) + (y - y0 - k * dy).powi(2)).sqrt()
}

/// Approximate distance from (x, y) to the ellipse with radii rx, ry
/// centered on the origin.
fn ellipse_dist(x: f32, y: f32, rx: f32, ry: f32) -> f32 {
    let (rx, ry) = (rx.max(0.5), ry.max(0.5));
    let f = (x / rx).powi(2) + (y / ry).powi(2) - 1.0;
    let gx = 2.0 * x / (rx * rx);
    let gy = 2.0 * y / (ry * ry);
    let g = (gx * gx + gy * gy).sqrt().max(1e-3);
    (f / g).abs()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn col(m: &Mask, x: usize) -> Vec<u8> {
        (0..m.h).map(|y| m.data[y * m.w + x]).collect()
    }

    fn row(m: &Mask, y: usize) -> Vec<u8> {
        m.data[y * m.w..(y + 1) * m.w].to_vec()
    }

    fn mask(c: char, w: usize, h: usize, t: usize) -> Mask {
        draw(c, w, h, t).unwrap()
    }

    /// Cell sizes that show up in practice (odd, even, small, big).
    const SIZES: [(usize, usize, usize); 5] = [
        (9, 19, 1),
        (10, 20, 1),
        (8, 16, 1),
        (14, 29, 2),
        (19, 38, 2),
    ];

    #[test]
    fn simple_lines_fill_the_cell() {
        for (w, h, t) in SIZES {
            let hl = mask('─', w, h, t);
            let painted: Vec<usize> = (0..h).filter(|&y| hl.data[y * w] == 255).collect();
            assert_eq!(painted.len(), t, "{w}x{h}");
            for &y in &painted {
                assert!(row(&hl, y).iter().all(|&p| p == 255));
            }
            let vl = mask('│', w, h, t);
            let painted: Vec<usize> = (0..w).filter(|&x| vl.data[x] == 255).collect();
            assert_eq!(painted.len(), t);
            for &x in &painted {
                assert!(col(&vl, x).iter().all(|&p| p == 255));
            }
            assert!(mask('█', w, h, t).data.iter().all(|&p| p == 255));
        }
    }

    /// Wherever a character has an arm reaching an edge, the pixels on that
    /// edge must be exactly those of the plain line of the same weight, so
    /// neighbors always meet without steps or gaps.
    #[test]
    fn arms_meet_their_neighbors() {
        for (w, h, t) in SIZES {
            let reference = |weight: u16, horizontal: bool| -> Vec<u8> {
                let c = match (weight, horizontal) {
                    (1, true) => '─',
                    (2, true) => '━',
                    (3, true) => '═',
                    (1, false) => '│',
                    (2, false) => '┃',
                    _ => '║',
                };
                let m = mask(c, w, h, t);
                if horizontal { col(&m, 0) } else { row(&m, 0) }
            };
            for (i, &arms) in ARMS.iter().enumerate() {
                if arms == X {
                    continue;
                }
                let c = char::from_u32(0x2500 + i as u32).unwrap();
                let m = mask(c, w, h, t);
                let (u, r, d, l) = (arms >> 12, (arms >> 8) & 0xF, (arms >> 4) & 0xF, arms & 0xF);
                let empty_col = vec![0u8; h];
                let empty_row = vec![0u8; w];
                let want = |a: u16, horizontal: bool| {
                    if a == 0 {
                        if horizontal {
                            empty_col.clone()
                        } else {
                            empty_row.clone()
                        }
                    } else {
                        reference(a, horizontal)
                    }
                };
                assert_eq!(col(&m, 0), want(l, true), "{c} left edge, {w}x{h}");
                assert_eq!(col(&m, w - 1), want(r, true), "{c} right edge, {w}x{h}");
                assert_eq!(row(&m, 0), want(u, false), "{c} top edge, {w}x{h}");
                assert_eq!(row(&m, h - 1), want(d, false), "{c} bottom edge, {w}x{h}");
            }
        }
    }

    #[test]
    fn corners_are_closed() {
        // ┌: the corner pixel where the two lines meet is painted, and
        // nothing sticks out past it.
        let m = mask('┌', 9, 19, 1);
        let (x, y) = (4, 9);
        assert_eq!(m.data[y * 9 + x], 255);
        assert_eq!(m.data[y * 9 + x - 1], 0);
        assert_eq!(m.data[(y - 1) * 9 + x], 0);
        // ╔: outer corner closed, inner corner closed, gap between them empty.
        let m = mask('╔', 9, 19, 1);
        let at = |x: usize, y: usize| m.data[y * 9 + x];
        assert_eq!(at(3, 8), 255); // outer corner (vl, hu)
        assert_eq!(at(5, 10), 255); // inner corner (vr, hd)
        assert_eq!(at(4, 9), 0); // between the strokes
        assert_eq!(at(2, 8), 0);
        // ╬: four separate corners, the middle stays empty.
        let m = mask('╬', 9, 19, 1);
        assert_eq!(m.data[9 * 9 + 4], 0);
    }

    #[test]
    fn rounded_corners_join_straight_lines() {
        for (w, h, t) in SIZES {
            for (c, right, down) in [
                ('╭', true, true),
                ('╮', false, true),
                ('╯', false, false),
                ('╰', true, false),
            ] {
                let m = mask(c, w, h, t);
                let edge_col = if right { col(&m, w - 1) } else { col(&m, 0) };
                assert_eq!(edge_col, col(&mask('─', w, h, t), 0), "{c} {w}x{h}");
                let edge_row = if down { row(&m, h - 1) } else { row(&m, 0) };
                assert_eq!(edge_row, row(&mask('│', w, h, t), 0), "{c} {w}x{h}");
            }
        }
    }

    #[test]
    fn halves_and_quadrants_tile() {
        for (w, h, t) in SIZES {
            let add = |a: &Mask, b: &Mask| -> Vec<u16> {
                a.data
                    .iter()
                    .zip(&b.data)
                    .map(|(&x, &y)| x as u16 + y as u16)
                    .collect()
            };
            let full = vec![255u16; w * h];
            assert_eq!(add(&mask('▀', w, h, t), &mask('▄', w, h, t)), full);
            assert_eq!(add(&mask('▌', w, h, t), &mask('▐', w, h, t)), full);
            assert_eq!(add(&mask('▘', w, h, t), &mask('▟', w, h, t)), full);
            assert_eq!(add(&mask('▚', w, h, t), &mask('▞', w, h, t)), full);
        }
    }

    #[test]
    fn powerline_arrow_fills_its_edge() {
        let m = mask('\u{e0b0}', 9, 19, 1);
        // Full height on the left edge (the two corners are where the
        // triangle starts, so they're only partly covered), a point on the right.
        assert!(col(&m, 0)[1..18].iter().all(|&p| p > 200));
        assert!(m.data[0] > 64 && m.data[18 * 9] > 64);
        assert!(m.data[8] == 0 && m.data[18 * 9 + 8] == 0);
        assert!(m.data[9 * 9 + 8] > 0);
        // The left-pointing one is its mirror image.
        let l = mask('\u{e0b2}', 9, 19, 1);
        for y in 0..19 {
            let mut r = row(&l, y);
            r.reverse();
            assert_eq!(r, row(&m, y));
        }
    }

    #[test]
    fn every_special_character_draws() {
        let ranges = [
            0x2500..=0x259F,
            0x2800..=0x28FF,
            0xE0B0..=0xE0BF,
            0x1FB00..=0x1FB3B,
        ];
        for u in ranges.into_iter().flatten() {
            let c = char::from_u32(u).unwrap();
            let m = draw(c, 9, 19, 1).unwrap();
            let ink = m.data.iter().any(|&p| p > 0);
            assert_eq!(ink, u != 0x2800, "U+{u:04X}");
        }
        assert!(draw('a', 9, 19, 1).is_none());
        assert!(!is_icon('\u{e0b0}'));
        assert!(is_icon('\u{f15b}') && is_icon('\u{f0001}'));
    }

    #[test]
    fn braille_dots_are_where_they_belong() {
        let m = mask('\u{2801}', 10, 20, 1); // dot 1: top left
        assert!(m.data[2 * 10 + 2] > 128);
        assert_eq!(m.data[17 * 10 + 7], 0);
        let m = mask('\u{2880}', 10, 20, 1); // dot 8: bottom right
        assert!(m.data[17 * 10 + 7] > 128);
    }

    #[test]
    fn sextants_skip_the_halves() {
        // U+1FB00 is the top-left sixth; U+1FB13 (the 20th) is pattern 20,
        // U+1FB14 is pattern 22 (21 = left half is skipped).
        let m = mask('\u{1fb00}', 10, 21, 1);
        assert_eq!(m.data[0], 255);
        assert_eq!(m.data[9], 0);
        let m = mask('\u{1fb14}', 10, 21, 1); // 22 = 0b010110: TR, ML, BL
        assert_eq!(m.data[0], 0);
        assert_eq!(m.data[9], 255);
        assert_eq!(m.data[10 * 10], 255);
        assert_eq!(m.data[20 * 10], 255);
    }
}

#[cfg(test)]
mod dump {
    /// `cargo test dump -- --ignored --nocapture` prints the characters as text.
    #[test]
    #[ignore]
    fn dump() {
        for c in "╔╗╚╝╠╬╭╮╯╰┼┏┓╪\u{e0b0}\u{e0b4}\u{e0b8}\u{2847}".chars()
        {
            let m = super::draw(c, 10, 20, 1).unwrap();
            println!("U+{:04X}", c as u32);
            for y in 0..m.h {
                let line: String = (0..m.w)
                    .map(|x| match m.data[y * m.w + x] {
                        0 => ' ',
                        1..=100 => '.',
                        101..=200 => '+',
                        _ => '#',
                    })
                    .collect();
                println!("|{line}|");
            }
        }
    }
}
