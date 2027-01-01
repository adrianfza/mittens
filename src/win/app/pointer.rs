//! The mouse: selecting and copying text, clicks and drags that programs ask for (nvim, tmux,
//! htop...), links, and what the wheel does.

use super::*;
use crate::config::{RightClick, TitleBarMode};
use crate::mouse::{self, Button, Clicks};
use crate::select::{self, Edge, Hit};
use crate::underline;
use alacritty_terminal::index::Point;
use alacritty_terminal::selection::SelectionType;

const SELECT_TICK: u32 = 50;

pub(super) enum Down {
    Nothing,
    Capture,
    CloseWindow,
    Menu,
    MoveWindow,
}

#[derive(Default)]
pub(super) struct Pointer {
    select: Option<PaneId>,
    report: Option<(PaneId, Button)>,
    last_cell: Option<(PaneId, usize, usize)>,
    clicks: Clicks,
    pos: (i32, i32),
    scroll_timer: bool,
    inside: bool,
    link: Option<(PaneId, Point, Point)>,
    menu: bool,
}

impl Pointer {
    pub(super) fn holding(&self) -> bool {
        self.select.is_some() || self.report.is_some() || self.menu
    }
}

impl App {
    pub(super) fn pane_at(&self, x: i32, y: i32) -> Option<PaneId> {
        let (cx, cy) = self.cell_at(x, y);
        self.tab()
            .visible(self.area())
            .into_iter()
            .find(|(_, r)| r.contains(cx, cy))
            .map(|(id, _)| id)
    }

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

    fn pane_origin(&self, id: PaneId) -> Option<(i32, i32)> {
        let f = &self.renderer.fonts;
        let (_, r) = self
            .tab()
            .visible(self.area())
            .into_iter()
            .find(|(i, _)| *i == id)?;
        Some((f.pad + r.x * f.cell_w, f.pad + r.y * f.cell_h))
    }

    fn hit(&self, id: PaneId, x: i32, y: i32) -> Option<Hit> {
        let (ox, oy) = self.pane_origin(id)?;
        let f = &self.renderer.fonts;
        let pane = self.tab().pane(id)?;
        Some(select::locate(
            &pane.terminal.term,
            x - ox,
            y - oy,
            (f.cell_w, f.cell_h),
            pane.terminal.cut(f.cell_h),
        ))
    }

    fn wants_mouse(&self, id: PaneId) -> bool {
        self.tab()
            .pane(id)
            .is_some_and(|p| p.terminal.mode().intersects(TermMode::MOUSE_MODE))
    }

    /// The link Ctrl+click would open at `(x, y)`.
    fn link_at_pixel(&self, x: i32, y: i32) -> Option<(PaneId, select::Link)> {
        let mods = current_mods();
        if !mods.ctrl || mods.alt {
            return None;
        }
        let id = self.pane_at(x, y)?;
        if self.wants_mouse(id) && !mods.shift {
            return None;
        }
        let hit = self.hit(id, x, y)?;
        let pane = self.tab().pane(id)?;
        Some((id, select::link_at(&pane.terminal.term, hit.point)?))
    }

    /// The link to underline: the one under the pointer, when nothing else has the mouse.
    fn hovered_link(&self) -> Option<(PaneId, select::Link)> {
        if !current_mods().ctrl || !self.focused || !self.pointer.inside {
            return None;
        }
        let (x, y) = self.pointer.pos;
        let elsewhere = self.pointer.holding()
            || self.drag.is_some()
            || self.hints.is_some()
            || self.on_title_bar(x, y)
            || (self.bar_for(self.session.tabs.len()) && self.cell_at(x, y).1 == 0)
            || self.divider_at(x, y).is_some();
        if elsewhere {
            return None;
        }
        self.link_at_pixel(x, y)
    }

