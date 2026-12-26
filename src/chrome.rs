//! The lines between split panes (pixel rectangles) and the tab bar (a hidden terminal).

use crate::layout::{Axis, Divider, Rect};
use crate::search::Status;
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

/// The same fills, `dy` pixels lower (higher when negative).
pub fn shifted(fills: &[Fill], dy: i32) -> Vec<Fill> {
    fills
        .iter()
        .map(|f| Fill {
            rect: [f.rect[0], f.rect[1] + dy, f.rect[2], f.rect[3]],
            color: f.color,
        })
        .collect()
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
    let t = m.thickness;
    let off_w = (m.cell_w - t) / 2;
    let off_h = (m.cell_h - t) / 2;
    let px = |x: i32| m.pad + x * m.cell_w;
    let py = |y: i32| m.pad + y * m.cell_h;

    let mut fills: Vec<Fill> = dividers
        .iter()
        .map(|d| {
            let rect = if d.axis == Axis::Columns {
                let (first, after) = (d.rect.y, d.rect.y + d.rect.h);
                let from = if first == area.y && area.y == 0 {
                    0
                } else if on.contains(&(d.rect.x, first - 1)) {
                    py(first - 1) + off_h
                } else {
                    py(first)
                };
                let to = if after == area.y + area.h {
                    m.window_h
                } else if on.contains(&(d.rect.x, after)) {
                    py(after) + off_h + t
                } else {
                    py(after)
                };
                [px(d.rect.x) + off_w, from, t, to - from]
            } else {
                let (first, after) = (d.rect.x, d.rect.x + d.rect.w);
                let from = if first == area.x && area.x == 0 {
                    0
                } else if on.contains(&(first - 1, d.rect.y)) {
                    px(first - 1) + off_w
                } else {
                    px(first)
                };
                let to = if after == area.x + area.w {
                    m.window_w
                } else if on.contains(&(after, d.rect.y)) {
                    px(after) + off_w + t
                } else {
                    px(after)
                };
                [from, py(d.rect.y) + off_h, to - from, t]
            };
            Fill { rect, color: line }
        })
        .collect();
    if let Some(pane) = active {
        fills.extend(outline(area, pane, m, accent));
    }
    fills
}

/// The lines on the sides of one pane, meeting at its corners.
fn outline(area: Rect, pane: Rect, m: &Metrics, color: Rgb) -> Vec<Fill> {
    let t = m.thickness;
    let line_x = |x: i32| m.pad + x * m.cell_w + (m.cell_w - t) / 2;
    let line_y = |y: i32| m.pad + y * m.cell_h + (m.cell_h - t) / 2;
    let left = (pane.x > area.x).then(|| line_x(pane.x - 1));
    let right = (pane.x + pane.w < area.x + area.w).then(|| line_x(pane.x + pane.w));
    let top = (pane.y > area.y).then(|| line_y(pane.y - 1));
    let bottom = (pane.y + pane.h < area.y + area.h).then(|| line_y(pane.y + pane.h));

    let window_left = if area.x == 0 {
        0
    } else {
        m.pad + area.x * m.cell_w
    };
    let window_top = if area.y == 0 {
        0
    } else {
        m.pad + area.y * m.cell_h
    };
    let (x0, x1) = (
        left.unwrap_or(window_left),
        right.map_or(m.window_w, |x| x + t),
    );
    let (y0, y1) = (
        top.unwrap_or(window_top),
        bottom.map_or(m.window_h, |y| y + t),
    );

    let upright = [left, right]
        .into_iter()
        .flatten()
        .map(|x| [x, y0, t, y1 - y0]);
    let flat = [top, bottom]
        .into_iter()
        .flatten()
        .map(|y| [x0, y, x1 - x0, t]);
    upright
        .chain(flat)
        .map(|rect| Fill { rect, color })
        .collect()
}

pub struct TabColors {
    /// The bar itself and inactive tabs.
    pub bar: Rgb,
    pub inactive_text: Rgb,
    pub active: Rgb,
    pub active_text: Rgb,
    /// An inactive tab that wants attention.
    pub alert: Rgb,
}

