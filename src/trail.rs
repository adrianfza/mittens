//! The cursor trail, like kitty's `cursor_trail` (see kitty/cursor_trail.c).
//!
//! When the cursor jumps, a quadrilateral stretches from where it was to
//! where it is: its four corners chase the new cursor position, the ones at
//! the front of the movement quickly and the ones at the back slowly, so the
//! shape smears out and then catches up. This file is only the maths (no
//! drawing, no clock), so it can be tested anywhere; the renderers draw the
//! rectangles from [`fill`].
//!
//! The rules are kitty's:
//! - a new cursor position only counts once the cursor has stayed there for
//!   `cursor_trail` milliseconds, so a program that jumps the cursor around
//!   while it redraws doesn't smear;
//! - jumps of at most `cursor_trail_start_threshold` cells get no trail;
//! - moving to another pane always gets one;
//! - while a trail is running, it just follows the cursor.

use crate::config::{Config, TrailColor};

/// A rectangle in window pixels.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct PxRect {
    pub x: f32,
    pub y: f32,
    pub w: f32,
    pub h: f32,
}

impl PxRect {
    /// Top-left, top-right, bottom-right, bottom-left.
    fn corners(&self) -> [(f32, f32); 4] {
        [
            (self.x, self.y),
            (self.x + self.w, self.y),
            (self.x + self.w, self.y + self.h),
            (self.x, self.y + self.h),
        ]
    }

    /// A rectangle at most `thickness` wide and high around the middle of
    /// this one. A trail between two of these is a thin line.
    pub fn thin(&self, thickness: f32) -> PxRect {
        let (w, h) = (self.w.min(thickness), self.h.min(thickness));
        PxRect {
            x: self.x + (self.w - w) / 2.0,
            y: self.y + (self.h - h) / 2.0,
            w,
            h,
        }
    }

    /// The pixels it covers, rounded outward.
    pub fn pixels(&self) -> [i32; 4] {
        let (x0, y0) = (self.x.floor() as i32, self.y.floor() as i32);
        let (x1, y1) = (
            (self.x + self.w).ceil() as i32,
            (self.y + self.h).ceil() as i32,
        );
        [x0, y0, x1 - x0, y1 - y0]
    }
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct TrailConfig {
    /// A cursor position counts after the cursor stayed there this long (seconds).
    pub delay: f64,
    /// Seconds the leading corners take to catch up.
    pub decay_fast: f32,
    /// Seconds the trailing corners take to catch up.
    pub decay_slow: f32,
    /// Jumps of at most this many cells (in both directions) get no trail.
    pub threshold: f32,
    /// How thick the trail is, in pixels at 100% scaling; 0 follows the whole cursor.
    pub thickness: f32,
    /// Fixed color, or the cursor color when `None`.
    pub color: Option<(u8, u8, u8)>,
}

impl TrailConfig {
    /// `None` when the trail is switched off (`cursor_trail = 0`).
    pub fn from_config(cfg: &Config) -> Option<TrailConfig> {
        if cfg.cursor.trail == 0 {
            return None;
        }
        Some(TrailConfig {
            delay: cfg.cursor.trail as f64 / 1000.0,
            decay_fast: cfg.cursor.trail_decay[0],
            decay_slow: cfg.cursor.trail_decay[1],
            threshold: cfg.cursor.trail_start_threshold as f32,
            thickness: cfg.cursor.trail_thickness as f32,
            color: match cfg.cursor.trail_color {
                TrailColor::Cursor => None,
                TrailColor::Rgb(h) => Some((h.r, h.g, h.b)),
            },
        })
    }
}

/// The four corners of the trail: top-left, top-right, bottom-right, bottom-left.
pub type Quad = [(f32, f32); 4];

/// Within this many pixels of the cursor the trail is done.
const DONE: f32 = 0.5;

pub struct CursorTrail {
    cfg: TrailConfig,
    /// Where the cursor is right now, and since when.
    seen: Option<PxRect>,
    seen_at: f64,
    /// Where the trail is going: the last position that stayed long enough.
    target: Option<PxRect>,
    /// What the target belongs to (a pane): moving to another one always gets a trail.
    context: u64,
    corners: Quad,
    active: bool,
    stepped_at: f64,
}

impl CursorTrail {
    pub fn new(cfg: TrailConfig) -> Self {
        CursorTrail {
            cfg,
            seen: None,
            seen_at: 0.0,
            target: None,
            context: 0,
            corners: [(0.0, 0.0); 4],
            active: false,
            stepped_at: 0.0,
        }
    }

