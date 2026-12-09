//! How panes are arranged inside a tab: a tree of splits, like kitty's
//! "splits" layout and WezTerm's panes.
//!
//! Everything is measured in terminal cells. Between two panes there is one
//! cell for the divider, so panes always have a whole number of columns and
//! rows and no pixels are wasted.

pub type PaneId = u32;

/// A rectangle of cells.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Rect {
    pub x: i32,
    pub y: i32,
    pub w: i32,
    pub h: i32,
}

impl Rect {
    pub fn new(x: i32, y: i32, w: i32, h: i32) -> Rect {
        Rect { x, y, w, h }
    }

    pub fn contains(&self, x: i32, y: i32) -> bool {
        x >= self.x && x < self.x + self.w && y >= self.y && y < self.y + self.h
    }
}

/// Which way a split divides its area.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Axis {
    /// Side by side: a left pane and a right pane, a vertical divider between.
    Columns,
    /// Stacked: a top pane and a bottom pane, a horizontal divider between.
    Rows,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Dir {
    Left,
    Right,
    Up,
    Down,
}

/// Smallest a pane may get.
pub const MIN_COLS: i32 = 4;
pub const MIN_ROWS: i32 = 2;

#[derive(Clone, Debug)]
enum Node {
    Leaf(PaneId),
    Split {
        axis: Axis,
        /// The share of the space (without the divider) that `a` gets.
        ratio: f32,
        a: Box<Node>,
        b: Box<Node>,
    },
}

/// A divider between two panes, for drawing and dragging.
#[derive(Clone, Debug, PartialEq)]
pub struct Divider {
    pub axis: Axis,
    /// One cell thick.
    pub rect: Rect,
    /// Which split it belongs to: from the root, `false` = first child.
    pub path: Vec<bool>,
}

#[derive(Clone, Debug)]
pub struct Layout {
    root: Node,
}

fn min_size(axis: Axis) -> i32 {
    match axis {
        Axis::Columns => MIN_COLS,
        Axis::Rows => MIN_ROWS,
    }
}

/// The least room `node` needs along `axis`: every pane in it at its minimum,
/// plus the dividers between them.
fn min_needed(node: &Node, axis: Axis) -> i32 {
    match node {
        Node::Leaf(_) => min_size(axis),
        Node::Split {
            axis: split_axis,
            a,
            b,
            ..
        } => {
            let (ma, mb) = (min_needed(a, axis), min_needed(b, axis));
            if *split_axis == axis {
                ma + 1 + mb
            } else {
                ma.max(mb)
            }
        }
    }
}

/// Sizes of the two halves of `total` cells split at `ratio`, with one cell
/// for the divider. Each half keeps at least what the panes inside it need,
/// if there's room. If there isn't, the space is shared in that proportion.
fn halves(axis: Axis, total: i32, ratio: f32, a: &Node, b: &Node) -> (i32, i32) {
    let avail = (total - 1).max(0);
    let (min_a, min_b) = (min_needed(a, axis), min_needed(b, axis));
    let size_a = if avail >= min_a + min_b {
        ((avail as f32 * ratio).round() as i32).clamp(min_a, avail - min_b)
    } else {
        avail * min_a / (min_a + min_b)
    };
    (size_a, avail - size_a)
}

fn place(axis: Axis, r: Rect, a: i32) -> (Rect, Rect, Rect) {
    match axis {
        Axis::Columns => (
            Rect::new(r.x, r.y, a, r.h),
            Rect::new(r.x + a, r.y, 1, r.h),
            Rect::new(r.x + a + 1, r.y, r.w - a - 1, r.h),
        ),
        Axis::Rows => (
            Rect::new(r.x, r.y, r.w, a),
            Rect::new(r.x, r.y + a, r.w, 1),
            Rect::new(r.x, r.y + a + 1, r.w, r.h - a - 1),
        ),
    }
}

impl Node {
    fn leaves(&self, out: &mut Vec<PaneId>) {
        match self {
            Node::Leaf(id) => out.push(*id),
            Node::Split { a, b, .. } => {
                a.leaves(out);
                b.leaves(out);
            }
        }
    }

