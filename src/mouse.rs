//! Mouse reports for programs that ask for them (nvim, tmux, htop, less...).
//!
//! A program turns the mouse on with `ESC [ ? 1000 h` (clicks), `1002`
//! (also drags), or `1003` (all movement) and picks how the position is
//! written: the old X10 way, UTF-8 (`1005`) or SGR (`1006`, the one everyone
//! should use). [`encode`] turns what the window saw into those bytes.

use crate::keys::Mods;
use alacritty_terminal::term::TermMode;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Button {
    Left,
    Middle,
    Right,
}

impl Button {
    fn code(self) -> u8 {
        match self {
            Button::Left => 0,
            Button::Middle => 1,
            Button::Right => 2,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Event {
    Press(Button),
    Release(Button),
    /// The pointer moved to another cell, with this button held (if any).
    Move(Option<Button>),
    WheelUp,
    WheelDown,
}

/// The bytes to send for `event` at cell (`col`, `row`), counted from 0 in
/// the pane. `None` when the program didn't ask for this kind of event.
pub fn encode(event: Event, col: usize, row: usize, mods: Mods, mode: TermMode) -> Option<Vec<u8>> {
    if !mode.intersects(TermMode::MOUSE_MODE) {
        return None;
    }
    let sgr = mode.contains(TermMode::SGR_MOUSE);
    let (mut code, release) = match event {
        Event::Press(b) => (b.code(), false),
        // The old encodings can't say which button was let go.
        Event::Release(b) => (if sgr { b.code() } else { 3 }, true),
        Event::Move(held) => {
            let wanted = mode.contains(TermMode::MOUSE_MOTION)
                || (mode.contains(TermMode::MOUSE_DRAG) && held.is_some());
            if !wanted {
                return None;
            }
            (32 + held.map_or(3, Button::code), false)
        }
        Event::WheelUp => (64, false),
        Event::WheelDown => (65, false),
    };
    if mods.shift {
        code += 4;
    }
    if mods.alt {
        code += 8;
    }
    if mods.ctrl {
        code += 16;
    }

    if sgr {
        let end = if release { 'm' } else { 'M' };
        return Some(format!("\x1b[<{code};{};{}{end}", col + 1, row + 1).into_bytes());
    }

    // ESC [ M, then button, column and row, each plus 32.
    let mut out = b"\x1b[M".to_vec();
    let mut push = |value: usize| -> Option<()> {
        let v = value + 32;
        if mode.contains(TermMode::UTF8_MOUSE) {
            let c = char::from_u32(v as u32).filter(|_| v < 2048)?;
            let mut buf = [0u8; 4];
            out.extend_from_slice(c.encode_utf8(&mut buf).as_bytes());
        } else {
            out.push(u8::try_from(v).ok()?);
        }
        Some(())
    };
    push(code as usize)?;
    push(col + 1)?;
    push(row + 1)?;
    Some(out)
}

/// Counts presses in quick succession on the same spot: 1 is a click,
/// 2 a double click (select a word), 3 a triple click (select the line).
/// The fourth starts over at 1.
#[derive(Debug, Default)]
pub struct Clicks {
    /// What was pressed on last: where, when (ms) and the count so far.
    last: Option<Press>,
}

#[derive(Debug, Clone, Copy)]
struct Press {
    target: u64,
    at_ms: u64,
    x: i32,
    y: i32,
    count: u8,
}

impl Clicks {
    /// A button went down at pixel (`x`, `y`) on `target` (any id, such as
    /// the pane) at `now_ms`. `interval_ms` is how long Windows waits for a
    /// second click and `slop` how far the pointer may move meanwhile.
    pub fn press(
        &mut self,
        target: u64,
        (x, y): (i32, i32),
        now_ms: u64,
        interval_ms: u64,
        slop: (i32, i32),
    ) -> u8 {
        let count = match self.last {
            Some(p)
                if p.target == target
                    && now_ms.saturating_sub(p.at_ms) <= interval_ms
                    && (x - p.x).abs() <= slop.0
                    && (y - p.y).abs() <= slop.1 =>
            {
                if p.count >= 3 {
                    1
                } else {
                    p.count + 1
                }
            }
            _ => 1,
        };
        self.last = Some(Press {
            target,
            at_ms: now_ms,
            x,
            y,
            count,
        });
        count
    }

    pub fn reset(&mut self) {
        self.last = None;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const NONE: Mods = Mods {
        shift: false,
        alt: false,
        ctrl: false,
    };

    fn modes(flags: &[TermMode]) -> TermMode {
        flags.iter().fold(TermMode::empty(), |a, &f| a | f)
    }

    fn text(bytes: Option<Vec<u8>>) -> String {
        String::from_utf8(bytes.expect("a report")).unwrap()
    }

    #[test]
    fn off_unless_asked_for() {
        let e = Event::Press(Button::Left);
        assert_eq!(encode(e, 0, 0, NONE, TermMode::empty()), None);
        assert_eq!(encode(e, 0, 0, NONE, TermMode::SGR_MOUSE), None);
    }

    #[test]
    fn sgr_press_and_release() {
        let m = modes(&[TermMode::MOUSE_REPORT_CLICK, TermMode::SGR_MOUSE]);
        assert_eq!(
            text(encode(Event::Press(Button::Left), 0, 0, NONE, m)),
            "\x1b[<0;1;1M"
        );
        assert_eq!(
            text(encode(Event::Release(Button::Left), 11, 4, NONE, m)),
            "\x1b[<0;12;5m"
        );
        assert_eq!(
            text(encode(Event::Press(Button::Right), 2, 3, NONE, m)),
            "\x1b[<2;3;4M"
        );
        assert_eq!(
            text(encode(Event::Press(Button::Middle), 2, 3, NONE, m)),
            "\x1b[<1;3;4M"
        );
    }

    #[test]
    fn sgr_has_no_limit_on_position() {
        let m = modes(&[TermMode::MOUSE_REPORT_CLICK, TermMode::SGR_MOUSE]);
        assert_eq!(
            text(encode(Event::Press(Button::Left), 499, 299, NONE, m)),
            "\x1b[<0;500;300M"
        );
    }

    #[test]
    fn old_encoding() {
        let m = TermMode::MOUSE_REPORT_CLICK;
        // 32 + button, 32 + column, 32 + row (columns and rows count from 1).
        assert_eq!(
            encode(Event::Press(Button::Left), 4, 9, NONE, m).unwrap(),
            [0x1b, b'[', b'M', 32, 32 + 5, 32 + 10]
        );
        // A release doesn't say which button: always 3.
        assert_eq!(
            encode(Event::Release(Button::Right), 0, 0, NONE, m).unwrap(),
            [0x1b, b'[', b'M', 35, 33, 33]
        );
    }

    #[test]
    fn old_encoding_runs_out_of_room() {
        let m = TermMode::MOUSE_REPORT_CLICK;
        assert!(encode(Event::Press(Button::Left), 222, 0, NONE, m).is_some());
        assert_eq!(encode(Event::Press(Button::Left), 223, 0, NONE, m), None);
        assert_eq!(encode(Event::Press(Button::Left), 0, 300, NONE, m), None);
    }

    #[test]
    fn utf8_encoding_reaches_further() {
        let m = modes(&[TermMode::MOUSE_REPORT_CLICK, TermMode::UTF8_MOUSE]);
        let bytes = encode(Event::Press(Button::Left), 299, 0, NONE, m).unwrap();
        let s = String::from_utf8(bytes).unwrap();
        let chars: Vec<u32> = s.chars().map(|c| c as u32).collect();
        assert_eq!(chars, [0x1b, '[' as u32, 'M' as u32, 32, 32 + 300, 33]);
        // Still has a limit.
        assert_eq!(encode(Event::Press(Button::Left), 2100, 0, NONE, m), None);
    }

    #[test]
    fn modifiers_add_up() {
        let m = modes(&[TermMode::MOUSE_REPORT_CLICK, TermMode::SGR_MOUSE]);
        let all = Mods {
            shift: true,
            alt: true,
            ctrl: true,
        };
        assert_eq!(
            text(encode(Event::Press(Button::Left), 0, 0, all, m)),
            "\x1b[<28;1;1M"
        );
        let ctrl = Mods { ctrl: true, ..NONE };
        assert_eq!(text(encode(Event::WheelUp, 0, 0, ctrl, m)), "\x1b[<80;1;1M");
    }

    #[test]
    fn wheel() {
        let m = modes(&[TermMode::MOUSE_REPORT_CLICK, TermMode::SGR_MOUSE]);
        assert_eq!(text(encode(Event::WheelUp, 5, 6, NONE, m)), "\x1b[<64;6;7M");
        assert_eq!(
            text(encode(Event::WheelDown, 5, 6, NONE, m)),
            "\x1b[<65;6;7M"
        );
    }

    #[test]
    fn motion_depends_on_the_mode() {
        let held = Event::Move(Some(Button::Left));
        let free = Event::Move(None);
        let click = modes(&[TermMode::MOUSE_REPORT_CLICK, TermMode::SGR_MOUSE]);
        let drag = modes(&[TermMode::MOUSE_DRAG, TermMode::SGR_MOUSE]);
        let any = modes(&[TermMode::MOUSE_MOTION, TermMode::SGR_MOUSE]);
        // Click-only: no motion at all.
        assert_eq!(encode(held, 1, 1, NONE, click), None);
        assert_eq!(encode(free, 1, 1, NONE, click), None);
        // Drag: only with a button down.
        assert_eq!(text(encode(held, 1, 1, NONE, drag)), "\x1b[<32;2;2M");
        assert_eq!(encode(free, 1, 1, NONE, drag), None);
        // Any motion: also without (button code 3, plus 32).
        assert_eq!(text(encode(held, 1, 1, NONE, any)), "\x1b[<32;2;2M");
        assert_eq!(text(encode(free, 1, 1, NONE, any)), "\x1b[<35;2;2M");
        assert_eq!(
            text(encode(Event::Move(Some(Button::Right)), 1, 1, NONE, any)),
            "\x1b[<34;2;2M"
        );
    }

    #[test]
    fn clicks_count_up_to_three_then_start_over() {
        let mut c = Clicks::default();
        let click = |c: &mut Clicks, t: u64, x: i32| c.press(1, (x, 10), t, 500, (2, 2));
        assert_eq!(click(&mut c, 0, 10), 1);
        assert_eq!(click(&mut c, 200, 11), 2);
        assert_eq!(click(&mut c, 400, 10), 3);
        assert_eq!(click(&mut c, 600, 10), 1);
        assert_eq!(click(&mut c, 700, 10), 2);
    }

    #[test]
    fn slow_or_far_or_elsewhere_is_a_new_click() {
        let mut c = Clicks::default();
        assert_eq!(c.press(1, (10, 10), 0, 500, (2, 2)), 1);
        // Too slow.
        assert_eq!(c.press(1, (10, 10), 501, 500, (2, 2)), 1);
        // Too far.
        assert_eq!(c.press(1, (13, 10), 600, 500, (2, 2)), 1);
        assert_eq!(c.press(1, (13, 13), 700, 500, (2, 2)), 1);
        // Another pane.
        assert_eq!(c.press(1, (13, 13), 800, 500, (2, 2)), 2);
        assert_eq!(c.press(2, (13, 13), 900, 500, (2, 2)), 1);
        // reset forgets.
        assert_eq!(c.press(2, (13, 13), 950, 500, (2, 2)), 2);
        c.reset();
        assert_eq!(c.press(2, (13, 13), 960, 500, (2, 2)), 1);
    }
}
