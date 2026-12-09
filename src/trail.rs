//! The cursor trail, like kitty's `cursor_trail`.
//!
//! When the cursor jumps, a quadrilateral stretches from where it was to
//! where it is: its four corners chase the new cursor position, the ones at
//! the front of the movement quickly and the ones at the back slowly, so the
//! shape smears out and then catches up. This file is only the maths (no
//! drawing, no clock), so it can be tested anywhere; the renderers draw the
//! rectangles from [`fill`].

use crate::config::Config;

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
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct TrailConfig {
    /// The cursor must have stayed put this long (seconds) before a jump
    /// gets a trail, so typing and key repeat don't smear.
    pub delay: f64,
    /// Seconds the leading corners take to catch up.
    pub decay_fast: f32,
    /// Seconds the trailing corners take to catch up.
    pub decay_slow: f32,
    /// Jumps shorter than this many cells (in both directions) get no trail.
    pub threshold: f32,
}

impl TrailConfig {
    /// `None` when the trail is switched off (`cursor_trail = 0`).
    pub fn from_config(cfg: &Config) -> Option<TrailConfig> {
        if cfg.cursor_trail == 0 {
            return None;
        }
        Some(TrailConfig {
            delay: cfg.cursor_trail as f64 / 1000.0,
            decay_fast: cfg.cursor_trail_decay[0],
            decay_slow: cfg.cursor_trail_decay[1],
            threshold: cfg.cursor_trail_start_threshold as f32,
        })
    }
}

/// The four corners of the trail: top-left, top-right, bottom-right, bottom-left.
pub type Quad = [(f32, f32); 4];

/// Within this many pixels of the cursor the trail is done.
const DONE: f32 = 0.5;

pub struct CursorTrail {
    cfg: TrailConfig,
    target: Option<PxRect>,
    corners: Quad,
    active: bool,
    /// When the cursor last moved, in seconds.
    moved_at: f64,
    stepped_at: f64,
}

impl CursorTrail {
    pub fn new(cfg: TrailConfig) -> Self {
        CursorTrail {
            cfg,
            target: None,
            corners: [(0.0, 0.0); 4],
            active: false,
            moved_at: 0.0,
            stepped_at: 0.0,
        }
    }

    pub fn config(&self) -> &TrailConfig {
        &self.cfg
    }

    /// Is a trail showing (so the next frame is needed soon)?
    pub fn active(&self) -> bool {
        self.active
    }

    /// Forget where the cursor was: the next position appears without a
    /// trail. For things that move everything at once (resize, other tab).
    pub fn snap(&mut self) {
        self.target = None;
        self.active = false;
    }