/// Where one tab sits in the bar (cells; `x1` is one past the end).
#[derive(Debug, PartialEq, Eq, Clone, Copy)]
pub struct Span {
    pub tab: usize,
    pub x0: i32,
    pub x1: i32,
}

const MAX_TITLE: i32 = 24;
const MIN_TITLE: i32 = 3;
const MAX_TAG: i32 = 16;
const TAG_JOIN: &str = " · ";
const TAGGED_TITLE_FLOOR: i32 = 6;
const ALERT_MARK: &str = "! ";

pub(crate) fn cells(s: &str) -> i32 {
    s.chars().map(|c| c.width().unwrap_or(0) as i32).sum()
}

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

/// Output that draws a one-row tab bar `width` cells wide, and where each tab ended up (for mouse
/// clicks).
pub fn tab_bar(
    titles: &[String],
    tags: &[String],
    alerts: &[bool],
    active: usize,
    width: i32,
    colors: &TabColors,
) -> (Vec<u8>, Vec<Span>) {
    let n = titles.len();
    let alerted = |i: usize| i != active && alerts.get(i).copied().unwrap_or(false);
    let overhead = |i: usize| {
        3 + (i + 1).to_string().len() as i32 + 1 + if alerted(i) { cells(ALERT_MARK) } else { 0 }
    };
    let total_overhead: i32 = (0..n).map(overhead).sum();
    let tags: Vec<Option<String>> = (0..n)
        .map(|i| {
            tags.get(i)
                .map(|t| clip(t, MAX_TAG))
                .filter(|t| !t.is_empty())
        })
        .collect();
    let tag_cells: i32 = tags
        .iter()
        .flatten()
        .map(|t| cells(TAG_JOIN) + cells(t))
        .sum();
    let fits = |extra: i32| (width - total_overhead - extra) / n.max(1) as i32;
    let extra = if tag_cells > 0 && fits(tag_cells) >= TAGGED_TITLE_FLOOR {
        tag_cells
    } else {
        0
    };
    let max_title = fits(extra).clamp(MIN_TITLE, MAX_TITLE);
    let labels: Vec<String> = titles
        .iter()
        .enumerate()
        .map(|(i, t)| {
            let tag = tags[i]
                .as_ref()
                .filter(|_| extra > 0)
                .map(|t| format!("{TAG_JOIN}{t}"))
                .unwrap_or_default();
            let mark = if alerted(i) { ALERT_MARK } else { "" };
            format!(" {} {mark}{}{tag} ", i + 1, clip(t, max_title))
        })
        .collect();
    let widths: Vec<i32> = labels.iter().map(|l| cells(l)).collect();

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
        } else if alerted(i) {
            (colors.bar, colors.alert, "\x1b[1m")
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

pub struct SearchColors {
    pub bar: Rgb,
    pub label: Rgb,
    pub text: Rgb,
    pub caret: Rgb,
    pub warning: Rgb,
}

const SEARCH_LABEL: &str = " Find: ";
const REGEX_LABEL: &str = " Regex: ";

fn status_text(status: &Status) -> String {
    match status {
        Status::Empty => String::new(),
        Status::NoMatch => "no match".into(),
        Status::BadPattern => "bad pattern".into(),
        Status::Found {
            index,
            total,
            capped,
        } => format!("{index}/{total}{}", if *capped { "+" } else { "" }),
    }
}

fn tail(text: &str, max: i32) -> String {
    let clean: String = text
        .chars()
        .map(|c| if c.is_control() { ' ' } else { c })
        .collect();
    if cells(&clean) <= max {
        return clean;
    }
    let mut kept: Vec<char> = Vec::new();
    let mut used = 1;
    for c in clean.chars().rev() {
        let w = c.width().unwrap_or(0) as i32;
        if used + w > max {
            break;
        }
        kept.push(c);
        used += w;
    }
    kept.push('…');
    kept.iter().rev().collect()
}

/// Output that draws the one-row search box `width` cells wide: the query with a caret, and how
/// many matches there are on the right.
pub fn search_bar(
    width: i32,
    query: &str,
    status: &Status,
    regex: bool,
    colors: &SearchColors,
) -> Vec<u8> {
    let label = if regex { REGEX_LABEL } else { SEARCH_LABEL };
    let width = width.max(1);
    let status_label = status_text(status);
    let right = if status_label.is_empty() {
        0
    } else {
        cells(&status_label) + 2
    };
    let room = (width - cells(label) - right - 1).max(0);
    let shown = tail(query, room);
    let mut out = String::from("\x1b[?25l\x1b[2J\x1b[0m");
    out += &bg(colors.bar);
    out += &format!("\x1b[1;1H{}", " ".repeat(width as usize));
    out += &format!("\x1b[1;1H{}{label}", fg(colors.label));
    out += &format!("{}{shown}", fg(colors.text));
    out += &format!("{} {}", bg(colors.caret), bg(colors.bar));
    if right > 0 {
        let warn = matches!(status, Status::NoMatch | Status::BadPattern);
        let color = if warn { colors.warning } else { colors.label };
        out += &format!("\x1b[1;{}H{} {status_label} ", width - right + 1, fg(color));
    }
    out.into_bytes()
}

/// Output that draws a short message on one row no wider than `max` cells, and how wide it is.
pub fn notice(text: &str, max: i32, bar: Rgb, ink: Rgb) -> (i32, Vec<u8>) {
    let shown = clip(text, (max - 2).max(1));
    let width = (cells(&shown) + 2).min(max).max(1);
    let out = format!(
        "\x1b[?25l\x1b[2J\x1b[0m{}{}\x1b[1;1H {shown} ",
        bg(bar),
        fg(ink)
    );
    (width, out.into_bytes())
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
    use alacritty_terminal::grid::Dimensions;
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
    const ALERT: Rgb = Rgb {
        r: 230,
        g: 190,
        b: 60,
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

    fn accent(fills: &[Fill]) -> Vec<[i32; 4]> {
        fills
            .iter()
            .filter(|f| f.color == ACCENT)
            .map(|f| f.rect)
            .collect()
    }

    #[test]
    fn the_side_of_the_active_pane_is_the_accent() {
        let area = Rect::new(0, 0, 21, 5);
        let layout = two_columns();
        for id in [0, 1] {
            let f = fills(area, &layout, Some(id));
            assert_eq!(accent(&f), [f[0].rect], "{id}");
        }
        let mut three = two_columns();
        three.split(1, Axis::Columns, 2);
        let area = Rect::new(0, 0, 41, 5);
        let f = fills(area, &three, Some(0));
        let first = three.dividers(area)[0].rect.x;
        let [only] = accent(&f)[..] else {
            panic!("{:?}", accent(&f))
        };
        assert_eq!(only[0], M.pad + first * M.cell_w + 4);
    }

    #[test]
    fn only_the_part_next_to_the_active_pane_is_the_accent() {
        let area = Rect::new(0, 0, 21, 8);
        let mut layout = two_columns();
        layout.split(1, Axis::Rows, 2);
        let [upright, flat] = accent(&fills(area, &layout, Some(1)))[..] else {
            panic!("two sides")
        };
        assert_eq!([upright[1], upright[2]], [0, M.thickness]);
        assert_eq!(upright[1] + upright[3], flat[1] + flat[3]);
        assert!(upright[3] < M.window_h);
        assert_eq!(flat[0], upright[0]);
        assert_eq!(flat[0] + flat[2], M.window_w);
    }

    #[test]
    fn the_accent_lines_meet_at_the_corner_of_the_active_pane() {
        let area = Rect::new(0, 0, 21, 8);
        let mut layout = two_columns();
        layout.split(1, Axis::Rows, 2);
        let [upright, flat] = accent(&fills(area, &layout, Some(2)))[..] else {
            panic!("two sides")
        };
        assert_eq!(upright[1], flat[1]);
        assert_eq!(upright[0], flat[0]);
        assert_eq!(upright[1] + upright[3], M.window_h);
        assert_eq!(flat[0] + flat[2], M.window_w);
    }

    #[test]
    fn every_side_of_every_pane_is_joined_to_the_next() {
        let area = Rect::new(0, 1, 81, 30);
        let mut layout = two_columns();
        layout.split(0, Axis::Rows, 2);
        layout.split(1, Axis::Rows, 3);
        layout.split(3, Axis::Columns, 4);
        layout.split(2, Axis::Columns, 5);
        layout.split(5, Axis::Rows, 6);
        let big = Metrics {
            window_w: 818,
            window_h: 628,
            ..M
        };
        let rects = layout.rects(area);
        let dividers = layout.dividers(area);
        for (id, pane) in rects {
            let lines = accent(&divider_fills(
                area,
                &dividers,
                Some(pane),
                &big,
                LINE,
                ACCENT,
            ));
            let upright = lines.iter().filter(|r| r[2] == M.thickness);
            let flat: Vec<&[i32; 4]> = lines.iter().filter(|r| r[3] == M.thickness).collect();
            assert!(!flat.is_empty() && upright.clone().count() > 0, "{id}");
            for v in upright {
                for h in &flat {
                    let across = h[0] <= v[0] && v[0] + v[2] <= h[0] + h[2];
                    let down = v[1] <= h[1] && h[1] + h[3] <= v[1] + v[3];
                    assert!(across && down, "pane {id}: {v:?} and {h:?}");
                }
            }
        }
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
            alert: ALERT,
        }
    }

    fn titles(v: &[&str]) -> Vec<String> {
        v.iter().map(|s| s.to_string()).collect()
    }

    #[test]
    fn tabs_are_numbered_and_clickable() {
        let (bytes, spans) = tab_bar(&titles(&["zsh", "nvim"]), &[], &[], 1, 40, &colors());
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
        assert_eq!(tab_at(&spans, 7), None);
        assert_eq!(tab_at(&spans, 9), Some(1));
        assert_eq!(tab_at(&spans, 30), None);
        let cell = &t.term.grid()[Point::new(Line(0), Column(10))];
        assert_eq!(
            cell.bg,
            alacritty_terminal::vte::ansi::Color::Spec(colors().active)
        );
    }

    #[test]
    fn long_titles_are_cut_with_an_ellipsis() {
        let long = "a".repeat(80);
        let (bytes, spans) = tab_bar(&titles(&[&long]), &[], &[], 0, 100, &colors());
        let t = screen(&bytes, 100, 1);
        assert!(row(&t, 0, 100).contains('…'));
        assert_eq!(spans[0].x1 - spans[0].x0, 3 + 1 + 24);
    }

    #[test]
    fn many_tabs_shrink_to_fit() {
        let names: Vec<String> = (0..8).map(|i| format!("a long title number {i}")).collect();
        let (_, spans) = tab_bar(&names, &[], &[], 7, 70, &colors());
        assert_eq!(spans.len(), 8);
        assert!(spans.last().unwrap().x1 <= 70);
        assert!(spans[0].x1 - spans[0].x0 <= 8);
    }

    #[test]
    fn the_active_tab_stays_visible() {
        let names: Vec<String> = (0..30).map(|i| format!("t{i}")).collect();
        let (_, spans) = tab_bar(&names, &[], &[], 29, 40, &colors());
        assert!(spans.iter().any(|s| s.tab == 29));
        assert!(spans.iter().all(|s| s.x1 <= 40));
        assert!(spans[0].tab > 0, "the first ones scrolled out");
    }

    #[test]
    fn control_characters_and_wide_text_are_handled() {
        let (bytes, spans) = tab_bar(
            &titles(&["a\x1b[31mb\u{7}", "日本語"]),
            &[],
            &[],
            0,
            40,
            &colors(),
        );
        let t = screen(&bytes, 40, 1);
        assert!(!row(&t, 0, 40).contains('\x1b'));
        assert_eq!(spans[1].x1 - spans[1].x0, 10);
    }

    #[test]
    fn an_alerted_tab_gets_a_mark_and_the_alert_color() {
        let (bytes, spans) = tab_bar(
            &titles(&["zsh", "build"]),
            &[],
            &[false, true],
            0,
            40,
            &colors(),
        );
        let t = screen(&bytes, 40, 1);
        let text = row(&t, 0, 40);
        assert!(text.contains(" 2 ! build "), "{text:?}");
        let at = text.find('!').unwrap();
        let cell = &t.term.grid()[Point::new(Line(0), Column(at))];
        let theme = Theme::from_config(&Config::default().colors);
        let (fg, _) = theme.cell_colors(cell.fg, cell.bg, cell.flags, t.term.colors());
        assert_eq!(fg, ALERT);
        assert_eq!(
            spans[1].x1 - spans[1].x0,
            " 2 ! build ".chars().count() as i32
        );
    }

    #[test]
    fn the_tab_you_are_on_never_shows_an_alert() {
        let (with, a) = tab_bar(
            &titles(&["zsh", "build"]),
            &[],
            &[true, true],
            0,
            40,
            &colors(),
        );
        let (without, b) = tab_bar(
            &titles(&["zsh", "build"]),
            &[],
            &[false, true],
            0,
            40,
            &colors(),
        );
        assert_eq!(with, without);
        assert_eq!(a, b);
    }

    #[test]
    fn missing_alerts_are_fine() {
        let (_, spans) = tab_bar(&titles(&["a", "b", "c"]), &[], &[false], 0, 60, &colors());
        assert_eq!(spans.len(), 3);
    }

    #[test]
    fn alerts_and_branches_together_stay_inside_the_bar() {
        let tags = titles(&["main", "main", "main"]);
        for width in 10..90 {
            let (_, spans) = tab_bar(
                &titles(&["one", "two", "three"]),
                &tags,
                &[false, true, true],
                1,
                width,
                &colors(),
            );
            assert!(spans.iter().all(|s| s.x1 <= width), "{width}");
            assert!(spans.iter().any(|s| s.tab == 1), "{width}");
        }
    }

    #[test]
    fn a_tab_shows_its_branch_after_the_title() {
        let (bytes, spans) = tab_bar(&titles(&["zsh"]), &titles(&["main"]), &[], 0, 40, &colors());
        let t = screen(&bytes, 40, 1);
        assert!(
            row(&t, 0, 40).starts_with(" 1 zsh · main "),
            "{:?}",
            row(&t, 0, 40)
        );
        assert_eq!(
            spans[0].x1 - spans[0].x0,
            " 1 zsh · main ".chars().count() as i32
        );
    }

    #[test]
    fn only_the_tabs_with_a_branch_show_one() {
        let tags = titles(&["", "dev"]);
        let (bytes, spans) = tab_bar(&titles(&["zsh", "nvim"]), &tags, &[], 0, 60, &colors());
        let t = screen(&bytes, 60, 1);
        let text = row(&t, 0, 60);
        assert!(text.starts_with(" 1 zsh  "), "{text:?}");
        assert!(text.contains(" 2 nvim · dev "), "{text:?}");
        assert_eq!(spans[0].x1 - spans[0].x0, 7);
    }

    #[test]
    fn a_long_branch_is_cut_to_sixteen_cells() {
        let tag = "feature/".to_string() + &"x".repeat(40);
        let (bytes, _) = tab_bar(&titles(&["zsh"]), &[tag], &[], 0, 80, &colors());
        let t = screen(&bytes, 80, 1);
        let text = row(&t, 0, 80);
        assert!(text.contains("feature/xxxxxxx…"), "{text:?}");
        assert!(!text.contains("xxxxxxxx…"), "{text:?}");
    }

    #[test]
    fn a_branch_with_control_characters_is_cleaned() {
        let (bytes, _) = tab_bar(
            &titles(&["zsh"]),
            &titles(&["a\x1b[31mb\u{7}"]),
            &[],
            0,
            40,
            &colors(),
        );
        let t = screen(&bytes, 40, 1);
        assert!(!row(&t, 0, 40).contains('\x1b'));
    }

    #[test]
    fn a_blank_branch_shows_nothing() {
        let (bytes, spans) = tab_bar(&titles(&["zsh"]), &titles(&["  "]), &[], 0, 40, &colors());
        let t = screen(&bytes, 40, 1);
        assert!(row(&t, 0, 40).starts_with(" 1 zsh  "));
        assert_eq!(spans[0].x1 - spans[0].x0, 7);
    }

    #[test]
    fn crowded_tabs_drop_their_branches_to_keep_their_titles() {
        let names: Vec<String> = (0..6).map(|i| format!("title{i}")).collect();
        let tags: Vec<String> = (0..6).map(|_| "main".to_string()).collect();
        let (with, a) = tab_bar(&names, &tags, &[], 0, 60, &colors());
        let (without, b) = tab_bar(&names, &[], &[], 0, 60, &colors());
        assert_eq!(with, without);
        assert_eq!(a, b);
    }

    #[test]
    fn missing_tags_are_fine() {
        let (_, spans) = tab_bar(
            &titles(&["a", "b", "c"]),
            &titles(&["x"]),
            &[],
            0,
            60,
            &colors(),
        );
        assert_eq!(spans.len(), 3);
    }

    #[test]
    fn a_branch_never_pushes_a_tab_past_the_edge() {
        let tags = titles(&["main", "main", "main"]);
        for width in 10..80 {
            let (_, spans) = tab_bar(
                &titles(&["one", "two", "three"]),
                &tags,
                &[],
                1,
                width,
                &colors(),
            );
            assert!(spans.iter().all(|s| s.x1 <= width), "{width}");
            assert!(spans.iter().any(|s| s.tab == 1), "{width}");
        }
    }

    fn search_colors() -> SearchColors {
        SearchColors {
            bar: Rgb {
                r: 10,
                g: 10,
                b: 10,
            },
            label: Rgb {
                r: 100,
                g: 100,
                b: 100,
            },
            text: Rgb {
                r: 250,
                g: 250,
                b: 250,
            },
            caret: Rgb {
                r: 250,
                g: 200,
                b: 0,
            },
            warning: Rgb {
                r: 255,
                g: 60,
                b: 60,
            },
        }
    }

    fn bar_row(width: usize, query: &str, status: Status) -> (Terminal, String) {
        let bytes = search_bar(width as i32, query, &status, false, &search_colors());
        let t = screen(&bytes, width, 1);
        let text = row(&t, 0, width);
        (t, text)
    }

    fn found(index: usize, total: usize, capped: bool) -> Status {
        Status::Found {
            index,
            total,
            capped,
        }
    }

    #[test]
    fn the_search_bar_shows_the_label_and_the_query() {
        let (_, text) = bar_row(40, "hello", Status::Empty);
        assert!(text.starts_with(" Find: hello"), "{text:?}");
    }

    #[test]
    fn the_search_bar_has_the_width_it_was_asked_for() {
        let (t, text) = bar_row(33, "x", found(1, 2, false));
        assert_eq!(text.chars().count(), 33);
        assert_eq!(t.term.grid().columns(), 33);
    }

    #[test]
    fn the_match_count_is_on_the_right() {
        let (_, text) = bar_row(40, "x", found(3, 17, false));
        assert!(text.ends_with(" 3/17 "), "{text:?}");
    }

    #[test]
    fn a_capped_count_has_a_plus() {
        let (_, text) = bar_row(40, "x", found(1, 10000, true));
        assert!(text.ends_with(" 1/10000+ "), "{text:?}");
    }

    #[test]
    fn no_match_is_said_in_words_and_in_the_warning_color() {
        let (t, text) = bar_row(40, "zzz", Status::NoMatch);
        assert!(text.ends_with(" no match "), "{text:?}");
        let at = text.find("no match").unwrap();
        let cell = &t.term.grid()[Point::new(Line(0), Column(at))];
        let theme = Theme::from_config(&Config::default().colors);
        let colors = search_colors();
        let (fg, _) = theme.cell_colors(cell.fg, cell.bg, cell.flags, t.term.colors());
        assert_eq!(fg, colors.warning);
    }

    #[test]
    fn the_regex_mode_says_so_in_its_label() {
        let bytes = search_bar(40, "a.c", &Status::Empty, true, &search_colors());
        let t = screen(&bytes, 40, 1);
        assert!(
            row(&t, 0, 40).starts_with(" Regex: a.c"),
            "{:?}",
            row(&t, 0, 40)
        );
    }

    #[test]
    fn a_bad_pattern_is_said_in_words_and_in_the_warning_color() {
        let (t, text) = bar_row(40, "(", Status::BadPattern);
        assert!(text.ends_with(" bad pattern "), "{text:?}");
        let at = text.find("bad pattern").unwrap();
        let cell = &t.term.grid()[Point::new(Line(0), Column(at))];
        let theme = Theme::from_config(&Config::default().colors);
        let (fg, _) = theme.cell_colors(cell.fg, cell.bg, cell.flags, t.term.colors());
        assert_eq!(fg, search_colors().warning);
    }

    #[test]
    fn an_empty_search_shows_no_count() {
        let (_, text) = bar_row(40, "", Status::Empty);
        assert_eq!(text.trim_end(), " Find:");
    }

    #[test]
    fn the_caret_is_the_cell_after_the_query() {
        let (t, _) = bar_row(40, "abc", Status::Empty);
        let theme = Theme::from_config(&Config::default().colors);
        let colors = search_colors();
        let at = cells(SEARCH_LABEL) as usize + 3;
        let cell = &t.term.grid()[Point::new(Line(0), Column(at))];
        let (_, back) = theme.cell_colors(cell.fg, cell.bg, cell.flags, t.term.colors());
        assert_eq!(back, colors.caret);
        let next = &t.term.grid()[Point::new(Line(0), Column(at + 1))];
        let (_, back) = theme.cell_colors(next.fg, next.bg, next.flags, t.term.colors());
        assert_eq!(back, colors.bar);
    }

    #[test]
    fn a_long_query_shows_its_end() {
        let (_, text) = bar_row(24, "abcdefghijklmnopqrstuvwxyz", found(1, 2, false));
        assert!(text.contains("…qrstuvwxyz"), "{text:?}");
        assert!(!text.contains("abc"), "{text:?}");
        assert!(text.ends_with(" 1/2 "), "{text:?}");
    }

    #[test]
    fn a_wide_query_never_overflows_the_bar() {
        let query = "漢字漢字漢字漢字漢字漢字漢字漢字";
        let (_, text) = bar_row(20, query, found(1, 2, false));
        assert_eq!(text.chars().count(), 20);
        assert!(text.ends_with(" 1/2 "), "{text:?}");
    }

    #[test]
    fn a_tiny_bar_still_draws() {
        for width in 1..=12 {
            let bytes = search_bar(width, "query", &found(1, 9, false), false, &search_colors());
            let t = screen(&bytes, width as usize, 1);
            assert_eq!(t.term.grid().columns(), width as usize);
        }
    }

    #[test]
    fn control_characters_in_the_query_cannot_move_the_cursor() {
        let (_, text) = bar_row(40, "a\x1b[2Jb\r\nc", Status::Empty);
        assert!(text.starts_with(" Find: a [2Jb  c"), "{text:?}");
    }

    #[test]
    fn tail_keeps_a_short_text_whole() {
        assert_eq!(tail("abc", 3), "abc");
        assert_eq!(tail("", 0), "");
    }

    #[test]
    fn tail_cuts_from_the_left_and_marks_it() {
        assert_eq!(tail("abcdef", 4), "…def");
        assert_eq!(tail("abcdef", 1), "…");
    }
}