    pub fn config(&self) -> &TrailConfig {
        &self.cfg
    }

    /// Is a trail showing, or about to start (so another frame is needed soon)?
    pub fn animating(&self) -> bool {
        self.active || self.seen != self.target
    }

    /// Forget where the cursor was: the next position appears without a
    /// trail. For things that move everything at once (resize, other tab).
    pub fn snap(&mut self) {
        self.seen = None;
        self.target = None;
        self.active = false;
    }

    /// Tell it where the cursor is now (`None`: no cursor to show).
    /// `context` says which pane it is in, `cell` is the size of a cell in
    /// pixels and `now` the time in seconds.
    pub fn observe(&mut self, cursor: Option<PxRect>, context: u64, cell: (f32, f32), now: f64) {
        let Some(new) = cursor else {
            self.snap();
            return;
        };
        if self.seen != Some(new) {
            self.seen = Some(new);
            self.seen_at = now;
        }
        if self.target == Some(new) || now - self.seen_at < self.cfg.delay {
            return;
        }
        // The cursor has stayed here long enough: it is the new target.
        match self.target {
            None => self.corners = new.corners(),
            Some(old) => {
                let jump_x = (new.x - old.x).abs() / cell.0.max(1.0);
                let jump_y = (new.y - old.y).abs() / cell.1.max(1.0);
                let far = jump_x > self.cfg.threshold + 1e-3 || jump_y > self.cfg.threshold + 1e-3;
                if self.active {
                    // Still smearing: keep going toward the new place.
                } else if far || context != self.context {
                    self.active = true;
                    self.stepped_at = now;
                } else {
                    self.corners = new.corners();
                }
            }
        }
        self.target = Some(new);
        self.context = context;
    }

    /// Move the corners for the time passed since the last call. Returns
    /// whether the trail is still showing.
    pub fn step(&mut self, now: f64) -> bool {
        if !self.active {
            return false;
        }
        let Some(t) = self.target else {
            self.active = false;
            return false;
        };
        let dt = (now - self.stepped_at).max(0.0) as f32;
        self.stepped_at = now;
        let goal = t.corners();
        let center = (t.x + t.w / 2.0, t.y + t.h / 2.0);

        // Which way is the cursor going? From the middle of the trail to the cursor.
        let mid = (
            self.corners.iter().map(|c| c.0).sum::<f32>() / 4.0,
            self.corners.iter().map(|c| c.1).sum::<f32>() / 4.0,
        );
        let dir = (center.0 - mid.0, center.1 - mid.1);
        let len = dir.0.hypot(dir.1);
        // How far each corner sticks out toward where the cursor is going.
        let lead: [f32; 4] = std::array::from_fn(|i| {
            if len > 1e-3 {
                ((goal[i].0 - center.0) * dir.0 + (goal[i].1 - center.1) * dir.1) / len
            } else {
                0.0
            }
        });
        let lo = lead.iter().copied().fold(f32::MAX, f32::min);
        let hi = lead.iter().copied().fold(f32::MIN, f32::max);

        let fast = self.cfg.decay_fast.max(1e-3);
        let slow = self.cfg.decay_slow.max(fast);
        let mut done = true;
        for i in 0..4 {
            // The corner furthest ahead catches up in `fast`, the one furthest
            // behind in `slow`, the others in between (all `slow` when none leads).
            let decay = if hi - lo > 1e-3 {
                slow + (fast - slow) * (lead[i] - lo) / (hi - lo)
            } else {
                slow
            };
            let a = 1.0 - (-10.0 * dt / decay).exp2();
            let c = &mut self.corners[i];
            c.0 += (goal[i].0 - c.0) * a;
            c.1 += (goal[i].1 - c.1) * a;
            if (goal[i].0 - c.0).abs() > DONE || (goal[i].1 - c.1).abs() > DONE {
                done = false;
            }
        }
        if done {
            self.corners = goal;
            self.active = false;
        }
        self.active
    }

