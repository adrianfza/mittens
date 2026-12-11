//! Selecting text with the mouse, and finding links in the text.
//!
//! The window only converts pixels to cells (see [`locate`]); everything else
//! happens on the terminal grid here, so it can be tested without a window.
//! The selection itself is `alacritty_terminal`'s: it knows about wide
//! characters, wrapped lines, scrollback and moves along when the screen scrolls.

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
    /// Above the first row: dragging here scrolls up.
    Above,
    /// Below the last row: dragging here scrolls down.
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

/// The cell at (`x`, `y`) pixels from the pane's top-left corner. Pixels
/// outside the pane count as the nearest cell, so a drag that leaves the
/// pane keeps selecting up to its edge.
pub fn locate(term: &Term<Listener>, x: i32, y: i32, cell_w: i32, cell_h: i32) -> Hit {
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
    let row = y.div_euclid(cell_h).clamp(0, rows - 1);
    let side = if x < 0 {
        Side::Left
    } else if x >= cols * cell_w {
        Side::Right
    } else if x.rem_euclid(cell_w) * 2 < cell_w {
        Side::Left
    } else {
        Side::Right
    };
    let offset = term.grid().display_offset() as i32;
    Hit {
        point: Point::new(Line(row - offset), Column(col as usize)),
        side,
        col: col as usize,
        row: row as usize,
        edge,
    }
}

/// Start selecting at `hit`: `Simple` is a drag, `Semantic` a word
/// (double-click), `Lines` whole lines (triple-click), `Block` a rectangle.
pub fn start(term: &mut Term<Listener>, kind: SelectionType, hit: &Hit) {
    term.selection = Some(Selection::new(kind, hit.point, hit.side));
}

/// The pointer moved while selecting.
pub fn extend(term: &mut Term<Listener>, hit: &Hit) {
    if let Some(selection) = term.selection.as_mut() {
        selection.update(hit.point, hit.side);
    }
}

/// Is there a selection that covers something? (A click without a drag
/// starts an empty one.)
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

/// Remove the selection. Returns whether there was one.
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

// ---------------------------------------------------------------------------
// Links

/// A web address found in the terminal text.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Link {
    pub url: String,
    /// First and last cell of it (it may continue over wrapped lines).
    pub start: Point,
    pub end: Point,
}

/// Only addresses that open in a browser: `file://` could start a program.
const SCHEMES: [&str; 3] = ["https://", "http://", "ftp://"];

/// The link under `point`, if there is one. Looks across lines that wrapped
/// because they were too long for the window.
pub fn link_at(term: &Term<Listener>, point: Point) -> Option<Link> {
    const MAX_ROWS: i32 = 40;
    let wraps = |line: Line| {
        let last = Column(term.columns() - 1);
        term.grid()[line][last].flags.contains(Flags::WRAPLINE)
    };
    if point.line < term.topmost_line() || point.line > term.bottommost_line() {
        return None;
    }
    let mut top = point.line;
    while top > term.topmost_line() && point.line.0 - top.0 < MAX_ROWS && wraps(top - 1) {
        top -= 1;
    }
    let mut bottom = point.line;
    while bottom < term.bottommost_line() && bottom.0 - point.line.0 < MAX_ROWS && wraps(bottom) {
        bottom += 1;
    }

    let mut chars = Vec::new();
    let mut points = Vec::new();
    let mut at = None;
    let mut line = top;
    while line <= bottom {
        for col in 0..term.columns() {
            let cell = &term.grid()[line][Column(col)];
            if cell
                .flags
                .intersects(Flags::WIDE_CHAR_SPACER | Flags::LEADING_WIDE_CHAR_SPACER)
            {
                // The pointer on the second half of a wide character means the character.
                if line == point.line && col == point.column.0 && !chars.is_empty() {
                    at = Some(chars.len() - 1);
                }
                continue;
            }
            if line == point.line && col == point.column.0 {
                at = Some(chars.len());
            }
            chars.push(if cell.c == '\0' { ' ' } else { cell.c });
            points.push(Point::new(line, Column(col)));
        }
        line += 1;
    }
    let (start, end) = find_url(&chars, at?)?;
    Some(Link {
        url: chars[start..end].iter().collect(),
        start: points[start],
        end: points[end - 1],
    })
}

fn is_url_char(c: char) -> bool {
    !(c.is_whitespace()
        || c.is_control()
        || matches!(c, '<' | '>' | '"' | '`' | '|' | '\\' | '^' | '{')
        || ('\u{2500}'..='\u{257f}').contains(&c)) // box drawing: borders around the text
}