    fn rects(&self, r: Rect, out: &mut Vec<(PaneId, Rect)>) {
        match self {
            Node::Leaf(id) => out.push((*id, r)),
            Node::Split { axis, ratio, a, b } => {
                let total = if *axis == Axis::Columns { r.w } else { r.h };
                let (size, _) = halves(*axis, total, *ratio, a, b);
                let (ra, _, rb) = place(*axis, r, size);
                a.rects(ra, out);
                b.rects(rb, out);
            }
        }
    }

    fn dividers(&self, r: Rect, path: &mut Vec<bool>, out: &mut Vec<Divider>) {
        if let Node::Split { axis, ratio, a, b } = self {
            let total = if *axis == Axis::Columns { r.w } else { r.h };
            let (size, _) = halves(*axis, total, *ratio, a, b);
            let (ra, rd, rb) = place(*axis, r, size);
            out.push(Divider {
                axis: *axis,
                rect: rd,
                path: path.clone(),
            });
            path.push(false);
            a.dividers(ra, path, out);
            path.pop();
            path.push(true);
            b.dividers(rb, path, out);
            path.pop();
        }
    }

    fn contains(&self, id: PaneId) -> bool {
        match self {
            Node::Leaf(x) => *x == id,
            Node::Split { a, b, .. } => a.contains(id) || b.contains(id),
        }
    }

    /// Replace the leaf `target` with a split holding it and `new`.
    fn split(&mut self, target: PaneId, axis: Axis, new: PaneId) -> bool {
        match self {
            Node::Leaf(id) if *id == target => {
                *self = Node::Split {
                    axis,
                    ratio: 0.5,
                    a: Box::new(Node::Leaf(target)),
                    b: Box::new(Node::Leaf(new)),
                };
                true
            }
            Node::Leaf(_) => false,
            Node::Split { a, b, .. } => a.split(target, axis, new) || b.split(target, axis, new),
        }
    }

    /// Remove the leaf `id`; its sibling takes the space. The caller makes
    /// sure `id` isn't the only leaf.
    fn remove(&mut self, id: PaneId) -> bool {
        let Node::Split { a, b, .. } = self else {
            return false;
        };
        let replacement = match (&**a, &**b) {
            (Node::Leaf(x), _) if *x == id => Some((**b).clone()),
            (_, Node::Leaf(x)) if *x == id => Some((**a).clone()),
            _ => None,
        };
        if let Some(node) = replacement {
            *self = node;
            return true;
        }
        a.remove(id) || b.remove(id)
    }

    fn split_at(&mut self, path: &[bool]) -> Option<&mut Node> {
        match path.split_first() {
            None => Some(self),
            Some((&second, rest)) => match self {
                Node::Split { a, b, .. } => if second { b } else { a }.split_at(rest),
                Node::Leaf(_) => None,
            },
        }
    }
}

impl Layout {
    pub fn new(id: PaneId) -> Layout {
        Layout {
            root: Node::Leaf(id),
        }
    }

    pub fn leaves(&self) -> Vec<PaneId> {
        let mut v = Vec::new();
        self.root.leaves(&mut v);
        v
    }

    pub fn len(&self) -> usize {
        self.leaves().len()
    }

    /// A layout always has at least one pane.
    pub fn is_empty(&self) -> bool {
        false
    }

    pub fn contains(&self, id: PaneId) -> bool {
        self.root.contains(id)
    }

    pub fn rects(&self, area: Rect) -> Vec<(PaneId, Rect)> {
        let mut v = Vec::new();
        self.root.rects(area, &mut v);
        v
    }

    pub fn dividers(&self, area: Rect) -> Vec<Divider> {
        let mut v = Vec::new();
        self.root.dividers(area, &mut Vec::new(), &mut v);
        v
    }

    /// Can `id`'s rectangle `r` take another pane along `axis`?
    pub fn can_split(r: Rect, axis: Axis) -> bool {
        match axis {
            Axis::Columns => r.w > 2 * MIN_COLS,
            Axis::Rows => r.h > 2 * MIN_ROWS,
        }
    }

    /// Which way to split a pane of `r` cells whose cells are `cell_w` x
    /// `cell_h` pixels: across its longer side, so the halves stay square-ish.
    pub fn auto_axis(r: Rect, cell_w: i32, cell_h: i32) -> Axis {
        if r.w * cell_w >= r.h * cell_h {
            Axis::Columns
        } else {
            Axis::Rows
        }
    }

