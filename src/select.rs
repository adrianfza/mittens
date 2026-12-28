//! Selecting text with the mouse, and finding links in the text.

use crate::term::Listener;
use alacritty_terminal::grid::Dimensions;
use alacritty_terminal::index::{Column, Line, Point, Side};
use alacritty_terminal::selection::{Selection, SelectionType};
use alacritty_terminal::term::Term;
use alacritty_terminal::term::cell::Flags;

/// Where a pointer is, compared with the pane.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Edge {
    Inside,
    Above,
    Below,
}

/// The cell under a pointer.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Hit {
    /// In the grid, counting scrollback (what the selection uses).
    pub point: Point,
    /// Which half of the cell the pointer is on.
    pub side: Side,
    /// On the screen, from 0.
    pub col: usize,
    pub row: usize,
    pub edge: Edge,
}

/// The cell at (`x`, `y`) pixels from the pane's corner, in a view shifted up by `cut` pixels.
pub fn locate(
    term: &Term<Listener>,
    x: i32,
    y: i32,
    (cell_w, cell_h): (i32, i32),
    cut: i32,
) -> Hit {
    let (cell_w, cell_h) = (cell_w.max(1), cell_h.max(1));
    let cols = term.columns() as i32;
    let rows = term.screen_lines() as i32;
    let edge = if y < 0 {
        Edge::Above
    } else if y >= rows * cell_h {
        Edge::Below
    } else {
        Edge::Inside
    };
    let col = x.div_euclid(cell_w).clamp(0, cols - 1);
    let offset = term.grid().display_offset() as i32;
    let cut = if offset > 0 {
        cut.clamp(0, cell_h - 1)
    } else {
        0
    };
    let row = (y + cut)
        .div_euclid(cell_h)
        .clamp(0, rows - 1 + i32::from(cut > 0));
    let side = if x < 0 {
        Side::Left
    } else if x >= cols * cell_w {
        Side::Right
    } else if x.rem_euclid(cell_w) * 2 < cell_w {
        Side::Left
    } else {
        Side::Right
    };
    Hit {
        point: Point::new(Line(row - offset), Column(col as usize)),
        side,
        col: col as usize,
        row: row.min(rows - 1) as usize,
        edge,
    }
}

/// Start selecting at `hit`: `Simple` is a drag, `Semantic` a word (double-click), `Lines` whole
/// lines (triple-click), `Block` a rectangle.
pub fn start(term: &mut Term<Listener>, kind: SelectionType, hit: &Hit) {
    term.selection = Some(Selection::new(kind, hit.point, hit.side));
}

/// The pointer moved while selecting.
pub fn extend(term: &mut Term<Listener>, hit: &Hit) {
    if let Some(selection) = term.selection.as_mut() {
        selection.update(hit.point, hit.side);
    }
}

/// Is there a selection that covers something?
pub fn has_text(term: &Term<Listener>) -> bool {
    term.selection.as_ref().is_some_and(|s| !s.is_empty())
}

/// The selected text.
pub fn text(term: &Term<Listener>) -> Option<String> {
    if !has_text(term) {
        return None;
    }
    term.selection_to_string().filter(|s| !s.is_empty())
}

/// Remove the selection.
pub fn clear(term: &mut Term<Listener>) -> bool {
    term.selection.take().is_some()
}

/// Select everything on the screen and in the scrollback.
pub fn select_all(term: &mut Term<Listener>) {
    let top = Point::new(term.topmost_line(), Column(0));
    let bottom = Point::new(term.bottommost_line(), Column(term.columns() - 1));
    let mut selection = Selection::new(SelectionType::Simple, top, Side::Left);
    selection.update(bottom, Side::Right);
    term.selection = Some(selection);
}

/// A web address found in the terminal text.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Link {
    pub url: String,
    /// First and last cell of it (it may continue over wrapped lines).
    pub start: Point,
    pub end: Point,
}

const SCHEMES: [&str; 3] = ["https://", "http://", "ftp://"];

const MAX_ROWS: i32 = 40;

fn wraps<T>(term: &Term<T>, line: Line) -> bool {
    let last = Column(term.columns() - 1);
    term.grid()[line][last].flags.contains(Flags::WRAPLINE)
}

/// The first row of the line of text that `line` is part of.
pub(crate) fn first_row<T>(term: &Term<T>, line: Line) -> Line {
    let mut top = line;
    while top > term.topmost_line() && line.0 - top.0 < MAX_ROWS && wraps(term, top - 1) {
        top -= 1;
    }
    top
}