    /// Tell it where the cursor is now (`None`: no cursor to show).
    /// `cell` is the size of a cell in pixels and `now` the time in seconds.
    pub fn set_target(&mut self, target: Option<PxRect>, cell: (f32, f32), now: f64) {
        let Some(new) = target else {
            self.snap();
            return;
        };
        match self.target {
            None => {
                self.corners = new.corners();
                self.active = false;
            }
            Some(old) if old == new => return,
            Some(old) => {
                let jump_x = (new.x - old.x).abs() / cell.0.max(1.0);
                let jump_y = (new.y - old.y).abs() / cell.1.max(1.0);
                let far =
                    jump_x >= self.cfg.threshold - 1e-3 || jump_y >= self.cfg.threshold - 1e-3;
                if self.active {
                    // Still smearing: keep going toward the new place.
                } else if far && now - self.moved_at >= self.cfg.delay {
                    self.active = true;
                    self.stepped_at = now;
                } else {
                    self.corners = new.corners();
                }
            }
        }
        self.moved_at = now;
        self.target = Some(new);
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
            // behind in `slow`, the others in between.
            let k = if hi - lo > 1e-3 {
                (lead[i] - lo) / (hi - lo)
            } else {
                1.0
            };
            let decay = slow + (fast - slow) * k;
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
}

/// The pixels inside `quad` as rectangles `[x, y, w, h]`, clipped to a
/// window of `size` pixels. A pixel is inside when its center is. Rows
/// with the same extent are joined, so a stretched rectangle is one entry.
pub fn fill(quad: &Quad, size: (i32, i32)) -> Vec<[i32; 4]> {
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
        match out.last_mut() {
            Some(r) if r[0] == x0 && r[2] == x1 - x0 && r[1] + r[3] == y => r[3] += 1,
            _ => out.push([x0, y, x1 - x0, 1]),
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

    #[test]
    fn first_position_has_no_trail() {
        let mut t = CursorTrail::new(cfg());
        t.set_target(Some(cursor(5.0, 5.0)), CELL, 1.0);
        assert!(!t.active());
        assert_eq!(t.quad(), None);
    }

    #[test]
    fn short_moves_do_not_smear() {
        let mut t = CursorTrail::new(cfg());
        t.set_target(Some(cursor(5.0, 5.0)), CELL, 1.0);
        t.set_target(Some(cursor(6.0, 5.0)), CELL, 2.0);
        assert!(!t.active());
        t.set_target(Some(cursor(6.0, 6.0)), CELL, 3.0);
        assert!(!t.active());
    }

    #[test]
    fn a_jump_starts_a_trail_that_ends_on_the_cursor() {
        let mut t = CursorTrail::new(cfg());
        t.set_target(Some(cursor(5.0, 5.0)), CELL, 1.0);
        t.set_target(Some(cursor(20.0, 5.0)), CELL, 2.0);
        assert!(t.active());
        // It starts where the cursor was.
        assert_eq!(t.quad().unwrap(), cursor(5.0, 5.0).corners());
        let mut now = 2.0;
        while t.step(now) {
            now += 1.0 / 60.0;
            assert!(now < 3.5, "the trail never finished");
        }
        assert!(now - 2.0 > 0.1, "it should take a while");
        assert_eq!(t.quad(), None);
        // And the next frame draws the plain cursor.
        t.set_target(Some(cursor(20.0, 5.0)), CELL, now);
        assert!(!t.active());
    }

    #[test]
    fn one_axis_is_enough() {
        let mut t = CursorTrail::new(cfg());
        t.set_target(Some(cursor(5.0, 5.0)), CELL, 1.0);
        t.set_target(Some(cursor(5.0, 7.0)), CELL, 2.0);
        assert!(t.active());
    }

    #[test]
    fn the_cursor_must_have_rested() {
        let mut t = CursorTrail::new(TrailConfig {
            delay: 0.5,
            ..cfg()
        });
        t.set_target(Some(cursor(5.0, 5.0)), CELL, 1.0);
        // Moved again after only 0.1 s: key repeat, no trail.
        t.set_target(Some(cursor(15.0, 5.0)), CELL, 1.1);
        assert!(!t.active());
        t.set_target(Some(cursor(25.0, 5.0)), CELL, 1.2);
        assert!(!t.active());
        // After resting for a second it does.
        t.set_target(Some(cursor(40.0, 5.0)), CELL, 2.3);
        assert!(t.active());
    }

    #[test]
    fn leading_corners_move_faster() {
        let mut t = CursorTrail::new(cfg());
        t.set_target(Some(cursor(0.0, 0.0)), CELL, 1.0);
        t.set_target(Some(cursor(30.0, 0.0)), CELL, 2.0);
        t.step(2.0 + 0.05);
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
        t.set_target(Some(cursor(3.0, 0.0)), CELL, 1.0);
        t.set_target(Some(cursor(3.0, 20.0)), CELL, 2.0);
        t.step(2.05);
        let q = t.quad().unwrap();
        let goal = cursor(3.0, 20.0).corners();
        assert!((goal[2].1 - q[2].1).abs() < (goal[0].1 - q[0].1).abs() * 0.5);
    }

    #[test]
    fn it_follows_a_cursor_that_moves_again() {
        let mut t = CursorTrail::new(cfg());
        t.set_target(Some(cursor(0.0, 0.0)), CELL, 1.0);
        t.set_target(Some(cursor(30.0, 0.0)), CELL, 2.0);
        t.step(2.05);
        let before = t.quad().unwrap();
        // One cell on: too short for a new trail, but this one keeps going.
        t.set_target(Some(cursor(31.0, 0.0)), CELL, 2.06);
        assert!(t.active());
        assert_eq!(t.quad().unwrap(), before);
        let mut now = 2.06;
        while t.step(now) {
            now += 1.0 / 60.0;
            assert!(now < 4.0);
        }
    }

    #[test]
    fn no_cursor_or_snap_clears_it() {
        let mut t = CursorTrail::new(cfg());
        t.set_target(Some(cursor(0.0, 0.0)), CELL, 1.0);
        t.set_target(Some(cursor(30.0, 0.0)), CELL, 2.0);
        assert!(t.active());
        t.set_target(None, CELL, 2.1);
        assert!(!t.active());
        // After a snap the next position is a fresh start, however far.
        t.set_target(Some(cursor(0.0, 0.0)), CELL, 3.0);
        t.set_target(Some(cursor(30.0, 0.0)), CELL, 4.0);
        t.snap();
        t.set_target(Some(cursor(60.0, 9.0)), CELL, 5.0);
        assert!(!t.active());
    }

    #[test]
    fn long_pauses_do_not_overshoot() {
        let mut t = CursorTrail::new(cfg());
        t.set_target(Some(cursor(0.0, 0.0)), CELL, 1.0);
        t.set_target(Some(cursor(30.0, 4.0)), CELL, 2.0);
        // The window was stuck for ten seconds.
        assert!(!t.step(12.0));
        assert_eq!(t.quad(), None);
    }

    #[test]
    fn off_when_zero() {
        let off = Config {
            cursor_trail: 0,
            ..Default::default()
        };
        assert!(TrailConfig::from_config(&off).is_none());
        let on = TrailConfig::from_config(&Config::default()).unwrap();
        assert_eq!(on.threshold, 2.0);
        assert_eq!((on.decay_fast, on.decay_slow), (0.1, 0.4));
        assert!(on.delay > 0.0);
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
        assert_eq!(fill(&q, (100, 100)), vec![[10, 20, 30, 40]]);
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
        assert_eq!(fill(&q, (10, 12)), vec![[0, 0, 10, 12]]);
    }

    #[test]
    fn fill_a_slanted_shape_covers_the_right_area() {
        // A parallelogram: 20 wide, 10 tall, slanted by 10.
        let q: Quad = [(10.0, 0.0), (30.0, 0.0), (20.0, 10.0), (0.0, 10.0)];
        let rects = fill(&q, (100, 100));
        let area: i32 = rects.iter().map(|r| r[2] * r[3]).sum();
        assert_eq!(area, 200);
        // Each row is shifted left by one more pixel than the last.
        assert_eq!(rects.len(), 10);
        assert_eq!(rects[0], [9, 0, 20, 1]);
        assert_eq!(rects[9][0], 0);
    }

    #[test]
    fn fill_a_stretched_cursor_is_cheap() {
        // Cursor stretched across the window: still one rectangle.
        let q: Quad = [(0.0, 0.0), (500.0, 0.0), (510.0, 20.0), (10.0, 20.0)];
        assert!(fill(&q, (1000, 1000)).len() <= 20);
        let flat: Quad = [(0.0, 0.0), (500.0, 0.0), (500.0, 20.0), (0.0, 20.0)];
        assert_eq!(fill(&flat, (1000, 1000)).len(), 1);
    }

    #[test]
    fn fill_ignores_nonsense() {
        let q: Quad = [(f32::NAN, 0.0); 4];
        assert!(fill(&q, (10, 10)).is_empty());
        let q: Quad = [(5.0, 5.0); 4];
        assert!(fill(&q, (10, 10)).is_empty());
    }
}
