//! The margin around a pane takes the color of the cells next to it, so a program that paints its
//! own background (nvim) has no frame of window color.

use crate::chrome::{Fill, Metrics};
use crate::layout::Rect;
use crate::term::Listener;
use crate::theme::Theme;
use alacritty_terminal::grid::Dimensions;
use alacritty_terminal::index::{Column, Line, Point};
use alacritty_terminal::term::Term;
use alacritty_terminal::vte::ansi::Rgb;

pub struct Edges {
    pub left: Vec<Rgb>,
    pub right: Vec<Rgb>,
    pub top: Vec<Rgb>,
    pub bottom: Vec<Rgb>,
    pub cut: i32,
}

pub fn edges(term: &Term<Listener>, theme: &Theme, cut: i32) -> Edges {
    let grid = term.grid();
    let (cols, screen_lines) = (grid.columns(), grid.screen_lines());
    let offset = grid.display_offset() as i32;
    let cut = if offset > 0 { cut } else { 0 };
    let rows = screen_lines + usize::from(cut > 0);
    let colors = term.colors();
    let at = |row: usize, col: usize| {
        let cell = &grid[Point::new(Line(row as i32 - offset), Column(col))];
        theme.cell_colors(cell.fg, cell.bg, cell.flags, colors).1
    };
    let last_col = cols.saturating_sub(1);
    let last_row = rows.saturating_sub(1);
    let line = |r: usize| (0..cols).map(|c| at(r, c)).collect::<Vec<_>>();
    let tall = rows > 1;
    Edges {
        left: (0..rows).map(|r| at(r, 0)).collect(),
        right: (0..rows).map(|r| at(r, last_col)).collect(),
        top: beyond(line(0), tall.then(|| line(1))),
        bottom: beyond(line(last_row), tall.then(|| line(last_row - 1))),
        cut,
    }
}

/// What the margin above or below the line `edge` shows. A color that also fills the next line
/// inward, like a sidebar, goes on to the window edge; the rest takes the most common color of
/// `edge`, so the blocks of a status line or a tab line are not stretched.
fn beyond(edge: Vec<Rgb>, inner: Option<Vec<Rgb>>) -> Vec<Rgb> {
    let Some(inner) = inner else {
        return edge;
    };
    let Some(main) = most_common(&edge) else {
        return edge;
    };
    edge.iter()
        .zip(inner)
        .map(|(&out, inward)| if out == inward { out } else { main })
        .collect()
}

fn most_common(colors: &[Rgb]) -> Option<Rgb> {
    let mut counts: Vec<(Rgb, usize)> = Vec::new();
    for (from, to, color) in runs(colors) {
        let n = (to - from) as usize;
        match counts.iter_mut().find(|(c, _)| *c == color) {
            Some((_, total)) => *total += n,
            None => counts.push((color, n)),
        }
    }
    counts.into_iter().max_by_key(|&(_, n)| n).map(|(c, _)| c)
}

/// The pixels a pane is responsible for: its cells, the window padding where it touches the window,
/// and half of the gap where it touches another pane.
pub fn bounds(r: Rect, area: Rect, m: &Metrics) -> [i32; 4] {
    let px = |x: i32| m.pad + x * m.cell_w;
    let py = |y: i32| m.pad + y * m.cell_h;
    let left = if r.x <= area.x {
        0
    } else {
        px(r.x) - (m.cell_w - m.cell_w / 2)
    };
    let top = if r.y > area.y {
        py(r.y) - (m.cell_h - m.cell_h / 2)
    } else if area.y == 0 {
        0
    } else {
        py(area.y)
    };
    let right = if r.x + r.w >= area.x + area.w {
        m.window_w
    } else {
        px(r.x + r.w) + m.cell_w / 2
    };
    let bottom = if r.y + r.h >= area.y + area.h {
        m.window_h
    } else {
        py(r.y + r.h) + m.cell_h / 2
    };
    [left, top, (right - left).max(0), (bottom - top).max(0)]
}

/// Rectangles that paint the margin of `bounds` around the cells starting at `origin`, leaving out
/// whatever is already `base`.
pub fn strips(
    bounds: [i32; 4],
    origin: (i32, i32),
    cell: (i32, i32),
    edges: &Edges,
    base: Rgb,
) -> Vec<Fill> {
    let cut = edges.cut;
    let (cols, shown) = (edges.top.len() as i32, edges.left.len() as i32);
    let rows = shown - i32::from(cut > 0);
    if cols == 0 || rows <= 0 {
        return Vec::new();
    }
    let [bx, by, bw, bh] = bounds;
    let (ox, oy) = origin;
    let (cw, ch) = cell;
    let (gx, gy) = (ox + cols * cw, oy + rows * ch);
    let (bx1, by1) = (bx + bw, by + bh);
    let mut out = Vec::new();
    let mut put = |x: i32, y: i32, w: i32, h: i32, color: Rgb| {
        if w > 0 && h > 0 && color != base {
            out.push(Fill {
                rect: [x, y, w, h],
                color,
            });
        }
    };
    let span = |from: i32, to: i32| {
        let top = (oy + from * ch - cut).max(oy);
        (top, (oy + to * ch - cut).min(gy) - top)
    };
    for (from, to, color) in runs(&edges.left) {
        let (y, h) = span(from, to);
        put(bx, y, ox - bx, h, color);
    }
    for (from, to, color) in runs(&edges.right) {
        let (y, h) = span(from, to);
        put(gx, y, bx1 - gx, h, color);
    }
    for (from, to, color) in runs(&edges.top) {
        put(ox + from * cw, by, (to - from) * cw, oy - by, color);
    }
    for (from, to, color) in runs(&edges.bottom) {
        put(ox + from * cw, gy, (to - from) * cw, by1 - gy, color);
    }
    let last = cols as usize - 1;
    put(bx, by, ox - bx, oy - by, edges.top[0]);
    put(gx, by, bx1 - gx, oy - by, edges.top[last]);
    put(bx, gy, ox - bx, by1 - gy, edges.bottom[0]);
    put(gx, gy, bx1 - gx, by1 - gy, edges.bottom[last]);
    out
}