    /// The shape to draw, while there is a trail.
    pub fn quad(&self) -> Option<Quad> {
        self.active.then_some(self.corners)
    }

    /// Is a trail showing right now?
    pub fn active_now(&self) -> bool {
        self.active
    }
}

/// The pixels inside `quad` as rectangles `[x, y, w, h]`, clipped to a
/// window of `size` pixels. A pixel is inside when its center is. `hole`
/// (the cursor itself) is left out, so the cursor is never painted over.
/// Rows with the same extent are joined, so a stretched rectangle is one entry.
pub fn fill(quad: &Quad, size: (i32, i32), hole: Option<[i32; 4]>) -> Vec<[i32; 4]> {
    let top = quad.iter().map(|c| c.1).fold(f32::MAX, f32::min);
    let bottom = quad.iter().map(|c| c.1).fold(f32::MIN, f32::max);
    if !(top.is_finite() && bottom.is_finite()) {
        return Vec::new();
    }
    let first = (top.floor() as i32).max(0);
    let last = (bottom.ceil() as i32).min(size.1);
    let mut out: Vec<[i32; 4]> = Vec::new();
    for y in first..last {
        let yc = y as f32 + 0.5;
        let mut lo = f32::MAX;
        let mut hi = f32::MIN;
        for i in 0..4 {
            let (p, q) = (quad[i], quad[(i + 1) % 4]);
            // Half-open, so a corner exactly on the row isn't counted twice.
            if (p.1 <= yc) != (q.1 <= yc) {
                let x = p.0 + (yc - p.1) / (q.1 - p.1) * (q.0 - p.0);
                lo = lo.min(x);
                hi = hi.max(x);
            }
        }
        if lo > hi {
            continue;
        }
        let x0 = ((lo - 0.5).ceil() as i32).max(0);
        let x1 = ((hi - 0.5).ceil() as i32).min(size.0);
        if x1 <= x0 {
            continue;
        }
        // Cut the cursor out of the row.
        let mut spans = [(x0, x1), (0, 0)];
        if let Some([hx, hy, hw, hh]) = hole
            && y >= hy
            && y < hy + hh
        {
            let (cut0, cut1) = (hx.max(x0), (hx + hw).min(x1));
            if cut0 < cut1 {
                spans = [(x0, cut0), (cut1, x1)];
            }
        }
        for (a, b) in spans {
            if b <= a {
                continue;
            }
            // Join with the rectangle above when it has the same extent.
            let above = out
                .iter_mut()
                .rev()
                .take_while(|r| r[1] + r[3] >= y)
                .find(|r| r[0] == a && r[2] == b - a && r[1] + r[3] == y);
            match above {
                Some(r) => r[3] += 1,
                None => out.push([a, y, b - a, 1]),
            }
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    const CELL: (f32, f32) = (10.0, 20.0);

    fn cfg() -> TrailConfig {
        TrailConfig {
            delay: 0.003,
            decay_fast: 0.1,
            decay_slow: 0.4,
            threshold: 2.0,
            thickness: 0.0,
            color: None,
        }
    }

    fn cursor(col: f32, row: f32) -> PxRect {
        PxRect {
            x: col * CELL.0,
            y: row * CELL.1,
            w: CELL.0,
            h: CELL.1,
        }
    }

    /// Cursor at (`col`, `row`) in pane 1, seen at `now`; then again a moment later,
    /// as the next frames would, so it has stayed long enough to count.
    fn put(t: &mut CursorTrail, col: f32, row: f32, now: f64) {
        put_in(t, 1, col, row, now);
    }

    fn put_in(t: &mut CursorTrail, pane: u64, col: f32, row: f32, now: f64) {
        t.observe(Some(cursor(col, row)), pane, CELL, now);
        t.observe(Some(cursor(col, row)), pane, CELL, now + 0.02);
    }

    #[test]
    fn first_position_has_no_trail() {
        let mut t = CursorTrail::new(cfg());
        put(&mut t, 5.0, 5.0, 1.0);
        assert!(!t.animating());
        assert_eq!(t.quad(), None);
    }

    #[test]
    fn short_moves_do_not_smear() {
        let mut t = CursorTrail::new(cfg());
        put(&mut t, 5.0, 5.0, 1.0);
        put(&mut t, 6.0, 5.0, 2.0);
        assert!(!t.animating());
        // Up to the threshold (2 cells) is still short...
        put(&mut t, 8.0, 5.0, 3.0);
        assert!(!t.animating());
        put(&mut t, 8.0, 7.0, 4.0);
        assert!(!t.animating());
    }

    #[test]
    fn a_jump_starts_a_trail_that_ends_on_the_cursor() {
        let mut t = CursorTrail::new(cfg());
        put(&mut t, 5.0, 5.0, 1.0);
        put(&mut t, 20.0, 5.0, 2.0);
        assert!(t.animating());
        let mut now = 2.02;
        // It starts where the cursor was.
        assert_eq!(t.quad().unwrap(), cursor(5.0, 5.0).corners());
        while t.step(now) {
            now += 1.0 / 60.0;
            assert!(now < 3.5, "the trail never finished");
        }
        assert!(now - 2.0 > 0.1, "it should take a while");
        assert_eq!(t.quad(), None);
        // And the next frame draws the plain cursor.
        t.observe(Some(cursor(20.0, 5.0)), 1, CELL, now);
        assert!(!t.animating());
    }

    #[test]
    fn more_than_the_threshold_in_one_direction_is_enough() {
        let mut t = CursorTrail::new(cfg());
        put(&mut t, 5.0, 5.0, 1.0);
        put(&mut t, 5.0, 8.0, 2.0); // 3 rows
        assert!(t.animating());
    }

    #[test]
    fn the_cursor_must_stay_before_the_trail_follows() {
        let mut t = CursorTrail::new(TrailConfig {
            delay: 0.5,
            ..cfg()
        });
        put_in(&mut t, 1, 5.0, 5.0, 1.0);
        t.observe(Some(cursor(5.0, 5.0)), 1, CELL, 2.0);
        // A program redraws the screen and the cursor flies around.
        for (i, col) in [15.0, 40.0, 3.0, 25.0].into_iter().enumerate() {
            t.observe(Some(cursor(col, 9.0)), 1, CELL, 2.0 + i as f64 * 0.1);
        }
        assert!(!t.quad().is_some(), "no trail for places it only passed");
        // It settles at the last place, and only after the delay does the trail go there.
        t.observe(Some(cursor(25.0, 9.0)), 1, CELL, 2.45);
        assert!(!t.active_now());
        assert!(t.animating(), "a frame is needed to see if it stays");
        t.observe(Some(cursor(25.0, 9.0)), 1, CELL, 2.9);
        assert!(t.active_now());
        // The trail starts from where it last rested, not where the cursor flew.
        assert_eq!(t.quad().unwrap(), cursor(5.0, 5.0).corners());
    }

    #[test]
    fn moving_to_another_pane_always_gets_a_trail() {
        let mut t = CursorTrail::new(cfg());
        put_in(&mut t, 1, 5.0, 5.0, 1.0);
        // One cell away, but in the other pane.
        put_in(&mut t, 2, 6.0, 5.0, 2.0);
        assert!(t.animating());
        // Within the same pane a cell is nothing.
        let mut t = CursorTrail::new(cfg());
        put_in(&mut t, 1, 5.0, 5.0, 1.0);
        put_in(&mut t, 1, 6.0, 5.0, 2.0);
        assert!(!t.animating());
    }

    #[test]
    fn leading_corners_move_faster() {
        let mut t = CursorTrail::new(cfg());
        put(&mut t, 0.0, 0.0, 1.0);
        put(&mut t, 30.0, 0.0, 2.0);
        t.step(2.02 + 0.05);
        let q = t.quad().unwrap();
        let goal = cursor(30.0, 0.0).corners();
        // Right side (the front) is much closer than the left side (the back).
        let front = (goal[1].0 - q[1].0).abs();
        let back = (goal[0].0 - q[0].0).abs();
        assert!(front < back * 0.5, "front {front}, back {back}");
        // Both sides of the front move together.
        assert!((q[1].0 - q[2].0).abs() < 1e-3);
        assert!((q[0].0 - q[3].0).abs() < 1e-3);
        // Moving straight right doesn't move anything up or down.
        assert!((q[0].1 - 0.0).abs() < 1e-3 && (q[2].1 - 20.0).abs() < 1e-3);
    }

    #[test]
    fn moving_down_stretches_vertically() {
        let mut t = CursorTrail::new(cfg());
        put(&mut t, 3.0, 0.0, 1.0);
        put(&mut t, 3.0, 20.0, 2.0);
        t.step(2.02 + 0.05);
        let q = t.quad().unwrap();
        let goal = cursor(3.0, 20.0).corners();
        assert!((goal[2].1 - q[2].1).abs() < (goal[0].1 - q[0].1).abs() * 0.5);
    }

    #[test]
    fn it_follows_a_cursor_that_moves_again() {
        let mut t = CursorTrail::new(cfg());
        put(&mut t, 0.0, 0.0, 1.0);
        put(&mut t, 30.0, 0.0, 2.0);
        t.step(2.07);
        let before = t.quad().unwrap();
        // One cell on: too short for a new trail, but this one keeps going.
        put(&mut t, 31.0, 0.0, 2.08);
        assert!(t.active_now());
        assert_eq!(t.quad().unwrap(), before);
        let mut now = 2.1;
        while t.step(now) {
            now += 1.0 / 60.0;
            assert!(now < 4.0);
        }
    }

    #[test]
    fn no_cursor_or_snap_clears_it() {
        let mut t = CursorTrail::new(cfg());
        put(&mut t, 0.0, 0.0, 1.0);
        put(&mut t, 30.0, 0.0, 2.0);
        assert!(t.animating());
        t.observe(None, 1, CELL, 2.1);
        assert!(!t.animating());
        // After a snap the next position is a fresh start, however far.
        put(&mut t, 0.0, 0.0, 3.0);
        put(&mut t, 30.0, 0.0, 4.0);
        t.snap();
        put(&mut t, 60.0, 9.0, 5.0);
        assert!(!t.animating());
    }

    #[test]
    fn long_pauses_do_not_overshoot() {
        let mut t = CursorTrail::new(cfg());
        put(&mut t, 0.0, 0.0, 1.0);
        put(&mut t, 30.0, 4.0, 2.0);
        // The window was stuck for ten seconds.
        assert!(!t.step(12.0));
        assert_eq!(t.quad(), None);
    }

    #[test]
    fn thin_rectangles() {
        let c = cursor(3.0, 2.0); // 10 x 20 at (30, 40)
        let t = c.thin(2.0);
        assert_eq!((t.w, t.h), (2.0, 2.0));
        assert_eq!((t.x, t.y), (34.0, 49.0));
        // Never bigger than the cursor.
        assert_eq!(c.thin(50.0), c);
        // A beam cursor stays as wide as it is.
        let beam = PxRect { w: 2.0, ..c };
        assert_eq!(beam.thin(5.0).w, 2.0);
        assert_eq!(c.pixels(), [30, 40, 10, 20]);
    }

    #[test]
    fn a_thin_trail_is_a_thin_line() {
        let mut t = CursorTrail::new(cfg());
        let thin = |col: f32, row: f32| cursor(col, row).thin(2.0);
        let seen = |t: &mut CursorTrail, col: f32, row: f32, now: f64| {
            t.observe(Some(thin(col, row)), 1, CELL, now);
            t.observe(Some(thin(col, row)), 1, CELL, now + 0.02);
        };
        seen(&mut t, 0.0, 3.0, 1.0);
        seen(&mut t, 30.0, 3.0, 2.0);
        t.step(2.05);
        let rects = fill(&t.quad().unwrap(), (1000, 1000), None);
        // Two pixels high, a long way across.
        assert_eq!(rects.len(), 1);
        assert_eq!(rects[0][3], 2);
        assert!(rects[0][2] > 100);
    }

    #[test]
    fn config_conversion() {
        let mut off = Config::default();
        off.cursor.trail = 0;
        assert!(TrailConfig::from_config(&off).is_none());
        let on = TrailConfig::from_config(&Config::default()).unwrap();
        assert_eq!(on.threshold, 2.0);
        assert_eq!((on.decay_fast, on.decay_slow), (0.1, 0.4));
        assert!(on.delay > 0.0);
        assert_eq!(on.thickness, 2.0);
        assert_eq!(on.color, Some((255, 255, 255)));
        let mut like_cursor = Config::default();
        like_cursor.cursor.trail_color = TrailColor::Cursor;
        assert_eq!(TrailConfig::from_config(&like_cursor).unwrap().color, None);
    }

    #[test]
    fn fill_a_pixel_aligned_rectangle() {
        let q = PxRect {
            x: 10.0,
            y: 20.0,
            w: 30.0,
            h: 40.0,
        }
        .corners();
        assert_eq!(fill(&q, (100, 100), None), vec![[10, 20, 30, 40]]);
    }

    #[test]
    fn fill_is_clipped_to_the_window() {
        let q = PxRect {
            x: -5.0,
            y: -5.0,
            w: 30.0,
            h: 30.0,
        }
        .corners();
        assert_eq!(fill(&q, (10, 12), None), vec![[0, 0, 10, 12]]);
    }

    #[test]
    fn fill_a_slanted_shape_covers_the_right_area() {
        // A parallelogram: 20 wide, 10 tall, slanted by 10.
        let q: Quad = [(10.0, 0.0), (30.0, 0.0), (20.0, 10.0), (0.0, 10.0)];
        let rects = fill(&q, (100, 100), None);
        let area: i32 = rects.iter().map(|r| r[2] * r[3]).sum();
        assert_eq!(area, 200);
        // Each row is shifted left by one more pixel than the last.
        assert_eq!(rects.len(), 10);
        assert_eq!(rects[0], [9, 0, 20, 1]);
        assert_eq!(rects[9][0], 0);
    }

    #[test]
    fn fill_leaves_the_cursor_alone() {
        let q = PxRect {
            x: 0.0,
            y: 0.0,
            w: 100.0,
            h: 10.0,
        }
        .corners();
        // The cursor sits in the middle of the streak.
        let rects = fill(&q, (200, 200), Some([40, 0, 10, 10]));
        let mut area = 0;
        for r in &rects {
            area += r[2] * r[3];
            // Nothing overlaps the cursor.
            assert!(r[0] + r[2] <= 40 || r[0] >= 50, "{r:?}");
        }
        assert_eq!(area, 900);
        assert_eq!(rects, vec![[0, 0, 40, 10], [50, 0, 50, 10]]);
        // A cursor that only covers some rows.
        let rects = fill(&q, (200, 200), Some([40, 5, 10, 20]));
        let area: i32 = rects.iter().map(|r| r[2] * r[3]).sum();
        assert_eq!(area, 1000 - 50);
        // A cursor somewhere else changes nothing.
        assert_eq!(
            fill(&q, (200, 200), Some([150, 0, 10, 10])),
            fill(&q, (200, 200), None)
        );
    }

    #[test]
    fn fill_a_stretched_cursor_is_cheap() {
        // Cursor stretched across the window: still one rectangle.
        let q: Quad = [(0.0, 0.0), (500.0, 0.0), (510.0, 20.0), (10.0, 20.0)];
        assert!(fill(&q, (1000, 1000), None).len() <= 20);
        let flat: Quad = [(0.0, 0.0), (500.0, 0.0), (500.0, 20.0), (0.0, 20.0)];
        assert_eq!(fill(&flat, (1000, 1000), None).len(), 1);
    }

    #[test]
    fn fill_ignores_nonsense() {
        let q: Quad = [(f32::NAN, 0.0); 4];
        assert!(fill(&q, (10, 10), None).is_empty());
        let q: Quad = [(5.0, 5.0); 4];
        assert!(fill(&q, (10, 10), None).is_empty());
    }
}
