//! The mouse: selecting and copying text, clicks and drags that programs ask
//! for (nvim, tmux, htop...), links, and what the wheel does.
//!
//! What can be decided without a window lives in `crate::select` (cells,
//! words, links) and `crate::mouse` (the bytes for programs, click counting),
//! where it is tested. This file connects those to the window's messages.
//!
//! Rules, in the order they apply to a click in a pane:
//!
//! 1. The tab bar and the lines between panes belong to mittens.
//! 2. A click on a pane that isn't focused only focuses it.
//! 3. If the program turned the mouse on and Shift is not held, the click goes
//!    to the program. Shift always means "I want to select".
//! 4. Otherwise mittens selects text: drag, double click for a word, triple
//!    click for a line, Ctrl+Alt drag for a rectangle, Shift+click to extend,
//!    Ctrl+click on a link to open it.

use super::*;
use crate::config::RightClick;
use crate::mouse::{self, Button, Clicks};
use crate::select::{self, Edge, Hit};
use alacritty_terminal::selection::SelectionType;

/// How often the view scrolls while a drag is held below or above the pane.
const SELECT_TICK: u32 = 50;

/// What the window has to do after a button went down.
pub(super) enum Down {
    Nothing,
    /// Keep getting mouse messages while the button is held.
    Capture,
    /// The last tab was closed with a middle click.
    CloseWindow,
    /// Show the title bar's menu here.
    Menu,
}

/// What is going on with the pointer between messages.
#[derive(Default)]
pub(super) struct Pointer {
    /// A left-button drag is selecting text in this pane.
    select: Option<PaneId>,
    /// This button went down on a program that asked for the mouse; its
    /// drag and release go there too.
    report: Option<(PaneId, Button)>,
    /// The last cell a motion was reported for, so a report goes out only
    /// when the pointer reaches another cell.
    last_cell: Option<(PaneId, usize, usize)>,
    clicks: Clicks,
    /// Where the pointer is, in window pixels.
    pos: (i32, i32),
    /// TIMER_SELECT runs.
    scroll_timer: bool,
}

impl Pointer {
    /// Is a button being held that wants the pointer captured?
    pub(super) fn holding(&self) -> bool {
        self.select.is_some() || self.report.is_some()
    }
}

impl App {
    // ---- where things are

    /// The pane under a pixel.
    pub(super) fn pane_at(&self, x: i32, y: i32) -> Option<PaneId> {
        let (cx, cy) = self.cell_at(x, y);
        self.tab()
            .visible(self.area())
            .into_iter()
            .find(|(_, r)| r.contains(cx, cy))
            .map(|(id, _)| id)
    }

    /// The divider under a pixel.
    fn divider_at(&self, x: i32, y: i32) -> Option<crate::layout::Divider> {
        let tab = self.tab();
        if tab.zoomed.is_some() {
            return None;
        }
        let (cx, cy) = self.cell_at(x, y);
        tab.layout
            .dividers(self.area())
            .into_iter()
            .find(|d| d.rect.contains(cx, cy))
    }

    /// The top-left corner of a pane, in window pixels.
    fn pane_origin(&self, id: PaneId) -> Option<(i32, i32)> {
        let f = &self.renderer.fonts;
        let (_, r) = self
            .tab()
            .visible(self.area())
            .into_iter()
            .find(|(i, _)| *i == id)?;
        Some((f.pad + r.x * f.cell_w, f.pad + r.y * f.cell_h))
    }

    /// The cell of pane `id` under window pixel (`x`, `y`). Pixels outside
    /// the pane give the nearest cell.
    fn hit(&self, id: PaneId, x: i32, y: i32) -> Option<Hit> {
        let (ox, oy) = self.pane_origin(id)?;
        let f = &self.renderer.fonts;
        let pane = self.tab().pane(id)?;
        Some(select::locate(
            &pane.terminal.term,
            x - ox,
            y - oy,
            f.cell_w,
            f.cell_h,
        ))
    }

    /// Did the program in pane `id` ask for mouse reports?
    fn wants_mouse(&self, id: PaneId) -> bool {
        self.tab()
            .pane(id)
            .is_some_and(|p| p.terminal.mode().intersects(TermMode::MOUSE_MODE))
    }

