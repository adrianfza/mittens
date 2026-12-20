//! Accents, flags and emoji sequences as the terminal stores them. These tests describe what
//! mittens does today (one cell per letter, no shaping) so a change to it is a decision.

mod common;
use alacritty_terminal::term::cell::Flags;
use common::{Screen, fixture, golden};

fn marks(s: &Screen, x: usize) -> Vec<char> {
    s.cell(x, 0)
        .zerowidth()
        .map(<[char]>::to_vec)
        .unwrap_or_default()
}

fn wide(s: &Screen, x: usize) -> bool {
    s.cell(x, 0).flags.contains(Flags::WIDE_CHAR)
}

fn typed(text: &str) -> Screen {
    let mut s = Screen::new(30, 3);
    s.feed_str(text);
    s
}

#[test]
fn a_mark_joins_the_cell_of_its_letter() {
    let s = typed("e\u{301}x");
    assert_eq!(s.cell(0, 0).c, 'e');
    assert_eq!(marks(&s, 0), vec!['\u{301}']);
    assert_eq!(s.cell(1, 0).c, 'x');
    assert_eq!(s.cursor().0, 2);
}

#[test]
fn several_marks_stack_in_the_order_they_came() {
    let s = typed("a\u{308}\u{323}x");
    assert_eq!(marks(&s, 0), vec!['\u{308}', '\u{323}']);
    assert_eq!(s.cursor().0, 2);
}

#[test]
fn the_romanian_comma_below_letters_work_both_ways() {
    let s = typed("\u{219}\u{21b}s\u{326}t\u{326}");
    assert_eq!(s.cursor().0, 4);
    assert_eq!((s.cell(0, 0).c, s.cell(1, 0).c), ('\u{219}', '\u{21b}'));
    assert_eq!(marks(&s, 2), vec!['\u{326}']);
    assert_eq!(marks(&s, 3), vec!['\u{326}']);
}

#[test]
fn a_flag_is_two_narrow_cells() {
    let s = typed("\u{1F1F7}\u{1F1F4}x");
    assert_eq!(s.cursor().0, 3);
    assert!(!wide(&s, 0) && !wide(&s, 1));
    assert_eq!(s.cell(2, 0).c, 'x');
}

#[test]
fn a_skin_tone_is_a_second_wide_character() {
    let s = typed("\u{1F44D}\u{1F3FD}x");
    assert!(wide(&s, 0) && wide(&s, 2));
    assert_eq!(s.cell(2, 0).c, '\u{1F3FD}');
    assert_eq!(s.cell(4, 0).c, 'x');
}

#[test]
fn a_joined_family_is_three_emoji_each_with_a_joiner() {
    let s = typed("\u{1F468}\u{200D}\u{1F469}\u{200D}\u{1F467}x");
    assert!(wide(&s, 0) && wide(&s, 2) && wide(&s, 4));
    assert_eq!(marks(&s, 0), vec!['\u{200D}']);
    assert_eq!(marks(&s, 2), vec!['\u{200D}']);
    assert!(marks(&s, 4).is_empty());
    assert_eq!(s.cell(6, 0).c, 'x');
}

#[test]
fn the_emoji_style_selector_does_not_widen_the_cell() {
    let s = typed("\u{2764}\u{FE0F}x");
    assert!(!wide(&s, 0));
    assert_eq!(marks(&s, 0), vec!['\u{FE0F}']);
    assert_eq!(s.cell(1, 0).c, 'x');
}

#[test]
fn a_keycap_is_the_digit_with_two_marks() {
    let s = typed("1\u{FE0F}\u{20E3}x");
    assert_eq!(marks(&s, 0), vec!['\u{FE0F}', '\u{20E3}']);
    assert_eq!(s.cursor().0, 2);
}

#[test]
fn the_fixture_screen_is_stable() {
    let mut s = Screen::new(40, 16);
    s.feed(&fixture("unicode_marks.ans"));
    golden("unicode_marks.txt", &s.text());
}
