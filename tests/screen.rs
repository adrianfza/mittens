//! What ends up on the screen when programs print things: shells, nvim-like
//! full-screen apps, wide characters, scrolling regions, colors. The expected
//! screens are in tests/golden/.
//!
//! These test the terminal model (where each character lands, with which
//! colors). How the characters are *drawn* is checked with the Wine
//! screenshots in tests/wine/.

mod common;
use alacritty_terminal::grid::Dimensions;
use alacritty_terminal::term::TermMode;
use common::{Screen, fixture, golden};
use mittens::term::Action;

#[test]
fn shell_session() {
    let mut s = Screen::new(60, 10);
    s.feed(&fixture("shell_session.ans"));
    golden("shell_session.txt", &s.text());
    assert_eq!(
        s.cursor(),
        (26, 5),
        "the cursor sits after the prompt and the reverse-video block"
    );
}

#[test]
fn nvim_like_screen() {
    let mut s = Screen::new(70, 14);
    s.feed(&fixture("nvim_like.ans"));
    golden("nvim_like.txt", &s.text());
    let mode = s.term.mode();
    assert!(mode.contains(TermMode::ALT_SCREEN));
    assert!(mode.contains(TermMode::APP_CURSOR));
    assert!(mode.contains(TermMode::BRACKETED_PASTE));
    assert!(mode.contains(TermMode::FOCUS_IN_OUT));
    assert!(mode.contains(TermMode::SHOW_CURSOR));
    // Powerline separators and Nerd Font icons are kept as the private-use characters they are.
    assert_eq!(s.cell(8, 11).c, '\u{e0b0}');
    assert_eq!(s.cell(4, 2).c, '\u{e7a8}');
}

#[test]
fn leaving_the_alt_screen_restores_the_shell() {
    let mut s = Screen::new(40, 6);
    s.feed_str("$ vim\r\n");
    let before = s.text();
    s.feed_str("\x1b[?1049h\x1b[2Jfull screen app");
    assert!(s.text().contains("full screen app"));
    assert!(!s.text().contains("$ vim"));
    s.feed_str("\x1b[?1049l");
    assert_eq!(s.text(), before);
}

#[test]
fn wide_and_combining_characters() {
    let mut s = Screen::new(20, 14);
    s.feed(&fixture("unicode_wide.ans"));
    golden("unicode_wide.txt", &s.text());
    // A wide character takes two cells: the second one is a spacer.
    let wide = (0..20).find(|&x| s.cell(x, 0).c == '日').unwrap();
    assert!(
        s.cell(wide, 0)
            .flags
            .contains(alacritty_terminal::term::cell::Flags::WIDE_CHAR)
    );
    assert_eq!(s.cell(wide + 2, 0).c, '本');
}

#[test]
fn scrolling_regions() {
    let mut s = Screen::new(20, 11);
    s.feed(&fixture("scroll_regions.ans"));
    golden("scroll_regions.txt", &s.text());
}

#[test]
fn colors_and_attributes() {
    let mut s = Screen::new(60, 6);
    s.feed(&fixture("colors.ans"));
    golden("colors.txt", &s.text());
    golden("colors_styles.txt", &s.styles());
}

#[test]
fn answers_to_queries() {
    let mut s = Screen::new(80, 24);
    s.feed_str("\x1b[5;9H"); // move the cursor
    s.feed_str("\x1b[6n"); // where is the cursor?
    s.feed_str("\x1b[c"); // who are you?
    s.feed_str("\x1b[14t"); // window size in pixels
    s.feed_str("\x1b[18t"); // window size in characters
    let replies: Vec<String> = s
        .actions
        .iter()
        .filter_map(|a| match a {
            Action::Reply(b) => Some(String::from_utf8_lossy(b).into_owned()),
            _ => None,
        })
        .collect();
    assert_eq!(replies[0], "\x1b[5;9R");
    assert!(
        replies[1].starts_with("\x1b[?6"),
        "device attributes: {:?}",
        replies[1]
    );
    assert_eq!(
        replies[2], "\x1b[4;480;800t",
        "24 rows x 20 px, 80 columns x 10 px"
    );
    assert_eq!(replies[3], "\x1b[8;24;80t");
}

#[test]
fn color_queries_get_the_theme_colors() {
    let mut s = Screen::new(80, 24);
    s.feed_str("\x1b]11;?\x1b\\"); // what's the background?
    let Action::Reply(bytes) = &s.actions[0] else {
        panic!("no reply: {:?}", s.actions)
    };
    let reply = String::from_utf8_lossy(bytes);
    assert!(
        reply.starts_with("\x1b]11;rgb:") && reply.ends_with("\x1b\\"),
        "{reply:?}"
    );
}