    // ---- telling programs

    /// Tell the program in pane `id` about a mouse event, if it asked.
    fn report_mouse(&mut self, id: PaneId, event: mouse::Event, hit: &Hit, mods: Mods) {
        let Some(p) = find_pane(&mut self.session.tabs, id) else {
            return;
        };
        let mode = p.terminal.mode();
        if let Some(bytes) = mouse::encode(event, hit.col, hit.row, mods, mode) {
            if let Some(pty) = &mut p.pty {
                pty.write(&bytes);
            }
            self.shared.log("mouse ->", &bytes);
        }
    }

    /// Focus in/out reports (`ESC [ I` / `ESC [ O`) for programs that asked
    /// with mode 1004, such as nvim (which uses them to check files again).
    pub(super) fn report_focus(&mut self, id: PaneId, gained: bool) {
        let Some(p) = find_pane(&mut self.session.tabs, id) else {
            return;
        };
        if !p.terminal.mode().contains(TermMode::FOCUS_IN_OUT) {
            return;
        }
        let bytes: &[u8] = if gained { b"\x1b[I" } else { b"\x1b[O" };
        if let Some(pty) = &mut p.pty {
            pty.write(bytes);
        }
    }

    // ---- buttons

    /// A mouse button went down at window pixel (`x`, `y`).
    pub(super) fn on_button_down(&mut self, button: Button, x: i32, y: i32) -> Down {
        self.pointer.pos = (x, y);
        let (cx, cy) = self.cell_at(x, y);

        // The title bar, when it is shown, is over everything else.
        if self.on_title_bar(x, y) {
            return self.title_button_down(button, x, y);
        }

        // The tab bar.
        if self.bar_for(self.session.tabs.len()) && cy == 0 {
            if let Some(i) = chrome::tab_at(&self.layers.spans, cx) {
                match button {
                    Button::Left => self.switch_tab(i),
                    Button::Middle => {
                        if self.remove_tab(i) {
                            return Down::CloseWindow;
                        }
                    }
                    Button::Right => {}
                }
            }
            return Down::Nothing;
        }

        // The lines between panes.
        if button == Button::Left
            && let Some(d) = self.divider_at(x, y)
        {
            self.drag = Some(d.path);
            return Down::Capture;
        }

        let Some(id) = self.pane_at(x, y) else {
            return Down::Nothing;
        };
        // The first click on another pane only moves the focus, so it can't
        // start a selection or press something in a program by accident.
        if id != self.tab().active {
            self.focus(id);
            if button == Button::Left {
                return Down::Nothing;
            }
        }
        let Some(hit) = self.hit(id, x, y) else {
            return Down::Nothing;
        };
        let mods = current_mods();

        // A program that asked for the mouse gets it, unless Shift is held.
        if self.wants_mouse(id) && !mods.shift {
            self.report_mouse(id, mouse::Event::Press(button), &hit, mods);
            self.pointer.report = Some((id, button));
            self.pointer.last_cell = Some((id, hit.col, hit.row));
            self.typed_at = Some(Instant::now());
            return Down::Capture;
        }

        match button {
            Button::Left => self.left_press(id, hit, (x, y), mods),
            Button::Right => {
                self.right_click(id);
                Down::Nothing
            }
            Button::Middle => {
                self.paste();
                Down::Nothing
            }
        }
    }