    /// Put `new` next to `target` (to its right, or below it).
    pub fn split(&mut self, target: PaneId, axis: Axis, new: PaneId) -> bool {
        self.root.split(target, axis, new)
    }

    /// Take `id` out; false if it's the only pane (or isn't here).
    pub fn remove(&mut self, id: PaneId) -> bool {
        self.len() > 1 && self.root.remove(id)
    }

    /// The pane after (or before) `id`, wrapping around.
    pub fn cycle(&self, id: PaneId, forward: bool) -> PaneId {
        let v = self.leaves();
        let i = v.iter().position(|&x| x == id).unwrap_or(0);
        let n = v.len();
        v[if forward {
            (i + 1) % n
        } else {
            (i + n - 1) % n
        }]
    }

    /// The pane next to `from` in direction `dir`, if any. Of several, the
    /// one sharing the most edge with `from`.
    pub fn neighbor(rects: &[(PaneId, Rect)], from: PaneId, dir: Dir) -> Option<PaneId> {
        let (_, f) = rects.iter().find(|(id, _)| *id == from)?;
        let overlap = |a0: i32, a1: i32, b0: i32, b1: i32| (a1.min(b1) - a0.max(b0)).max(0);
        rects
            .iter()
            .filter(|(id, _)| *id != from)
            .filter_map(|(id, r)| {
                let (adjacent, shared) = match dir {
                    Dir::Right => (
                        r.x == f.x + f.w + 1,
                        overlap(f.y, f.y + f.h, r.y, r.y + r.h),
                    ),
                    Dir::Left => (
                        r.x + r.w + 1 == f.x,
                        overlap(f.y, f.y + f.h, r.y, r.y + r.h),
                    ),
                    Dir::Down => (
                        r.y == f.y + f.h + 1,
                        overlap(f.x, f.x + f.w, r.x, r.x + r.w),
                    ),
                    Dir::Up => (
                        r.y + r.h + 1 == f.y,
                        overlap(f.x, f.x + f.w, r.x, r.x + r.w),
                    ),
                };
                (adjacent && shared > 0).then_some((*id, shared, r.y, r.x))
            })
            // Most shared edge first; then the top-most, left-most.
            .min_by_key(|&(_, shared, y, x)| (-shared, y, x))
            .map(|(id, ..)| id)
    }

    /// The path of splits from the root down to the one holding `id`, with
    /// which side `id` is on at each: `(path to the split, id is in b)`.
    fn ancestors(&self, id: PaneId) -> Vec<(Vec<bool>, bool)> {
        let mut out = Vec::new();
        let mut path: Vec<bool> = Vec::new();
        let mut node = &self.root;
        while let Node::Split { a, b, .. } = node {
            let in_b = b.contains(id);
            out.push((path.clone(), in_b));
            path.push(in_b);
            node = if in_b { b } else { a };
        }
        out
    }

    /// The rectangle of the split at `path`.
    fn split_rect(&self, area: Rect, path: &[bool]) -> Option<Rect> {
        let mut node = &self.root;
        let mut r = area;
        for &second in path {
            let Node::Split { axis, ratio, a, b } = node else {
                return None;
            };
            let total = if *axis == Axis::Columns { r.w } else { r.h };
            let (size, _) = halves(*axis, total, *ratio, a, b);
            let (ra, _, rb) = place(*axis, r, size);
            (node, r) = if second { (&**b, rb) } else { (&**a, ra) };
        }
        Some(r)
    }

    /// Move the divider of the split at `path` so it sits at cell `pos`
    /// (x for side-by-side splits, y for stacked ones).
    pub fn set_divider(&mut self, area: Rect, path: &[bool], pos: i32) {
        let Some(r) = self.split_rect(area, path) else {
            return;
        };
        if let Some(Node::Split {
            axis,
            ratio,
            a: a_node,
            b: b_node,
        }) = self.root.split_at(path)
        {
            let (start, total) = match axis {
                Axis::Columns => (r.x, r.w),
                Axis::Rows => (r.y, r.h),
            };
            let avail = (total - 1).max(1);
            // Neither side may get less than the panes inside it need.
            let min_a = min_needed(a_node, *axis);
            let min_b = min_needed(b_node, *axis);
            let hi = (avail - min_b).max(min_a);
            let a = (pos - start).clamp(min_a, hi);
            *ratio = a as f32 / avail as f32;
        }
    }