/// A whole line of text from `top`, wrapped rows joined, with the cell of every character, and
/// its last row.
pub(crate) fn logical_line<T>(term: &Term<T>, top: Line) -> (Vec<char>, Vec<Point>, Line) {
    let mut bottom = top;
    while bottom < term.bottommost_line() && bottom.0 - top.0 < 2 * MAX_ROWS && wraps(term, bottom)
    {
        bottom += 1;
    }
    let mut chars = Vec::new();
    let mut points = Vec::new();
    let mut line = top;
    while line <= bottom {
        for col in 0..term.columns() {
            let cell = &term.grid()[line][Column(col)];
            if cell
                .flags
                .intersects(Flags::WIDE_CHAR_SPACER | Flags::LEADING_WIDE_CHAR_SPACER)
            {
                continue;
            }
            chars.push(if cell.c == '\0' { ' ' } else { cell.c });
            points.push(Point::new(line, Column(col)));
        }
        line += 1;
    }
    (chars, points, bottom)
}

/// The link under `point`, if there is one.
pub fn link_at(term: &Term<Listener>, point: Point) -> Option<Link> {
    if point.line < term.topmost_line() || point.line > term.bottommost_line() {
        return None;
    }
    let (chars, points, _) = logical_line(term, first_row(term, point.line));
    let at = points.partition_point(|&p| p <= point).checked_sub(1)?;
    let (start, end) = find_url(&chars, at)?;
    Some(Link {
        url: chars[start..end].iter().collect(),
        start: points[start],
        end: points[end - 1],
    })
}

/// The screen rows that show the text from `start` to `end`, as `(row, first column, last
/// column)`. Rows out of view are left out; a view shifted up by `cut` pixels shows one row more.
pub fn screen_spans<T>(
    term: &Term<T>,
    start: Point,
    end: Point,
    cut: i32,
) -> Vec<(usize, usize, usize)> {
    let grid = term.grid();
    let last = term.columns() - 1;
    let offset = grid.display_offset() as i32;
    (start.line.0..=end.line.0)
        .filter_map(|line| {
            let row = usize::try_from(line + offset).ok()?;
            if row >= term.screen_lines() + usize::from(cut > 0 && offset > 0) {
                return None;
            }
            let from = if line == start.line.0 {
                start.column.0
            } else {
                0
            };
            let to = if line != end.line.0 {
                last
            } else if grid[end].flags.contains(Flags::WIDE_CHAR) {
                (end.column.0 + 1).min(last)
            } else {
                end.column.0
            };
            Some((row, from, to))
        })
        .collect()
}

fn is_url_char(c: char) -> bool {
    !(c.is_whitespace()
        || c.is_control()
        || matches!(c, '<' | '>' | '"' | '`' | '|' | '\\' | '^' | '{')
        || ('\u{2500}'..='\u{257f}').contains(&c))
}

/// The address in `text` that covers position `at`, as a half-open range.
pub fn find_url(text: &[char], at: usize) -> Option<(usize, usize)> {
    find_urls(text)
        .into_iter()
        .find(|&(start, end)| (start..end).contains(&at))
}

