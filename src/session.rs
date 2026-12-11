//! The terminal's backend: tabs, panes and what happens to them.
//!
//! Nothing here knows about windows, pixels or Windows. The window (`src/win`)
//! tells the session what the user did ("split right", "go to tab 3") and gets
//! back what changed, then draws it. Because of that every rule about tabs and
//! panes is tested here, on any machine, without opening a window.
//!
//! ```text
//!   window (src/win)                         backend (this crate)
//!   ───────────────                         ─────────────────────
//!   keys, mouse, timers  ── commands ──▶  Session ── Tab ── Pane ── Terminal
//!   draws the screen     ◀── results ───          Layout           Selection
//!   starts shells (ConPTY)── Child ────▶  Pane.pty (a `Child`)
//! ```

use crate::layout::{Axis, Dir, Layout, PaneId, Rect};
use crate::term::Terminal;
use std::time::Instant;

/// What a pane needs from whatever runs its program. On Windows that is a
/// ConPTY; the tests use a fake that records what it was sent.
pub trait Child {
    /// Send keystrokes (or anything else) to the program.
    fn write(&mut self, bytes: &[u8]);
    /// Stop the program.
    fn kill(&mut self);
}

/// One shell (or replayed file) with its screen.
pub struct Pane<C> {
    pub id: PaneId,
    pub terminal: Terminal,
    /// The running program; `None` when it could not start or is replayed.
    pub pty: Option<C>,
    /// Set by the program with an escape sequence (OSC 0/2).
    pub title: Option<String>,
    /// Shown when the program hasn't set a title: the shell's name.
    pub label: String,
    pub started: Instant,
}

impl<C: Child> Pane<C> {
    pub fn display_title(&self) -> &str {
        self.title
            .as_deref()
            .filter(|t| !t.is_empty())
            .unwrap_or(&self.label)
    }

    pub fn write(&mut self, bytes: &[u8]) {
        if let Some(pty) = &mut self.pty {
            pty.write(bytes);
        }
    }

    pub fn kill(&mut self) {
        if let Some(pty) = &mut self.pty {
            pty.kill();
        }
    }
}

/// A tab: panes arranged by a [`Layout`].
pub struct Tab<C> {
    pub layout: Layout,
    pub panes: Vec<Pane<C>>,
    pub active: PaneId,
    /// The pane shown alone, filling the tab.
    pub zoomed: Option<PaneId>,
}

impl<C: Child> Tab<C> {
    pub fn new(pane: Pane<C>) -> Tab<C> {
        Tab {
            layout: Layout::new(pane.id),
            active: pane.id,
            zoomed: None,
            panes: vec![pane],
        }
    }

    pub fn pane(&self, id: PaneId) -> Option<&Pane<C>> {
        self.panes.iter().find(|p| p.id == id)
    }

    pub fn pane_mut(&mut self, id: PaneId) -> Option<&mut Pane<C>> {
        self.panes.iter_mut().find(|p| p.id == id)
    }

    pub fn active_pane(&self) -> &Pane<C> {
        self.pane(self.active).unwrap_or(&self.panes[0])
    }

    pub fn active_pane_mut(&mut self) -> &mut Pane<C> {
        let id = self.active;
        let i = self.panes.iter().position(|p| p.id == id).unwrap_or(0);
        &mut self.panes[i]
    }

    /// The panes on screen and where they are, in cells, inside `area`.
    pub fn visible(&self, area: Rect) -> Vec<(PaneId, Rect)> {
        match self.zoomed {
            Some(z) if self.layout.contains(z) => vec![(z, area)],
            _ => self.layout.rects(area),
        }
    }

    pub fn title(&self) -> &str {
        self.active_pane().display_title()
    }
}

/// The pane with this id, in whichever tab it is.
pub fn find_pane<C: Child>(tabs: &mut [Tab<C>], id: PaneId) -> Option<&mut Pane<C>> {
    tabs.iter_mut().find_map(|t| t.pane_mut(id))
}