    /// Where the divider of the split at `path` is (x or y of its cell).
    pub fn divider_pos(&self, area: Rect, path: &[bool]) -> Option<i32> {
        self.dividers(area)
            .into_iter()
            .find(|d| d.path == path)
            .map(|d| match d.axis {
                Axis::Columns => d.rect.x,
                Axis::Rows => d.rect.y,
            })
    }

    /// Grow `id` by `cells` toward `dir` (negative shrinks it). The divider on
    /// that side moves; if there is none, the one on the other side does.
    pub fn resize(&mut self, area: Rect, id: PaneId, dir: Dir, cells: i32) {
        let (axis, toward_end) = match dir {
            Dir::Left => (Axis::Columns, false),
            Dir::Right => (Axis::Columns, true),
            Dir::Up => (Axis::Rows, false),
            Dir::Down => (Axis::Rows, true),
        };
        let ancestors = self.ancestors(id);
        let axis_of = |path: &[bool]| match self.root_at(path) {
            Some(Node::Split { axis, .. }) => Some(*axis),
            _ => None,
        };
        // The innermost split on that axis with the pane on the near side of
        // its divider, or else the innermost one on that axis at all.
        let path = ancestors
            .iter()
            .rev()
            .find(|(p, in_b)| axis_of(p) == Some(axis) && *in_b != toward_end)
            .or_else(|| {
                ancestors
                    .iter()
                    .rev()
                    .find(|(p, _)| axis_of(p) == Some(axis))
            })
            .map(|(p, _)| p.clone());
        let Some(path) = path else { return };
        let Some(pos) = self.divider_pos(area, &path) else {
            return;
        };
        // Either way the divider moves the way the pane was asked to grow.
        self.set_divider(area, &path, pos + if toward_end { cells } else { -cells });
    }

