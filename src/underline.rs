//! Where the pixels of an underline go, for the renderer that draws with plain rectangles.
//! Positions match the GPU renderer: the same rows, and the patterns follow the pixel column in the
//! window, so a line that crosses several cells (or several runs) stays in step.

use alacritty_terminal::term::cell::Flags;

/// The kinds of underline a program can ask for (`SGR 4`, `4:2` to `4:5`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Style {
    Single,
    Double,
    Curly,
    Dotted,
    Dashed,
}

impl Style {
    /// The style a cell asks for, if it asks for one.
    pub fn of(flags: Flags) -> Option<Style> {
        if !flags.intersects(Flags::ALL_UNDERLINES) {
            None
        } else if flags.contains(Flags::DOUBLE_UNDERLINE) {
            Some(Style::Double)
        } else if flags.contains(Flags::UNDERCURL) {
            Some(Style::Curly)
        } else if flags.contains(Flags::DOTTED_UNDERLINE) {
            Some(Style::Dotted)
        } else if flags.contains(Flags::DASHED_UNDERLINE) {
            Some(Style::Dashed)
        } else {
            Some(Style::Single)
        }
    }
}

/// The size of a cell and of the lines in it, in pixels.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Metrics {
    pub cell_w: i32,
    pub cell_h: i32,
    pub ascent: i32,
    pub thick: i32,
}

/// A filled rectangle, in window pixels.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Bar {
    pub x: i32,
    pub y: i32,
    pub w: i32,
    pub h: i32,
}

/// The rectangles that make an underline of `style` under `width` pixels starting at `left`, in a
/// cell row whose top is `top`.
pub fn bars(style: Style, left: i32, top: i32, width: i32, m: Metrics) -> Vec<Bar> {
    if width <= 0 || m.cell_h <= 0 || m.thick <= 0 {
        return Vec::new();
    }
    let thick = m.thick.min(m.cell_h);
    let bottom = top + m.cell_h;
    let line_y = top + (m.ascent + 1).min(m.cell_h - thick);
    match style {
        Style::Single => vec![Bar {
            x: left,
            y: line_y,
            w: width,
            h: thick,
        }],
        Style::Double => {
            let thick = thick.min((m.cell_h / 3).max(1));
            let second = (line_y + 2 * thick).min(bottom - thick);
            let first = (second - 2 * thick).max(top);
            [first, second]
                .into_iter()
                .map(|y| Bar {
                    x: left,
                    y,
                    w: width,
                    h: thick,
                })
                .collect()
        }
        Style::Dotted => pattern(left, width, line_y, thick, thick.max(2)),
        Style::Dashed => pattern(left, width, line_y, thick, (m.cell_w / 2).max(3)),
        Style::Curly => curl(left, top, width, line_y, m, thick),
    }
}

/// A single underline under each `(row, first column, last column)` of the cells that start at
/// `origin`.
pub fn under_cells(spans: &[(usize, usize, usize)], origin: (i32, i32), m: Metrics) -> Vec<Bar> {
    spans
        .iter()
        .flat_map(|&(row, from, to)| {
            let left = origin.0 + from as i32 * m.cell_w;
            let top = origin.1 + row as i32 * m.cell_h;
            bars(
                Style::Single,
                left,
                top,
                (to + 1 - from) as i32 * m.cell_w,
                m,
            )
        })
        .collect()
}

fn pattern(left: i32, width: i32, y: i32, thick: i32, on: i32) -> Vec<Bar> {
    let end = left + width;
    let mut out = Vec::new();
    let mut x = left;
    while x < end {
        let phase = x.rem_euclid(2 * on);
        if phase < on {
            let w = (on - phase).min(end - x);
            out.push(Bar { x, y, w, h: thick });
            x += w;
        } else {
            x += 2 * on - phase;
        }
    }
    out
}