/// A focus change: which pane had it before, and whether the tab is zoomed
/// (then the shown pane changes too, so the sizes change).
#[derive(Debug, PartialEq, Eq)]
pub struct Focused {
    pub old: PaneId,
    pub zoomed: bool,
}

/// What closing a pane or a tab did.
#[derive(Debug, PartialEq, Eq)]
pub enum Closed {
    /// It was the last pane of the last tab. Nothing was removed: the window
    /// should close instead.
    Window,
    /// The pane's tab went with it.
    Tab,
    /// Only the pane went.
    Pane,
}

/// A split that fits: how, which pane is cut and the id and size (in cells)
/// the new pane will have, so its shell can start at the right size.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct SplitPlan {
    pub axis: Axis,
    pub active: PaneId,
    pub new_id: PaneId,
    pub size: Rect,
}

/// All the tabs and which one is shown.
pub struct Session<C> {
    pub tabs: Vec<Tab<C>>,
    pub current: usize,
    next_id: PaneId,
}

impl<C: Child> Default for Session<C> {
    fn default() -> Self {
        Self::new()
    }
}

impl<C: Child> Session<C> {
    /// A session without tabs. Add the first one with [`Session::push_tab`]
    /// before using anything else.
    pub fn new() -> Self {
        Session {
            tabs: Vec::new(),
            current: 0,
            next_id: 1,
        }
    }

    /// The id the next pane will get.
    pub fn peek_id(&self) -> PaneId {
        self.next_id
    }

    /// Hands out a pane id.
    pub fn alloc_id(&mut self) -> PaneId {
        let id = self.next_id;
        self.next_id += 1;
        id
    }

    pub fn tab(&self) -> &Tab<C> {
        &self.tabs[self.current]
    }

    pub fn tab_mut(&mut self) -> &mut Tab<C> {
        &mut self.tabs[self.current]
    }

    pub fn active(&self) -> &Pane<C> {
        self.tab().active_pane()
    }

    pub fn pane_mut(&mut self, id: PaneId) -> Option<&mut Pane<C>> {
        find_pane(&mut self.tabs, id)
    }

    // ---- tabs

    /// Adds a tab after the others and shows it.
    pub fn push_tab(&mut self, pane: Pane<C>) {
        self.tabs.push(Tab::new(pane));
        self.current = self.tabs.len() - 1;
    }

    /// Shows tab `i`. Returns the active pane of the tab left and of the tab
    /// shown (they get focus reports), or `None` if nothing changed.
    pub fn switch_tab(&mut self, i: usize) -> Option<(PaneId, PaneId)> {
        if i >= self.tabs.len() || i == self.current {
            return None;
        }
        let before = self.tab().active;
        self.current = i;
        Some((before, self.tab().active))
    }

    /// The tab next to the current one, wrapping around.
    pub fn neighbor_tab(&self, forward: bool) -> usize {
        let n = self.tabs.len();
        if forward {
            (self.current + 1) % n
        } else {
            (self.current + n - 1) % n
        }
    }

    /// The tab for "go to tab `n`" (1 to 9). 9 is the last one, like in browsers.
    pub fn tab_number(&self, n: u8) -> usize {
        if n >= 9 {
            self.tabs.len() - 1
        } else {
            (n as usize).saturating_sub(1)
        }
    }

    /// Moves the current tab one place left or right. Returns false at the end.
    pub fn move_tab(&mut self, left: bool) -> bool {
        let i = self.current;
        let j = if left {
            i.checked_sub(1)
        } else {
            (i + 1 < self.tabs.len()).then_some(i + 1)
        };
        match j {
            Some(j) => {
                self.tabs.swap(i, j);
                self.current = j;
                true
            }
            None => false,
        }
    }

