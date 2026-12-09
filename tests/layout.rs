//! The split layout under stress: random sequences of splits, closes,
//! resizes and divider drags must always leave the window tiled exactly,
//! with every pane big enough to use.

use mittens::layout::{Axis, Dir, Layout, MIN_COLS, MIN_ROWS, PaneId, Rect};

/// A small deterministic random number generator (no dependencies).
struct Rng(u64);

impl Rng {
    fn next(&mut self) -> u64 {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 7;
        self.0 ^= self.0 << 17;
        self.0
    }
    fn below(&mut self, n: usize) -> usize {
        (self.next() % n as u64) as usize
    }
}

const DIRS: [Dir; 4] = [Dir::Left, Dir::Right, Dir::Up, Dir::Down];

/// Every cell of `area` belongs to exactly one pane or one divider, and every
/// pane is at least MIN_COLS x MIN_ROWS.
fn check_tiling(layout: &Layout, area: Rect) {
    let mut seen = vec![0u8; (area.w * area.h) as usize];
    let mut mark = |r: Rect, what: &str| {
        assert!(r.w > 0 && r.h > 0, "{what} {r:?} is empty");
        for y in r.y..r.y + r.h {
            for x in r.x..r.x + r.w {
                assert!(area.contains(x, y), "{what} {r:?} sticks out of {area:?}");
                seen[((y - area.y) * area.w + (x - area.x)) as usize] += 1;
            }
        }
    };
    for (id, r) in layout.rects(area) {
        assert!(
            r.w >= MIN_COLS && r.h >= MIN_ROWS,
            "pane {id} is too small: {r:?}"
        );
        mark(r, "pane");
    }
    for d in layout.dividers(area) {
        mark(d.rect, "divider");
    }
    for (i, n) in seen.iter().enumerate() {
        let (x, y) = (i as i32 % area.w, i as i32 / area.w);
        assert_eq!(*n, 1, "cell ({x},{y}) is covered {n} times\n{layout:?}");
    }
}

fn rect_of(layout: &Layout, area: Rect, id: PaneId) -> Rect {
    layout
        .rects(area)
        .into_iter()
        .find(|(i, _)| *i == id)
        .unwrap()
        .1
}

fn run(seed: u64, area: Rect, steps: usize) {
    let mut rng = Rng(seed);
    let mut layout = Layout::new(0);
    let mut next: PaneId = 1;
    for step in 0..steps {
        let ids = layout.leaves();
        let id = ids[rng.below(ids.len())];
        match rng.below(10) {
            0..=3 => {
                let axis = if rng.below(2) == 0 {
                    Axis::Columns
                } else {
                    Axis::Rows
                };
                if Layout::can_split(rect_of(&layout, area, id), axis) {
                    assert!(layout.split(id, axis, next));
                    next += 1;
                }
            }
            4 | 5 => {
                if layout.len() > 1 {
                    assert!(layout.remove(id));
                }
            }
            6 | 7 => layout.resize(area, id, DIRS[rng.below(4)], 1 + rng.below(6) as i32),
            _ => {
                let divs = layout.dividers(area);
                if !divs.is_empty() {
                    let d = &divs[rng.below(divs.len())];
                    let pos = rng.below((area.w.max(area.h) + 10) as usize) as i32 - 5;
                    layout.set_divider(area, &d.path, pos);
                }
            }
        }
        check_tiling(&layout, area);
        assert_eq!(layout.len(), layout.leaves().len());
        let _ = step;
    }
}

#[test]
fn random_edits_keep_the_window_tiled() {
    for seed in 1..=40u64 {
        run(
            seed.wrapping_mul(0x9E37_79B9_7F4A_7C15),
            Rect::new(0, 1, 110, 29),
            120,
        );
    }
}

#[test]
fn small_windows_are_handled() {
    for (i, (w, h)) in [(9, 3), (10, 5), (20, 6), (40, 12), (200, 60)]
        .into_iter()
        .enumerate()
    {
        run(77 + i as u64, Rect::new(0, 0, w, h), 80);
    }
}