/// Every web address in `text`, in order, as half-open ranges.
pub fn find_urls(text: &[char]) -> Vec<(usize, usize)> {
    let lower = |c: char| c.to_ascii_lowercase();
    let mut found = Vec::new();
    let mut i = 0;
    while i < text.len() {
        let word_start = i == 0 || !text[i - 1].is_alphanumeric();
        let scheme = word_start
            .then(|| {
                SCHEMES.iter().find(|s| {
                    text.len() >= i + s.len()
                        && s.chars().zip(&text[i..]).all(|(a, &b)| a == lower(b))
                })
            })
            .flatten();
        let Some(scheme) = scheme else {
            i += 1;
            continue;
        };
        let body = i + scheme.len();
        let mut end = body;
        while end < text.len() && is_url_char(text[end]) {
            end += 1;
        }
        while end > body {
            let c = text[end - 1];
            let opens = |open: char| text[i..end].iter().filter(|&&x| x == open).count();
            let closes = |close: char| text[i..end].iter().filter(|&&x| x == close).count();
            let trim = match c {
                '.' | ',' | ';' | ':' | '!' | '?' | '\'' | '*' => true,
                ')' => closes(')') > opens('('),
                ']' => closes(']') > opens('['),
                _ => false,
            };
            if !trim {
                break;
            }
            end -= 1;
        }
        if end > body {
            found.push((i, end));
        }
        i = end.max(i + 1);
    }
    found
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::config::{ColorSettings, Config};
    use crate::term::{GridSize, Terminal};
    use crate::theme::Theme;

    const CW: i32 = 10;
    const CH: i32 = 20;

    fn terminal(cols: usize, rows: usize, content: &str) -> Terminal {
        let mut t = Terminal::new(&Config::default(), GridSize { cols, rows });
        let theme = Theme::from_config(&ColorSettings::default());
        t.feed(content.as_bytes(), &theme, (CW as u16, CH as u16));
        t
    }

    fn hit(t: &Terminal, col: i32, row: i32) -> Hit {
        locate(&t.term, col * CW + 2, row * CH + CH / 2, (CW, CH), 0)
    }

    fn drag(t: &mut Terminal, col: i32, row: i32) {
        let h = locate(&t.term, col * CW + CW - 2, row * CH + CH / 2, (CW, CH), 0);
        extend(&mut t.term, &h);
    }

    fn chars(s: &str) -> Vec<char> {
        s.chars().collect()
    }

    fn url_in(s: &str, needle: &str) -> Option<String> {
        let text = chars(s);
        let at = s.find(needle)?;
        let (a, b) = find_url(&text, at)?;
        Some(text[a..b].iter().collect())
    }

    #[test]
    fn locate_cells_and_sides() {
        let t = terminal(20, 5, "");
        let h = locate(&t.term, 34, 45, (CW, CH), 0);
        assert_eq!((h.col, h.row), (3, 2));
        assert_eq!(h.side, Side::Left);
        assert_eq!(h.point, Point::new(Line(2), Column(3)));
        assert_eq!(h.edge, Edge::Inside);
        assert_eq!(locate(&t.term, 36, 45, (CW, CH), 0).side, Side::Right);
    }

    #[test]
    fn locate_outside_the_pane() {
        let t = terminal(20, 5, "");
        let h = locate(&t.term, -30, -5, (CW, CH), 0);
        assert_eq!(
            (h.col, h.row, h.side, h.edge),
            (0, 0, Side::Left, Edge::Above)
        );
        let h = locate(&t.term, 999, 500, (CW, CH), 0);
        assert_eq!(
            (h.col, h.row, h.side, h.edge),
            (19, 4, Side::Right, Edge::Below)
        );
        assert_eq!(locate(&t.term, 5, 99, (CW, CH), 0).edge, Edge::Inside);
    }

    #[test]
    fn locate_counts_scrollback() {
        let mut t = terminal(20, 5, "");
        let theme = Theme::from_config(&ColorSettings::default());
        for i in 0..30 {
            t.feed(format!("line {i}\r\n").as_bytes(), &theme, (8, 16));
        }
        t.scroll(10);
        let h = locate(&t.term, 5, 5, (CW, CH), 0);
        assert_eq!(h.row, 0);
        assert_eq!(h.point.line, Line(-10));
    }

    #[test]
    fn drag_selects_text() {
        let mut t = terminal(30, 5, "hello world\r\nsecond line");
        let a = hit(&t, 6, 0);
        start(&mut t.term, SelectionType::Simple, &a);
        drag(&mut t, 10, 0);
        assert_eq!(text(&t.term).as_deref(), Some("world"));
        drag(&mut t, 5, 1);
        assert_eq!(text(&t.term).as_deref(), Some("world\nsecond"));
        let a = locate(&t.term, 5 * CW + CW - 2, CH + 5, (CW, CH), 0);
        start(&mut t.term, SelectionType::Simple, &a);
        let b = locate(&t.term, 6 * CW + 2, 5, (CW, CH), 0);
        extend(&mut t.term, &b);
        assert_eq!(text(&t.term).as_deref(), Some("world\nsecond"));
    }

    #[test]
    fn halves_of_cells_decide_the_edges() {
        let mut t = terminal(30, 2, "abcdef");
        let a = locate(&t.term, CW + 8, 5, (CW, CH), 0);
        start(&mut t.term, SelectionType::Simple, &a);
        let b = locate(&t.term, 4 * CW + 1, 5, (CW, CH), 0);
        extend(&mut t.term, &b);
        assert_eq!(text(&t.term).as_deref(), Some("cd"));
    }

    #[test]
    fn a_click_without_a_drag_selects_nothing() {
        let mut t = terminal(30, 2, "abcdef");
        let a = hit(&t, 2, 0);
        start(&mut t.term, SelectionType::Simple, &a);
        assert!(!has_text(&t.term));
        assert_eq!(text(&t.term), None);
        assert!(clear(&mut t.term));
        assert!(!clear(&mut t.term));
    }

    #[test]
    fn double_click_selects_a_word() {
        let mut t = terminal(40, 2, "cd /home/adrian/my-project now");
        let a = hit(&t, 12, 0);
        start(&mut t.term, SelectionType::Semantic, &a);
        assert_eq!(text(&t.term).as_deref(), Some("/home/adrian/my-project"));
        let a = hit(&t, 1, 0);
        start(&mut t.term, SelectionType::Semantic, &a);
        assert_eq!(text(&t.term).as_deref(), Some("cd"));
    }

    #[test]
    fn triple_click_selects_the_line() {
        let mut t = terminal(40, 3, "first line here\r\nsecond line\r\n");
        let a = hit(&t, 3, 1);
        start(&mut t.term, SelectionType::Lines, &a);
        assert_eq!(text(&t.term).as_deref(), Some("second line\n"));
        drag(&mut t, 3, 0);
        assert_eq!(
            text(&t.term).as_deref(),
            Some("first line here\nsecond line\n")
        );
    }

    #[test]
    fn block_selection_is_a_rectangle() {
        let mut t = terminal(20, 4, "abcdef\r\nghijkl\r\nmnopqr");
        let a = hit(&t, 1, 0);
        start(&mut t.term, SelectionType::Block, &a);
        drag(&mut t, 3, 2);
        assert_eq!(text(&t.term).as_deref(), Some("bcd\nhij\nnop"));
    }

    #[test]
    fn wide_characters_are_selected_whole() {
        let mut t = terminal(20, 2, "a\u{4f60}\u{597d}b");
        let a = hit(&t, 1, 0);
        start(&mut t.term, SelectionType::Simple, &a);
        drag(&mut t, 4, 0);
        assert_eq!(text(&t.term).as_deref(), Some("\u{4f60}\u{597d}"));
    }

    #[test]
    fn trailing_blanks_are_not_copied() {
        let mut t = terminal(30, 3, "one\r\ntwo");
        let a = hit(&t, 0, 0);
        start(&mut t.term, SelectionType::Simple, &a);
        drag(&mut t, 25, 1);
        assert_eq!(text(&t.term).as_deref(), Some("one\ntwo"));
    }

    #[test]
    fn the_selection_follows_the_text_when_it_scrolls() {
        let mut t = terminal(20, 3, "alpha\r\nbeta\r\ngamma");
        let a = hit(&t, 0, 0);
        start(&mut t.term, SelectionType::Simple, &a);
        drag(&mut t, 4, 0);
        assert_eq!(text(&t.term).as_deref(), Some("alpha"));
        let theme = Theme::from_config(&ColorSettings::default());
        t.feed(b"\r\ndelta", &theme, (8, 16));
        assert_eq!(text(&t.term).as_deref(), Some("alpha"));
    }

    #[test]
    fn select_all_takes_the_scrollback_too() {
        let mut t = terminal(20, 3, "");
        let theme = Theme::from_config(&ColorSettings::default());
        for i in 0..6 {
            t.feed(format!("row{i}\r\n").as_bytes(), &theme, (8, 16));
        }
        select_all(&mut t.term);
        let all = text(&t.term).unwrap();
        assert!(all.starts_with("row0\nrow1\n"), "{all:?}");
        assert!(all.contains("row5"));
    }

    #[test]
    fn finds_addresses() {
        assert_eq!(
            url_in("see https://example.com/a/b?x=1#top for more", "example").as_deref(),
            Some("https://example.com/a/b?x=1#top")
        );
        assert_eq!(
            url_in("HTTP://EXAMPLE.COM/x", "EXAMPLE").as_deref(),
            Some("HTTP://EXAMPLE.COM/x")
        );
        assert_eq!(
            url_in("ftp://host/file.zip", "host").as_deref(),
            Some("ftp://host/file.zip")
        );
        assert_eq!(url_in("open file:///C:/Users/me/a.exe now", "Users"), None);
        assert_eq!(url_in("no links here", "links"), None);
        assert_eq!(url_in("http://", "http"), None);
        let s = "a https://one.com b https://two.com c";
        assert_eq!(url_in(s, "one").as_deref(), Some("https://one.com"));
        assert_eq!(url_in(s, "two").as_deref(), Some("https://two.com"));
        assert_eq!(url_in(s, " b "), None);
    }

    #[test]
    fn punctuation_around_addresses() {
        let u = |s: &str| url_in(s, "example");
        assert_eq!(
            u("(see https://example.com/x).").as_deref(),
            Some("https://example.com/x")
        );
        assert_eq!(
            u("https://example.com/x, then").as_deref(),
            Some("https://example.com/x")
        );
        assert_eq!(
            u("\"https://example.com/x\"").as_deref(),
            Some("https://example.com/x")
        );
        assert_eq!(
            u("<https://example.com/x>").as_deref(),
            Some("https://example.com/x")
        );
        assert_eq!(
            u("https://example.com/x?").as_deref(),
            Some("https://example.com/x")
        );
        assert_eq!(
            u("https://example.com/wiki/Rust_(language)").as_deref(),
            Some("https://example.com/wiki/Rust_(language)")
        );
        assert_eq!(
            u("(https://example.com/wiki/Rust_(language))").as_deref(),
            Some("https://example.com/wiki/Rust_(language)")
        );
        assert_eq!(u("xhttps://example.com"), None);
        assert_eq!(
            u("\u{2502} https://example.com/x \u{2502}").as_deref(),
            Some("https://example.com/x")
        );
        assert_eq!(
            u("https://example.com/x\u{2502}").as_deref(),
            Some("https://example.com/x")
        );
    }

    #[test]
    fn link_under_a_cell() {
        let t = terminal(50, 3, "docs at https://example.com/docs ok\r\nnext");
        let at = |col: usize| Point::new(Line(0), Column(col));
        let link = link_at(&t.term, at(15)).unwrap();
        assert_eq!(link.url, "https://example.com/docs");
        assert_eq!(link.start, at(8));
        assert_eq!(link.end, at(31));
        assert!(link_at(&t.term, at(2)).is_none());
        assert!(link_at(&t.term, at(33)).is_none());
        assert!(link_at(&t.term, Point::new(Line(1), Column(1))).is_none());
    }

    #[test]
    fn link_over_wrapped_lines() {
        let t = terminal(20, 5, "go https://example.com/a/very/long/path/here now");
        let url = "https://example.com/a/very/long/path/here";
        for (line, col) in [(0, 5), (1, 5), (2, 1)] {
            let link = link_at(&t.term, Point::new(Line(line), Column(col)));
            assert_eq!(link.map(|l| l.url).as_deref(), Some(url), "row {line}");
        }
        assert!(link_at(&t.term, Point::new(Line(2), Column(6))).is_none());
        let link = link_at(&t.term, Point::new(Line(1), Column(5))).unwrap();
        assert_eq!(link.start, Point::new(Line(0), Column(3)));
        assert_eq!(link.end.line, Line(2));
    }

    #[test]
    fn the_cells_of_a_link_on_screen() {
        let mut t = terminal(10, 3, "ab https://x.io/abcdefgh\r\nnext\r\nlast");
        let link = link_at(&t.term, Point::new(Line(-1), Column(5))).unwrap();
        assert_eq!(screen_spans(&t.term, link.start, link.end, 0), [(0, 0, 3)]);
        t.scroll(2);
        assert_eq!(
            screen_spans(&t.term, link.start, link.end, 0),
            [(0, 3, 9), (1, 0, 9), (2, 0, 3)]
        );
    }

    #[test]
    fn a_view_between_two_lines_has_one_row_more() {
        let mut t = terminal(10, 3, "one\r\ntwo\r\nthree\r\nfour\r\nfive");
        t.scroll_pixels(10, CH);
        assert_eq!(t.cut(CH), CH - 10);
        let cut = t.cut(CH);
        let top = locate(&t.term, 2, 2, (CW, CH), cut);
        assert_eq!((top.point.line, top.row), (Line(-1), 0));
        let next = locate(&t.term, 2, 12, (CW, CH), cut);
        assert_eq!((next.point.line, next.row), (Line(0), 1));
        let under = locate(&t.term, 2, 3 * CH - 2, (CW, CH), cut);
        assert_eq!((under.point.line, under.row), (Line(2), 2));
        assert_eq!(under.edge, Edge::Inside);
        let five = Point::new(Line(2), Column(0));
        assert_eq!(screen_spans(&t.term, five, five, 0), []);
        assert_eq!(screen_spans(&t.term, five, five, cut), [(3, 0, 0)]);
    }

    #[test]
    fn a_wide_character_at_the_end_of_a_link_is_covered_whole() {
        let t = terminal(30, 2, "http://x.io/\u{65e5}");
        let link = link_at(&t.term, Point::new(Line(0), Column(1))).unwrap();
        assert_eq!(screen_spans(&t.term, link.start, link.end, 0), [(0, 0, 13)]);
    }

    #[test]
    fn link_after_a_wide_character() {
        let t = terminal(40, 2, "\u{4f60}\u{597d} https://example.com ok");
        let link = link_at(&t.term, Point::new(Line(0), Column(8))).unwrap();
        assert_eq!(link.url, "https://example.com");
        assert_eq!(link.start, Point::new(Line(0), Column(5)));
    }
}
