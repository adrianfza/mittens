//! The lines between split panes (pixel rectangles) and the tab bar (a hidden terminal).

use crate::layout::{Axis, Divider, Rect};
use alacritty_terminal::vte::ansi::Rgb;
use std::collections::HashSet;
use unicode_width::UnicodeWidthChar;

pub(crate) fn fg(c: Rgb) -> String {
    format!("\x1b[38;2;{};{};{}m", c.r, c.g, c.b)
}

pub(crate) fn bg(c: Rgb) -> String {
    format!("\x1b[48;2;{};{};{}m", c.r, c.g, c.b)
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Fill {
    pub rect: [i32; 4],
    pub color: Rgb,
}

pub struct Metrics {
    pub pad: i32,
    pub cell_w: i32,
    pub cell_h: i32,
    pub window_w: i32,
    pub window_h: i32,
    pub thickness: i32,
}

pub fn divider_fills(
    area: Rect,
    dividers: &[Divider],
    active: Option<Rect>,
    m: &Metrics,
    line: Rgb,
    accent: Rgb,
) -> Vec<Fill> {
    let on: HashSet<(i32, i32)> = dividers
        .iter()
        .flat_map(|d| {
            (d.rect.y..d.rect.y + d.rect.h)
                .flat_map(move |y| (d.rect.x..d.rect.x + d.rect.w).map(move |x| (x, y)))
        })
        .collect();
    let touches = |x: i32, y: i32| active.is_some_and(|r| r.contains(x, y));
    let t = m.thickness;
    let off_w = (m.cell_w - t) / 2;
    let off_h = (m.cell_h - t) / 2;
    let px = |x: i32| m.pad + x * m.cell_w;
    let py = |y: i32| m.pad + y * m.cell_h;
    let (mut plain, mut hot) = (Vec::new(), Vec::new());

    for d in dividers {
        let vertical = d.axis == Axis::Columns;
        let (start, len) = if vertical {
            (d.rect.y, d.rect.h)
        } else {
            (d.rect.x, d.rect.w)
        };
        let cell = |i: i32| {
            if vertical {
                (d.rect.x, i)
            } else {
                (i, d.rect.y)
            }
        };
        let is_hot = |i: i32| {
            let (x, y) = cell(i);
            if vertical {
                touches(x - 1, y) || touches(x + 1, y)
            } else {
                touches(x, y - 1) || touches(x, y + 1)
            }
        };
        let mut i = start;
        while i < start + len {
            let warm = is_hot(i);
            let mut j = i;
            while j < start + len && is_hot(j) == warm {
                j += 1;
            }
            let (mut from, mut to) = if vertical {
                (py(i), py(j))
            } else {
                (px(i), px(j))
            };
            if i == start {
                let (bx, by) = cell(i - 1);
                from = if vertical {
                    if d.rect.y == area.y && area.y == 0 {
                        0
                    } else if on.contains(&(bx, by)) {
                        py(i - 1) + off_h
                    } else {
                        from
                    }
                } else if d.rect.x == area.x && area.x == 0 {
                    0
                } else if on.contains(&(bx, by)) {
                    px(i - 1) + off_w
                } else {
                    from
                };
            }
            if j == start + len {
                let (bx, by) = cell(j);
                to = if vertical {
                    if j == area.y + area.h {
                        m.window_h
                    } else if on.contains(&(bx, by)) {
                        py(j) + off_h + t
                    } else {
                        to
                    }
                } else if j == area.x + area.w {
                    m.window_w
                } else if on.contains(&(bx, by)) {
                    px(j) + off_w + t
                } else {
                    to
                };
            }
            let rect = if vertical {
                [px(d.rect.x) + off_w, from, t, to - from]
            } else {
                [from, py(d.rect.y) + off_h, to - from, t]
            };
            let fill = Fill {
                rect,
                color: if warm { accent } else { line },
            };
            if warm { &mut hot } else { &mut plain }.push(fill);
            i = j;
        }
    }
    plain.extend(hot);
    plain
}

pub struct TabColors {
    /// The bar itself and inactive tabs.
    pub bar: Rgb,
    pub inactive_text: Rgb,
    pub active: Rgb,
    pub active_text: Rgb,
}

/// Where one tab sits in the bar (cells; `x1` is one past the end).
#[derive(Debug, PartialEq, Eq, Clone, Copy)]
pub struct Span {
    pub tab: usize,
    pub x0: i32,
    pub x1: i32,
}

/// Longest a tab title gets before it's cut off with an ellipsis.
const MAX_TITLE: i32 = 24;
const MIN_TITLE: i32 = 3;

pub(crate) fn cells(s: &str) -> i32 {
    s.chars().map(|c| c.width().unwrap_or(0) as i32).sum()
}

/// `title` with control characters removed, cut to `max` cells.
pub(crate) fn clip(title: &str, max: i32) -> String {
    let clean: String = title
        .chars()
        .map(|c| if c.is_control() { ' ' } else { c })
        .collect();
    let clean = clean.trim();
    if cells(clean) <= max {
        return clean.to_string();
    }
    let mut out = String::new();
    let mut used = 0;
    for c in clean.chars() {
        let w = c.width().unwrap_or(0) as i32;
        if used + w > max - 1 {
            break;
        }
        out.push(c);
        used += w;
    }
    out.push('…');
    out
}

/// Output that draws a one-row tab bar `width` cells wide, and where each
/// tab ended up (for mouse clicks). When the tabs don't fit, the ones
/// before the active tab are left out.
pub fn tab_bar(
    titles: &[String],
    active: usize,
    width: i32,
    colors: &TabColors,
) -> (Vec<u8>, Vec<Span>) {
    let n = titles.len();
    // " 1 title " per tab plus a one cell gap.
    let overhead = |i: usize| 3 + (i + 1).to_string().len() as i32 + 1;
    let total_overhead: i32 = (0..n).map(overhead).sum();
    let max_title = ((width - total_overhead) / n.max(1) as i32).clamp(MIN_TITLE, MAX_TITLE);
    let labels: Vec<String> = titles
        .iter()
        .enumerate()
        .map(|(i, t)| format!(" {} {} ", i + 1, clip(t, max_title)))
        .collect();
    let widths: Vec<i32> = labels.iter().map(|l| cells(l)).collect();

    // Drop tabs from the left until the active one fits.
    let mut first = 0;
    while first < active && widths[first..=active].iter().map(|w| w + 1).sum::<i32>() > width {
        first += 1;
    }
    let mut out = String::from("\x1b[?25l\x1b[2J");
    out += &bg(colors.bar);
    out += &format!("\x1b[1;1H{}", " ".repeat(width.max(0) as usize));
    let mut spans = Vec::new();
    let mut x = 0;
    for i in first..n {
        if x + widths[i] > width {
            break;
        }
        let (back, text, bold) = if i == active {
            (colors.active, colors.active_text, "\x1b[1m")
        } else {
            (colors.bar, colors.inactive_text, "\x1b[22m")
        };
        out += &format!(
            "\x1b[1;{}H{}{}{bold}{}",
            x + 1,
            bg(back),
            fg(text),
            labels[i]
        );
        spans.push(Span {
            tab: i,
            x0: x,
            x1: x + widths[i],
        });
        x += widths[i] + 1;
    }
    (out.into_bytes(), spans)
}

/// Which tab is under cell column `x`.
pub fn tab_at(spans: &[Span], x: i32) -> Option<usize> {
    spans.iter().find(|s| x >= s.x0 && x < s.x1).map(|s| s.tab)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::config::Config;
    use crate::layout::{Axis, Layout};
    use crate::term::{GridSize, Terminal};
    use crate::theme::Theme;
    use alacritty_terminal::index::{Column, Line, Point};

    const LINE: Rgb = Rgb {
        r: 90,
        g: 90,
        b: 90,
    };
    const ACCENT: Rgb = Rgb {
        r: 200,
        g: 100,
        b: 50,
    };

    fn screen(bytes: &[u8], cols: usize, rows: usize) -> Terminal {
        let mut t = Terminal::new(&Config::default(), GridSize { cols, rows });
        let theme = Theme::from_config(&Config::default().colors);
        t.feed(bytes, &theme, (8, 16));
        t
    }

    fn ch(t: &Terminal, x: usize, y: i32) -> char {
        t.term.grid()[Point::new(Line(y), Column(x))].c
    }

    fn row(t: &Terminal, y: i32, cols: usize) -> String {
        (0..cols).map(|x| ch(t, x, y)).collect()
    }

    const M: Metrics = Metrics {
        pad: 4,
        cell_w: 10,
        cell_h: 20,
        window_w: 218,
        window_h: 120,
        thickness: 2,
    };

    fn fills(area: Rect, layout: &Layout, active: Option<u32>) -> Vec<Fill> {
        let rects = layout.rects(area);
        let active = active.and_then(|id| rects.iter().find(|(i, _)| *i == id).map(|(_, r)| *r));
        divider_fills(area, &layout.dividers(area), active, &M, LINE, ACCENT)
    }

    fn two_columns() -> Layout {
        let mut layout = Layout::new(0);
        layout.split(0, Axis::Columns, 1);
        layout
    }

    #[test]
    fn a_vertical_divider_runs_from_the_top_of_the_window_to_the_bottom() {
        let area = Rect::new(0, 0, 21, 5);
        let layout = two_columns();
        let x = layout.dividers(area)[0].rect.x;
        let f = fills(area, &layout, None);
        assert_eq!(f.len(), 1);
        assert_eq!(f[0].rect, [M.pad + x * M.cell_w + 4, 0, 2, M.window_h]);
        assert_eq!(f[0].color, LINE);
    }

    #[test]
    fn under_a_tab_bar_the_divider_starts_at_the_bar() {
        let area = Rect::new(0, 1, 21, 4);
        let f = fills(area, &two_columns(), None);
        assert_eq!(f[0].rect[1], M.pad + M.cell_h);
        assert_eq!(f[0].rect[1] + f[0].rect[3], M.window_h);
    }

    #[test]
    fn the_side_of_the_active_pane_is_the_accent() {
        let area = Rect::new(0, 0, 21, 5);
        let layout = two_columns();
        assert_eq!(fills(area, &layout, Some(0))[0].color, ACCENT);
        assert_eq!(fills(area, &layout, Some(1))[0].color, ACCENT);
        let mut three = two_columns();
        three.split(1, Axis::Columns, 2);
        let area = Rect::new(0, 0, 41, 5);
        let colors: Vec<Rgb> = fills(area, &three, Some(0))
            .iter()
            .map(|f| f.color)
            .collect();
        assert_eq!(colors.iter().filter(|c| **c == ACCENT).count(), 1);
        assert_eq!(colors.iter().filter(|c| **c == LINE).count(), 1);
    }

    #[test]
    fn only_the_part_next_to_the_active_pane_is_the_accent() {
        let area = Rect::new(0, 0, 21, 8);
        let mut layout = two_columns();
        layout.split(1, Axis::Rows, 2);
        let f = fills(area, &layout, Some(1));
        let vertical: Vec<&Fill> = f
            .iter()
            .filter(|f| f.rect[2] == M.thickness && f.rect[3] > 20)
            .collect();
        assert_eq!(vertical.len(), 2);
        let hot = vertical.iter().find(|f| f.color == ACCENT).unwrap();
        let plain = vertical.iter().find(|f| f.color == LINE).unwrap();
        assert_eq!(hot.rect[1], 0);
        assert_eq!(hot.rect[1] + hot.rect[3], plain.rect[1]);
        assert_eq!(plain.rect[1] + plain.rect[3], M.window_h);
    }

    #[test]
    fn a_horizontal_divider_runs_to_both_sides_of_the_window() {
        let area = Rect::new(0, 0, 21, 5);
        let mut layout = Layout::new(0);
        layout.split(0, Axis::Rows, 1);
        let f = fills(area, &layout, None);
        assert_eq!(f.len(), 1);
        assert_eq!([f[0].rect[0], f[0].rect[2]], [0, M.window_w]);
        assert_eq!(f[0].rect[3], 2);
    }

    #[test]
    fn a_divider_that_ends_at_another_reaches_its_middle() {
        let area = Rect::new(0, 0, 21, 5);
        let mut layout = two_columns();
        layout.split(1, Axis::Rows, 2);
        let divs = layout.dividers(area);
        let vx = divs
            .iter()
            .find(|d| d.axis == Axis::Columns)
            .unwrap()
            .rect
            .x;
        let f = fills(area, &layout, None);
        let horizontal = f.iter().find(|f| f.rect[3] == M.thickness).unwrap();
        let vertical_x = M.pad + vx * M.cell_w + (M.cell_w - M.thickness) / 2;
        assert!(horizontal.rect[0] <= vertical_x + M.thickness);
        assert!(horizontal.rect[0] >= vertical_x);
        assert_eq!(horizontal.rect[0] + horizontal.rect[2], M.window_w);
    }

    #[test]
    fn no_dividers_draw_nothing() {
        let f = divider_fills(Rect::new(0, 0, 10, 3), &[], None, &M, LINE, ACCENT);
        assert!(f.is_empty());
    }

    fn colors() -> TabColors {
        TabColors {
            bar: Rgb {
                r: 20,
                g: 20,
                b: 20,
            },
            inactive_text: LINE,
            active: ACCENT,
            active_text: Rgb { r: 0, g: 0, b: 0 },
        }
    }

    fn titles(v: &[&str]) -> Vec<String> {
        v.iter().map(|s| s.to_string()).collect()
    }

    #[test]
    fn tabs_are_numbered_and_clickable() {
        let (bytes, spans) = tab_bar(&titles(&["zsh", "nvim"]), 1, 40, &colors());
        let t = screen(&bytes, 40, 1);
        assert!(
            row(&t, 0, 40).starts_with(" 1 zsh  "),
            "{:?}",
            row(&t, 0, 40)
        );
        assert!(row(&t, 0, 40).contains(" 2 nvim "));
        assert_eq!(
            spans,
            vec![
                Span {
                    tab: 0,
                    x0: 0,
                    x1: 7
                },
                Span {
                    tab: 1,
                    x0: 8,
                    x1: 16
                }
            ]
        );
        assert_eq!(tab_at(&spans, 3), Some(0));
        assert_eq!(tab_at(&spans, 7), None); // the gap
        assert_eq!(tab_at(&spans, 9), Some(1));
        assert_eq!(tab_at(&spans, 30), None);
        // The active tab has its own background.
        let cell = &t.term.grid()[Point::new(Line(0), Column(10))];
        assert_eq!(
            cell.bg,
            alacritty_terminal::vte::ansi::Color::Spec(colors().active)
        );
    }

    #[test]
    fn long_titles_are_cut_with_an_ellipsis() {
        let long = "a".repeat(80);
        let (bytes, spans) = tab_bar(&titles(&[&long]), 0, 100, &colors());
        let t = screen(&bytes, 100, 1);
        assert!(row(&t, 0, 100).contains('…'));
        assert_eq!(spans[0].x1 - spans[0].x0, 3 + 1 + 24);
    }

    #[test]
    fn many_tabs_shrink_to_fit() {
        let names: Vec<String> = (0..8).map(|i| format!("a long title number {i}")).collect();
        let (_, spans) = tab_bar(&names, 7, 70, &colors());
        assert_eq!(spans.len(), 8);
        assert!(spans.last().unwrap().x1 <= 70);
        // The titles got shorter than they'd like to be.
        assert!(spans[0].x1 - spans[0].x0 <= 8);
    }

    #[test]
    fn the_active_tab_stays_visible() {
        let names: Vec<String> = (0..30).map(|i| format!("t{i}")).collect();
        let (_, spans) = tab_bar(&names, 29, 40, &colors());
        assert!(spans.iter().any(|s| s.tab == 29));
        assert!(spans.iter().all(|s| s.x1 <= 40));
        assert!(spans[0].tab > 0, "the first ones scrolled out");
    }

    #[test]
    fn control_characters_and_wide_text_are_handled() {
        let (bytes, spans) = tab_bar(&titles(&["a\x1b[31mb\u{7}", "日本語"]), 0, 40, &colors());
        let t = screen(&bytes, 40, 1);
        assert!(!row(&t, 0, 40).contains('\x1b'));
        // Wide characters count twice: " 2 " + 6 + " " = 10 cells.
        assert_eq!(spans[1].x1 - spans[1].x0, 10);
    }
}