#[test]
fn shrinking_and_growing_the_window_keeps_it_tiled() {
    let mut layout = Layout::new(0);
    let area = Rect::new(0, 0, 120, 40);
    let mut next = 1;
    for axis in [
        Axis::Columns,
        Axis::Rows,
        Axis::Columns,
        Axis::Rows,
        Axis::Columns,
    ] {
        let id = *layout.leaves().last().unwrap();
        if Layout::can_split(rect_of(&layout, area, id), axis) {
            layout.split(id, axis, next);
            next += 1;
        }
    }
    assert!(layout.len() >= 5);
    for (w, h) in [
        (120, 40),
        (90, 30),
        (60, 20),
        (45, 14),
        (120, 40),
        (200, 70),
    ] {
        let a = Rect::new(0, 0, w, h);
        // Panes that no longer fit are the caller's problem (it won't shrink
        // the window that far); until then the tiling must hold.
        let rects = layout.rects(a);
        let covered: i32 = rects.iter().map(|(_, r)| r.w * r.h).sum::<i32>()
            + layout
                .dividers(a)
                .iter()
                .map(|d| d.rect.w * d.rect.h)
                .sum::<i32>();
        assert_eq!(covered, w * h, "{w}x{h}");
    }
}

#[test]
fn focus_moves_in_the_direction_asked() {
    let area = Rect::new(0, 0, 100, 30);
    for seed in 1..=20 {
        let mut rng = Rng(seed * 31337);
        let mut layout = Layout::new(0);
        let mut next = 1;
        for _ in 0..8 {
            let ids = layout.leaves();
            let id = ids[rng.below(ids.len())];
            let axis = if rng.below(2) == 0 {
                Axis::Columns
            } else {
                Axis::Rows
            };
            if Layout::can_split(rect_of(&layout, area, id), axis) {
                layout.split(id, axis, next);
                next += 1;
            }
        }
        let rects = layout.rects(area);
        for &(id, from) in &rects {
            for dir in DIRS {
                let Some(to) = Layout::neighbor(&rects, id, dir) else {
                    continue;
                };
                let to = rect_of(&layout, area, to);
                match dir {
                    Dir::Left => assert!(to.x + to.w <= from.x, "{from:?} -> {to:?}"),
                    Dir::Right => assert!(to.x >= from.x + from.w, "{from:?} -> {to:?}"),
                    Dir::Up => assert!(to.y + to.h <= from.y, "{from:?} -> {to:?}"),
                    Dir::Down => assert!(to.y >= from.y + from.h, "{from:?} -> {to:?}"),
                }
            }
        }
    }
}

#[test]
fn cycling_visits_every_pane_once() {
    let area = Rect::new(0, 0, 100, 30);
    let mut layout = Layout::new(0);
    for (i, axis) in [Axis::Columns, Axis::Rows, Axis::Columns, Axis::Rows]
        .into_iter()
        .enumerate()
    {
        let id = layout.leaves()[i / 2];
        assert!(Layout::can_split(rect_of(&layout, area, id), axis));
        layout.split(id, axis, i as PaneId + 1);
    }
    let mut seen = vec![layout.leaves()[0]];
    let mut id = seen[0];
    for _ in 1..layout.len() {
        id = layout.cycle(id, true);
        assert!(!seen.contains(&id));
        seen.push(id);
    }
    assert_eq!(layout.cycle(id, true), seen[0], "wraps around");
    assert_eq!(layout.cycle(seen[0], false), id, "and backwards");
}

#[test]
fn the_last_pane_cannot_be_removed() {
    let mut layout = Layout::new(7);
    assert!(!layout.remove(7));
    assert_eq!(layout.leaves(), vec![7]);
    assert_eq!(
        layout.rects(Rect::new(0, 0, 80, 24)),
        vec![(7, Rect::new(0, 0, 80, 24))]
    );
    assert!(layout.dividers(Rect::new(0, 0, 80, 24)).is_empty());
}

#[test]
fn splitting_needs_room() {
    assert!(!Layout::can_split(
        Rect::new(0, 0, 2 * MIN_COLS, 30),
        Axis::Columns
    ));
    assert!(Layout::can_split(
        Rect::new(0, 0, 2 * MIN_COLS + 1, 30),
        Axis::Columns
    ));
    assert!(!Layout::can_split(
        Rect::new(0, 0, 80, 2 * MIN_ROWS),
        Axis::Rows
    ));
    assert!(Layout::can_split(
        Rect::new(0, 0, 80, 2 * MIN_ROWS + 1),
        Axis::Rows
    ));
}