    /// Left button on text: select, or open a link.
    fn left_press(&mut self, id: PaneId, hit: Hit, at: (i32, i32), mods: Mods) -> Down {
        // Ctrl+click opens a link (Ctrl+Alt is the rectangle selection).
        if mods.ctrl
            && !mods.alt
            && let Some(pane) = self.tab().pane(id)
            && let Some(link) = select::link_at(&pane.terminal.term, hit.point)
        {
            open_url(self.hwnd, &link.url);
            return Down::Nothing;
        }

        let interval = unsafe { GetDoubleClickTime() } as u64;
        let slop = unsafe {
            (
                GetSystemMetrics(SM_CXDOUBLECLK),
                GetSystemMetrics(SM_CYDOUBLECLK),
            )
        };
        let now = self.shared.start.elapsed().as_millis() as u64;
        let count =
            self.pointer
                .clicks
                .press(id as u64, at, now, interval, (slop.0 / 2, slop.1 / 2));

        let kind = match count {
            2 => SelectionType::Semantic,
            3 => SelectionType::Lines,
            _ if mods.ctrl && mods.alt => SelectionType::Block,
            _ => SelectionType::Simple,
        };
        let Some(pane) = self.tab_mut().pane_mut(id) else {
            return Down::Nothing;
        };
        let term = &mut pane.terminal.term;
        if mods.shift && count == 1 && select::has_text(term) {
            // Shift+click moves the end of what is selected.
            select::extend(term, &hit);
        } else {
            select::start(term, kind, &hit);
        }
        self.pointer.select = Some(id);
        self.redraw_now();
        Down::Capture
    }

    /// Right button on text. Like Windows Terminal: with something selected it
    /// copies (and lets go of the selection), without it pastes.
    fn right_click(&mut self, id: PaneId) {
        if self.cfg.mouse.right_click == RightClick::None {
            return;
        }
        let selected = self
            .tab()
            .pane(id)
            .is_some_and(|p| select::has_text(&p.terminal.term));
        if selected {
            self.copy_selection();
            if let Some(p) = self.tab_mut().pane_mut(id) {
                select::clear(&mut p.terminal.term);
            }
            self.redraw_now();
        } else {
            self.paste();
        }
    }

    /// A mouse button was let go.
    pub(super) fn on_button_up(&mut self, button: Button, x: i32, y: i32) {
        self.pointer.pos = (x, y);
        if button == Button::Left && self.title_button_up(x, y) {
            return;
        }
        if button == Button::Left {
            self.drag = None;
        }
        if let Some((id, held)) = self.pointer.report
            && held == button
        {
            self.pointer.report = None;
            self.pointer.last_cell = None;
            if let Some(hit) = self.hit(id, x, y) {
                self.report_mouse(id, mouse::Event::Release(button), &hit, current_mods());
            }
            self.typed_at = Some(Instant::now());
            return;
        }
        if button == Button::Left
            && let Some(id) = self.pointer.select.take()
        {
            self.stop_autoscroll();
            let copy = self.cfg.mouse.copy_on_select;
            let Some(pane) = self.tab_mut().pane_mut(id) else {
                return;
            };
            if select::has_text(&pane.terminal.term) {
                if copy {
                    self.copy_selection_of(id);
                }
            } else if select::clear(&mut pane.terminal.term) {
                // A click without a drag lets go of the old selection.
                self.redraw_now();
            }
        }
    }

    /// The window lost the mouse (another window took it, or we let go).
    pub(super) fn on_capture_lost(&mut self) {
        self.title_capture_lost();
        self.drag = None;
        self.pointer.report = None;
        self.pointer.last_cell = None;
        if self.pointer.select.take().is_some() {
            self.stop_autoscroll();
        }
    }

    // ---- moving

    pub(super) fn on_mouse_move(&mut self, x: i32, y: i32) {
        self.pointer.pos = (x, y);
        self.title_update(Some((x, y)));
        self.title_hover(x, y);
        if self.on_title_bar(x, y) && !self.pointer.holding() && self.drag.is_none() {
            return; // over the bar, not over the program under it
        }
        if self.drag.is_some() {
            self.drag_divider(x, y);
            return;
        }
        let mods = current_mods();
        if let Some((id, button)) = self.pointer.report {
            self.report_motion(id, x, y, Some(button), mods);
        } else if let Some(id) = self.pointer.select {
            self.drag_selection(id);
        } else if !mods.shift
            && let Some(id) = self.pane_at(x, y)
            && self
                .tab()
                .pane(id)
                .is_some_and(|p| p.terminal.mode().contains(TermMode::MOUSE_MOTION))
        {
            // Programs that asked for every movement (mode 1003).
            self.report_motion(id, x, y, None, mods);
        }
    }