#[test]
fn window_titles() {
    let mut s = Screen::new(40, 5);
    s.feed_str("\x1b]0;first\x07");
    s.feed_str("\x1b]2;second\x1b\\");
    s.feed_str("\x1b]2;with ünïcode ✓\x07");
    let titles: Vec<&Action> = s
        .actions
        .iter()
        .filter(|a| matches!(a, Action::Title(_)))
        .collect();
    assert_eq!(
        titles,
        [
            &Action::Title("first".into()),
            &Action::Title("second".into()),
            &Action::Title("with ünïcode ✓".into())
        ]
    );
}

#[test]
fn synchronized_updates_are_held_back() {
    let mut s = Screen::new(30, 4);
    s.feed_str("old\r\n");
    s.feed_str("\x1b[?2026h\x1b[2J\x1b[Hnew half-drawn");
    assert!(
        s.term.sync_deadline().is_some(),
        "waiting for the end of the update"
    );
    assert!(
        s.text().contains("old"),
        "the screen still shows the old frame"
    );
    s.feed_str(" frame\x1b[?2026l");
    assert!(s.term.sync_deadline().is_none());
    assert_eq!(s.text(), "new half-drawn frame\n");
}

#[test]
fn a_stuck_synchronized_update_can_be_flushed() {
    let mut s = Screen::new(30, 4);
    s.feed_str("\x1b[?2026hhidden for now");
    assert_eq!(s.text(), "\n");
    s.term.flush_sync(); // what the sync timer does after its deadline
    assert_eq!(s.text(), "hidden for now\n");
}

#[test]
fn long_lines_wrap_and_reflow_on_resize() {
    let mut s = Screen::new(10, 5);
    s.feed_str("abcdefghijklmnopqrstuvwxyz");
    assert_eq!(s.line(0), "abcdefghij");
    assert_eq!(s.line(1), "klmnopqrst");
    assert_eq!(s.line(2), "uvwxyz");
    s.resize(20, 5);
    assert_eq!(s.line(0), "abcdefghijklmnopqrst");
    assert_eq!(s.line(1), "uvwxyz");
    s.resize(5, 5);
    // Six lines of five: the first four moved into the history, the rest is on screen.
    assert_eq!(s.line(0), "uvwxy");
    assert_eq!(s.line(1), "z");
    s.term.scroll(4);
    assert_eq!(s.line(0), "abcde");
    assert_eq!(s.line(3), "pqrst");
}

#[test]
fn scrollback_and_scrolling_back() {
    let mut s = Screen::new(20, 5);
    for i in 1..=50 {
        s.feed_str(&format!("line {i}\r\n"));
    }
    let grid = s.term.term.grid();
    assert_eq!(grid.display_offset(), 0);
    assert!(
        grid.history_size() >= 46,
        "{} lines of history",
        grid.history_size()
    );
    let bottom = s.text();
    s.term.scroll(3);
    assert_eq!(s.term.term.grid().display_offset(), 3);
    assert_ne!(s.text(), bottom);
    s.term.scroll_to_bottom();
    assert_eq!(s.term.term.grid().display_offset(), 0);
    assert_eq!(s.text(), bottom);
}

#[test]
fn history_is_limited() {
    let cfg = mittens::config::Config {
        scrollback: 100,
        ..Default::default()
    };
    let mut s = Screen::with_config(&cfg, 20, 5);
    for i in 0..1000 {
        s.feed_str(&format!("{i}\r\n"));
    }
    assert_eq!(s.term.term.grid().history_size(), 100);
}

#[test]
fn bracketed_paste_and_other_modes_follow_the_program() {
    let mut s = Screen::new(20, 5);
    assert!(!s.term.mode().contains(TermMode::BRACKETED_PASTE));
    s.feed_str("\x1b[?2004h");
    assert!(s.term.mode().contains(TermMode::BRACKETED_PASTE));
    s.feed_str("\x1b[?2004l");
    assert!(!s.term.mode().contains(TermMode::BRACKETED_PASTE));
    s.feed_str("\x1b[?1h");
    assert!(s.term.mode().contains(TermMode::APP_CURSOR));
}

#[test]
fn garbage_does_not_break_the_terminal() {
    let mut s = Screen::new(20, 5);
    // Cut-off sequences, bad UTF-8, huge numbers, a lone ESC at the end.
    s.feed(b"\x1b[999999999999;1H\x1b[\xff\xfe\x1b]0;unfinished title");
    s.feed(b"\x1b[38;2;1m\x1b[?9999h\x1b(Z\x1bP+q\x1b\\ok\x1b");
    s.feed_str("\x1b[0m\x1b[2J\x1b[Hstill works");
    assert!(s.text().contains("still works"), "{}", s.text());
}
