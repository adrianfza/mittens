//! Searching the text of a pane, scrollback included.

use crate::theme::{Theme, mix};
use alacritty_terminal::event::EventListener;
use alacritty_terminal::grid::{Dimensions, Scroll};
use alacritty_terminal::index::{Column, Direction, Line, Point};
use alacritty_terminal::term::Term;
use alacritty_terminal::term::search::{Match, RegexIter, RegexSearch};
use alacritty_terminal::vte::ansi::Rgb;

/// More matches than this are not kept (the count then reads "10000+").
pub const MAX_MATCHES: usize = 10_000;
/// The longest query, in characters.
pub const MAX_QUERY: usize = 200;

const TINT: f32 = 0.45;

/// How a cell is marked.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Mark {
    Match,
    Current,
}

/// What the search bar says about the result.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Status {
    Empty,
    NoMatch,
    BadPattern,
    Found {
        index: usize,
        total: usize,
        capped: bool,
    },
}

/// A search in one pane: the text typed so far and every place it was found.
#[derive(Debug, Default)]
pub struct Search {
    query: String,
    matches: Vec<Match>,
    current: Option<usize>,
    stamp: Option<u64>,
    regex: bool,
    invalid: bool,
}

fn escape(text: &str) -> String {
    let mut out = String::with_capacity(text.len() + 4);
    for c in text.chars() {
        if "\\.+*?()|[]{}^$#&-~".contains(c) {
            out.push('\\');
        }
        out.push(c);
    }
    out
}

fn collect<T>(term: &Term<T>, regex: &mut RegexSearch, cap: usize) -> Vec<Match> {
    let start = Point::new(term.topmost_line(), Column(0));
    let end = Point::new(term.bottommost_line(), term.last_column());
    RegexIter::new(start, end, Direction::Right, term, regex)
        .take(cap)
        .collect()
}

fn viewport_bottom<T>(term: &Term<T>) -> Point {
    let offset = term.grid().display_offset() as i32;
    let last = term.screen_lines() as i32 - 1;
    Point::new(Line(last - offset), term.last_column())
}

/// Scroll the pane so `line` can be seen, with it in the middle if it has to move. The first row
/// counts as hidden: the search box is drawn over it.
pub fn reveal<T: EventListener>(term: &mut Term<T>, line: Line) {
    let rows = term.screen_lines() as i32;
    let offset = term.grid().display_offset() as i32;
    if (1..rows).contains(&(line.0 + offset)) {
        return;
    }
    let history = (term.total_lines() - term.screen_lines()) as i32;
    let wanted = (rows / 2 - line.0).clamp(0, history);
    term.scroll_display(Scroll::Delta(wanted - offset));
}

impl Search {
    pub fn new() -> Search {
        Search::default()
    }

    pub fn query(&self) -> &str {
        &self.query
    }

    /// Whether the text is a regular expression (otherwise it is looked for as typed).
    pub fn is_regex(&self) -> bool {
        self.regex
    }

    /// Switch between plain text and a regular expression. Always a change: the matches differ.
    pub fn toggle_regex(&mut self) -> bool {
        self.regex = !self.regex;
        true
    }

    /// Add a typed character. False if it was not taken (a control character, or the query is
    /// full).
    pub fn push(&mut self, c: char) -> bool {
        if c.is_control() || self.query.chars().count() >= MAX_QUERY {
            return false;
        }
        self.query.push(c);
        true
    }

    /// Add pasted text: its first line, without control characters.
    pub fn insert(&mut self, text: &str) -> bool {
        let line = text.lines().next().unwrap_or("");
        let mut changed = false;
        for c in line.chars() {
            changed |= self.push(c);
        }
        changed
    }

    pub fn pop(&mut self) -> bool {
        self.query.pop().is_some()
    }

    /// Remove the last word and the spaces before it.
    pub fn delete_word(&mut self) -> bool {
        let before = self.query.len();
        let kept = self
            .query
            .trim_end()
            .trim_end_matches(|c: char| !c.is_whitespace());
        self.query.truncate(kept.len());
        self.query.len() != before
    }