fn curl(left: i32, top: i32, width: i32, line_y: i32, m: Metrics, thick: i32) -> Vec<Bar> {
    let wave_h = (m.cell_h / 5).max(3 * thick).min(m.cell_h);
    let box_top = (line_y + thick / 2 - wave_h / 2).min(top + m.cell_h - wave_h);
    let box_bottom = box_top + wave_h;
    let amplitude = ((wave_h - thick) as f32 * 0.5).max(0.0);
    let k = std::f32::consts::TAU / (m.cell_w.max(1) as f32 * 1.5);
    let middle = box_top as f32 + wave_h as f32 * 0.5;
    let mut out: Vec<Bar> = Vec::new();
    for x in left..left + width {
        let phase = (x as f32 + 0.5) * k;
        let center = middle - amplitude * phase.sin();
        let slope = amplitude * k * phase.cos();
        let half = 0.5 * thick as f32 * (1.0 + slope * slope).sqrt();
        let y0 = ((center - half).round() as i32).max(box_top);
        let y1 = ((center + half).round() as i32).min(box_bottom).max(y0 + 1);
        let y0 = y0.min(box_bottom - 1);
        match out.last_mut() {
            Some(last) if last.y == y0 && last.h == y1 - y0 && last.x + last.w == x => last.w += 1,
            _ => out.push(Bar {
                x,
                y: y0,
                w: 1,
                h: y1 - y0,
            }),
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    const M: Metrics = Metrics {
        cell_w: 10,
        cell_h: 20,
        ascent: 15,
        thick: 1,
    };

    fn covered(bars: &[Bar]) -> Vec<(i32, i32)> {
        let mut pixels: Vec<(i32, i32)> = Vec::new();
        for b in bars {
            for x in b.x..b.x + b.w {
                for y in b.y..b.y + b.h {
                    pixels.push((x, y));
                }
            }
        }
        pixels.sort_unstable();
        pixels
    }

    fn columns(bars: &[Bar]) -> Vec<i32> {
        let mut cols: Vec<i32> = covered(bars).iter().map(|p| p.0).collect();
        cols.dedup();
        cols
    }

    const ALL: [Style; 5] = [
        Style::Single,
        Style::Double,
        Style::Curly,
        Style::Dotted,
        Style::Dashed,
    ];

    #[test]
    fn flags_pick_the_style() {
        assert_eq!(Style::of(Flags::empty()), None);
        assert_eq!(Style::of(Flags::BOLD | Flags::ITALIC), None);
        assert_eq!(Style::of(Flags::UNDERLINE), Some(Style::Single));
        assert_eq!(Style::of(Flags::DOUBLE_UNDERLINE), Some(Style::Double));
        assert_eq!(Style::of(Flags::UNDERCURL), Some(Style::Curly));
        assert_eq!(Style::of(Flags::DOTTED_UNDERLINE), Some(Style::Dotted));
        assert_eq!(Style::of(Flags::DASHED_UNDERLINE), Some(Style::Dashed));
        assert_eq!(
            Style::of(Flags::UNDERLINE | Flags::BOLD),
            Some(Style::Single)
        );
    }

    #[test]
    fn a_line_under_cells_sits_where_a_program_underline_would() {
        let got = under_cells(&[(0, 2, 4), (1, 0, 0)], (7, 100), M);
        let first = bars(Style::Single, 7 + 2 * M.cell_w, 100, 3 * M.cell_w, M);
        let second = bars(Style::Single, 7, 100 + M.cell_h, M.cell_w, M);
        assert_eq!(got, [first, second].concat());
        assert!(under_cells(&[], (0, 0), M).is_empty());
    }

    #[test]
    fn a_single_underline_is_one_bar_below_the_baseline() {
        let b = bars(Style::Single, 100, 40, 30, M);
        assert_eq!(
            b,
            vec![Bar {
                x: 100,
                y: 40 + 16,
                w: 30,
                h: 1
            }]
        );
    }

    #[test]
    fn a_single_underline_stays_inside_a_short_cell() {
        let m = Metrics { ascent: 30, ..M };
        let b = bars(Style::Single, 0, 0, 10, m);
        assert_eq!(b[0].y + b[0].h, m.cell_h);
    }

    #[test]
    fn a_double_underline_is_two_bars_with_a_gap() {
        let b = bars(Style::Double, 0, 0, 10, M);
        assert_eq!(b.len(), 2);
        assert!(b[0].y + b[0].h < b[1].y, "{b:?}");
        assert!(b[1].y + b[1].h <= M.cell_h);
        assert_eq!(b[1].y - b[0].y, 2);
    }

    #[test]
    fn a_double_underline_near_the_bottom_is_pushed_up_not_cut() {
        let m = Metrics { ascent: 19, ..M };
        let b = bars(Style::Double, 0, 0, 10, m);
        assert_eq!(b[1].y + b[1].h, m.cell_h);
        assert_eq!(b[1].y - b[0].y, 2);
    }

    #[test]
    fn dots_are_as_long_as_the_gaps_between_them() {
        let b = bars(Style::Dotted, 0, 0, 12, M);
        let xs: Vec<(i32, i32)> = b.iter().map(|b| (b.x, b.w)).collect();
        assert_eq!(xs, vec![(0, 2), (4, 2), (8, 2)]);
    }

    #[test]
    fn dashes_are_half_a_cell_long() {
        let b = bars(Style::Dashed, 0, 0, 20, M);
        let xs: Vec<(i32, i32)> = b.iter().map(|b| (b.x, b.w)).collect();
        assert_eq!(xs, vec![(0, 5), (10, 5)]);
    }

    #[test]
    fn a_pattern_follows_the_window_not_the_start_of_the_run() {
        let b = bars(Style::Dashed, 3, 0, 14, M);
        let xs: Vec<(i32, i32)> = b.iter().map(|b| (b.x, b.w)).collect();
        assert_eq!(xs, vec![(3, 2), (10, 5)]);
    }

    #[test]
    fn two_halves_of_a_line_draw_what_the_whole_line_draws() {
        for style in ALL {
            for split in [1, 7, 10, 13, 25] {
                let whole = covered(&bars(style, 5, 0, 40, M));
                let mut parts = bars(style, 5, 0, split, M);
                parts.extend(bars(style, 5 + split, 0, 40 - split, M));
                assert_eq!(covered(&parts), whole, "{style:?} split at {split}");
            }
        }
    }

    #[test]
    fn nothing_leaves_the_cell_row_or_the_span() {
        for style in ALL {
            for thick in [1, 2, 3] {
                for (cell_w, cell_h, ascent) in [(8, 16, 12), (10, 20, 15), (12, 24, 19), (6, 8, 6)]
                {
                    let m = Metrics {
                        cell_w,
                        cell_h,
                        ascent,
                        thick,
                    };
                    for b in bars(style, 17, 100, 37, m) {
                        assert!(b.w > 0 && b.h > 0, "{style:?} {b:?}");
                        assert!(b.x >= 17 && b.x + b.w <= 17 + 37, "{style:?} {b:?}");
                        assert!(
                            b.y >= 100 && b.y + b.h <= 100 + cell_h,
                            "{style:?} {b:?} {m:?}"
                        );
                    }
                }
            }
        }
    }

    #[test]
    fn bars_of_one_line_never_overlap() {
        for style in ALL {
            for thick in [1, 2, 3] {
                for (cell_w, cell_h, ascent) in [(8, 16, 12), (10, 20, 15), (6, 8, 6), (12, 24, 19)]
                {
                    let m = Metrics {
                        cell_w,
                        cell_h,
                        ascent,
                        thick,
                    };
                    let pixels = covered(&bars(style, 0, 0, 60, m));
                    let mut unique = pixels.clone();
                    unique.dedup();
                    assert_eq!(pixels.len(), unique.len(), "{style:?} {m:?}");
                }
            }
        }
    }

    #[test]
    fn a_wave_goes_up_and_down_and_every_column_has_ink() {
        let b = bars(Style::Curly, 0, 0, 30, M);
        let ys: std::collections::BTreeSet<i32> = b.iter().map(|b| b.y).collect();
        assert!(ys.len() >= 3, "{ys:?}");
        assert_eq!(columns(&b), (0..30).collect::<Vec<_>>());
    }

    #[test]
    fn a_wave_repeats_every_cell_and_a_half() {
        let m = Metrics { cell_w: 10, ..M };
        let b = bars(Style::Curly, 0, 0, 60, m);
        let ink = covered(&b);
        let at = |x: i32| -> Vec<i32> { ink.iter().filter(|p| p.0 == x).map(|p| p.1).collect() };
        for x in 0..30 {
            assert_eq!(at(x), at(x + 15), "column {x}");
        }
    }

    #[test]
    fn a_wave_is_no_thinner_than_the_line_anywhere() {
        for thick in [1, 2, 3] {
            let m = Metrics { thick, ..M };
            let b = bars(Style::Curly, 0, 0, 45, m);
            let ink = covered(&b);
            for x in 0..45 {
                let height = ink.iter().filter(|p| p.0 == x).count() as i32;
                assert!(height >= thick, "column {x} has {height}, wants {thick}");
            }
        }
    }

    #[test]
    fn nothing_is_drawn_for_an_empty_span_or_a_broken_cell() {
        for style in ALL {
            assert!(bars(style, 0, 0, 0, M).is_empty());
            assert!(bars(style, 0, 0, -3, M).is_empty());
            assert!(bars(style, 0, 0, 10, Metrics { cell_h: 0, ..M }).is_empty());
            assert!(bars(style, 0, 0, 10, Metrics { thick: 0, ..M }).is_empty());
        }
    }

    #[test]
    fn a_tiny_cell_does_not_panic() {
        for style in ALL {
            for (cell_w, cell_h) in [(1, 1), (2, 2), (3, 4), (1, 30)] {
                let m = Metrics {
                    cell_w,
                    cell_h,
                    ascent: cell_h,
                    thick: 1,
                };
                let _ = bars(style, -5, 0, 20, m);
            }
        }
    }
}
