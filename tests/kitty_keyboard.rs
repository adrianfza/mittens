//! The kitty keyboard protocol from the program's side: asking for it, answering a query, giving it
//! up, and the keys that come out.

mod common;
use common::Screen;
use mittens::config::Config;
use mittens::keys::Mods;
use mittens::kitty_keys::{Code, Enhancements, Event, Kind, encode};
use mittens::term::Action;

fn enabled() -> Screen {
    let mut cfg = Config::default();
    cfg.terminal.kitty_keyboard = true;
    Screen::with_config(&cfg, 40, 5)
}

fn asked_for(s: &Screen) -> Enhancements {
    Enhancements::from_mode(s.term.mode())
}

fn replies(s: &Screen) -> Vec<Vec<u8>> {
    s.actions
        .iter()
        .filter_map(|a| match a {
            Action::Reply(bytes) => Some(bytes.clone()),
            _ => None,
        })
        .collect()
}

#[test]
fn it_is_off_unless_the_setting_is_on() {
    let mut s = Screen::new(40, 5);
    s.feed(b"\x1b[>1u\x1b[?u");
    assert!(asked_for(&s).is_empty());
    assert!(replies(&s).is_empty());
}

#[test]
fn a_program_can_turn_enhancements_on_and_off() {
    let mut s = enabled();
    s.feed(b"\x1b[>5u");
    let on = asked_for(&s);
    assert!(on.disambiguate() && on.alternates());
    assert!(!on.events() && !on.all_keys() && !on.text());

    s.feed(b"\x1b[>8u");
    assert!(asked_for(&s).all_keys());
    assert!(!asked_for(&s).disambiguate());

    s.feed(b"\x1b[<u");
    assert_eq!(asked_for(&s), on);
    s.feed(b"\x1b[<u");
    assert!(asked_for(&s).is_empty());
}

#[test]
fn the_terminal_answers_a_query_with_the_active_flags() {
    let mut s = enabled();
    s.feed(b"\x1b[?u");
    s.feed(b"\x1b[>3u\x1b[?u");
    assert_eq!(
        replies(&s),
        vec![b"\x1b[?0u".to_vec(), b"\x1b[?3u".to_vec()]
    );
}

#[test]
fn switching_the_setting_off_while_running_drops_the_flags() {
    let mut cfg = Config::default();
    cfg.terminal.kitty_keyboard = true;
    let mut s = Screen::with_config(&cfg, 40, 5);
    s.feed(b"\x1b[>1u");
    assert!(!asked_for(&s).is_empty());
    cfg.terminal.kitty_keyboard = false;
    s.term.apply_config(&cfg);
    assert!(asked_for(&s).is_empty());
}

#[test]
fn keys_follow_what_the_program_asked_for() {
    let mut s = enabled();
    let ctrl = Mods {
        shift: false,
        alt: false,
        ctrl: true,
    };
    let ctrl_i = Event::new(Code::Char('i'), ctrl, Kind::Press);
    assert_eq!(encode(asked_for(&s), &ctrl_i), None);
    s.feed(b"\x1b[>1u");
    assert_eq!(
        encode(asked_for(&s), &ctrl_i).as_deref(),
        Some(&b"\x1b[105;5u"[..])
    );
    s.feed(b"\x1b[<u");
    assert_eq!(encode(asked_for(&s), &ctrl_i), None);
}
