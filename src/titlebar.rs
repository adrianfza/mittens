//! The hidden title bar, like the top bar of the Zen browser.
//!
//! With `title_bar = "hover"` the window has no title bar. When the pointer
//! rests at the top edge for a moment, a thin bar with the title and the
//! window buttons appears over the first row; when the pointer leaves, it
//! goes away again after a short wait.
//!
//! This file is the part that doesn't need Windows: when the bar shows or
//! hides ([`Reveal`]), what it looks like ([`bar`]) and what is in its
//! right-click menu ([`crate::menu`]). The window itself (hit testing,
//! dragging, the pop-up menu) is in `win/app/titlebar.rs`.

use crate::chrome::{bg, cells, clip, fg};
use alacritty_terminal::vte::ansi::Rgb;

/// Where the pointer is, as far as the bar is concerned.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Spot {
    /// Somewhere else.
    Away,
    /// In the strip along the top edge that asks for the bar.
    Edge,
    /// On the bar itself (only while it is shown).
    Bar,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum State {
    Hidden,
    /// The pointer arrived at the edge at this time (ms).
    Waiting(u64),
    Shown,
    /// The pointer left the bar at this time (ms).
    Leaving(u64),
}

/// When the bar is shown. Pure timing, so it can be tested: the window feeds
/// it where the pointer is and what time it is.
///
/// - The pointer must **rest** at the edge for `show_after` ms. Moving past
///   the edge, or leaving before the time is up, starts over.
/// - Once shown, it stays while the pointer is on the bar or the edge, and
///   goes `hide_after` ms after the pointer left. Coming back in time keeps it.
/// - While a mouse button is held (selecting text, dragging a divider) the bar
///   doesn't start to show.
#[derive(Debug, Clone)]
pub struct Reveal {
    show_after: u64,
    hide_after: u64,
    state: State,
}

impl Reveal {
    pub fn new(show_after_ms: u32, hide_after_ms: u32) -> Reveal {
        Reveal {
            show_after: show_after_ms as u64,
            hide_after: hide_after_ms as u64,
            state: State::Hidden,
        }
    }

    /// New delays (the config was reloaded).
    pub fn set_delays(&mut self, show_after_ms: u32, hide_after_ms: u32) {
        self.show_after = show_after_ms as u64;
        self.hide_after = hide_after_ms as u64;
    }

    pub fn visible(&self) -> bool {
        matches!(self.state, State::Shown | State::Leaving(_))
    }

    /// Nothing is going on: no need to wake up and look at the pointer.
    pub fn idle(&self) -> bool {
        self.state == State::Hidden
    }

    /// Hide it right away (a menu item was picked, the mode changed).
    pub fn hide(&mut self) {
        self.state = State::Hidden;
    }

    /// Show it right away.
    pub fn show(&mut self, now: u64) {
        self.state = State::Leaving(now);
    }

    /// Look at where the pointer is. Returns true if the bar was shown or
    /// hidden by this, so the window must be redrawn.
    pub fn update(&mut self, now: u64, at: Spot, held: bool) -> bool {
        let before = self.visible();
        self.state = match (self.state, at) {
            (State::Hidden, Spot::Edge) if !held => State::Waiting(now),
            (State::Hidden, _) => State::Hidden,

            (State::Waiting(_), Spot::Edge) if held => State::Hidden,
            (State::Waiting(since), Spot::Edge) => {
                if now.saturating_sub(since) >= self.show_after {
                    State::Shown
                } else {
                    State::Waiting(since)
                }
            }
            (State::Waiting(_), _) => State::Hidden,

            (State::Shown, Spot::Away) => State::Leaving(now),
            (State::Shown, _) => State::Shown,

            (State::Leaving(since), Spot::Away) => {
                if now.saturating_sub(since) >= self.hide_after {
                    State::Hidden
                } else {
                    State::Leaving(since)
                }
            }
            (State::Leaving(_), _) => State::Shown,
        };
        before != self.visible()
    }
}

/// One of the three buttons at the right end of the bar.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Button {
    Minimize,
    Maximize,
    Close,
}

/// How wide a button is, in cells.
pub const BUTTON_CELLS: i32 = 6;

/// Where a button is in the bar (cells; `x1` is one past the end).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ButtonSpan {
    pub button: Button,
    pub x0: i32,
    pub x1: i32,
}