    /// Removes tab `i` and stops its programs. The only tab is left alone
    /// ([`Closed::Window`]).
    pub fn remove_tab(&mut self, i: usize) -> Closed {
        if self.tabs.len() == 1 {
            return Closed::Window;
        }
        let mut tab = self.tabs.remove(i);
        for p in &mut tab.panes {
            p.kill();
        }
        if i < self.current {
            self.current -= 1;
        }
        self.current = self.current.min(self.tabs.len() - 1);
        Closed::Tab
    }

    /// Removes a pane, and its tab if it was the last pane there.
    pub fn close_pane(&mut self, tab_index: usize, id: PaneId) -> Closed {
        let tab = &mut self.tabs[tab_index];
        if tab.layout.len() <= 1 {
            return self.remove_tab(tab_index);
        }
        if tab.active == id {
            tab.active = tab.layout.cycle(id, true);
        }
        if tab.zoomed == Some(id) {
            tab.zoomed = None;
        }
        tab.layout.remove(id);
        if let Some(i) = tab.panes.iter().position(|p| p.id == id) {
            tab.panes.remove(i).kill();
        }
        Closed::Pane
    }

    /// Stops every program.
    pub fn kill_all(&mut self) {
        for p in self.tabs.iter_mut().flat_map(|t| t.panes.iter_mut()) {
            p.kill();
        }
    }

    // ---- panes of the current tab

    /// Gives focus to pane `id` of the current tab. `None` if it has it
    /// already or isn't there.
    pub fn focus(&mut self, id: PaneId) -> Option<Focused> {
        let tab = self.tab_mut();
        if tab.active == id || !tab.layout.contains(id) {
            return None;
        }
        let old = tab.active;
        tab.active = id;
        let zoomed = tab.zoomed.is_some();
        if zoomed {
            tab.zoomed = Some(id);
        }
        Some(Focused { old, zoomed })
    }

    /// The pane next to the focused one in `dir` on screen.
    pub fn neighbor_pane(&self, dir: Dir, area: Rect) -> Option<PaneId> {
        let tab = self.tab();
        Layout::neighbor(&tab.visible(area), tab.active, dir)
    }

    /// The pane after or before the focused one, wrapping around.
    pub fn cycle_pane(&self, forward: bool) -> PaneId {
        let tab = self.tab();
        tab.layout.cycle(tab.active, forward)
    }

    /// Leaves the zoom. Returns true if the tab was zoomed.
    pub fn unzoom(&mut self) -> bool {
        self.tab_mut().zoomed.take().is_some()
    }

    /// Zooms the focused pane, or lets go of the zoom. A tab with one pane
    /// can't be zoomed.
    pub fn toggle_zoom(&mut self) {
        let tab = self.tab_mut();
        if tab.zoomed.is_some() {
            tab.zoomed = None;
        } else if tab.layout.len() > 1 {
            tab.zoomed = Some(tab.active);
        }
    }

    /// Moves the edge of the focused pane. Returns true if something moved
    /// (not while zoomed).
    pub fn resize(&mut self, area: Rect, dir: Dir) -> bool {
        let tab = self.tab_mut();
        if tab.zoomed.is_some() {
            return false;
        }
        let id = tab.active;
        // Sideways steps are two cells, because a cell is about half as wide
        // as it is high.
        let cells = if matches!(dir, Dir::Left | Dir::Right) {
            2
        } else {
            1
        };
        tab.layout.resize(area, id, dir, cells);
        true
    }

    /// Works out a split of the focused pane (`None` for the longer side of
    /// it) without doing it, so the new shell can start at its final size.
    /// `None` if there is no room.
    pub fn plan_split(
        &self,
        axis: Option<Axis>,
        area: Rect,
        (cell_w, cell_h): (i32, i32),
    ) -> Option<SplitPlan> {
        let tab = self.tab();
        let active = tab.active;
        let (_, r) = tab
            .layout
            .rects(area)
            .into_iter()
            .find(|(id, _)| *id == active)?;
        let axis = axis.unwrap_or_else(|| Layout::auto_axis(r, cell_w, cell_h));
        if !Layout::can_split(r, axis) {
            return None;
        }
        let new_id = self.next_id;
        let mut probe = tab.layout.clone();
        probe.split(active, axis, new_id);
        let (_, size) = probe
            .rects(area)
            .into_iter()
            .find(|(id, _)| *id == new_id)?;
        Some(SplitPlan {
            axis,
            active,
            new_id,
            size,
        })
    }