    /// Report that the pointer moved, if it reached another cell.
    fn report_motion(&mut self, id: PaneId, x: i32, y: i32, held: Option<Button>, mods: Mods) {
        let Some(hit) = self.hit(id, x, y) else {
            return;
        };
        if self.pointer.last_cell == Some((id, hit.col, hit.row)) {
            return;
        }
        self.pointer.last_cell = Some((id, hit.col, hit.row));
        self.report_mouse(id, mouse::Event::Move(held), &hit, mods);
    }

    /// A divider is being dragged.
    fn drag_divider(&mut self, x: i32, y: i32) {
        let Some(path) = self.drag.clone() else {
            return;
        };
        let area = self.area();
        let (cx, cy) = self.cell_at(x, y);
        let tab = self.tab_mut();
        let Some(d) = tab
            .layout
            .dividers(area)
            .into_iter()
            .find(|d| d.path == path)
        else {
            return;
        };
        let before = tab.layout.divider_pos(area, &path);
        tab.layout.set_divider(
            area,
            &path,
            match d.axis {
                Axis::Columns => cx,
                Axis::Rows => cy,
            },
        );
        if tab.layout.divider_pos(area, &path) != before {
            self.relayout();
        }
    }

    /// The pointer moved while the left button selects.
    fn drag_selection(&mut self, id: PaneId) {
        let (x, y) = self.pointer.pos;
        let Some(hit) = self.hit(id, x, y) else {
            self.pointer.select = None;
            return;
        };
        if let Some(p) = self.tab_mut().pane_mut(id) {
            select::extend(&mut p.terminal.term, &hit);
        }
        // Past the top or bottom edge the view keeps scrolling by itself.
        if hit.edge == Edge::Inside {
            self.stop_autoscroll();
        } else if !self.pointer.scroll_timer {
            self.pointer.scroll_timer = true;
            unsafe { SetTimer(self.hwnd, TIMER_SELECT, SELECT_TICK, None) };
        }
        self.redraw_now();
    }

    /// TIMER_SELECT: scroll while a drag is held past the edge.
    pub(super) fn on_select_tick(&mut self) {
        let Some(id) = self.pointer.select else {
            self.stop_autoscroll();
            return;
        };
        let (x, y) = self.pointer.pos;
        let Some(hit) = self.hit(id, x, y) else {
            self.stop_autoscroll();
            return;
        };
        let (Some((_, oy)), cell_h) = (self.pane_origin(id), self.renderer.fonts.cell_h.max(1))
        else {
            return;
        };
        let rows = self
            .tab()
            .pane(id)
            .map_or(0, |p| p.terminal.term.screen_lines() as i32);
        // How far past the edge, in cells: further away scrolls faster.
        let far = match hit.edge {
            Edge::Above => (oy - y) / cell_h,
            Edge::Below => (y - (oy + rows * cell_h)) / cell_h,
            Edge::Inside => {
                self.stop_autoscroll();
                return;
            }
        };
        let lines = 1 + far.clamp(0, 4);
        if let Some(p) = self.tab_mut().pane_mut(id) {
            p.terminal.scroll(if hit.edge == Edge::Above {
                lines
            } else {
                -lines
            });
        }
        // The cell under the pointer is another one now.
        if let Some(hit) = self.hit(id, x, y)
            && let Some(p) = self.tab_mut().pane_mut(id)
        {
            select::extend(&mut p.terminal.term, &hit);
        }
        self.redraw_now();
    }

    fn stop_autoscroll(&mut self) {
        if self.pointer.scroll_timer {
            self.pointer.scroll_timer = false;
            unsafe { KillTimer(self.hwnd, TIMER_SELECT) };
        }
    }

    // ---- the wheel