    fn root_at(&self, path: &[bool]) -> Option<&Node> {
        let mut node = &self.root;
        for &second in path {
            match node {
                Node::Split { a, b, .. } => node = if second { b } else { a },
                Node::Leaf(_) => return None,
            }
        }
        Some(node)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const AREA: Rect = Rect {
        x: 0,
        y: 0,
        w: 81,
        h: 25,
    };

    fn two() -> Layout {
        let mut l = Layout::new(1);
        assert!(l.split(1, Axis::Columns, 2));
        l
    }

    fn rect_of(l: &Layout, area: Rect, id: PaneId) -> Rect {
        l.rects(area).into_iter().find(|(i, _)| *i == id).unwrap().1
    }

    #[test]
    fn one_pane_fills_the_area() {
        let l = Layout::new(7);
        assert_eq!(l.rects(AREA), vec![(7, AREA)]);
        assert!(l.dividers(AREA).is_empty());
    }

    #[test]
    fn a_split_leaves_one_cell_for_the_divider() {
        let l = two();
        let rects = l.rects(AREA);
        assert_eq!(rects[0], (1, Rect::new(0, 0, 40, 25)));
        assert_eq!(rects[1], (2, Rect::new(41, 0, 40, 25)));
        let d = l.dividers(AREA);
        assert_eq!(d.len(), 1);
        assert_eq!(d[0].rect, Rect::new(40, 0, 1, 25));
        assert_eq!(d[0].axis, Axis::Columns);
        assert!(d[0].path.is_empty());
    }

    #[test]
    fn nested_splits_tile_exactly() {
        let mut l = two();
        assert!(l.split(2, Axis::Rows, 3));
        assert!(l.split(1, Axis::Rows, 4));
        // Every cell of the area belongs to exactly one pane or divider.
        let mut owner = vec![0u8; (AREA.w * AREA.h) as usize];
        let mut mark = |r: Rect| {
            for y in r.y..r.y + r.h {
                for x in r.x..r.x + r.w {
                    owner[(y * AREA.w + x) as usize] += 1;
                }
            }
        };
        for (_, r) in l.rects(AREA) {
            mark(r);
        }
        for d in l.dividers(AREA) {
            mark(d.rect);
        }
        assert!(owner.iter().all(|&n| n == 1), "gaps or overlaps");
        assert_eq!(l.leaves(), vec![1, 4, 2, 3]);
    }

    #[test]
    fn removing_a_pane_gives_its_space_to_the_sibling() {
        let mut l = two();
        assert!(l.split(2, Axis::Rows, 3));
        assert!(l.remove(2));
        assert_eq!(l.leaves(), vec![1, 3]);
        assert_eq!(rect_of(&l, AREA, 3), Rect::new(41, 0, 40, 25));
        assert!(l.remove(1));
        assert_eq!(l.rects(AREA), vec![(3, AREA)]);
        assert!(!l.remove(3), "the last pane stays");
    }

    #[test]
    fn neighbors_by_direction() {
        let mut l = two();
        l.split(2, Axis::Rows, 3);
        let rects = l.rects(AREA);
        assert_eq!(Layout::neighbor(&rects, 1, Dir::Right), Some(2)); // top-most of the two
        assert_eq!(Layout::neighbor(&rects, 3, Dir::Left), Some(1));
        assert_eq!(Layout::neighbor(&rects, 2, Dir::Down), Some(3));
        assert_eq!(Layout::neighbor(&rects, 3, Dir::Up), Some(2));
        assert_eq!(Layout::neighbor(&rects, 1, Dir::Left), None);
        assert_eq!(Layout::neighbor(&rects, 1, Dir::Up), None);
    }

    #[test]
    fn cycling_wraps() {
        let mut l = two();
        l.split(2, Axis::Rows, 3);
        assert_eq!(l.cycle(1, true), 2);
        assert_eq!(l.cycle(3, true), 1);
        assert_eq!(l.cycle(1, false), 3);
    }

    #[test]
    fn dragging_a_divider() {
        let mut l = two();
        let path = l.dividers(AREA)[0].path.clone();
        l.set_divider(AREA, &path, 20);
        assert_eq!(l.dividers(AREA)[0].rect.x, 20);
        assert_eq!(rect_of(&l, AREA, 1).w, 20);
        assert_eq!(rect_of(&l, AREA, 2), Rect::new(21, 0, 60, 25));
        // It can't squash a pane below the minimum.
        l.set_divider(AREA, &path, 0);
        assert_eq!(rect_of(&l, AREA, 1).w, MIN_COLS);
        l.set_divider(AREA, &path, 500);
        assert_eq!(rect_of(&l, AREA, 2).w, MIN_COLS);
    }

    #[test]
    fn resizing_with_the_keyboard() {
        let mut l = two();
        // Grow the left pane to the right: its divider moves right.
        l.resize(AREA, 1, Dir::Right, 5);
        assert_eq!(rect_of(&l, AREA, 1).w, 45);
        // Grow the right pane to the left: the same divider moves left.
        l.resize(AREA, 2, Dir::Left, 10);
        assert_eq!(rect_of(&l, AREA, 1).w, 35);
        // The left pane has no divider on its left: asking it to grow that
        // way moves the one on its right, so it shrinks.
        l.resize(AREA, 1, Dir::Left, 5);
        assert_eq!(rect_of(&l, AREA, 1).w, 30);
        // Rows don't care about columns.
        l.resize(AREA, 1, Dir::Down, 3);
        assert_eq!(rect_of(&l, AREA, 1).h, 25);
    }

    #[test]
    fn stays_sane_in_tiny_areas() {
        let l = two();
        let tiny = Rect::new(0, 0, 5, 3);
        let rects = l.rects(tiny);
        assert_eq!(rects.iter().map(|(_, r)| r.w).sum::<i32>() + 1, 5);
        assert!(!Layout::can_split(tiny, Axis::Columns));
        assert!(Layout::can_split(AREA, Axis::Columns));
        assert!(!Layout::can_split(Rect::new(0, 0, 80, 4), Axis::Rows));
    }

    #[test]
    fn auto_split_goes_across_the_longer_side() {
        // 80x24 cells of 10x20 px: wider than tall.
        assert_eq!(
            Layout::auto_axis(Rect::new(0, 0, 80, 24), 10, 20),
            Axis::Columns
        );
        assert_eq!(
            Layout::auto_axis(Rect::new(0, 0, 30, 40), 10, 20),
            Axis::Rows
        );
    }
}