    pub fn clear(&mut self) -> bool {
        let changed = !self.query.is_empty();
        self.query.clear();
        changed
    }

    /// Is what was found out of date because the text changed since `stamp`?
    pub fn is_stale(&self, stamp: u64) -> bool {
        self.stamp != Some(stamp)
    }

    /// Search the whole grid again. The current match stays at the nearest place to where it was,
    /// or is the last one before the bottom of the screen at first.
    pub fn refresh<T>(&mut self, term: &Term<T>, stamp: u64) {
        self.refresh_capped(term, stamp, MAX_MATCHES);
    }

    fn refresh_capped<T>(&mut self, term: &Term<T>, stamp: u64, cap: usize) {
        let anchor = self
            .current_match()
            .map(|m| *m.start())
            .unwrap_or_else(|| viewport_bottom(term));
        self.stamp = Some(stamp);
        self.matches.clear();
        self.current = None;
        self.invalid = false;
        if self.query.is_empty() {
            return;
        }
        let pattern = if self.regex {
            self.query.clone()
        } else {
            escape(&self.query)
        };
        let Ok(mut regex) = RegexSearch::new(&pattern) else {
            self.invalid = true;
            return;
        };
        self.matches = collect(term, &mut regex, cap);
        if self.matches.is_empty() {
            return;
        }
        let after = self.matches.partition_point(|m| *m.start() <= anchor);
        self.current = Some(after.saturating_sub(1));
    }

    pub fn current_match(&self) -> Option<&Match> {
        self.current.and_then(|i| self.matches.get(i))
    }

    /// Go to the match before the current one, and the last one after the first. Gives the place
    /// to show.
    pub fn older(&mut self) -> Option<Point> {
        let n = self.matches.len();
        let i = self.current?;
        self.current = Some((i + n - 1) % n);
        self.current_match().map(|m| *m.start())
    }

    /// Go to the match after the current one, and the first one after the last.
    pub fn newer(&mut self) -> Option<Point> {
        let n = self.matches.len();
        let i = self.current?;
        self.current = Some((i + 1) % n);
        self.current_match().map(|m| *m.start())
    }

    pub fn status(&self) -> Status {
        if self.query.is_empty() {
            return Status::Empty;
        }
        if self.invalid {
            return Status::BadPattern;
        }
        match self.current {
            None => Status::NoMatch,
            Some(i) => Status::Found {
                index: i + 1,
                total: self.matches.len(),
                capped: self.matches.len() >= MAX_MATCHES,
            },
        }
    }

    /// How the cell at grid position `point` is marked.
    pub fn mark_at(&self, point: Point) -> Option<Mark> {
        let i = self.matches.partition_point(|m| *m.end() < point);
        let found = self.matches.get(i)?;
        if *found.start() > point {
            return None;
        }
        Some(if self.current == Some(i) {
            Mark::Current
        } else {
            Mark::Match
        })
    }
}