/// The address in `text` that covers position `at`, as a half-open range.
pub fn find_url(text: &[char], at: usize) -> Option<(usize, usize)> {
    let lower = |c: char| c.to_ascii_lowercase();
    let mut i = 0;
    while i < text.len() {
        // A scheme starts a word: not in the middle of "xhttp://".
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
        // Punctuation that ends a sentence, or a bracket that closes
        // something outside the address, isn't part of it.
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
        if end > body && (i..end).contains(&at) {
            return Some((i, end));
        }
        i = end.max(i + 1);
    }
    None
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

    /// The pointer on the left half of cell (`col`, `row`): where a selection starts
    /// so that it includes that cell.
    fn hit(t: &Terminal, col: i32, row: i32) -> Hit {
        locate(&t.term, col * CW + 2, row * CH + CH / 2, CW, CH)
    }

    /// Move the pointer to the right half of cell (`col`, `row`) while selecting,
    /// which includes that cell.
    fn drag(t: &mut Terminal, col: i32, row: i32) {
        let h = locate(&t.term, col * CW + CW - 2, row * CH + CH / 2, CW, CH);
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
        let h = locate(&t.term, 34, 45, CW, CH);
        assert_eq!((h.col, h.row), (3, 2));
        assert_eq!(h.side, Side::Left); // 4 of 10 pixels in
        assert_eq!(h.point, Point::new(Line(2), Column(3)));
        assert_eq!(h.edge, Edge::Inside);
        assert_eq!(locate(&t.term, 36, 45, CW, CH).side, Side::Right);
    }

    #[test]
    fn locate_outside_the_pane() {
        let t = terminal(20, 5, "");
        let h = locate(&t.term, -30, -5, CW, CH);
        assert_eq!(
            (h.col, h.row, h.side, h.edge),
            (0, 0, Side::Left, Edge::Above)
        );
        let h = locate(&t.term, 999, 500, CW, CH);
        assert_eq!(
            (h.col, h.row, h.side, h.edge),
            (19, 4, Side::Right, Edge::Below)
        );
        // Between the last row and the bottom edge of the cells is still inside.
        assert_eq!(locate(&t.term, 5, 99, CW, CH).edge, Edge::Inside);
    }

    #[test]
    fn locate_counts_scrollback() {
        let mut t = terminal(20, 5, "");
        let theme = Theme::from_config(&ColorSettings::default());
        for i in 0..30 {
            t.feed(format!("line {i}\r\n").as_bytes(), &theme, (8, 16));
        }
        t.scroll(10);
        let h = locate(&t.term, 5, 5, CW, CH);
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
        // Dragging on to the next line.
        drag(&mut t, 5, 1);
        assert_eq!(text(&t.term).as_deref(), Some("world\nsecond"));
        // Backwards works too: from the right half of 'd' to the left half of 'w'.
        let a = locate(&t.term, 5 * CW + CW - 2, CH + 5, CW, CH);
        start(&mut t.term, SelectionType::Simple, &a);
        let b = locate(&t.term, 6 * CW + 2, 5, CW, CH);
        extend(&mut t.term, &b);
        assert_eq!(text(&t.term).as_deref(), Some("world\nsecond"));
    }

    #[test]
    fn halves_of_cells_decide_the_edges() {
        let mut t = terminal(30, 2, "abcdef");
        // From the right half of 'b' to the left half of 'e': c and d only.
        let a = locate(&t.term, CW + 8, 5, CW, CH);
        start(&mut t.term, SelectionType::Simple, &a);
        let b = locate(&t.term, 4 * CW + 1, 5, CW, CH);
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
        // A plain word.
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
        // Dragging on selects more lines.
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
        // "alpha" is in the scrollback now, and still selected.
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

    // ---- links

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
        // Not file: links, which could start a program.
        assert_eq!(url_in("open file:///C:/Users/me/a.exe now", "Users"), None);
        assert_eq!(url_in("no links here", "links"), None);
        assert_eq!(url_in("http://", "http"), None);
        // Only the address under the pointer.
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
        // Brackets that belong to the address stay.
        assert_eq!(
            u("https://example.com/wiki/Rust_(language)").as_deref(),
            Some("https://example.com/wiki/Rust_(language)")
        );
        assert_eq!(
            u("(https://example.com/wiki/Rust_(language))").as_deref(),
            Some("https://example.com/wiki/Rust_(language)")
        );
        // Not in the middle of a word.
        assert_eq!(u("xhttps://example.com"), None);
        // Table borders stop it.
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
        // 20 columns: the address is cut into three rows by the window.
        let t = terminal(20, 5, "go https://example.com/a/very/long/path/here now");
        let url = "https://example.com/a/very/long/path/here";
        for (line, col) in [(0, 5), (1, 5), (2, 1)] {
            let link = link_at(&t.term, Point::new(Line(line), Column(col)));
            assert_eq!(link.map(|l| l.url).as_deref(), Some(url), "row {line}");
        }
        // The text after it on the last row is not part of it.
        assert!(link_at(&t.term, Point::new(Line(2), Column(6))).is_none());
        let link = link_at(&t.term, Point::new(Line(1), Column(5))).unwrap();
        assert_eq!(link.start, Point::new(Line(0), Column(3)));
        assert_eq!(link.end.line, Line(2));
    }

    #[test]
    fn link_after_a_wide_character() {
        let t = terminal(40, 2, "\u{4f60}\u{597d} https://example.com ok");
        // Each wide character takes two cells, so the link starts at column 5.
        let link = link_at(&t.term, Point::new(Line(0), Column(8))).unwrap();
        assert_eq!(link.url, "https://example.com");
        assert_eq!(link.start, Point::new(Line(0), Column(5)));
    }
}