    /// The line under the hovered link.
    pub(super) fn link_underline(&self) -> Vec<Fill> {
        let Some((id, link)) = self.hovered_link() else {
            return Vec::new();
        };
        let (Some(origin), Some(pane)) = (self.pane_origin(id), self.tab().pane(id)) else {
            return Vec::new();
        };
        let f = &self.renderer.fonts;
        let metrics = underline::Metrics {
            cell_w: f.cell_w,
            cell_h: f.cell_h,
            ascent: f.ascent,
            thick: f.line_thickness(),
        };
        let cut = pane.terminal.cut(f.cell_h);
        let spans = select::screen_spans(&pane.terminal.term, link.start, link.end, cut);
        let bottom = origin.1 + pane.terminal.term.screen_lines() as i32 * f.cell_h;
        let theme = self
            .theme
            .for_profile(&self.profile_themes, pane.profile.as_deref());
        underline::under_cells(&spans, (origin.0, origin.1 - cut), metrics)
            .into_iter()
            .filter(|b| b.y >= origin.1 && b.y + b.h <= bottom)
            .map(|b| Fill {
                rect: [b.x, b.y, b.w, b.h],
                color: theme.accent,
            })
            .collect()
    }

    /// Redraws and sets the pointer shape when the link under the pointer changes.
    pub(super) fn update_link_hover(&mut self) {
        let now = self
            .hovered_link()
            .map(|(id, link)| (id, link.start, link.end));
        if now == self.pointer.link {
            return;
        }
        self.pointer.link = now;
        if self.pointer.inside {
            let (x, y) = self.pointer.pos;
            unsafe { SetCursor(LoadCursorW(null_mut(), self.cursor_at(x, y))) };
        }
        if now.is_some() {
            let mut leave = TRACKMOUSEEVENT {
                cbSize: size_of::<TRACKMOUSEEVENT>() as u32,
                dwFlags: TME_LEAVE,
                hwndTrack: self.hwnd,
                dwHoverTime: 0,
            };
            unsafe { TrackMouseEvent(&mut leave) };
        }
        self.redraw_now();
    }

    pub(super) fn on_mouse_leave(&mut self) {
        self.pointer.inside = false;
        self.update_link_hover();
    }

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

