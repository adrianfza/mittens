//! The hidden title bar, like the top bar of the Zen browser.

use crate::chrome::{Fill, bg, cells, clip, fg};
use alacritty_terminal::vte::ansi::Rgb;

/// Where the pointer is, as far as the bar is concerned.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Spot {
    Away,
    Edge,
    Near,
    Bar,
}

/// The sizes, in pixels, that decide which spot a pointer position is.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Zones {
    pub width: i32,
    pub bar: i32,
    pub edge: i32,
    pub near: i32,
}

/// Which spot the pointer is at; `drawn` is how many pixels of the bar are on screen (some while it slides away).
pub fn spot(zones: &Zones, visible: bool, drawn: i32, x: i32, y: i32) -> Spot {
    if x < 0 || x >= zones.width || y < 0 {
        Spot::Away
    } else if (visible && y < zones.bar) || y < drawn {
        Spot::Bar
    } else if visible && y < zones.bar + zones.near {
        Spot::Near
    } else if y < zones.edge {
        Spot::Edge
    } else {
        Spot::Away
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum State {
    Hidden,
    Waiting(u64),
    Shown,
    Leaving(u64),
}

const SETTLED_TO_ONE_PERCENT: f64 = 6.64;
const REST_DISTANCE: f64 = 0.004;
const REST_SPEED: f64 = 0.2;

/// How often to look at the pointer while something is going on, and while the bar just sits there.
pub const POLL_ACTIVE_MS: u32 = 10;
pub const POLL_RESTING_MS: u32 = 30;

#[derive(Debug, Clone, Copy)]
struct Spring {
    from: f64,
    speed: f64,
    target: f64,
    since: u64,
}

impl Spring {
    fn at_rest(target: f64) -> Spring {
        Spring {
            from: target,
            speed: 0.0,
            target,
            since: 0,
        }
    }

    fn at(&self, omega: f64, now: u64) -> (f64, f64) {
        let t = now.saturating_sub(self.since) as f64 / 1000.0;
        let a = self.from - self.target;
        let b = self.speed + omega * a;
        let decay = (-omega * t).exp();
        (
            self.target + (a + b * t) * decay,
            (b - omega * (a + b * t)) * decay,
        )
    }
}

/// When the bar is shown, and how far it has slid in.
#[derive(Debug, Clone)]
pub struct Reveal {
    show_after: u64,
    hide_after: u64,
    slide_ms: u64,
    state: State,
    spring: Spring,
}

impl Reveal {
    pub fn new(show_after_ms: u32, hide_after_ms: u32, slide_ms: u32) -> Reveal {
        Reveal {
            show_after: show_after_ms as u64,
            hide_after: hide_after_ms as u64,
            slide_ms: slide_ms as u64,
            state: State::Hidden,
            spring: Spring::at_rest(0.0),
        }
    }

    /// New timings (the config was reloaded).
    pub fn set_timing(&mut self, show_after_ms: u32, hide_after_ms: u32, slide_ms: u32) {
        self.show_after = show_after_ms as u64;
        self.hide_after = hide_after_ms as u64;
        self.slide_ms = slide_ms as u64;
    }

    /// The bar is meant to be there: it is shown or waiting to hide.
    pub fn visible(&self) -> bool {
        matches!(self.state, State::Shown | State::Leaving(_))
    }

    /// Some of the bar is on screen: it is visible, or still sliding away.
    pub fn drawn(&self, now: u64) -> bool {
        self.visible() || self.shown(now) > 0.0
    }

    /// How much of the bar is in view, from 0 (hidden) to 1 (all of it).
    pub fn shown(&self, now: u64) -> f32 {
        self.motion(now).0 as f32
    }

    /// The bar is sliding.
    pub fn moving(&self, now: u64) -> bool {
        self.motion(now).1
    }

    /// Milliseconds until the pointer needs to be looked at again, or `None` when nothing is going on.
    pub fn poll_ms(&self, now: u64) -> Option<u32> {
        if self.moving(now) {
            return Some(POLL_ACTIVE_MS);
        }
        match self.state {
            State::Hidden => None,
            State::Waiting(_) | State::Leaving(_) => Some(POLL_ACTIVE_MS),
            State::Shown => Some(POLL_RESTING_MS),
        }
    }

    /// Hide it right away (a menu item was picked, the mode changed).
    pub fn hide(&mut self) {
        self.state = State::Hidden;
        self.spring = Spring::at_rest(0.0);
    }

    /// Show it, sliding in.
    pub fn show(&mut self, now: u64) {
        self.state = State::Leaving(now);
        self.retarget(now, 1.0);
    }

    /// Look at where the pointer is. True when the bar became visible or stopped being visible.
    pub fn update(&mut self, now: u64, at: Spot, held: bool) -> bool {
        let before = self.visible();
        self.state = match (self.state, at) {
            (State::Hidden | State::Waiting(_), Spot::Bar) => State::Shown,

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
        let after = self.visible();
        if before != after {
            self.retarget(now, f64::from(after));
        }
        before != after
    }

    fn omega(&self) -> Option<f64> {
        (self.slide_ms > 0).then(|| SETTLED_TO_ONE_PERCENT * 1000.0 / self.slide_ms as f64)
    }

    fn motion(&self, now: u64) -> (f64, bool) {
        let target = self.spring.target;
        let Some(omega) = self.omega() else {
            return (target, false);
        };
        let (x, speed) = self.spring.at(omega, now);
        if (x - target).abs() < REST_DISTANCE && speed.abs() < REST_SPEED {
            (target, false)
        } else {
            (x.clamp(0.0, 1.0), true)
        }
    }

    fn retarget(&mut self, now: u64, target: f64) {
        let (from, speed) = match self.omega() {
            Some(omega) => self.spring.at(omega, now),
            None => (target, 0.0),
        };
        self.spring = Spring {
            from,
            speed,
            target,
            since: now,
        };
    }
}

/// How far up the bar sits, in pixels (zero or less), when `shown` of it is in view.
pub fn offset(shown: f32, height: i32) -> i32 {
    -(((1.0 - shown.clamp(0.0, 1.0)) * height as f32).round() as i32)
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
/// Where the title starts when nothing is drawn before it.
pub const TITLE_COLUMN: i32 = 2;
const MAX_TAG: i32 = 24;
const TAG_GAP: i32 = 2;
const MIN_TITLE_ROOM: i32 = 8;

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
    /// The branch beside the buttons.
    pub tag: Rgb,
    /// Behind a button under the pointer.
    pub hover: Rgb,
    /// Behind the close button under the pointer, and its glyph.
    pub close_hover: Rgb,
    pub close_text: Rgb,
}

pub fn bar(
    title: &str,
    tag: &str,
    width: i32,
    start: i32,
    hover: Option<Button>,
    colors: &BarColors,
) -> (Vec<u8>, Vec<ButtonSpan>) {
    let width = width.max(1);
    let row = 1;
    let mut out = String::from("\x1b[?25l\x1b[2J");
    out += &bg(colors.bar);
    out += &format!("\x1b[{row};1H{}", " ".repeat(width as usize));

    let buttons = [Button::Minimize, Button::Maximize, Button::Close];
    let total = BUTTON_CELLS * buttons.len() as i32;
    let mut spans = Vec::new();
    let shown = if width >= total { buttons.len() } else { 0 };
    let mut x = width - BUTTON_CELLS * shown as i32;
    for &button in &buttons[..shown] {
        let (back, text) = match (hover == Some(button), button) {
            (true, Button::Close) => (colors.close_hover, colors.close_text),
            (true, _) => (colors.hover, colors.text),
            _ => (colors.bar, colors.text),
        };
        out += &format!(
            "\x1b[{row};{}H{}{}{}",
            x + 1,
            bg(back),
            fg(text),
            " ".repeat(BUTTON_CELLS as usize)
        );
        spans.push(ButtonSpan {
            button,
            x0: x,
            x1: x + BUTTON_CELLS,
        });
        x += BUTTON_CELLS;
    }

    let mut room = width - start - BUTTON_CELLS * shown as i32 - 1;
    let tag = clip(tag, MAX_TAG);
    let tag_cells = cells(&tag);
    if tag_cells > 0 && room - tag_cells - TAG_GAP >= MIN_TITLE_ROOM {
        let at = width - BUTTON_CELLS * shown as i32 - 1 - tag_cells;
        out += &format!(
            "\x1b[{row};{}H{}{}{tag}",
            at + 1,
            bg(colors.bar),
            fg(colors.tag)
        );
        room -= tag_cells + TAG_GAP;
    }
    if room >= 3 {
        let text = clip(title, room);
        debug_assert!(cells(&text) <= room);
        out += &format!(
            "\x1b[{row};{}H{}{}{text}",
            start + 1,
            bg(colors.bar),
            fg(colors.text)
        );
    }
    (out.into_bytes(), spans)
}

/// The column the title starts in when it has to begin `px` pixels or more from the window edge,
/// in a bar whose cells are `cell_w` wide and whose first cell starts at `left`.
pub fn title_column(px: i32, left: i32, cell_w: i32) -> i32 {
    let cell_w = cell_w.max(1);
    ((px - left + cell_w - 1) / cell_w).max(TITLE_COLUMN)
}

/// `pixels` (`0xRRGGBB`, row by row, `width` to a row) as rectangles with the top left corner at
/// `(x, y)`. Pixels in the color `back` are already there and are left out.
pub fn picture(pixels: &[u32], width: i32, x: i32, y: i32, back: Rgb) -> Vec<Fill> {
    let back = u32::from(back.r) << 16 | u32::from(back.g) << 8 | u32::from(back.b);
    let mut fills = Vec::new();
    for (row, line) in pixels.chunks(width.max(1) as usize).enumerate() {
        let mut at = 0;
        for run in line.chunk_by(|a, b| a == b) {
            let color = run[0];
            if color != back {
                fills.push(Fill {
                    rect: [x + at, y + row as i32, run.len() as i32, 1],
                    color: Rgb {
                        r: (color >> 16) as u8,
                        g: (color >> 8) as u8,
                        b: color as u8,
                    },
                });
            }
            at += run.len() as i32;
        }
    }
    fills
}

/// The picture on a button, drawn as rectangles and centered in `area` (`[x, y, w, h]` in pixels),
/// `size` pixels across and `thickness` thick.
pub fn icon(
    button: Button,
    maximized: bool,
    area: [i32; 4],
    size: i32,
    thickness: i32,
    color: Rgb,
) -> Vec<Fill> {
    let [ax, ay, aw, ah] = area;
    let size = size.max(3);
    let t = thickness.clamp(1, size / 2);
    let (x, y) = (ax + (aw - size) / 2, ay + (ah - size) / 2);
    let rect = |x, y, w, h| Fill {
        rect: [x, y, w, h],
        color,
    };
    let outline = |x, y, w, h| {
        vec![
            rect(x, y, w, t),
            rect(x, y + h - t, w, t),
            rect(x, y + t, t, h - 2 * t),
            rect(x + w - t, y + t, t, h - 2 * t),
        ]
    };
    match button {
        Button::Minimize => vec![rect(x, ay + (ah - t) / 2, size, t)],
        Button::Maximize if !maximized => outline(x, y, size, size),
        Button::Maximize => {
            let d = (size / 5).max(t + 1);
            let front = size - d;
            let mut out = outline(x, y + d, front, front);
            out.push(rect(x + d, y, front, t));
            out.push(rect(x + size - t, y + t, t, front - t));
            out
        }
        Button::Close => (0..size)
            .flat_map(|i| {
                let dx = i * (size - t) / (size - 1);
                [
                    rect(x + dx, y + i, t, 1),
                    rect(x + size - t - dx, y + i, t, 1),
                ]
            })
            .collect(),
    }
}

/// Which button is under cell column `x`.
pub fn button_at(spans: &[ButtonSpan], x: i32) -> Option<Button> {
    spans
        .iter()
        .find(|s| x >= s.x0 && x < s.x1)
        .map(|s| s.button)
}

/// Where the bar is, in pixels, for turning a pointer position into a button.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct BarMetrics {
    pub height: i32,
    pub cell_w: i32,
    pub left: i32,
}

/// The button under the pixel `(x, y)`, if the bar is up and the pixel is on a button.
pub fn button_under(
    spans: &[ButtonSpan],
    metrics: &BarMetrics,
    visible: bool,
    x: i32,
    y: i32,
) -> Option<Button> {
    if !visible || y < 0 || y >= metrics.height {
        return None;
    }
    button_at(spans, (x - metrics.left).div_euclid(metrics.cell_w.max(1)))
}

/// What a click on a button asks the window to do.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SysCommand {
    Minimize,
    Maximize,
    Restore,
    Close,
}

/// A click that was pressed on `pressed` and let go over `released_on`.
pub fn click(pressed: Button, released_on: Option<Button>, maximized: bool) -> Option<SysCommand> {
    if released_on != Some(pressed) {
        return None;
    }
    Some(match pressed {
        Button::Minimize => SysCommand::Minimize,
        Button::Maximize if maximized => SysCommand::Restore,
        Button::Maximize => SysCommand::Maximize,
        Button::Close => SysCommand::Close,
    })
}

/// Where the pointer counts as being for the bar. Windows draws the Snap Layouts flyout in a window
/// of its own, so a pointer that went from the maximize button into the flyout (`snap`, in the
/// window, inside its frame) still belongs to the button and keeps the bar up.
pub fn bar_pointer(
    over_window: bool,
    inside_frame: bool,
    snap: Option<(i32, i32)>,
    at: (i32, i32),
) -> Option<(i32, i32)> {
    if over_window {
        Some(at)
    } else if inside_frame {
        snap
    } else {
        None
    }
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
        Reveal::new(350, 600, 0)
    }

    fn sliding() -> Reveal {
        Reveal::new(0, 250, 160)
    }

    fn shown_at(r: &mut Reveal, now: u64) {
        r.update(now, Spot::Edge, false);
        assert!(r.update(now, Spot::Edge, false));
    }

    #[test]
    fn moving_past_the_edge_shows_nothing() {
        let mut r = reveal();
        r.update(0, Spot::Edge, false);
        assert!(!r.update(200, Spot::Away, false));
        assert_eq!(r.poll_ms(200), None);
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
        assert!(!r.update(5000, Spot::Edge, false));
        assert!(r.visible());
    }

    #[test]
    fn the_bar_waits_before_it_hides_and_comes_back_if_you_do() {
        let mut r = reveal();
        r.update(0, Spot::Edge, false);
        r.update(400, Spot::Edge, false);
        assert!(r.visible());
        assert!(!r.update(1000, Spot::Away, false));
        assert!(!r.update(1500, Spot::Away, false));
        assert!(r.visible());
        assert!(!r.update(1550, Spot::Bar, false));
        assert!(!r.update(1600, Spot::Away, false));
        assert!(!r.update(2100, Spot::Away, false));
        assert!(r.visible());
        assert!(r.update(2200, Spot::Away, false));
        assert!(!r.visible());
        assert_eq!(r.poll_ms(2200), None);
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
        let mut r = reveal();
        assert!(!r.update(0, Spot::Edge, true));
        assert!(!r.update(1000, Spot::Edge, true));
        assert_eq!(r.poll_ms(1000), None);
        r.update(2000, Spot::Edge, false);
        r.update(2100, Spot::Edge, true);
        assert!(!r.update(2500, Spot::Edge, true));
        assert!(!r.visible());
    }

    #[test]
    fn a_held_button_does_not_hide_a_shown_bar() {
        let mut r = reveal();
        r.update(0, Spot::Edge, false);
        r.update(350, Spot::Edge, false);
        assert!(!r.update(400, Spot::Bar, true));
        assert!(r.visible());
    }

    #[test]
    fn zero_delays_are_allowed() {
        let mut r = Reveal::new(0, 0, 0);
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
        assert_eq!(r.shown(10), 1.0);
        r.hide();
        assert!(!r.visible() && !r.drawn(10) && r.poll_ms(10).is_none());
    }

    #[test]
    fn staying_just_below_the_bar_keeps_it() {
        let mut r = sliding();
        shown_at(&mut r, 0);
        for t in (100..10_000).step_by(100) {
            assert!(!r.update(t, Spot::Near, false));
        }
        assert!(r.visible());
        r.update(10_000, Spot::Away, false);
        assert!(!r.update(10_500, Spot::Near, false));
        assert!(!r.update(20_000, Spot::Near, false));
        assert!(r.visible());
    }

    #[test]
    fn the_bar_slides_in_smoothly_and_ends_exactly_shown() {
        let mut r = sliding();
        shown_at(&mut r, 0);
        assert_eq!(r.shown(0), 0.0);
        assert!(r.drawn(0) && r.moving(0));
        let mut last = 0.0;
        for t in 1..=500 {
            let now = r.shown(t);
            assert!(now >= last && now <= 1.0, "{t} ms: {last} -> {now}");
            assert!(now - last < 0.02, "{t} ms: a jump from {last} to {now}");
            last = now;
        }
        assert_eq!(r.shown(500), 1.0);
        assert!(!r.moving(500));
        assert!(r.shown(40) > 0.3 && r.shown(40) < 0.7);
        assert!(r.shown(160) > 0.95);
    }

    #[test]
    fn the_bar_slides_out_and_is_gone_afterwards() {
        let mut r = sliding();
        shown_at(&mut r, 0);
        r.update(1000, Spot::Away, false);
        assert!(r.update(1250, Spot::Away, false));
        assert!(!r.visible());
        assert!(r.drawn(1250), "still sliding away");
        let mut last = 1.0;
        for t in 1251..=1900 {
            let now = r.shown(t);
            assert!(now <= last && now >= 0.0, "{t} ms: {last} -> {now}");
            last = now;
        }
        assert_eq!(r.shown(1900), 0.0);
        assert!(!r.drawn(1900));
        assert_eq!(r.poll_ms(1900), None);
    }

    #[test]
    fn turning_around_mid_slide_continues_from_where_it_is() {
        let mut r = Reveal::new(0, 0, 160);
        shown_at(&mut r, 0);
        let before = r.shown(60);
        r.update(60, Spot::Away, false);
        assert!(r.update(60, Spot::Away, false));
        assert!((r.shown(60) - before).abs() < 1e-6);
        let mut peak = before;
        for t in 61..=400 {
            let now = r.shown(t);
            assert!((0.0..=1.0).contains(&now));
            peak = peak.max(now);
        }
        assert!(peak < before + 0.12, "overshot from {before} to {peak}");
        assert_eq!(r.shown(400), 0.0);
        assert!(r.update(400, Spot::Bar, false));
        assert!(r.visible() && r.shown(400) < 1e-3);
        assert_eq!(r.shown(900), 1.0);
    }

    #[test]
    fn pointing_at_a_bar_that_is_sliding_away_brings_it_back() {
        let mut r = Reveal::new(0, 0, 160);
        shown_at(&mut r, 0);
        r.update(500, Spot::Away, false);
        assert!(r.update(500, Spot::Away, false));
        let mid = r.shown(530);
        assert!(mid > 0.1 && mid < 1.0, "{mid}");
        assert!(r.update(530, Spot::Bar, false));
        assert!(r.visible());
        assert!((r.shown(530) - mid).abs() < 1e-6);
        assert_eq!(r.shown(1200), 1.0);
    }

    #[test]
    fn no_slide_time_means_it_jumps() {
        let mut r = Reveal::new(0, 0, 0);
        shown_at(&mut r, 0);
        assert_eq!(r.shown(0), 1.0);
        assert!(!r.moving(0));
        r.update(5, Spot::Away, false);
        r.update(5, Spot::Away, false);
        assert_eq!(r.shown(5), 0.0);
        assert!(!r.drawn(5));
    }

    #[test]
    fn the_slide_time_can_change_while_running() {
        let mut r = Reveal::new(0, 0, 160);
        shown_at(&mut r, 0);
        r.set_timing(0, 0, 0);
        assert_eq!(r.shown(10), 1.0);
        r.set_timing(0, 0, 400);
        assert!(r.shown(10) <= 1.0);
    }

    #[test]
    fn the_wait_between_looks_follows_what_is_going_on() {
        let mut r = Reveal::new(100, 200, 160);
        assert_eq!(r.poll_ms(0), None);
        r.update(0, Spot::Edge, false);
        assert_eq!(r.poll_ms(10), Some(POLL_ACTIVE_MS));
        r.update(100, Spot::Edge, false);
        assert_eq!(r.poll_ms(100), Some(POLL_ACTIVE_MS), "sliding in");
        assert_eq!(r.poll_ms(2000), Some(POLL_RESTING_MS), "sitting there");
        r.update(2000, Spot::Away, false);
        assert_eq!(r.poll_ms(2050), Some(POLL_ACTIVE_MS), "about to leave");
    }

    #[test]
    fn the_offset_moves_the_bar_up_by_what_is_out_of_view() {
        assert_eq!(offset(1.0, 32), 0);
        assert_eq!(offset(0.0, 32), -32);
        assert_eq!(offset(0.5, 32), -16);
        assert_eq!(offset(2.0, 32), 0);
        assert_eq!(offset(-1.0, 32), -32);
        assert_eq!(offset(0.25, 33), -25);
    }

    fn zones() -> Zones {
        Zones {
            width: 800,
            bar: 32,
            edge: 6,
            near: 10,
        }
    }

    #[test]
    fn the_spot_depends_on_where_the_bar_is() {
        let z = zones();
        assert_eq!(spot(&z, false, 0, 100, 0), Spot::Edge);
        assert_eq!(spot(&z, false, 0, 100, 5), Spot::Edge);
        assert_eq!(spot(&z, false, 0, 100, 6), Spot::Away);
        assert_eq!(spot(&z, true, 32, 100, 0), Spot::Bar);
        assert_eq!(spot(&z, true, 32, 100, 31), Spot::Bar);
        assert_eq!(spot(&z, true, 32, 100, 32), Spot::Near);
        assert_eq!(spot(&z, true, 32, 100, 41), Spot::Near);
        assert_eq!(spot(&z, true, 32, 100, 42), Spot::Away);
    }

    #[test]
    fn a_bar_on_its_way_out_still_counts_as_the_bar() {
        let z = zones();
        assert_eq!(spot(&z, false, 20, 100, 19), Spot::Bar);
        assert_eq!(spot(&z, false, 20, 100, 20), Spot::Away);
        assert_eq!(spot(&z, false, 3, 100, 4), Spot::Edge);
    }

    #[test]
    fn outside_the_window_is_away() {
        let z = zones();
        for (x, y) in [(-1, 3), (800, 3), (100, -1), (-5, -5)] {
            assert_eq!(spot(&z, true, 32, x, y), Spot::Away, "{x},{y}");
        }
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
            tag: Rgb {
                r: 90,
                g: 160,
                b: 250,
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

    fn draw(title: &str, width: i32, hover: Option<Button>) -> (Terminal, Vec<ButtonSpan>) {
        draw_tagged(title, "", width, hover)
    }

    fn draw_tagged(
        title: &str,
        tag: &str,
        width: i32,
        hover: Option<Button>,
    ) -> (Terminal, Vec<ButtonSpan>) {
        let (bytes, spans) = bar(title, tag, width, TITLE_COLUMN, hover, &colors());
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
    fn the_title_starts_after_what_is_drawn_before_it() {
        assert_eq!(title_column(0, 0, 8), TITLE_COLUMN);
        assert_eq!(title_column(34, 0, 8), 5);
        assert_eq!(title_column(32, 0, 8), 4);
        assert_eq!(title_column(32, -3, 8), 5);
        let (bytes, _) = bar("name", "", 60, 5, None, &colors());
        let cfg = Config::default();
        let mut t = Terminal::new(&cfg, GridSize { cols: 60, rows: 1 });
        t.feed(&bytes, &Theme::from_config(&cfg.colors), (8, 16));
        assert!(row(&t).starts_with("     name "), "{:?}", row(&t));
    }

    #[test]
    fn a_picture_becomes_runs_of_one_color_without_the_background() {
        let back = Rgb { r: 1, g: 2, b: 3 };
        let (b, x, y) = (0x010203, 0xff0000, 0x00ff00);
        let fills = picture(&[b, x, x, y, b, b, b, b], 4, 10, 20, back);
        let got: Vec<([i32; 4], u8, u8)> = fills
            .iter()
            .map(|f| (f.rect, f.color.r, f.color.g))
            .collect();
        assert_eq!(got, [([11, 20, 2, 1], 255, 0), ([13, 20, 1, 1], 0, 255)]);
        assert!(picture(&[], 0, 0, 0, back).is_empty());
    }

    #[test]
    fn the_bar_shows_the_title_and_three_buttons_at_the_right() {
        let (t, spans) = draw("mittens · bash", 60, None);
        let text = row(&t);
        assert!(text.contains("mittens · bash"), "{text:?}");
        assert!(text.starts_with("  mittens"), "{text:?}");
        assert_eq!(spans.len(), 3);
        assert_eq!(
            spans.iter().map(|s| s.button).collect::<Vec<_>>(),
            [Button::Minimize, Button::Maximize, Button::Close]
        );
        assert_eq!(spans[2].x1, 60);
        assert_eq!(spans[1].x1, spans[2].x0);
        assert_eq!(spans[0].x1, spans[1].x0);
    }

    fn fg_at(t: &Terminal, x: usize) -> alacritty_terminal::vte::ansi::Color {
        t.term.grid()[Point::new(Line(0), Column(x))].fg
    }

    #[test]
    fn the_branch_sits_just_left_of_the_buttons() {
        let (t, _) = draw_tagged("mittens · zsh", "main", 80, None);
        let text = row(&t);
        let at = text
            .chars()
            .collect::<Vec<_>>()
            .windows(4)
            .position(|w| w == ['m', 'a', 'i', 'n'])
            .expect("branch shown");
        assert_eq!(at + 4 + 1 + BUTTON_CELLS as usize * 3, 80, "{text:?}");
        assert!(text.starts_with("  mittens · zsh"), "{text:?}");
        let blue = alacritty_terminal::vte::ansi::Color::Spec(colors().tag);
        assert_eq!(fg_at(&t, at), blue);
        assert_ne!(fg_at(&t, 3), blue);
    }

    #[test]
    fn no_branch_leaves_the_bar_as_it_was() {
        let (a, _) = draw_tagged("mittens · zsh", "", 80, None);
        let (b, _) = draw("mittens · zsh", 80, None);
        assert_eq!(row(&a), row(&b));
    }

    #[test]
    fn a_long_title_is_cut_before_it_reaches_the_branch() {
        let long = "t".repeat(200);
        let (t, _) = draw_tagged(&long, "main", 80, None);
        let text = row(&t);
        let chars: Vec<char> = text.chars().collect();
        let ellipsis = chars.iter().position(|&c| c == '…').expect("cut title");
        let tag_at = chars
            .windows(4)
            .position(|w| w == ['m', 'a', 'i', 'n'])
            .unwrap();
        assert!(ellipsis + 1 + TAG_GAP as usize <= tag_at, "{text:?}");
    }

    #[test]
    fn a_narrow_bar_drops_the_branch_and_keeps_the_title() {
        let (t, _) = draw_tagged("mittens · zsh", "main", 34, None);
        let text = row(&t);
        assert!(!text.contains("main"), "{text:?}");
        assert!(text.contains("mittens"), "{text:?}");
    }

    #[test]
    fn a_long_branch_is_cut_and_control_characters_are_cleaned() {
        let (t, _) = draw_tagged("zsh", &format!("feat/{}", "y".repeat(80)), 120, None);
        let text = row(&t);
        assert!(text.contains("feat/yyyy"), "{text:?}");
        assert!(text.contains('…'), "{text:?}");
        let (t, _) = draw_tagged("zsh", "a\x1b[31mb", 120, None);
        assert!(!row(&t).contains('\x1b'));
    }

    #[test]
    fn the_branch_never_reaches_the_buttons() {
        for width in 1..140 {
            let (t, spans) = draw_tagged("mittens · zsh", "release/very-long-branch", width, None);
            let text = row(&t);
            if let Some(first) = spans.first() {
                let left: String = text.chars().take(first.x0 as usize).collect();
                assert!(left.chars().count() <= width as usize, "{width}");
            }
            assert_eq!(text.chars().count(), width as usize, "{width}");
        }
    }

    fn extent(fills: &[Fill]) -> [i32; 4] {
        let x0 = fills.iter().map(|f| f.rect[0]).min().unwrap();
        let y0 = fills.iter().map(|f| f.rect[1]).min().unwrap();
        let x1 = fills.iter().map(|f| f.rect[0] + f.rect[2]).max().unwrap();
        let y1 = fills.iter().map(|f| f.rect[1] + f.rect[3]).max().unwrap();
        [x0, y0, x1, y1]
    }

    #[test]
    fn every_icon_is_centered_in_its_button() {
        let white = Rgb {
            r: 255,
            g: 255,
            b: 255,
        };
        for (w, h) in [(46, 32), (60, 32), (75, 40), (61, 33)] {
            for (size, thick) in [(10, 1), (12, 1), (15, 2), (9, 1)] {
                for (button, maximized) in [
                    (Button::Minimize, false),
                    (Button::Maximize, false),
                    (Button::Maximize, true),
                    (Button::Close, false),
                ] {
                    let fills = icon(button, maximized, [100, 0, w, h], size, thick, white);
                    let [x0, y0, x1, y1] = extent(&fills);
                    assert_eq!(x1 - x0, size, "{button:?} {maximized} width");
                    assert!(
                        ((x0 + x1) - (200 + w)).abs() <= 1,
                        "{button:?} off-center horizontally in {w}x{h}: {x0}..{x1}"
                    );
                    let tall = if button == Button::Minimize {
                        thick
                    } else {
                        size
                    };
                    assert_eq!(y1 - y0, tall, "{button:?} height");
                    assert!(
                        ((y0 + y1) - h).abs() <= 1,
                        "{button:?} off-center vertically in {w}x{h}: {y0}..{y1}"
                    );
                }
            }
        }
    }

    #[test]
    fn the_maximize_square_becomes_two_squares_when_maximized() {
        let c = Rgb { r: 1, g: 2, b: 3 };
        let area = [0, 0, 46, 32];
        let one = icon(Button::Maximize, false, area, 10, 1, c);
        let two = icon(Button::Maximize, true, area, 10, 1, c);
        assert_eq!(one.len(), 4);
        assert_eq!(two.len(), 6);
        assert!(one.iter().chain(&two).all(|f| f.color == c));
    }

    #[test]
    fn the_cross_has_two_mirrored_diagonals() {
        let c = Rgb { r: 1, g: 2, b: 3 };
        let fills = icon(Button::Close, false, [0, 0, 46, 32], 10, 1, c);
        assert_eq!(fills.len(), 20);
        let (a, b) = (fills[0].rect, fills[1].rect);
        assert_eq!(a[1], b[1]);
        assert_eq!(a[0] + b[0], 2 * 18 + 9);
    }

    #[test]
    fn the_title_is_cut_before_it_reaches_the_buttons() {
        let long = "a very long window title that cannot possibly fit in this bar";
        let (t, spans) = draw(long, 40, None);
        let text = row(&t);
        assert!(text.contains('…'), "{text:?}");
        let first_button = spans[0].x0 as usize;
        let title_end = text.chars().position(|c| c == '…').unwrap();
        assert!(title_end < first_button, "{text:?}");
    }

    #[test]
    fn a_very_narrow_bar_has_no_buttons_and_does_not_panic() {
        for w in [1, 2, 5, 10, 17] {
            let (t, spans) = draw("title", w, None);
            assert!(spans.is_empty(), "width {w}");
            assert_eq!(t.term.columns(), w as usize);
        }
        let (_, spans) = draw("title", 18, None);
        assert_eq!(spans.len(), 3);
    }

    #[test]
    fn the_hovered_button_is_lit_and_close_turns_red() {
        use alacritty_terminal::vte::ansi::Color;
        let rgb = |c: Rgb| Color::Spec(c);
        let (t, spans) = draw("x", 60, Some(Button::Maximize));
        assert_eq!(bg_at(&t, spans[1].x0 as usize + 1), rgb(colors().hover));
        assert_eq!(bg_at(&t, spans[2].x0 as usize + 1), rgb(colors().bar));
        let (t, spans) = draw("x", 60, Some(Button::Close));
        assert_eq!(
            bg_at(&t, spans[2].x0 as usize + 1),
            rgb(colors().close_hover)
        );
        assert_eq!(bg_at(&t, spans[1].x0 as usize + 1), rgb(colors().bar));
    }

    #[test]
    fn button_at_finds_the_button_under_a_cell() {
        let (_, spans) = draw("x", 60, None);
        assert_eq!(button_at(&spans, 10), None);
        assert_eq!(button_at(&spans, spans[0].x0), Some(Button::Minimize));
        assert_eq!(button_at(&spans, spans[1].x1 - 1), Some(Button::Maximize));
        assert_eq!(button_at(&spans, 59), Some(Button::Close));
        assert_eq!(button_at(&spans, 60), None);
    }

    fn metrics() -> BarMetrics {
        BarMetrics {
            height: 32,
            cell_w: 10,
            left: 4,
        }
    }

    fn pixel_in(span: &ButtonSpan) -> i32 {
        metrics().left + span.x0 * metrics().cell_w + metrics().cell_w / 2
    }

    #[test]
    fn button_under_maps_pixels_to_buttons() {
        let (_, spans) = draw("x", 60, None);
        let m = metrics();
        assert_eq!(
            button_under(&spans, &m, true, pixel_in(&spans[0]), 10),
            Some(Button::Minimize)
        );
        assert_eq!(
            button_under(&spans, &m, true, pixel_in(&spans[1]), 10),
            Some(Button::Maximize)
        );
        assert_eq!(
            button_under(&spans, &m, true, pixel_in(&spans[2]), 10),
            Some(Button::Close)
        );
        assert_eq!(button_under(&spans, &m, true, 100, 10), None);
    }

    #[test]
    fn button_under_knows_the_edges_of_a_button() {
        let (_, spans) = draw("x", 60, None);
        let m = metrics();
        let first = m.left + spans[1].x0 * m.cell_w;
        let last = m.left + spans[1].x1 * m.cell_w - 1;
        assert_eq!(
            button_under(&spans, &m, true, first, 0),
            Some(Button::Maximize)
        );
        assert_eq!(
            button_under(&spans, &m, true, last, m.height - 1),
            Some(Button::Maximize)
        );
        assert_eq!(
            button_under(&spans, &m, true, first - 1, 0),
            Some(Button::Minimize)
        );
        assert_eq!(
            button_under(&spans, &m, true, last + 1, 0),
            Some(Button::Close)
        );
        assert_eq!(button_under(&spans, &m, true, first, -1), None);
        assert_eq!(button_under(&spans, &m, true, first, m.height), None);
    }

    #[test]
    fn button_under_finds_nothing_while_the_bar_is_away() {
        let (_, spans) = draw("x", 60, None);
        assert_eq!(
            button_under(&spans, &metrics(), false, pixel_in(&spans[1]), 10),
            None
        );
    }

    #[test]
    fn button_under_left_of_the_cells_is_no_button() {
        let (_, spans) = draw("x", 60, None);
        assert_eq!(button_under(&spans, &metrics(), true, -50, 10), None);
    }

    #[test]
    fn button_under_survives_a_zero_cell_width() {
        let (_, spans) = draw("x", 60, None);
        let m = BarMetrics {
            cell_w: 0,
            ..metrics()
        };
        assert_eq!(button_under(&spans, &m, true, 1000, 10), None);
        assert!(button_under(&spans, &m, true, 59 + m.left, 10).is_some());
    }

    #[test]
    fn a_click_runs_the_command_of_its_button() {
        let on = |b| click(b, Some(b), false);
        assert_eq!(on(Button::Minimize), Some(SysCommand::Minimize));
        assert_eq!(on(Button::Maximize), Some(SysCommand::Maximize));
        assert_eq!(on(Button::Close), Some(SysCommand::Close));
    }

    #[test]
    fn the_maximize_button_restores_a_maximized_window() {
        assert_eq!(
            click(Button::Maximize, Some(Button::Maximize), true),
            Some(SysCommand::Restore)
        );
        assert_eq!(
            click(Button::Minimize, Some(Button::Minimize), true),
            Some(SysCommand::Minimize)
        );
        assert_eq!(
            click(Button::Close, Some(Button::Close), true),
            Some(SysCommand::Close)
        );
    }

    #[test]
    fn letting_go_somewhere_else_is_no_click() {
        assert_eq!(click(Button::Close, None, false), None);
        assert_eq!(click(Button::Close, Some(Button::Maximize), false), None);
        assert_eq!(click(Button::Maximize, Some(Button::Close), true), None);
        assert_eq!(click(Button::Minimize, Some(Button::Maximize), false), None);
    }

    #[test]
    fn a_pointer_over_the_window_is_where_it_is() {
        assert_eq!(bar_pointer(true, true, Some((9, 9)), (3, 4)), Some((3, 4)));
        assert_eq!(bar_pointer(true, false, None, (3, 4)), Some((3, 4)));
    }

    #[test]
    fn a_pointer_in_the_flyout_stays_on_the_maximize_button() {
        assert_eq!(
            bar_pointer(false, true, Some((900, 12)), (880, 200)),
            Some((900, 12))
        );
    }

    #[test]
    fn a_pointer_over_another_window_is_gone_unless_it_came_from_the_button() {
        assert_eq!(bar_pointer(false, true, None, (50, 50)), None);
        assert_eq!(bar_pointer(false, false, None, (50, 50)), None);
    }

    #[test]
    fn a_pointer_that_left_the_frame_is_gone_even_after_the_button() {
        assert_eq!(
            bar_pointer(false, false, Some((900, 12)), (2000, 900)),
            None
        );
    }

    #[test]
    fn the_flyout_pointer_keeps_the_bar_up() {
        let (_, spans) = draw("x", 60, None);
        let m = metrics();
        let on_button = (pixel_in(&spans[1]), 10);
        let held = bar_pointer(false, true, Some(on_button), (on_button.0, 300)).unwrap();
        let zones = Zones {
            width: 700,
            bar: 32,
            edge: 6,
            near: 10,
        };
        assert_eq!(spot(&zones, true, 32, held.0, held.1), Spot::Bar);
        assert_eq!(
            button_under(&spans, &m, true, held.0, held.1),
            Some(Button::Maximize)
        );
        let mut r = sliding();
        shown_at(&mut r, 0);
        for t in (0..3000).step_by(10) {
            assert!(!r.update(t, spot(&zones, true, 32, held.0, held.1), false));
        }
        assert!(r.visible());
    }
}