    /// Carries out a split from [`Session::plan_split`] with the new pane
    /// (whose id came from [`Session::alloc_id`]); the new pane gets focus.
    pub fn commit_split(&mut self, plan: SplitPlan, pane: Pane<C>) {
        debug_assert_eq!(pane.id, plan.new_id, "the pane must have the planned id");
        let tab = self.tab_mut();
        tab.layout.split(plan.active, plan.axis, plan.new_id);
        tab.panes.push(pane);
        tab.active = plan.new_id;
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::config::Config;
    use crate::term::GridSize;
    use std::cell::RefCell;
    use std::rc::Rc;

    /// Records what happened to it.
    #[derive(Default, Clone)]
    struct Fake {
        log: Rc<RefCell<Vec<String>>>,
    }

    impl Child for Fake {
        fn write(&mut self, bytes: &[u8]) {
            self.log
                .borrow_mut()
                .push(format!("write {}", String::from_utf8_lossy(bytes)));
        }
        fn kill(&mut self) {
            self.log.borrow_mut().push("kill".into());
        }
    }

    const AREA: Rect = Rect {
        x: 0,
        y: 0,
        w: 100,
        h: 30,
    };

    fn pane(session: &mut Session<Fake>, log: &Rc<RefCell<Vec<String>>>) -> Pane<Fake> {
        let id = session.alloc_id();
        Pane {
            id,
            terminal: Terminal::new(&Config::default(), GridSize { cols: 10, rows: 5 }),
            pty: Some(Fake { log: log.clone() }),
            title: None,
            label: format!("pane{id}"),
            started: Instant::now(),
        }
    }

    /// A session with one tab and a shared log of what its programs saw.
    fn start() -> (Session<Fake>, Rc<RefCell<Vec<String>>>) {
        let log = Rc::new(RefCell::new(Vec::new()));
        let mut s = Session::new();
        let p = pane(&mut s, &log);
        s.push_tab(p);
        (s, log)
    }

    fn split(s: &mut Session<Fake>, log: &Rc<RefCell<Vec<String>>>, axis: Axis) -> PaneId {
        let plan = s
            .plan_split(Some(axis), AREA, (8, 16))
            .expect("room to split");
        let p = pane(s, log);
        let id = p.id;
        s.commit_split(plan, p);
        id
    }

    fn ids(s: &Session<Fake>) -> Vec<PaneId> {
        s.tab().panes.iter().map(|p| p.id).collect()
    }

    #[test]
    fn a_split_gets_focus_and_the_size_it_was_planned_with() {
        let (mut s, log) = start();
        let plan = s.plan_split(Some(Axis::Columns), AREA, (8, 16)).unwrap();
        assert_eq!(plan.active, 1);
        assert_eq!(plan.new_id, 2);
        assert_eq!(plan.size.h, AREA.h);
        assert!(plan.size.w < AREA.w);
        let p = pane(&mut s, &log);
        s.commit_split(plan, p);
        assert_eq!(s.tab().active, 2);
        assert_eq!(ids(&s), [1, 2]);
        // The panes really have the size that was planned.
        let rect = s
            .tab()
            .layout
            .rects(AREA)
            .into_iter()
            .find(|(i, _)| *i == 2);
        assert_eq!(rect.map(|(_, r)| r), Some(plan.size));
    }

    #[test]
    fn a_split_with_no_room_is_refused() {
        let (s, _) = start();
        let tiny = Rect {
            x: 0,
            y: 0,
            w: 3,
            h: 1,
        };
        assert!(s.plan_split(Some(Axis::Columns), tiny, (8, 16)).is_none());
        assert!(s.plan_split(Some(Axis::Rows), tiny, (8, 16)).is_none());
    }

    #[test]
    fn auto_split_cuts_the_longer_side() {
        let (s, _) = start();
        // 100 cells of 8px are wider than 30 rows of 16px: side by side.
        let plan = s.plan_split(None, AREA, (8, 16)).unwrap();
        assert_eq!(plan.axis, Axis::Columns);
        let tall = Rect {
            x: 0,
            y: 0,
            w: 20,
            h: 60,
        };
        assert_eq!(s.plan_split(None, tall, (8, 16)).unwrap().axis, Axis::Rows);
    }

    #[test]
    fn focus_moves_and_reports_who_had_it() {
        let (mut s, log) = start();
        let second = split(&mut s, &log, Axis::Columns);
        assert_eq!(
            s.focus(1),
            Some(Focused {
                old: second,
                zoomed: false
            })
        );
        assert_eq!(s.tab().active, 1);
        // Already there, or not in this tab.
        assert_eq!(s.focus(1), None);
        assert_eq!(s.focus(99), None);
    }

    #[test]
    fn neighbor_and_cycle_follow_the_layout() {
        let (mut s, log) = start();
        let second = split(&mut s, &log, Axis::Columns);
        s.focus(1);
        assert_eq!(s.neighbor_pane(Dir::Right, AREA), Some(second));
        assert_eq!(s.neighbor_pane(Dir::Left, AREA), None);
        assert_eq!(s.cycle_pane(true), second);
        assert_eq!(s.cycle_pane(false), second);
    }

    #[test]
    fn zoom_follows_focus_and_ends_on_split() {
        let (mut s, log) = start();
        s.toggle_zoom();
        assert!(s.tab().zoomed.is_none(), "one pane can't be zoomed");
        let second = split(&mut s, &log, Axis::Rows);
        s.toggle_zoom();
        assert_eq!(s.tab().zoomed, Some(second));
        assert_eq!(s.tab().visible(AREA), vec![(second, AREA)]);
        // Moving focus while zoomed shows the other pane.
        assert_eq!(
            s.focus(1),
            Some(Focused {
                old: second,
                zoomed: true
            })
        );
        assert_eq!(s.tab().zoomed, Some(1));
        // Not resizable while zoomed.
        assert!(!s.resize(AREA, Dir::Right));
        assert!(s.unzoom());
        assert!(!s.unzoom());
        assert!(s.resize(AREA, Dir::Down));
    }

    #[test]
    fn closing_a_pane_stops_it_and_moves_focus() {
        let (mut s, log) = start();
        let second = split(&mut s, &log, Axis::Columns);
        assert_eq!(s.close_pane(0, second), Closed::Pane);
        assert_eq!(ids(&s), [1]);
        assert_eq!(s.tab().active, 1);
        assert_eq!(log.borrow().as_slice(), ["kill"]);
        assert!(s.tab().layout.contains(1) && !s.tab().layout.contains(second));
    }

    #[test]
    fn closing_the_zoomed_pane_ends_the_zoom() {
        let (mut s, log) = start();
        let second = split(&mut s, &log, Axis::Columns);
        s.toggle_zoom();
        s.close_pane(0, second);
        assert!(s.tab().zoomed.is_none());
    }

    #[test]
    fn closing_the_last_pane_of_a_tab_removes_the_tab() {
        let (mut s, log) = start();
        let p = pane(&mut s, &log);
        s.push_tab(p);
        assert_eq!((s.tabs.len(), s.current), (2, 1));
        assert_eq!(s.close_pane(1, 2), Closed::Tab);
        assert_eq!((s.tabs.len(), s.current), (1, 0));
        // The very last pane is not removed: the window closes instead.
        assert_eq!(s.close_pane(0, 1), Closed::Window);
        assert_eq!(s.tabs.len(), 1);
        assert_eq!(log.borrow().as_slice(), ["kill"]);
    }

    #[test]
    fn removing_a_tab_keeps_the_same_tab_shown() {
        let (mut s, log) = start();
        for _ in 0..3 {
            let p = pane(&mut s, &log);
            s.push_tab(p);
        }
        // Tabs: [1, 2, 3, 4], showing the last.
        assert_eq!(s.current, 3);
        s.switch_tab(2);
        assert_eq!(s.remove_tab(0), Closed::Tab);
        assert_eq!(s.current, 1, "still on the tab that was 3");
        assert_eq!(s.tab().panes[0].id, 3);
        s.switch_tab(2);
        s.remove_tab(2);
        assert_eq!(s.current, 1, "the one before takes over");
    }

    #[test]
    fn switching_reports_the_panes_involved() {
        let (mut s, log) = start();
        let p = pane(&mut s, &log);
        s.push_tab(p);
        assert_eq!(s.switch_tab(0), Some((2, 1)));
        assert_eq!(s.switch_tab(0), None);
        assert_eq!(s.switch_tab(7), None);
    }

    #[test]
    fn tab_neighbors_wrap_and_nine_is_the_last() {
        let (mut s, log) = start();
        for _ in 0..4 {
            let p = pane(&mut s, &log);
            s.push_tab(p);
        }
        s.switch_tab(4);
        assert_eq!(s.neighbor_tab(true), 0);
        assert_eq!(s.neighbor_tab(false), 3);
        s.switch_tab(0);
        assert_eq!(s.neighbor_tab(false), 4);
        assert_eq!(s.tab_number(1), 0);
        assert_eq!(s.tab_number(3), 2);
        assert_eq!(s.tab_number(9), 4);
    }

    #[test]
    fn tabs_can_be_moved_but_not_past_the_ends() {
        let (mut s, log) = start();
        for _ in 0..2 {
            let p = pane(&mut s, &log);
            s.push_tab(p);
        }
        let order = |s: &Session<Fake>| s.tabs.iter().map(|t| t.panes[0].id).collect::<Vec<_>>();
        assert!(!s.move_tab(false), "already last");
        assert!(s.move_tab(true));
        assert_eq!((order(&s), s.current), (vec![1, 3, 2], 1));
        assert!(s.move_tab(true));
        assert!(!s.move_tab(true), "already first");
        assert_eq!((order(&s), s.current), (vec![3, 1, 2], 0));
    }

    #[test]
    fn pane_ids_are_never_reused() {
        let (mut s, log) = start();
        let second = split(&mut s, &log, Axis::Columns);
        s.close_pane(0, second);
        let third = split(&mut s, &log, Axis::Columns);
        assert_eq!((second, third), (2, 3));
        assert_eq!(s.peek_id(), 4);
    }

    #[test]
    fn panes_are_found_in_any_tab() {
        let (mut s, log) = start();
        let p = pane(&mut s, &log);
        s.push_tab(p);
        assert!(s.pane_mut(1).is_some(), "pane 1 is in the other tab");
        assert!(s.pane_mut(5).is_none());
        s.pane_mut(1).unwrap().write(b"hi");
        assert_eq!(log.borrow().as_slice(), ["write hi"]);
    }

    #[test]
    fn titles_fall_back_to_the_label() {
        let (mut s, _) = start();
        assert_eq!(s.tab().title(), "pane1");
        s.pane_mut(1).unwrap().title = Some(String::new());
        assert_eq!(s.tab().title(), "pane1");
        s.pane_mut(1).unwrap().title = Some("nvim".into());
        assert_eq!(s.active().display_title(), "nvim");
    }

    #[test]
    fn kill_all_stops_every_program() {
        let (mut s, log) = start();
        split(&mut s, &log, Axis::Columns);
        let p = pane(&mut s, &log);
        s.push_tab(p);
        s.kill_all();
        assert_eq!(log.borrow().iter().filter(|l| *l == "kill").count(), 3);
    }
}