    pub(super) fn on_button_down(&mut self, button: Button, x: i32, y: i32) -> Down {
        self.close_hints();
        self.pointer.pos = (x, y);
        self.title_forget_press();
        let (cx, cy) = self.cell_at(x, y);

        if self.on_title_bar(x, y) {
            return self.title_button_down(button, x, y);
        }

        if button == Button::Left && self.drags_the_window(current_mods()) {
            return Down::MoveWindow;
        }

        if self.bar_for(self.session.tabs.len()) && cy == 0 {
            if let Some(i) = chrome::tab_at(&self.layers.spans, cx) {
                match button {
                    Button::Left => self.switch_tab(i),
                    Button::Middle => {
                        if self.remove_tab(i) {
                            return Down::CloseWindow;
                        }
                    }
                    Button::Right => return self.menu_on_release(),
                }
            }
            return Down::Nothing;
        }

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

        if self.wants_mouse(id) && !mods.shift {
            self.report_mouse(id, mouse::Event::Press(button), &hit, mods);
            self.pointer.report = Some((id, button));
            self.pointer.last_cell = Some((id, hit.col, hit.row));
            self.typed_at = Some(Instant::now());
            return Down::Capture;
        }

        match button {
            Button::Left => self.left_press(id, hit, (x, y), mods),
            Button::Right if self.right_click_opens_menu(mods) => self.menu_on_release(),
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

    fn left_press(&mut self, id: PaneId, hit: Hit, at: (i32, i32), mods: Mods) -> Down {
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
            select::extend(term, &hit);
        } else {
            select::start(term, kind, &hit);
        }
        self.pointer.select = Some(id);
        self.redraw_now();
        Down::Capture
    }

    fn menu_on_release(&mut self) -> Down {
        self.pointer.menu = true;
        Down::Capture
    }

    fn right_click_opens_menu(&self, mods: Mods) -> bool {
        // Without a title bar this is the way back to the settings, whatever a right click does.
        self.cfg.mouse.right_click == RightClick::Menu
            || self.cfg.window.title_bar == TitleBarMode::None
            || mods.ctrl
    }

    /// Alt+drag moves a window that has no title bar to drag.
    fn drags_the_window(&self, mods: Mods) -> bool {
        self.cfg.window.title_bar == TitleBarMode::None
            && self.quake.is_none()
            && mods.alt
            && !mods.ctrl
            && !mods.shift
    }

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

    /// True when this release is the one that opens the right-click menu.
    pub(super) fn on_button_up(&mut self, button: Button, x: i32, y: i32) -> bool {
        self.pointer.pos = (x, y);
        if button == Button::Right && std::mem::take(&mut self.pointer.menu) {
            return true;
        }
        if button == Button::Left && self.title_button_up(x, y) {
            return false;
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
            return false;
        }
        if button == Button::Left
            && let Some(id) = self.pointer.select.take()
        {
            self.stop_autoscroll();
            let copy = self.cfg.mouse.copy_on_select;
            let Some(pane) = self.tab_mut().pane_mut(id) else {
                return false;
            };
            if select::has_text(&pane.terminal.term) {
                if copy {
                    self.copy_selection_of(id);
                }
            } else if select::clear(&mut pane.terminal.term) {
                self.redraw_now();
            }
        }
        false
    }

    pub(super) fn on_capture_lost(&mut self) {
        self.title_capture_lost();
        self.drag = None;
        self.pointer.report = None;
        self.pointer.last_cell = None;
        self.pointer.menu = false;
        if self.pointer.select.take().is_some() {
            self.stop_autoscroll();
        }
    }

    pub(super) fn on_mouse_move(&mut self, x: i32, y: i32) {
        self.pointer.pos = (x, y);
        self.pointer.inside = true;
        self.on_client_move(x, y);
        self.update_link_hover();
        if self.on_title_bar(x, y) && !self.pointer.holding() && self.drag.is_none() {
            return;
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
            self.report_motion(id, x, y, None, mods);
        }
    }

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

    fn drag_selection(&mut self, id: PaneId) {
        let (x, y) = self.pointer.pos;
        let Some(hit) = self.hit(id, x, y) else {
            self.pointer.select = None;
            return;
        };
        if let Some(p) = self.tab_mut().pane_mut(id) {
            select::extend(&mut p.terminal.term, &hit);
        }
        if hit.edge == Edge::Inside {
            self.stop_autoscroll();
        } else if !self.pointer.scroll_timer {
            self.pointer.scroll_timer = true;
            unsafe { SetTimer(self.hwnd, TIMER_SELECT, SELECT_TICK, None) };
        }
        self.redraw_now();
    }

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

    pub(super) fn on_wheel(&mut self, delta: i16, x: i32, y: i32) {
        let id = self.pane_at(x, y).unwrap_or(self.tab().active);
        let mods = current_mods();
        let mode = match self.tab().pane(id) {
            Some(p) => p.terminal.mode(),
            None => return,
        };
        let to_program = mode.intersects(TermMode::MOUSE_MODE) && !mods.shift;
        let by_pixels =
            !to_program && !mode.contains(TermMode::ALT_SCREEN) && self.cfg.mouse.smooth_scroll;
        if by_pixels {
            self.scroll_by_pixels(id, delta);
            return;
        }
        let lines = self.wheel.lines(delta);
        if lines == 0 {
            return;
        }
        self.close_hints();

        if to_program && let Some(hit) = self.hit(id, x, y) {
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
            self.redraw_now();
        }
    }

    fn scroll_by_pixels(&mut self, id: PaneId, delta: i16) {
        let cell_h = self.renderer.fonts.cell_h;
        let pixels = self.wheel.pixels(delta, cell_h);
        if pixels == 0 {
            return;
        }
        self.close_hints();
        if let Some(pane) = self.tab_mut().pane_mut(id) {
            pane.terminal.scroll_pixels(pixels, cell_h);
            self.redraw_now();
        }
    }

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

    pub(super) fn select_all(&mut self) {
        select::select_all(&mut self.tab_mut().active_pane_mut().terminal.term);
        self.redraw_now();
    }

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
        if self.link_at_pixel(x, y).is_some() {
            return IDC_HAND;
        }
        IDC_IBEAM
    }
}

pub(super) fn open_url(hwnd: HWND, url: &str) {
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