fn runs(colors: &[Rgb]) -> Vec<(i32, i32, Rgb)> {
    let mut out: Vec<(i32, i32, Rgb)> = Vec::new();
    for (i, &color) in colors.iter().enumerate() {
        match out.last_mut() {
            Some(run) if run.2 == color => run.1 = i as i32 + 1,
            _ => out.push((i as i32, i as i32 + 1, color)),
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::config::Config;
    use crate::term::{GridSize, Terminal};

    const BASE: Rgb = Rgb { r: 0, g: 0, b: 0 };
    const A: Rgb = Rgb {
        r: 30,
        g: 30,
        b: 46,
    };
    const B: Rgb = Rgb {
        r: 90,
        g: 20,
        b: 20,
    };

    fn edges_of(cols: usize, rows: usize, bytes: &str) -> Edges {
        let cfg = Config::default();
        let theme = Theme::from_config(&cfg.colors);
        let mut t = Terminal::new(&cfg, GridSize { cols, rows });
        t.feed(bytes.as_bytes(), &theme, (8, 16));
        edges(&t.term, &theme, 0)
    }

    fn uniform(cols: usize, rows: usize, color: Rgb) -> Edges {
        Edges {
            left: vec![color; rows],
            right: vec![color; rows],
            top: vec![color; cols],
            bottom: vec![color; cols],
            cut: 0,
        }
    }

    fn area(fills: &[Fill]) -> i32 {
        fills.iter().map(|f| f.rect[2] * f.rect[3]).sum()
    }

    #[test]
    fn a_painted_grid_fills_the_whole_margin() {
        let e = uniform(4, 3, A);
        let fills = strips([0, 0, 100, 80], (6, 6), (10, 16), &e, BASE);
        assert_eq!(area(&fills), 100 * 80 - 40 * 48);
        assert!(fills.iter().all(|f| f.color == A));
    }

    #[test]
    fn a_margin_that_is_already_the_base_color_costs_nothing() {
        let e = uniform(4, 3, BASE);
        assert!(strips([0, 0, 100, 80], (6, 6), (10, 16), &e, BASE).is_empty());
    }

    #[test]
    fn strips_follow_the_color_of_each_row_and_column() {
        let mut e = uniform(4, 3, A);
        e.left[1] = B;
        e.bottom[3] = B;
        let fills = strips([0, 0, 100, 80], (6, 6), (10, 16), &e, A);
        let left: Vec<_> = fills
            .iter()
            .filter(|f| f.rect[0] == 0 && f.color == B)
            .collect();
        assert_eq!(left.len(), 1);
        assert_eq!(left[0].rect, [0, 22, 6, 16]);
        let bottom: Vec<_> = fills
            .iter()
            .filter(|f| f.rect[1] == 54 && f.color == B)
            .map(|f| f.rect)
            .collect();
        assert_eq!(bottom, [[36, 54, 10, 26], [46, 54, 54, 26]]);
    }

    fn painted(cols: usize, rows: usize, lines: &[&[(Rgb, usize)]]) -> Edges {
        let mut bytes = String::new();
        for (row, blocks) in lines.iter().enumerate() {
            bytes += &format!("\x1b[{};1H", row + 1);
            for &(c, n) in *blocks {
                bytes += &format!("\x1b[48;2;{};{};{}m{}", c.r, c.g, c.b, " ".repeat(n));
            }
        }
        edges_of(cols, rows, &bytes)
    }

    const C: Rgb = Rgb {
        r: 20,
        g: 22,
        b: 30,
    };

    #[test]
    fn the_blocks_of_a_status_line_are_not_stretched_downward() {
        let text: &[(Rgb, usize)] = &[(A, 12)];
        let status: &[(Rgb, usize)] = &[(B, 3), (C, 6), (B, 3)];
        let e = painted(12, 3, &[text, text, status]);
        assert_eq!(e.bottom, vec![C; 12]);
        assert_eq!([e.left[2], e.right[2]], [B, B]);
        assert_eq!(e.top, vec![A; 12]);
        let fills = strips([0, 0, 200, 90], (4, 4), (10, 20), &e, BASE);
        let below: Vec<_> = fills.iter().filter(|f| f.rect[1] == 64).collect();
        assert!(!below.is_empty());
        assert!(below.iter().all(|f| f.color == C), "{below:?}");
    }

    #[test]
    fn the_blocks_of_a_tab_line_are_not_stretched_upward() {
        let tabs: &[(Rgb, usize)] = &[(B, 4), (C, 8)];
        let text: &[(Rgb, usize)] = &[(A, 12)];
        let e = painted(12, 3, &[tabs, text, text]);
        assert_eq!(e.top, vec![C; 12]);
    }

    #[test]
    fn a_column_that_runs_down_the_screen_goes_on_to_the_window_edge() {
        let row: &[(Rgb, usize)] = &[(B, 3), (A, 9)];
        let status: &[(Rgb, usize)] = &[(B, 3), (C, 9)];
        let e = painted(12, 3, &[row, row, status]);
        assert_eq!(e.top, [[B; 3].as_slice(), &[A; 9]].concat());
        assert_eq!(e.bottom, [[B; 3].as_slice(), &[C; 9]].concat());
    }

    #[test]
    fn a_single_line_keeps_its_colors() {
        let e = painted(6, 1, &[&[(B, 2), (A, 4)]]);
        assert_eq!(e.top, e.bottom);
        assert_eq!(e.bottom, [[B; 2].as_slice(), &[A; 4]].concat());
    }

    #[test]
    fn rows_of_the_same_color_become_one_rectangle() {
        let e = uniform(2, 5, A);
        let fills = strips([0, 0, 60, 120], (10, 10), (10, 20), &e, BASE);
        let left: Vec<_> = fills
            .iter()
            .filter(|f| f.rect[0] == 0 && f.rect[1] == 10)
            .collect();
        assert_eq!(left.len(), 1);
        assert_eq!(left[0].rect, [0, 10, 10, 100]);
    }

    #[test]
    fn margin_rows_move_with_a_view_between_two_lines() {
        let mut e = uniform(4, 4, A);
        e.left = vec![B, A, A, B];
        e.cut = 10;
        let fills = strips([0, 0, 100, 80], (6, 6), (10, 16), &e, A);
        let left: Vec<_> = fills
            .iter()
            .filter(|f| f.rect[0] == 0)
            .map(|f| f.rect)
            .collect();
        assert_eq!(left, [[0, 6, 6, 6], [0, 44, 6, 10]]);
    }

    #[test]
    fn a_margin_without_room_draws_nothing() {
        let e = uniform(4, 3, A);
        let (ox, oy) = (6, 6);
        assert!(strips([ox, oy, 40, 48], (ox, oy), (10, 16), &e, BASE).is_empty());
        let none = Edges {
            left: vec![],
            right: vec![],
            top: vec![],
            bottom: vec![],
            cut: 0,
        };
        assert!(strips([0, 0, 50, 50], (0, 0), (10, 16), &none, BASE).is_empty());
    }

    #[test]
    fn the_edges_are_read_from_the_screen() {
        let e = edges_of(
            4,
            3,
            "\x1b[48;2;30;30;46m\x1b[2J\x1b[2;1H\x1b[48;2;90;20;20m ",
        );
        assert_eq!(e.top, vec![A; 4]);
        assert_eq!(e.left, vec![A, B, A]);
        assert_eq!(e.right, vec![A; 3]);
        assert_eq!(e.bottom, vec![A; 4]);
    }

    fn metrics() -> Metrics {
        Metrics {
            pad: 6,
            cell_w: 10,
            cell_h: 20,
            window_w: 200,
            window_h: 150,
            thickness: 1,
        }
    }

    #[test]
    fn a_lone_pane_owns_the_whole_window() {
        let area = Rect::new(0, 0, 19, 7);
        assert_eq!(bounds(area, area, &metrics()), [0, 0, 200, 150]);
    }

    #[test]
    fn neighbors_meet_in_the_middle_of_the_gap() {
        let area = Rect::new(0, 0, 19, 7);
        let left = bounds(Rect::new(0, 0, 9, 7), area, &metrics());
        let right = bounds(Rect::new(10, 0, 9, 7), area, &metrics());
        assert_eq!(left[0] + left[2], right[0]);
        assert_eq!(left[0] + left[2], 6 + 9 * 10 + 5);
        assert_eq!(right[0] + right[2], 200);
    }

    #[test]
    fn stacked_panes_meet_in_the_middle_of_their_gap() {
        let area = Rect::new(0, 0, 19, 7);
        let top = bounds(Rect::new(0, 0, 19, 3), area, &metrics());
        let bottom = bounds(Rect::new(0, 4, 19, 3), area, &metrics());
        assert_eq!(top[1] + top[3], bottom[1]);
        assert_eq!(bottom[1] + bottom[3], 150);
    }

    #[test]
    fn panes_start_below_the_tab_bar() {
        let area = Rect::new(0, 1, 19, 6);
        let b = bounds(area, area, &metrics());
        assert_eq!(b[1], 6 + 20);
        assert_eq!(b[1] + b[3], 150);
    }
}