pub struct BarColors {
    pub bar: Rgb,
    pub text: Rgb,
    /// Behind a button under the pointer.
    pub hover: Rgb,
    /// Behind the close button under the pointer, and its glyph.
    pub close_hover: Rgb,
    pub close_text: Rgb,
}

// Window button glyphs from the Codicons in the bundled symbols font.
const MINIMIZE: char = '\u{eaba}';
const MAXIMIZE: char = '\u{eab9}';
const RESTORE: char = '\u{eabb}';
const CLOSE: char = '\u{eab8}';

/// Output that draws a one-row bar `width` cells wide: the `title` on the
/// left, the buttons on the right. Returns where the buttons are.
///
/// With `filler` the bar is two rows: an empty row of the same color above the
/// real one. The window puts that row partly off the top edge, so that the bar
/// covers the padding above the first line of text as well as the line.
///
/// An icon followed by a space is drawn two cells wide, so each button is
/// `"  " icon " " "  "`: the glyph sits in the middle of its six cells.
pub fn bar(
    title: &str,
    width: i32,
    maximized: bool,
    hover: Option<Button>,
    filler: bool,
    colors: &BarColors,
) -> (Vec<u8>, Vec<ButtonSpan>) {
    let width = width.max(1);
    let row = 1 + filler as i32;
    let mut out = String::from("\x1b[?25l\x1b[2J");
    out += &bg(colors.bar);
    for r in 1..=row {
        out += &format!("\x1b[{r};1H{}", " ".repeat(width as usize));
    }

    let buttons = [
        (Button::Minimize, MINIMIZE),
        (Button::Maximize, if maximized { RESTORE } else { MAXIMIZE }),
        (Button::Close, CLOSE),
    ];
    let total = BUTTON_CELLS * buttons.len() as i32;
    let mut spans = Vec::new();
    // Buttons that don't fit are left out (a very narrow window).
    let shown = if width >= total { buttons.len() } else { 0 };
    let mut x = width - BUTTON_CELLS * shown as i32;
    for &(button, glyph) in &buttons[..shown] {
        let (back, text) = match (hover == Some(button), button) {
            (true, Button::Close) => (colors.close_hover, colors.close_text),
            (true, _) => (colors.hover, colors.text),
            _ => (colors.bar, colors.text),
        };
        out += &format!("\x1b[{row};{}H{}{}  {glyph}   ", x + 1, bg(back), fg(text));
        spans.push(ButtonSpan {
            button,
            x0: x,
            x1: x + BUTTON_CELLS,
        });
        x += BUTTON_CELLS;
    }

    // The title: two cells in, and not under the buttons.
    let room = width - 2 - BUTTON_CELLS * shown as i32 - 1;
    if room >= 3 {
        let text = clip(title, room);
        debug_assert!(cells(&text) <= room);
        out += &format!("\x1b[{row};3H{}{}{text}", bg(colors.bar), fg(colors.text));
    }
    (out.into_bytes(), spans)
}