    /// The wheel turned with the mouse at (`x`, `y`) in the window.
    pub(super) fn on_wheel(&mut self, delta: i16, x: i32, y: i32) {
        // 120 units per notch, 3 lines per notch.
        self.wheel_rest += delta as i32;
        let lines = self.wheel_rest / 40;
        self.wheel_rest -= lines * 40;
        if lines == 0 {
            return;
        }
        // The pane under the mouse gets it, focused or not.
        let id = self.pane_at(x, y).unwrap_or(self.tab().active);
        let mods = current_mods();
        let mode = match self.tab().pane(id) {
            Some(p) => p.terminal.mode(),
            None => return,
        };

        if mode.intersects(TermMode::MOUSE_MODE)
            && !mods.shift
            && let Some(hit) = self.hit(id, x, y)
        {
            let event = if lines > 0 {
                mouse::Event::WheelUp
            } else {
                mouse::Event::WheelDown
            };
            for _ in 0..lines.unsigned_abs() {
                self.report_mouse(id, event, &hit, mods);
            }
            self.typed_at = Some(Instant::now());
            return;
        }

        let tab = &mut self.session.tabs[self.session.current];
        let Some(pane) = tab.pane_mut(id) else {
            return;
        };
        if mode.contains(TermMode::ALT_SCREEN) {
            // Full-screen apps (less, vim) get arrow keys instead.
            if mode.contains(TermMode::ALTERNATE_SCROLL) {
                let key = if lines > 0 { Key::Up } else { Key::Down };
                let bytes =
                    keys::encode_key(key, Mods::default(), mode.contains(TermMode::APP_CURSOR))
                        .unwrap_or_default();
                for _ in 0..lines.unsigned_abs() {
                    if let Some(pty) = &mut pane.pty {
                        pty.write(&bytes);
                    }
                }
                self.typed_at = Some(Instant::now());
            }
        } else {
            pane.terminal.scroll(lines);
            // A selection moves with the text, so it keeps its meaning.
            self.redraw_now();
        }
    }

    // ---- clipboard

    /// Copy what is selected in the focused pane. Returns whether there was
    /// something to copy.
    pub(super) fn copy_selection(&mut self) -> bool {
        let id = self.tab().active;
        self.copy_selection_of(id)
    }

    fn copy_selection_of(&mut self, id: PaneId) -> bool {
        let text = self
            .tab()
            .pane(id)
            .and_then(|p| select::text(&p.terminal.term));
        match text {
            Some(text) => set_clipboard_text(self.hwnd, &text),
            None => false,
        }
    }

    /// Select everything in the focused pane, scrollback included.
    pub(super) fn select_all(&mut self) {
        select::select_all(&mut self.tab_mut().active_pane_mut().terminal.term);
        self.redraw_now();
    }

    // ---- the pointer's shape

    /// Which mouse cursor to show at a pixel.
    pub(super) fn cursor_at(&self, x: i32, y: i32) -> windows_sys::core::PCWSTR {
        let axis_cursor = |axis| match axis {
            Axis::Columns => IDC_SIZEWE,
            Axis::Rows => IDC_SIZENS,
        };
        if let Some(path) = &self.drag
            && let Some(d) = self
                .tab()
                .layout
                .dividers(self.area())
                .into_iter()
                .find(|d| &d.path == path)
        {
            return axis_cursor(d.axis);
        }
        if self.on_title_bar(x, y) {
            return IDC_ARROW;
        }
        let (_, cy) = self.cell_at(x, y);
        if self.bar_for(self.session.tabs.len()) && cy == 0 {
            return IDC_ARROW;
        }
        if let Some(d) = self.divider_at(x, y) {
            return axis_cursor(d.axis);
        }
        // A hand over a link while Ctrl is held, which is what opens it.
        let mods = current_mods();
        if mods.ctrl
            && !mods.alt
            && let Some(id) = self.pane_at(x, y)
            && (!self.wants_mouse(id) || mods.shift)
            && let Some(hit) = self.hit(id, x, y)
            && let Some(pane) = self.tab().pane(id)
            && select::link_at(&pane.terminal.term, hit.point).is_some()
        {
            return IDC_HAND;
        }
        IDC_IBEAM
    }
}

/// Open a web address in the default browser. Only `select::find_url`'s
/// schemes (https, http, ftp) get here, never `file:` or a program path.
fn open_url(hwnd: HWND, url: &str) {
    use windows_sys::Win32::UI::Shell::ShellExecuteW;
    let verb = wide("open");
    let target = wide(url);
    unsafe {
        ShellExecuteW(
            hwnd,
            verb.as_ptr(),
            target.as_ptr(),
            null(),
            null(),
            SW_SHOWNORMAL,
        );
    }
}
