//! What mittens draws besides the panes themselves: the lines between split
//! panes and the tab bar.
//!
//! Both are made as plain terminal output (box-drawing characters and colored
//! spaces) and shown by hidden terminals, so they're drawn by the same code
//! and in the same font as everything else, and line up with the cell grid.

use crate::layout::{Divider, Rect};
use alacritty_terminal::vte::ansi::Rgb;
use unicode_width::UnicodeWidthChar;

pub(crate) fn fg(c: Rgb) -> String {
    format!("\x1b[38;2;{};{};{}m", c.r, c.g, c.b)
}

pub(crate) fn bg(c: Rgb) -> String {
    format!("\x1b[48;2;{};{};{}m", c.r, c.g, c.b)
}

/// The line character for a cell with lines toward these sides.
fn joint(n: bool, s: bool, e: bool, w: bool) -> char {
    match (n, s, e, w) {
        (true, true, true, true) => '┼',
        (true, true, true, false) => '├',
        (true, true, false, true) => '┤',
        (false, true, true, true) => '┬',
        (true, false, true, true) => '┴',
        (true, false, true, false) => '└',
        (true, false, false, true) => '┘',
        (false, true, true, false) => '┌',
        (false, true, false, true) => '┐',
        // A line that just stops: draw it straight.
        (_, _, false, false) => '│',
        _ => '─',
    }
}

/// Output that draws the dividers into a blank terminal as big as `area`
/// (coordinates are relative to it). Dividers touching the `active` pane get
/// the `accent` color, the others `line`.
pub fn dividers(
    area: Rect,
    dividers: &[Divider],
    active: Option<Rect>,
    line: Rgb,
    accent: Rgb,
) -> Vec<u8> {
    let (w, h) = (area.w.max(0), area.h.max(0));
    let mut on = vec![false; (w * h) as usize];
    let idx = |x: i32, y: i32| ((y - area.y) * w + (x - area.x)) as usize;
    let inside = |x: i32, y: i32| area.contains(x, y);
    for d in dividers {
        for y in d.rect.y..d.rect.y + d.rect.h {
            for x in d.rect.x..d.rect.x + d.rect.w {
                if inside(x, y) {
                    on[idx(x, y)] = true;
                }
            }
        }
    }
    let at = |x: i32, y: i32| inside(x, y) && on[idx(x, y)];
    let mut out = String::from("\x1b[?25l\x1b[2J");
    for y in area.y..area.y + h {
        for x in area.x..area.x + w {
            if !at(x, y) {
                continue;
            }
            let touches = |x: i32, y: i32| active.is_some_and(|r| r.contains(x, y));
            let hot =
                touches(x - 1, y) || touches(x + 1, y) || touches(x, y - 1) || touches(x, y + 1);
            let c = joint(at(x, y - 1), at(x, y + 1), at(x + 1, y), at(x - 1, y));
            out += &format!(
                "\x1b[{};{}H{}{c}",
                y - area.y + 1,
                x - area.x + 1,
                fg(if hot { accent } else { line })
            );
        }
    }
    out.into_bytes()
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

    #[test]
    fn one_vertical_divider() {
        let area = Rect::new(0, 0, 21, 5);
        let mut layout = Layout::new(0);
        layout.split(0, Axis::Columns, 1);
        let rects = layout.rects(area);
        let divs = layout.dividers(area);
        let bytes = dividers(area, &divs, Some(rects[0].1), LINE, ACCENT);
        let t = screen(&bytes, 21, 5);
        let x = divs[0].rect.x as usize;
        for y in 0..5 {
            assert_eq!(ch(&t, x, y), '│');
            assert_eq!(ch(&t, x - 1, y), ' ');
            assert_eq!(ch(&t, x + 1, y), ' ');
        }
        // Next to the active pane: accent color.
        let cell = &t.term.grid()[Point::new(Line(2), Column(x))];
        assert_eq!(cell.fg, alacritty_terminal::vte::ansi::Color::Spec(ACCENT));
    }

    #[test]
    fn dividers_away_from_the_active_pane_are_plain() {
        // Three columns: the middle divider touches the active pane (0)? No: the outer
        // layout is (0 | (1 | 2)), the divider between 1 and 2 doesn't touch pane 0.
        let area = Rect::new(0, 0, 40, 5);
        let mut layout = Layout::new(0);
        layout.split(0, Axis::Columns, 1);
        layout.split(1, Axis::Columns, 2);
        let rects = layout.rects(area);
        let divs = layout.dividers(area);
        let active = rects.iter().find(|(id, _)| *id == 0).unwrap().1;
        let t = screen(&dividers(area, &divs, Some(active), LINE, ACCENT), 40, 5);
        let hot = |d: &Divider| {
            let cell = &t.term.grid()[Point::new(Line(1), Column(d.rect.x as usize))];
            cell.fg == alacritty_terminal::vte::ansi::Color::Spec(ACCENT)
        };
        assert!(
            hot(&divs[0]) ^ hot(&divs[1]),
            "exactly one divider is next to pane 0"
        );
        let first = divs.iter().min_by_key(|d| d.rect.x).unwrap();
        assert!(hot(first));
    }

    #[test]
    fn a_divider_that_ends_at_another_makes_a_t() {
        // (0 | (1 / 2)): a horizontal divider on the right meets the vertical one.
        let area = Rect::new(0, 0, 21, 9);
        let mut layout = Layout::new(0);
        layout.split(0, Axis::Columns, 1);
        layout.split(1, Axis::Rows, 2);
        let divs = layout.dividers(area);
        let t = screen(&dividers(area, &divs, None, LINE, ACCENT), 21, 9);
        let vertical = divs
            .iter()
            .find(|d| d.rect.w == 1 && d.rect.h == 9)
            .unwrap();
        let horizontal = divs.iter().find(|d| d.rect.h == 1).unwrap();
        let (vx, hy) = (vertical.rect.x as usize, horizontal.rect.y);
        assert_eq!(ch(&t, vx, hy), '├');
        assert_eq!(ch(&t, vx, 0), '│');
        assert_eq!(ch(&t, vx + 1, hy), '─');
        assert_eq!(ch(&t, vx + horizontal.rect.w as usize, hy), '─');
    }

    #[test]
    fn four_panes_make_a_cross() {
        // (0 / 1) | (2 / 3) with the horizontal dividers lined up.
        let area = Rect::new(0, 0, 21, 9);
        let mut layout = Layout::new(0);
        layout.split(0, Axis::Columns, 2);
        layout.split(0, Axis::Rows, 1);
        layout.split(2, Axis::Rows, 3);
        let divs = layout.dividers(area);
        let t = screen(&dividers(area, &divs, None, LINE, ACCENT), 21, 9);
        let crosses = (0..9)
            .flat_map(|y| (0..21).map(move |x| (x, y)))
            .filter(|&(x, y)| ch(&t, x, y) == '┼')
            .count();
        assert_eq!(crosses, 1);
    }

    #[test]
    fn no_dividers_draw_nothing() {
        let area = Rect::new(0, 0, 10, 3);
        let t = screen(&dividers(area, &[], None, LINE, ACCENT), 10, 3);
        assert_eq!(row(&t, 1, 10).trim(), "");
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
