//! Scrolling back by pixels.

use alacritty_terminal::grid::{Dimensions, Indexed};
use alacritty_terminal::index::{Column, Line, Point};
use alacritty_terminal::term::Term;
use alacritty_terminal::term::cell::Cell;

const NOTCH: i32 = 120;
const LINES_PER_NOTCH: i32 = 3;

/// Turns wheel movement into lines or pixels and keeps the rest; touchpads send tiny movements.
#[derive(Debug, Default)]
pub struct Wheel {
    line_rest: i32,
    pixel_rest: i32,
}

impl Wheel {
    /// Whole lines to scroll, three per notch. Positive is towards older output.
    pub fn lines(&mut self, delta: i16) -> i32 {
        self.line_rest += i32::from(delta);
        let per_line = NOTCH / LINES_PER_NOTCH;
        let lines = self.line_rest / per_line;
        self.line_rest -= lines * per_line;
        lines
    }

    /// Pixels to scroll, three lines of `cell_h` per notch.
    pub fn pixels(&mut self, delta: i16, cell_h: i32) -> i32 {
        self.pixel_rest += i32::from(delta) * LINES_PER_NOTCH * cell_h.max(1);
        let pixels = self.pixel_rest / NOTCH;
        self.pixel_rest -= pixels * NOTCH;
        pixels
    }
}

/// The view `(lines, cut)` after moving `pixels` towards older output: `lines` back, up by `cut`.
pub fn moved(lines: usize, cut: i32, pixels: i32, history: usize, cell_h: i32) -> (usize, i32) {
    let h = i64::from(cell_h.max(1));
    let top = history as i64 * h;
    let position = (lines as i64 * h - i64::from(cut) + i64::from(pixels)).clamp(0, top);
    let lines = (position + h - 1) / h;
    (lines as usize, (lines * h - position) as i32)
}

/// The cells of the line under a view that is shifted up by `cut` pixels; none when it is not.
pub fn line_below<T>(term: &Term<T>, cut: i32) -> impl Iterator<Item = Indexed<&Cell>> {
    let grid = term.grid();
    let offset = grid.display_offset();
    let line = Line(grid.screen_lines() as i32 - offset as i32);
    let columns = if cut > 0 && offset > 0 {
        grid.columns()
    } else {
        0
    };
    (0..columns).map(move |column| {
        let point = Point::new(line, Column(column));
        Indexed {
            point,
            cell: &grid[point],
        }
    })
}

/// The part of `[x, y, w, h]` between `top` and `bottom`, and how much its upper side lost.
pub fn clip_rows(rect: [f32; 4], top: f32, bottom: f32) -> Option<([f32; 4], f32)> {
    let [x, y, w, h] = rect;
    let from = y.max(top);
    let height = (y + h).min(bottom) - from;
    (height > 0.0).then_some(([x, from, w, height], from - y))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::config::Config;
    use crate::term::{GridSize, Terminal};
    use crate::theme::Theme;

    #[test]
    fn a_notch_is_three_lines() {
        let mut wheel = Wheel::default();
        assert_eq!(wheel.lines(120), 3);
        assert_eq!(wheel.lines(-120), -3);
        assert_eq!(wheel.pixels(120, 20), 60);
        assert_eq!(wheel.pixels(-120, 20), -60);
    }

    #[test]
    fn small_touchpad_movements_add_up() {
        let mut wheel = Wheel::default();
        let lines: i32 = (0..12).map(|_| wheel.lines(10)).sum();
        assert_eq!(lines, 3);
        let pixels: Vec<i32> = (0..12).map(|_| wheel.pixels(10, 17)).collect();
        assert_eq!(pixels.iter().sum::<i32>(), 51);
        assert!(pixels.iter().all(|&p| (4..=5).contains(&p)), "{pixels:?}");
        let back: i32 = (0..12).map(|_| wheel.pixels(-10, 17)).sum();
        assert_eq!(back, -51);
    }

    #[test]
    fn a_view_moves_between_lines() {
        assert_eq!(moved(0, 0, 5, 100, 20), (1, 15));
        assert_eq!(moved(1, 15, 15, 100, 20), (1, 0));
        assert_eq!(moved(1, 0, 1, 100, 20), (2, 19));
        assert_eq!(moved(2, 19, -1, 100, 20), (1, 0));
        assert_eq!(moved(1, 15, -5, 100, 20), (0, 0));
    }

    #[test]
    fn a_view_stops_at_both_ends() {
        assert_eq!(moved(0, 0, -30, 100, 20), (0, 0));
        assert_eq!(moved(99, 10, 500, 100, 20), (100, 0));
        assert_eq!(moved(0, 0, 500, 0, 20), (0, 0));
        let huge = usize::from(u16::MAX);
        assert_eq!(moved(huge, 0, i32::MAX, huge, 200), (huge, 0));
    }

    fn scrolled_terminal() -> Terminal {
        let cfg = Config::default();
        let theme = Theme::from_config(&cfg.colors);
        let mut t = Terminal::new(&cfg, GridSize { cols: 6, rows: 3 });
        for n in 0..10 {
            t.feed(format!("\r\nline{n}").as_bytes(), &theme, (8, 16));
        }
        t
    }

    fn text<'a>(cells: impl Iterator<Item = Indexed<&'a Cell>>) -> String {
        cells.map(|c| c.cell.c).collect()
    }

    #[test]
    fn the_line_under_the_view_is_the_next_one() {
        let mut t = scrolled_terminal();
        assert_eq!(text(line_below(&t.term, 5)), "");
        t.scroll_pixels(30, 20);
        assert_eq!(t.term.grid().display_offset(), 2);
        assert_eq!(t.cut(20), 10);
        assert_eq!(text(line_below(&t.term, t.cut(20))), "line8 ");
        assert_eq!(text(line_below(&t.term, 0)), "");
    }

    #[test]
    fn a_rectangle_is_cut_to_the_rows_of_its_pane() {
        assert_eq!(
            clip_rows([1.0, -5.0, 8.0, 20.0], 0.0, 100.0),
            Some(([1.0, 0.0, 8.0, 15.0], 5.0))
        );
        assert_eq!(
            clip_rows([1.0, 90.0, 8.0, 20.0], 0.0, 100.0),
            Some(([1.0, 90.0, 8.0, 10.0], 0.0))
        );
        assert_eq!(clip_rows([1.0, 100.0, 8.0, 20.0], 0.0, 100.0), None);
        assert_eq!(clip_rows([1.0, -20.0, 8.0, 20.0], 0.0, 100.0), None);
    }
}