/// The colors of a marked cell, from the ones it would have had.
pub fn mark_colors(theme: &Theme, mark: Mark, fg: Rgb, bg: Rgb) -> (Rgb, Rgb) {
    match mark {
        Mark::Match => (fg, mix(bg, theme.accent, TINT)),
        Mark::Current => (theme.bg, theme.accent),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::config::{ColorSettings, Config};
    use crate::term::{GridSize, Terminal};

    fn pane(cols: usize, rows: usize) -> (Terminal, Theme) {
        let t = Terminal::new(&Config::default(), GridSize { cols, rows });
        (t, Theme::from_config(&ColorSettings::default()))
    }

    fn filled(text: &str, cols: usize, rows: usize) -> Terminal {
        let (mut t, theme) = pane(cols, rows);
        t.feed(text.as_bytes(), &theme, (8, 16));
        t
    }

    fn found(query: &str, t: &Terminal) -> Search {
        let mut s = Search::new();
        s.insert(query);
        s.refresh(&t.term, t.serial());
        s
    }

    fn at(line: i32, col: usize) -> Point {
        Point::new(Line(line), Column(col))
    }

    fn starts(s: &Search) -> Vec<Point> {
        s.matches.iter().map(|m| *m.start()).collect()
    }

    fn regex_found(query: &str, t: &Terminal) -> Search {
        let mut s = Search::new();
        s.toggle_regex();
        s.insert(query);
        s.refresh(&t.term, t.serial());
        s
    }

    #[test]
    fn a_plain_search_takes_dots_literally_and_a_regex_does_not() {
        let t = filled("abc a.c\r\n", 20, 5);
        assert_eq!(starts(&found("a.c", &t)), vec![at(0, 4)]);
        assert_eq!(starts(&regex_found("a.c", &t)), vec![at(0, 0), at(0, 4)]);
    }

    #[test]
    fn a_regex_can_use_classes_and_repeats() {
        let t = filled("v1 v22 vx v333\r\n", 30, 5);
        assert_eq!(
            starts(&regex_found("v[0-9]+", &t)),
            vec![at(0, 0), at(0, 3), at(0, 10)]
        );
    }

    #[test]
    fn a_regex_anchors_the_start_of_a_line_only_with_the_m_flag() {
        let t = filled("ab\r\nxab\r\nab\r\n", 20, 6);
        assert_eq!(
            starts(&regex_found("(?m)^ab", &t)),
            vec![at(0, 0), at(2, 0)]
        );
        assert_eq!(starts(&regex_found("^ab", &t)), vec![at(0, 0)]);
    }

    #[test]
    fn a_pattern_that_does_not_parse_is_called_bad_and_finds_nothing() {
        let t = filled("(a\r\n", 20, 5);
        let s = regex_found("(", &t);
        assert_eq!(s.status(), Status::BadPattern);
        assert!(s.current_match().is_none());
        assert_eq!(
            found("(", &t).status(),
            Status::Found {
                index: 1,
                total: 1,
                capped: false
            }
        );
    }

    #[test]
    fn a_bad_pattern_goes_away_when_the_text_is_fixed() {
        let t = filled("(a)\r\n", 20, 5);
        let mut s = regex_found("(", &t);
        assert_eq!(s.status(), Status::BadPattern);
        s.push('a');
        s.push(')');
        s.refresh(&t.term, t.serial());
        assert_eq!(
            s.status(),
            Status::Found {
                index: 1,
                total: 1,
                capped: false
            }
        );
    }

    #[test]
    fn switching_the_mode_back_makes_the_text_literal_again() {
        let t = filled("abc\r\n", 20, 5);
        let mut s = regex_found("a.c", &t);
        assert_eq!(
            s.status(),
            Status::Found {
                index: 1,
                total: 1,
                capped: false
            }
        );
        assert!(s.toggle_regex());
        s.refresh(&t.term, t.serial());
        assert_eq!(s.status(), Status::NoMatch);
        assert!(!s.is_regex());
    }

    #[test]
    fn a_pattern_that_can_match_nothing_does_not_flood_the_matches() {
        let t = filled("aaa b\r\n", 20, 5);
        let s = regex_found("x*", &t);
        assert!(s.matches.len() <= 20, "{}", s.matches.len());
        let s = regex_found("^", &t);
        assert!(s.matches.len() <= 20, "{}", s.matches.len());
    }

    #[test]
    fn a_huge_repeat_is_refused_instead_of_eating_memory() {
        let t = filled("hello\r\n", 20, 5);
        let started = std::time::Instant::now();
        let s = regex_found(r"(\w{500}){500}", &t);
        assert!(started.elapsed() < std::time::Duration::from_secs(2));
        assert!(matches!(s.status(), Status::BadPattern | Status::NoMatch));
    }

    #[test]
    fn an_empty_query_finds_nothing() {
        let t = filled("hello\r\n", 20, 5);
        let s = found("", &t);
        assert_eq!(s.status(), Status::Empty);
        assert!(s.current_match().is_none());
        assert_eq!(s.mark_at(at(0, 0)), None);
    }

    #[test]
    fn a_word_is_found_where_it_is() {
        let t = filled("one two\r\nthree two\r\n", 20, 5);
        let s = found("two", &t);
        assert_eq!(starts(&s), vec![at(0, 4), at(1, 6)]);
        assert_eq!(*s.matches[0].end(), at(0, 6));
    }

    #[test]
    fn text_that_is_not_there_is_no_match() {
        let t = filled("one two\r\n", 20, 5);
        let s = found("zebra", &t);
        assert_eq!(s.status(), Status::NoMatch);
        assert!(s.current_match().is_none());
        assert_eq!(s.mark_at(at(0, 0)), None);
    }

    #[test]
    fn lower_case_ignores_the_case_of_the_text() {
        let t = filled("Foo foo FOO\r\n", 20, 5);
        assert_eq!(found("foo", &t).matches.len(), 3);
    }

    #[test]
    fn a_capital_in_the_query_makes_the_case_count() {
        let t = filled("Foo foo FOO\r\n", 20, 5);
        let s = found("Foo", &t);
        assert_eq!(starts(&s), vec![at(0, 0)]);
        assert_eq!(found("FOO", &t).matches.len(), 1);
    }

    #[test]
    fn regex_characters_are_plain_text() {
        let t = filled("axb a.b (x) [y] a\\b *+?\r\n", 30, 5);
        assert_eq!(starts(&found("a.b", &t)), vec![at(0, 4)]);
        assert_eq!(starts(&found("(x)", &t)), vec![at(0, 8)]);
        assert_eq!(starts(&found("[y]", &t)), vec![at(0, 12)]);
        assert_eq!(starts(&found("a\\b", &t)), vec![at(0, 16)]);
        assert_eq!(starts(&found("*+?", &t)), vec![at(0, 20)]);
    }

    #[test]
    fn every_punctuation_character_can_be_searched() {
        let text = "\\.+*?()|[]{}^$#&-~/<>=!@%,;:'\"`_ ";
        let t = filled(&format!("{text}\r\n"), 40, 5);
        for c in text.chars().filter(|c| *c != ' ') {
            let s = found(&c.to_string(), &t);
            assert_eq!(s.matches.len(), 1, "{c:?}");
        }
    }

    #[test]
    fn spaces_in_the_query_match_spaces() {
        let t = filled("a b\r\nab\r\n", 20, 5);
        assert_eq!(starts(&found("a b", &t)), vec![at(0, 0)]);
    }

    #[test]
    fn scrollback_is_searched_too() {
        let mut text = String::from("needle\r\n");
        for i in 0..30 {
            text += &format!("line {i}\r\n");
        }
        let t = filled(&text, 20, 5);
        let s = found("needle", &t);
        let line = s.matches[0].start().line.0;
        assert!(line < 0, "the match is in the history: {line}");
    }

    #[test]
    fn a_word_that_wraps_onto_the_next_row_is_found() {
        let t = filled("0123456789abcdefghij", 10, 5);
        let s = found("89ab", &t);
        assert_eq!(s.matches.len(), 1);
        assert_eq!(*s.matches[0].start(), at(0, 8));
        assert_eq!(*s.matches[0].end(), at(1, 1));
    }

    #[test]
    fn wide_characters_are_found() {
        let t = filled("a漢字b\r\n", 20, 5);
        let s = found("漢字", &t);
        assert_eq!(s.matches.len(), 1);
        assert_eq!(*s.matches[0].start(), at(0, 1));
    }

    #[test]
    fn matches_come_in_reading_order() {
        let t = filled("x x\r\nx\r\nx x\r\n", 20, 5);
        let s = found("x", &t);
        let places = starts(&s);
        let mut sorted = places.clone();
        sorted.sort();
        assert_eq!(places, sorted);
        assert_eq!(places.len(), 5);
    }

    #[test]
    fn it_starts_at_the_last_match_above_the_bottom_of_the_screen() {
        let t = filled("x\r\nx\r\nx\r\n", 20, 5);
        let s = found("x", &t);
        assert_eq!(s.current, Some(2));
        assert_eq!(
            s.status(),
            Status::Found {
                index: 3,
                total: 3,
                capped: false
            }
        );
    }

    #[test]
    fn it_starts_at_the_first_match_when_the_screen_is_above_all_of_them() {
        let mut text = String::new();
        for i in 0..40 {
            text += &format!("line {i}\r\n");
        }
        let mut t = filled(&text, 20, 5);
        t.term.scroll_display(Scroll::Top);
        let s = found("line 3", &t);
        let first = s.matches.iter().map(|m| *m.start()).min().unwrap();
        assert_eq!(*s.current_match().unwrap().start(), first);
    }

    #[test]
    fn older_goes_up_and_wraps_to_the_newest() {
        let t = filled("x\r\nx\r\nx\r\n", 20, 5);
        let mut s = found("x", &t);
        assert_eq!(s.older(), Some(at(1, 0)));
        assert_eq!(s.older(), Some(at(0, 0)));
        assert_eq!(s.older(), Some(at(2, 0)));
    }

    #[test]
    fn newer_goes_down_and_wraps_to_the_oldest() {
        let t = filled("x\r\nx\r\nx\r\n", 20, 5);
        let mut s = found("x", &t);
        assert_eq!(s.newer(), Some(at(0, 0)));
        assert_eq!(s.newer(), Some(at(1, 0)));
        assert_eq!(s.newer(), Some(at(2, 0)));
    }

    #[test]
    fn stepping_with_no_matches_goes_nowhere() {
        let t = filled("abc\r\n", 20, 5);
        let mut s = found("zzz", &t);
        assert_eq!(s.older(), None);
        assert_eq!(s.newer(), None);
    }

    #[test]
    fn one_match_steps_onto_itself() {
        let t = filled("abc\r\n", 20, 5);
        let mut s = found("abc", &t);
        assert_eq!(s.older(), Some(at(0, 0)));
        assert_eq!(s.newer(), Some(at(0, 0)));
    }

    #[test]
    fn the_status_counts_from_one() {
        let t = filled("x\r\nx\r\n", 20, 5);
        let mut s = found("x", &t);
        s.older();
        assert_eq!(
            s.status(),
            Status::Found {
                index: 1,
                total: 2,
                capped: false
            }
        );
    }

    #[test]
    fn too_many_matches_are_cut_off_and_said_to_be() {
        let mut text = String::new();
        for _ in 0..30 {
            text += "x\r\n";
        }
        let t = filled(&text, 20, 5);
        let mut s = Search::new();
        s.insert("x");
        s.refresh_capped(&t.term, t.serial(), 10);
        assert_eq!(s.matches.len(), 10);
        assert!(s.current.is_some());
    }

    #[test]
    fn marks_cover_the_whole_match_and_nothing_else() {
        let t = filled("ab cd ab\r\n", 20, 5);
        let mut s = found("ab", &t);
        s.newer();
        for col in [0, 1] {
            assert_eq!(s.mark_at(at(0, col)), Some(Mark::Current), "{col}");
        }
        assert_eq!(s.mark_at(at(0, 2)), None);
        assert_eq!(s.mark_at(at(0, 5)), None);
        for col in [6, 7] {
            assert_eq!(s.mark_at(at(0, col)), Some(Mark::Match), "{col}");
        }
        assert_eq!(s.mark_at(at(0, 8)), None);
        assert_eq!(s.mark_at(at(1, 0)), None);
    }

    #[test]
    fn a_refresh_keeps_the_current_match_where_it_was() {
        let (mut t, theme) = pane(20, 5);
        t.feed(b"x\r\nx\r\nx\r\n", &theme, (8, 16));
        let mut s = found("x", &t);
        s.older();
        s.older();
        assert_eq!(*s.current_match().unwrap().start(), at(0, 0));
        t.feed(b"more\r\n", &theme, (8, 16));
        assert!(s.is_stale(t.serial()));
        s.refresh(&t.term, t.serial());
        assert_eq!(s.matches.len(), 3);
        assert_eq!(
            s.status(),
            Status::Found {
                index: 1,
                total: 3,
                capped: false
            }
        );
    }

    #[test]
    fn a_refresh_keeps_a_match_in_the_middle_where_it_was() {
        let (mut t, theme) = pane(20, 6);
        t.feed(b"x\r\nx\r\nx\r\n", &theme, (8, 16));
        let mut s = found("x", &t);
        s.older();
        assert_eq!(*s.current_match().unwrap().start(), at(1, 0));
        t.feed(b"more\r\n", &theme, (8, 16));
        s.refresh(&t.term, t.serial());
        assert_eq!(*s.current_match().unwrap().start(), at(1, 0));
        s.refresh(&t.term, t.serial());
        assert_eq!(*s.current_match().unwrap().start(), at(1, 0));
    }

    #[test]
    fn a_refresh_notices_new_matches() {
        let (mut t, theme) = pane(20, 5);
        t.feed(b"foo\r\n", &theme, (8, 16));
        let mut s = found("foo", &t);
        assert_eq!(s.matches.len(), 1);
        t.feed(b"foo again\r\n", &theme, (8, 16));
        s.refresh(&t.term, t.serial());
        assert_eq!(s.matches.len(), 2);
    }

    #[test]
    fn nothing_is_stale_right_after_a_refresh() {
        let t = filled("foo\r\n", 20, 5);
        let s = found("foo", &t);
        assert!(!s.is_stale(t.serial()));
        assert!(Search::new().is_stale(t.serial()));
    }

    #[test]
    fn typing_a_longer_query_keeps_the_place() {
        let t = filled("foo\r\nfoobar\r\nfoo\r\n", 20, 5);
        let mut s = found("foo", &t);
        s.older();
        let place = *s.current_match().unwrap().start();
        s.push('b');
        s.refresh(&t.term, t.serial());
        assert_eq!(*s.current_match().unwrap().start(), at(1, 0));
        assert_eq!(place, at(1, 0));
    }

    #[test]
    fn a_query_is_edited_like_a_line() {
        let mut s = Search::new();
        assert!(s.push('a'));
        assert!(s.push(' '));
        assert!(s.push('b'));
        assert_eq!(s.query(), "a b");
        assert!(s.pop());
        assert_eq!(s.query(), "a ");
        assert!(s.clear());
        assert_eq!(s.query(), "");
        assert!(!s.pop());
        assert!(!s.clear());
    }

    #[test]
    fn control_characters_are_not_typed() {
        let mut s = Search::new();
        for c in ['\r', '\n', '\u{8}', '\u{1b}', '\u{17}', '\t', '\u{7f}'] {
            assert!(!s.push(c), "{c:?}");
        }
        assert_eq!(s.query(), "");
    }

    #[test]
    fn the_query_has_a_longest_length() {
        let mut s = Search::new();
        for _ in 0..MAX_QUERY {
            assert!(s.push('x'));
        }
        assert!(!s.push('x'));
        assert_eq!(s.query().chars().count(), MAX_QUERY);
    }

    #[test]
    fn pasting_takes_the_first_line_only() {
        let mut s = Search::new();
        assert!(s.insert("first\r\nsecond"));
        assert_eq!(s.query(), "first");
        let mut s = Search::new();
        assert!(s.insert("a\tb\u{7}c"));
        assert_eq!(s.query(), "abc");
        assert!(!Search::new().insert(""));
        assert!(!Search::new().insert("\r\nonly second"));
    }

    #[test]
    fn deleting_a_word_takes_the_spaces_before_it_too() {
        let mut s = Search::new();
        s.insert("one two  three");
        assert!(s.delete_word());
        assert_eq!(s.query(), "one two  ");
        assert!(s.delete_word());
        assert_eq!(s.query(), "one ");
        assert!(s.delete_word());
        assert_eq!(s.query(), "");
        assert!(!s.delete_word());
    }

    #[test]
    fn deleting_a_word_at_trailing_spaces_removes_the_word_before() {
        let mut s = Search::new();
        s.insert("one two   ");
        assert!(s.delete_word());
        assert_eq!(s.query(), "one ");
    }

    #[test]
    fn revealing_scrolls_to_a_line_in_the_history_and_centers_it() {
        let mut text = String::new();
        for i in 0..60 {
            text += &format!("line {i}\r\n");
        }
        let mut t = filled(&text, 20, 10);
        let s = found("line 5", &t);
        let line = s.matches[0].start().line;
        reveal(&mut t.term, line);
        let row = line.0 + t.term.grid().display_offset() as i32;
        assert_eq!(row, 5);
    }

    #[test]
    fn revealing_leaves_a_visible_line_alone() {
        let t = filled("a\r\nb\r\nc\r\n", 20, 5);
        let mut t = t;
        reveal(&mut t.term, Line(1));
        assert_eq!(t.term.grid().display_offset(), 0);
    }

    #[test]
    fn revealing_moves_a_line_off_the_first_row_where_the_box_covers_it() {
        let mut text = String::new();
        for i in 0..60 {
            text += &format!("line {i}\r\n");
        }
        let mut t = filled(&text, 20, 10);
        t.term.scroll_display(Scroll::Delta(20));
        let line = Line(-(t.term.grid().display_offset() as i32));
        reveal(&mut t.term, line);
        assert_eq!(line.0 + t.term.grid().display_offset() as i32, 5);
    }

    #[test]
    fn revealing_leaves_the_first_row_when_nothing_is_older() {
        let mut t = filled("a\r\nb\r\n", 20, 5);
        reveal(&mut t.term, Line(0));
        assert_eq!(t.term.grid().display_offset(), 0);
    }

    #[test]
    fn revealing_does_not_scroll_past_the_oldest_line() {
        let mut text = String::new();
        for i in 0..30 {
            text += &format!("line {i}\r\n");
        }
        let mut t = filled(&text, 20, 10);
        let top = t.term.topmost_line();
        reveal(&mut t.term, top);
        let history = t.term.total_lines() - t.term.screen_lines();
        assert_eq!(t.term.grid().display_offset(), history);
    }

    #[test]
    fn revealing_brings_the_screen_back_down_to_a_line_below() {
        let mut text = String::new();
        for i in 0..60 {
            text += &format!("line {i}\r\n");
        }
        let mut t = filled(&text, 20, 10);
        t.term.scroll_display(Scroll::Top);
        reveal(&mut t.term, Line(3));
        let row = 3 + t.term.grid().display_offset() as i32;
        assert!((0..10).contains(&row));
    }

    #[test]
    fn a_match_is_current_colored_on_the_accent() {
        let theme = Theme::from_config(&ColorSettings::default());
        let (fg, bg) = (Rgb { r: 1, g: 2, b: 3 }, Rgb { r: 9, g: 8, b: 7 });
        assert_eq!(
            mark_colors(&theme, Mark::Current, fg, bg),
            (theme.bg, theme.accent)
        );
    }

    #[test]
    fn other_matches_keep_their_text_and_tint_the_background() {
        let theme = Theme::from_config(&ColorSettings::default());
        let (fg, bg) = (Rgb { r: 1, g: 2, b: 3 }, theme.bg);
        let (new_fg, new_bg) = mark_colors(&theme, Mark::Match, fg, bg);
        assert_eq!(new_fg, fg);
        assert_ne!(new_bg, bg);
        assert_ne!(new_bg, theme.accent);
    }

    #[test]
    fn a_long_search_over_full_scrollback_is_quick_enough() {
        let mut text = String::new();
        for i in 0..12_000 {
            text += &format!("log line {i} some words that fill the row to its end here\r\n");
        }
        let t = filled(&text, 120, 40);
        let start = std::time::Instant::now();
        let s = found("zzz", &t);
        let took = start.elapsed();
        assert_eq!(s.status(), Status::NoMatch);
        assert!(
            took < std::time::Duration::from_secs(5),
            "a full search took {took:?}"
        );
    }
}