/// Which button is under cell column `x`.
pub fn button_at(spans: &[ButtonSpan], x: i32) -> Option<Button> {
    spans
        .iter()
        .find(|s| x >= s.x0 && x < s.x1)
        .map(|s| s.button)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::config::Config;
    use crate::term::{GridSize, Terminal};
    use crate::theme::Theme;
    use alacritty_terminal::grid::Dimensions;
    use alacritty_terminal::index::{Column, Line, Point};

    fn reveal() -> Reveal {
        Reveal::new(350, 600)
    }

    #[test]
    fn moving_past_the_edge_shows_nothing() {
        let mut r = reveal();
        r.update(0, Spot::Edge, false);
        // Gone again before the delay.
        assert!(!r.update(200, Spot::Away, false));
        assert!(r.idle());
        // A later visit starts counting from scratch.
        r.update(1000, Spot::Edge, false);
        assert!(!r.update(1200, Spot::Edge, false));
        assert!(!r.visible());
    }

    #[test]
    fn resting_at_the_edge_shows_the_bar_after_the_delay() {
        let mut r = reveal();
        assert!(!r.update(0, Spot::Edge, false));
        assert!(!r.update(349, Spot::Edge, false));
        assert!(r.update(350, Spot::Edge, false));
        assert!(r.visible());
        // Nothing changes while it stays there.
        assert!(!r.update(5000, Spot::Edge, false));
        assert!(r.visible());
    }

    #[test]
    fn the_bar_waits_before_it_hides_and_comes_back_if_you_do() {
        let mut r = reveal();
        r.update(0, Spot::Edge, false);
        r.update(400, Spot::Edge, false);
        assert!(r.visible());
        // Pointer leaves.
        assert!(!r.update(1000, Spot::Away, false));
        assert!(!r.update(1500, Spot::Away, false));
        assert!(r.visible());
        // Back on the bar in time: it stays, and the wait starts over later.
        assert!(!r.update(1550, Spot::Bar, false));
        assert!(!r.update(1600, Spot::Away, false));
        assert!(!r.update(2100, Spot::Away, false));
        assert!(r.visible());
        // Gone for the full wait.
        assert!(r.update(2200, Spot::Away, false));
        assert!(!r.visible());
        assert!(r.idle());
    }

    #[test]
    fn being_on_the_bar_keeps_it_shown() {
        let mut r = reveal();
        r.update(0, Spot::Edge, false);
        r.update(350, Spot::Edge, false);
        for t in (400..20_000).step_by(100) {
            assert!(!r.update(t, Spot::Bar, false));
        }
        assert!(r.visible());
    }

    #[test]
    fn a_held_button_does_not_start_the_bar() {
        // Dragging a selection up past the top row must not pop the bar up.
        let mut r = reveal();
        assert!(!r.update(0, Spot::Edge, true));
        assert!(!r.update(1000, Spot::Edge, true));
        assert!(r.idle());
        // ...and one that is pressed during the wait cancels it.
        r.update(2000, Spot::Edge, false);
        r.update(2100, Spot::Edge, true);
        assert!(!r.update(2500, Spot::Edge, true));
        assert!(!r.visible());
    }

    #[test]
    fn a_held_button_does_not_hide_a_shown_bar() {
        // Dragging the window by the bar: the pointer is on the bar.
        let mut r = reveal();
        r.update(0, Spot::Edge, false);
        r.update(350, Spot::Edge, false);
        assert!(!r.update(400, Spot::Bar, true));
        assert!(r.visible());
    }

    #[test]
    fn zero_delays_are_allowed() {
        let mut r = Reveal::new(0, 0);
        r.update(0, Spot::Edge, false);
        assert!(r.update(0, Spot::Edge, false));
        r.update(1, Spot::Away, false);
        assert!(r.update(1, Spot::Away, false));
    }

    #[test]
    fn show_and_hide_are_immediate() {
        let mut r = reveal();
        r.show(10);
        assert!(r.visible());
        r.hide();
        assert!(!r.visible() && r.idle());
    }

    fn colors() -> BarColors {
        BarColors {
            bar: Rgb {
                r: 10,
                g: 10,
                b: 10,
            },
            text: Rgb {
                r: 200,
                g: 200,
                b: 200,
            },
            hover: Rgb {
                r: 50,
                g: 50,
                b: 50,
            },
            close_hover: Rgb {
                r: 200,
                g: 20,
                b: 20,
            },
            close_text: Rgb {
                r: 255,
                g: 255,
                b: 255,
            },
        }
    }

    fn draw(
        title: &str,
        width: i32,
        maximized: bool,
        hover: Option<Button>,
    ) -> (Terminal, Vec<ButtonSpan>) {
        let (bytes, spans) = bar(title, width, maximized, hover, false, &colors());
        let cfg = Config::default();
        let size = GridSize {
            cols: width as usize,
            rows: 1,
        };
        let mut t = Terminal::new(&cfg, size);
        t.feed(&bytes, &Theme::from_config(&cfg.colors), (8, 16));
        (t, spans)
    }

    fn row(t: &Terminal) -> String {
        let n = t.term.columns();
        (0..n)
            .map(|c| t.term.grid()[Point::new(Line(0), Column(c))].c)
            .collect()
    }

    fn bg_at(t: &Terminal, x: usize) -> alacritty_terminal::vte::ansi::Color {
        t.term.grid()[Point::new(Line(0), Column(x))].bg
    }

    #[test]
    fn the_bar_shows_the_title_and_three_buttons_at_the_right() {
        let (t, spans) = draw("mittens · bash", 60, false, None);
        let text = row(&t);
        assert!(text.contains("mittens · bash"), "{text:?}");
        assert!(text.starts_with("  mittens"), "{text:?}");
        assert_eq!(spans.len(), 3);
        assert_eq!(
            spans.iter().map(|s| s.button).collect::<Vec<_>>(),
            [Button::Minimize, Button::Maximize, Button::Close]
        );
        // They end at the right edge, side by side.
        assert_eq!(spans[2].x1, 60);
        assert_eq!(spans[1].x1, spans[2].x0);
        assert_eq!(spans[0].x1, spans[1].x0);
        assert!(
            text.contains('\u{eaba}') && text.contains('\u{eab9}') && text.contains('\u{eab8}')
        );
        assert!(!text.contains('\u{eabb}'));
    }

    #[test]
    fn a_lifted_bar_has_a_filler_row_above_it() {
        use alacritty_terminal::vte::ansi::Color;
        let (bytes, spans) = bar("title", 40, false, None, true, &colors());
        let cfg = Config::default();
        let size = GridSize { cols: 40, rows: 2 };
        let mut t = Terminal::new(&cfg, size);
        t.feed(&bytes, &Theme::from_config(&cfg.colors), (8, 16));
        let cell =
            |line: i32, col: usize| t.term.grid()[Point::new(Line(line), Column(col))].clone();
        // Row 0 is only color; the title and the buttons are on row 1.
        assert!((0..40).all(|c| cell(0, c).c == ' '));
        assert_eq!(cell(0, 5).bg, Color::Spec(colors().bar));
        assert_eq!(cell(1, 2).c, 't');
        assert_eq!(cell(1, spans[0].x0 as usize + 2).c, '\u{eaba}');
    }

    #[test]
    fn a_maximized_window_offers_restore() {
        let (t, _) = draw("x", 60, true, None);
        let text = row(&t);
        assert!(text.contains('\u{eabb}') && !text.contains('\u{eab9}'));
    }

    #[test]
    fn the_title_is_cut_before_it_reaches_the_buttons() {
        let long = "a very long window title that cannot possibly fit in this bar";
        let (t, spans) = draw(long, 40, false, None);
        let text = row(&t);
        assert!(text.contains('…'), "{text:?}");
        let first_button = spans[0].x0 as usize;
        let title_end = text.chars().position(|c| c == '…').unwrap();
        assert!(title_end < first_button, "{text:?}");
    }

    #[test]
    fn a_very_narrow_bar_has_no_buttons_and_does_not_panic() {
        for w in [1, 2, 5, 10, 17] {
            let (t, spans) = draw("title", w, false, None);
            assert!(spans.is_empty(), "width {w}");
            assert_eq!(t.term.columns(), w as usize);
        }
        // Exactly enough room for the buttons.
        let (_, spans) = draw("title", 18, false, None);
        assert_eq!(spans.len(), 3);
    }

    #[test]
    fn the_hovered_button_is_lit_and_close_turns_red() {
        use alacritty_terminal::vte::ansi::Color;
        let rgb = |c: Rgb| Color::Spec(c);
        let (t, spans) = draw("x", 60, false, Some(Button::Maximize));
        assert_eq!(bg_at(&t, spans[1].x0 as usize + 1), rgb(colors().hover));
        assert_eq!(bg_at(&t, spans[2].x0 as usize + 1), rgb(colors().bar));
        let (t, spans) = draw("x", 60, false, Some(Button::Close));
        assert_eq!(
            bg_at(&t, spans[2].x0 as usize + 1),
            rgb(colors().close_hover)
        );
        assert_eq!(bg_at(&t, spans[1].x0 as usize + 1), rgb(colors().bar));
    }

    #[test]
    fn button_at_finds_the_button_under_a_cell() {
        let (_, spans) = draw("x", 60, false, None);
        assert_eq!(button_at(&spans, 10), None);
        assert_eq!(button_at(&spans, spans[0].x0), Some(Button::Minimize));
        assert_eq!(button_at(&spans, spans[1].x1 - 1), Some(Button::Maximize));
        assert_eq!(button_at(&spans, 59), Some(Button::Close));
        assert_eq!(button_at(&spans, 60), None);
    }
}
