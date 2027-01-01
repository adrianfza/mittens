//! The hidden title bar: the window without its frame, the bar that shows when the pointer rests at
//! the top, and the right-click menus.

use super::*;
use crate::config::TitleBarMode;
use crate::layout_file;
use crate::menu::{self, Choice, Entry};
use crate::titlebar::{
    self, BarColors, BarMetrics, Button as BarButton, ButtonSpan, Reveal, Spot, SysCommand, Zones,
};
use windows_sys::Win32::UI::HiDpi::GetSystemMetricsForDpi;
use windows_sys::Win32::UI::Shell::ShellExecuteW;

const RESIZE_BORDER: f32 = 5.0;
const EDGE: f32 = 6.0;
const NEAR: f32 = 10.0;
const PACE_STALE_MS: u64 = 50;
const BAR_HEIGHT: f32 = 32.0;
const ICON_SIZE: f32 = 10.0;
const LOGO_SIZE: f32 = 24.0;
const LOGO_LEFT: f32 = 8.0;
const LOGO_GAP: f32 = 8.0;

pub(super) const IDM_MENU: u32 = 0x0100;
pub(super) const IDM_TITLE_BAR: u32 = 0x0110;

pub(super) fn add_system_menu(hwnd: HWND) {
    unsafe {
        let menu = GetSystemMenu(hwnd, 0);
        if menu.is_null() {
            return;
        }
        AppendMenuW(menu, MF_SEPARATOR, 0, null());
        let menu_text = wide("mittens menu...\tCtrl+Shift+M");
        AppendMenuW(menu, MF_STRING, IDM_MENU as usize, menu_text.as_ptr());
        let bar_text = wide("Hidden title bar on / off\tCtrl+Shift+B");
        AppendMenuW(menu, MF_STRING, IDM_TITLE_BAR as usize, bar_text.as_ptr());
    }
}

static FRAMELESS: AtomicBool = AtomicBool::new(false);
static MENU_OPEN: AtomicBool = AtomicBool::new(false);

pub(super) fn set_frameless(on: bool) {
    FRAMELESS.store(on, SeqCst);
}

pub(super) fn frameless() -> bool {
    FRAMELESS.load(SeqCst)
}

pub(super) struct TitleBar {
    reveal: Reveal,
    timer: Option<u32>,
    was_moving: bool,
    pacing: bool,
    pacer: Option<Pacer>,
    pacer_failed: bool,
    paced_at: u64,
    hover: Option<BarButton>,
    pressed: Option<BarButton>,
    snap: Option<(i32, i32)>,
    spans: Vec<ButtonSpan>,
    logo: Option<((i32, Rgb), Vec<u32>)>,
}

impl TitleBar {
    pub(super) fn new(cfg: &Config) -> TitleBar {
        let w = &cfg.window;
        TitleBar {
            reveal: Reveal::new(
                w.title_bar_delay,
                w.title_bar_hide_delay,
                w.title_bar_animation,
            ),
            timer: None,
            was_moving: false,
            pacing: false,
            pacer: None,
            pacer_failed: false,
            paced_at: 0,
            hover: None,
            pressed: None,
            snap: None,
            spans: Vec::new(),
            logo: None,
        }
    }

    pub(super) fn visible(&self) -> bool {
        self.reveal.visible()
    }

    pub(super) fn set_timing(&mut self, w: &config::WindowSettings) {
        self.reveal.set_timing(
            w.title_bar_delay,
            w.title_bar_hide_delay,
            w.title_bar_animation,
        );
    }

    fn pace(&mut self, on: bool, shared: &Arc<Shared>) {
        if on == self.pacing {
            return;
        }
        self.pacing = on;
        if on && self.pacer.is_none() && !self.pacer_failed {
            self.pacer = Pacer::start(Arc::clone(shared));
            self.pacer_failed = self.pacer.is_none();
        }
        if let Some(pacer) = &self.pacer {
            pacer.set(on);
        }
    }
}

pub(super) fn refresh_frame(hwnd: HWND) {
    unsafe {
        SetWindowPos(
            hwnd,
            null_mut(),
            0,
            0,
            0,
            0,
            SWP_FRAMECHANGED | SWP_NOMOVE | SWP_NOSIZE | SWP_NOZORDER | SWP_NOACTIVATE,
        );
    }
}

pub(super) fn calc_size(hwnd: HWND, wparam: WPARAM, lparam: LPARAM) -> LRESULT {
    unsafe {
        if wparam != 0 && IsZoomed(hwnd) != 0 {
            let params = &mut *(lparam as *mut NCCALCSIZE_PARAMS);
            let dpi = GetDpiForWindow(hwnd);
            let pad = GetSystemMetricsForDpi(SM_CXPADDEDBORDER, dpi);
            let fx = GetSystemMetricsForDpi(SM_CXFRAME, dpi) + pad;
            let fy = GetSystemMetricsForDpi(SM_CYFRAME, dpi) + pad;
            let r = &mut params.rgrc[0];
            r.left += fx;
            r.right -= fx;
            r.top += fy;
            r.bottom -= fy;
        }
    }
    0
}

impl App {
    pub(super) fn now_ms(&self) -> u64 {
        self.shared.start.elapsed().as_millis() as u64
    }

    pub(super) fn title_text(&self) -> String {
        let p = self.active();
        match &p.title {
            Some(t) if !t.is_empty() => t.clone(),
            _ => format!("mittens · {}", p.label),
        }
    }

    fn edge_px(&self) -> i32 {
        self.renderer.fonts.scale(EDGE).max(2)
    }

    pub(super) fn bar_px(&self) -> i32 {
        let f = &self.renderer.fonts;
        (f.pad + f.cell_h).max(f.scale(BAR_HEIGHT))
    }

    pub(super) fn bar_top(&self) -> i32 {
        (self.bar_px() - self.renderer.fonts.cell_h) / 2
    }

    pub(super) fn bar_cells(&self) -> (i32, i32) {
        let (w, _) = client_size(self.hwnd);
        let cw = self.renderer.fonts.cell_w.max(1);
        let cols = (w + cw - 1) / cw;
        (cols.max(1), w - cols.max(1) * cw)
    }

    pub(super) fn title_drawn(&self) -> bool {
        self.title.reveal.drawn(self.now_ms())
    }

    pub(super) fn title_shift(&self) -> i32 {
        titlebar::offset(self.title.reveal.shown(self.now_ms()), self.bar_px())
    }

    fn spot(&self, x: i32, y: i32, now: u64) -> Spot {
        let (width, _) = client_size(self.hwnd);
        let bar = self.bar_px();
        let zones = Zones {
            width,
            bar,
            edge: self.edge_px(),
            near: self.renderer.fonts.scale(NEAR).max(1),
        };
        let drawn = (bar as f32 * self.title.reveal.shown(now)).ceil() as i32;
        titlebar::spot(&zones, self.title.visible(), drawn, x, y)
    }

    pub(super) fn title_update(&mut self, pos: Option<(i32, i32)>) {
        self.title_step(pos, false);
    }

    fn title_step(&mut self, pos: Option<(i32, i32)>, paced: bool) {
        if !frameless() || MENU_OPEN.load(SeqCst) || self.cfg.window.title_bar == TitleBarMode::None
        {
            return;
        }
        let now = self.now_ms();
        let at = pos.map_or(Spot::Away, |(x, y)| self.spot(x, y, now));
        let held = self.pointer.holding() || self.drag.is_some();
        if self.title.reveal.update(now, at, held) {
            self.title.hover = None;
            self.title.snap = None;
            self.layers.dirty = true;
            self.redraw_now();
        }
        self.title_animate(now, paced);
        self.title_schedule(now);
    }

    fn title_animate(&mut self, now: u64, paced: bool) {
        let moving = self.title.reveal.moving(now);
        let settled = self.title.was_moving && !moving;
        if settled && !self.title.visible() {
            self.layers.dirty = true;
        }
        let stale = now.saturating_sub(self.title.paced_at) > PACE_STALE_MS;
        if settled || (moving && (paced || self.title.pacer.is_none() || stale)) {
            self.redraw_now();
        }
        self.title.was_moving = moving;
        self.title.pace(moving, &self.shared);
    }

    fn title_schedule(&mut self, now: u64) {
        let want = self.title.reveal.poll_ms(now);
        if want == self.title.timer {
            return;
        }
        unsafe {
            match want {
                Some(ms) => {
                    SetTimer(self.hwnd, TIMER_TITLE, ms, None);
                }
                None => {
                    KillTimer(self.hwnd, TIMER_TITLE);
                }
            }
        }
        self.title.timer = want;
    }

    fn cursor_in_window(&mut self) -> Option<(i32, i32)> {
        let mut pt = POINT { x: 0, y: 0 };
        let mut frame = RECT {
            left: 0,
            top: 0,
            right: 0,
            bottom: 0,
        };
        let (over_window, inside_frame) = unsafe {
            GetCursorPos(&mut pt);
            GetWindowRect(self.hwnd, &mut frame);
            (WindowFromPoint(pt) == self.hwnd, PtInRect(&frame, pt) != 0)
        };
        if !inside_frame {
            self.title.snap = None;
        }
        unsafe { ScreenToClient(self.hwnd, &mut pt) };
        titlebar::bar_pointer(over_window, inside_frame, self.title.snap, (pt.x, pt.y))
    }

    pub(super) fn on_title_timer(&mut self) {
        let pos = self.cursor_in_window();
        self.title_step(pos, false);
    }

    pub(super) fn on_pace(&mut self) {
        self.title.paced_at = self.now_ms();
        let pos = self.cursor_in_window();
        self.title_step(pos, true);
    }

    pub(super) fn title_hide_now(&mut self) {
        self.title.reveal.hide();
        self.title.was_moving = false;
        self.title.pace(false, &self.shared);
        self.title.hover = None;
        self.title.snap = None;
        self.layers.dirty = true;
    }

    fn bar_button_at(&self, x: i32, y: i32) -> Option<BarButton> {
        let (_, left) = self.bar_cells();
        let metrics = BarMetrics {
            height: self.bar_px(),
            cell_w: self.renderer.fonts.cell_w,
            left,
        };
        titlebar::button_under(&self.title.spans, &metrics, self.title.visible(), x, y)
    }

    pub(super) fn on_title_bar(&self, x: i32, y: i32) -> bool {
        let (w, _) = client_size(self.hwnd);
        self.title.visible() && y >= 0 && y < self.bar_px() && x >= 0 && x < w
    }

    pub(super) fn title_button_down(&mut self, button: mouse::Button, x: i32, y: i32) -> Down {
        match button {
            mouse::Button::Left => match self.bar_button_at(x, y) {
                Some(b) => {
                    self.title.pressed = Some(b);
                    Down::Capture
                }
                None => Down::Nothing,
            },
            mouse::Button::Right => Down::Menu,
            mouse::Button::Middle => Down::Nothing,
        }
    }

    pub(super) fn title_button_up(&mut self, x: i32, y: i32) -> bool {
        let under = self.bar_button_at(x, y);
        self.title_release(under)
    }

    fn title_release(&mut self, under: Option<BarButton>) -> bool {
        let Some(pressed) = self.title.pressed.take() else {
            return false;
        };
        let maximized = unsafe { IsZoomed(self.hwnd) } != 0;
        if let Some(command) = titlebar::click(pressed, under, maximized) {
            let sys = match command {
                SysCommand::Minimize => SC_MINIMIZE,
                SysCommand::Maximize => SC_MAXIMIZE,
                SysCommand::Restore => SC_RESTORE,
                SysCommand::Close => SC_CLOSE,
            };
            unsafe { PostMessageW(self.hwnd, WM_SYSCOMMAND, sys as usize, 0) };
        }
        true
    }

    pub(super) fn title_forget_press(&mut self) {
        self.title.pressed = None;
    }

    pub(super) fn nc_button_down(&mut self) {
        self.title.pressed = Some(BarButton::Maximize);
    }

    pub(super) fn nc_button_up(&mut self, on_maximize: bool) {
        self.title_release(on_maximize.then_some(BarButton::Maximize));
    }

    pub(super) fn title_capture_lost(&mut self) {
        self.title.pressed = None;
    }

    pub(super) fn title_hover(&mut self, x: i32, y: i32) {
        let hover = self.bar_button_at(x, y);
        if hover != self.title.hover {
            self.title.hover = hover;
            self.layers.dirty = true;
            self.redraw_now();
        }
    }

    pub(super) fn nc_hit(&self, sx: i32, sy: i32) -> LRESULT {
        let mut pt = POINT { x: sx, y: sy };
        unsafe { ScreenToClient(self.hwnd, &mut pt) };
        let (w, h) = client_size(self.hwnd);
        let maximized = unsafe { IsZoomed(self.hwnd) } != 0;
        if !maximized {
            let b = self.renderer.fonts.scale(RESIZE_BORDER).max(2);
            let (left, right) = (pt.x < b, pt.x >= w - b);
            let (top, bottom) = (pt.y < b, pt.y >= h - b);
            let hit = match (left, right, top, bottom) {
                (true, _, true, _) => HTTOPLEFT,
                (_, true, true, _) => HTTOPRIGHT,
                (true, _, _, true) => HTBOTTOMLEFT,
                (_, true, _, true) => HTBOTTOMRIGHT,
                (true, ..) => HTLEFT,
                (_, true, ..) => HTRIGHT,
                (_, _, true, _) => HTTOP,
                (_, _, _, true) => HTBOTTOM,
                _ => 0,
            };
            if hit != 0 {
                return hit as LRESULT;
            }
        }
        match self.bar_button_at(pt.x, pt.y) {
            Some(BarButton::Maximize) => HTMAXBUTTON as LRESULT,
            Some(_) => HTCLIENT as LRESULT,
            None if self.on_title_bar(pt.x, pt.y) => HTCAPTION as LRESULT,
            None => HTCLIENT as LRESULT,
        }
    }

    pub(super) fn on_nc_move(&mut self, hit: u32, sx: i32, sy: i32) {
        let mut pt = POINT { x: sx, y: sy };
        unsafe { ScreenToClient(self.hwnd, &mut pt) };
        self.title_update(Some((pt.x, pt.y)));
        self.title_hover(pt.x, pt.y);
        self.title.snap = (hit == HTMAXBUTTON).then_some((pt.x, pt.y));
    }

    pub(super) fn on_client_move(&mut self, x: i32, y: i32) {
        self.title.snap = None;
        self.title_update(Some((x, y)));
        self.title_hover(x, y);
    }

    pub(super) fn build_title_layer(&mut self) {
        self.layers.title = None;
        self.layers.title_fills.clear();
        self.layers.title_top.clear();
        if !self.title_drawn() {
            self.title.spans.clear();
            return;
        }
        let theme = &self.theme;
        let colors = BarColors {
            bar: mix(theme.bg, theme.fg, 0.10),
            text: mix(theme.fg, theme.bg, 0.25),
            hover: mix(theme.bg, theme.fg, 0.22),
            close_hover: Rgb {
                r: 0xc4,
                g: 0x2b,
                b: 0x1c,
            },
            close_text: Rgb {
                r: 0xff,
                g: 0xff,
                b: 0xff,
            },
            tag: theme.accent,
        };
        let (cols, left) = self.bar_cells();
        let maximized = unsafe { IsZoomed(self.hwnd) } != 0;
        let tag = self.branch_label(self.active());
        let (w, _) = client_size(self.hwnd);
        let height = self.bar_px();
        let cw = self.renderer.fonts.cell_w;
        let (logo_left, logo_size, logo_gap) = {
            let f = &self.renderer.fonts;
            (f.scale(LOGO_LEFT), f.scale(LOGO_SIZE), f.scale(LOGO_GAP))
        };
        let key = (logo_size, colors.bar);
        if self.title.logo.as_ref().is_none_or(|(k, _)| *k != key) {
            self.title.logo = Some((key, icon::pixels(logo_size, colors.bar)));
        }
        let pixels = self.title.logo.as_ref().map_or(&[][..], |(_, p)| p);
        let room = logo_left + logo_size + logo_gap;
        let start = if pixels.is_empty() || room > w - titlebar::BUTTON_CELLS * 3 * cw {
            titlebar::TITLE_COLUMN
        } else {
            let top = (height - logo_size) / 2;
            self.layers.title_top.extend(titlebar::picture(
                pixels, logo_size, logo_left, top, colors.bar,
            ));
            titlebar::title_column(room, left, cw)
        };
        let (bytes, spans) = titlebar::bar(
            &self.title_text(),
            &tag,
            cols,
            start,
            self.title.hover,
            &colors,
        );
        self.layers.title_fills.push(Fill {
            rect: [0, 0, w, height],
            color: colors.bar,
        });
        if let Some(span) = spans.iter().find(|s| Some(s.button) == self.title.hover) {
            let color = if span.button == BarButton::Close {
                colors.close_hover
            } else {
                colors.hover
            };
            self.layers.title_fills.push(Fill {
                rect: [left + span.x0 * cw, 0, (span.x1 - span.x0) * cw, height],
                color,
            });
        }
        let (size, thickness) = {
            let f = &self.renderer.fonts;
            (f.scale(ICON_SIZE), f.scale(1.0).max(1))
        };
        for span in &spans {
            let area = [left + span.x0 * cw, 0, (span.x1 - span.x0) * cw, height];
            let lit = span.button == BarButton::Close && self.title.hover == Some(BarButton::Close);
            let color = if lit { colors.close_text } else { colors.text };
            self.layers.title_top.extend(titlebar::icon(
                span.button,
                maximized,
                area,
                size,
                thickness,
                color,
            ));
        }
        let mut cfg = self.cfg.clone();
        cfg.terminal.scrollback = 0;
        let size = GridSize {
            cols: cols as usize,
            rows: 1,
        };
        let cell = self.cell_px();
        let mut t = Terminal::new(&cfg, size);
        t.feed(&bytes, &self.theme, cell);
        self.layers.title = Some(t);
        self.title.spans = spans;
    }

    pub(super) fn menu_state(&self) -> menu::State {
        menu::State {
            maximized: unsafe { IsZoomed(self.hwnd) } != 0,
            tab_bar: self.cfg.window.tab_bar,
            title_bar: self.cfg.window.title_bar,
            opacity: self.cfg.window.opacity,
            opaque_when_focused: self.cfg.window.opaque_when_focused,
            cursor: self.cfg.cursor.style,
            trail: self.cfg.cursor.trail > 0,
            copy_on_select: self.cfg.mouse.copy_on_select,
            layout_at_start: self.cfg.shell.startup_session == layout_file::FILE_NAME,
            dropdown: self.quake.is_some(),
            selection: select::has_text(&self.active().terminal.term),
            theme: config::themes::builtin(&self.cfg.theme.name)
                .map(|t| t.name)
                .unwrap_or(""),
            profiles: self.cfg.profiles.iter().map(|p| p.name.clone()).collect(),
        }
    }

    pub(super) fn config_file(&self) -> Option<std::path::PathBuf> {
        self.config_path.clone().or_else(config::default_path)
    }

    fn save_setting(&self, key: &str, value: &str) {
        let saved = self
            .config_file()
            .ok_or_else(|| "no place for the config file".to_string())
            .and_then(|path| config::save_key(&path, key, value));
        if let Err(e) = saved {
            eprintln!("mittens: can't save `{key}`: {e}");
            unsafe { MessageBeep(MB_ICONERROR) };
        }
    }

    pub(super) fn run_choice(&mut self, choice: Choice, state: menu::State) {
        let hwnd = self.hwnd;
        let post = |command: u32| unsafe {
            PostMessageW(hwnd, WM_SYSCOMMAND, command as usize, 0);
        };
        match choice {
            Choice::Restore => post(SC_RESTORE),
            Choice::Maximize => post(SC_MAXIMIZE),
            Choice::Minimize => post(SC_MINIMIZE),
            Choice::Move => post(SC_MOVE),
            Choice::Size => post(SC_SIZE),
            Choice::Close => self.request_close(),
            Choice::CopyTitle => {
                let title = self.title_text();
                set_clipboard_text(self.hwnd, &title);
            }
            Choice::Run(command) => {
                self.run_command(command);
            }
            Choice::OpenConfig => self.open_config(),
            Choice::NewWindow => self.new_window(),
            Choice::TabBar(mode) => {
                self.cfg.window.tab_bar = mode;
                self.bar_override = None;
                self.relayout();
            }
            Choice::TitleBar(mode) => self.set_title_mode(mode),
            Choice::CursorTrail => {
                self.cfg.cursor.trail = if state.trail { 0 } else { menu::TRAIL_ON };
                self.trail = TrailConfig::from_config(&self.cfg).map(CursorTrail::new);
                self.trail_key = (0, 0, 0, 0, 0);
                self.redraw_now();
            }
            Choice::CopyOnSelect => {
                self.cfg.mouse.copy_on_select = !state.copy_on_select;
            }
            Choice::Theme(_)
            | Choice::Cursor(_)
            | Choice::Opacity(_)
            | Choice::OpaqueWhenFocused => {}
            Choice::SaveLayout => self.save_layout(),
            Choice::LayoutAtStart => self.set_layout_at_start(!state.layout_at_start),
            Choice::NewTabProfile(n) => self.new_tab_profile(n),
        }
        if let Some((key, value)) = menu::setting(choice, &state) {
            self.save_setting(key, &value);
            if matches!(
                choice,
                Choice::Theme(_)
                    | Choice::Cursor(_)
                    | Choice::Opacity(_)
                    | Choice::OpaqueWhenFocused
            ) {
                self.reload_config(true);
            }
        }
    }

    fn set_layout_at_start(&mut self, on: bool) {
        let file = if on { layout_file::FILE_NAME } else { "" };
        self.cfg.shell.startup_session = file.to_string();
        let missing = self
            .config_file()
            .is_some_and(|path| !path.with_file_name(layout_file::FILE_NAME).exists());
        if on && missing {
            self.save_layout();
        }
    }

    pub(super) fn toggle_title_bar(&mut self) {
        if self.quake.is_some() {
            return;
        }
        let mode = match self.cfg.window.title_bar {
            TitleBarMode::Hover => TitleBarMode::Native,
            TitleBarMode::Native | TitleBarMode::None => TitleBarMode::Hover,
        };
        let state = self.menu_state();
        self.run_choice(Choice::TitleBar(mode), state);
    }

    pub(super) fn set_title_mode(&mut self, mode: TitleBarMode) {
        self.cfg.window.title_bar = mode;
        set_frameless(mode != TitleBarMode::Native && self.quake.is_none());
        self.title_hide_now();
        if self.title.timer.take().is_some() {
            unsafe { KillTimer(self.hwnd, TIMER_TITLE) };
        }
        unsafe { PostMessageW(self.hwnd, WM_APP_FRAME, 0, 0) };
        if mode == TitleBarMode::None && self.quake.is_none() {
            self.notify_for(
                "No title bar: right-click for the menu, Alt+drag to move",
                8000,
            );
        }
    }

    pub(super) fn open_config(&self) {
        let Some(path) = self.config_file() else {
            return;
        };
        if !path.exists() {
            if let Some(dir) = path.parent() {
                let _ = std::fs::create_dir_all(dir);
            }
            let _ = std::fs::write(&path, config::DEFAULT_CONFIG);
        }
        let file = wide(&path.to_string_lossy());
        unsafe {
            let open = wide("open");
            let r = ShellExecuteW(
                self.hwnd,
                open.as_ptr(),
                file.as_ptr(),
                null(),
                null(),
                SW_SHOWNORMAL,
            ) as usize;
            if r <= 32 {
                let notepad = wide("notepad.exe");
                ShellExecuteW(
                    self.hwnd,
                    open.as_ptr(),
                    notepad.as_ptr(),
                    file.as_ptr(),
                    null(),
                    SW_SHOWNORMAL,
                );
            }
        }
    }

    fn new_window(&self) {
        let Ok(exe) = std::env::current_exe() else {
            return;
        };
        let mut cmd = std::process::Command::new(exe);
        if let Some(path) = &self.cli_config {
            cmd.arg("--config").arg(path);
        }
        if let Some(folder) = &self.cli_directory {
            cmd.arg("--directory").arg(folder);
        }
        cmd.arg("--no-startup-session");
        let _ = cmd.spawn();
    }
}

#[derive(Clone, Copy)]
pub(super) enum Which {
    Terminal,
    TitleBar,
}

pub(super) fn pop_up_at_pointer(hwnd: HWND, which: Which) {
    let mut pt = POINT { x: 0, y: 0 };
    let mut r: RECT = unsafe { std::mem::zeroed() };
    unsafe {
        GetCursorPos(&mut pt);
        GetWindowRect(hwnd, &mut r);
    }
    let inside = pt.x >= r.left && pt.x < r.right && pt.y >= r.top && pt.y < r.bottom;
    if !inside {
        pt = POINT {
            x: r.left + 40,
            y: r.top + 40,
        };
    }
    pop_up(hwnd, pt.x, pt.y, which);
}

pub(super) fn pop_up(hwnd: HWND, x: i32, y: i32, which: Which) {
    let Some((entries, state)) = with_app(|a| {
        let state = a.menu_state();
        let entries = match which {
            Which::Terminal => menu::terminal(&state, &a.keymap),
            Which::TitleBar => menu::title(&state, &a.keymap),
        };
        (entries, state)
    }) else {
        return;
    };
    let mut ids = Vec::new();
    unsafe {
        let hmenu = build_menu(&entries, &mut ids);
        MENU_OPEN.store(true, SeqCst);
        SetForegroundWindow(hwnd);
        let id = TrackPopupMenu(
            hmenu,
            TPM_RETURNCMD | TPM_RIGHTBUTTON | TPM_NONOTIFY,
            x,
            y,
            0,
            hwnd,
            null(),
        );
        MENU_OPEN.store(false, SeqCst);
        PostMessageW(hwnd, WM_NULL, 0, 0);
        DestroyMenu(hmenu);
        if id > 0
            && let Some(&choice) = ids.get(id as usize - 1)
        {
            with_app(|a| a.run_choice(choice, state));
        }
    }
    with_app(|a| a.title_update(None));
}

unsafe fn build_menu(entries: &[Entry], ids: &mut Vec<Choice>) -> HMENU {
    unsafe {
        let hmenu = CreatePopupMenu();
        for (pos, entry) in entries.iter().enumerate() {
            let mut info: MENUITEMINFOW = std::mem::zeroed();
            info.cbSize = std::mem::size_of::<MENUITEMINFOW>() as u32;
            let text;
            match entry {
                Entry::Separator => {
                    info.fMask = MIIM_FTYPE;
                    info.fType = MFT_SEPARATOR;
                }
                Entry::Item(item) => {
                    ids.push(item.choice);
                    text = wide(&if item.hint.is_empty() {
                        item.label.clone()
                    } else {
                        format!("{}\t{}", item.label, item.hint)
                    });
                    info.fMask = MIIM_ID | MIIM_STRING | MIIM_STATE | MIIM_FTYPE;
                    info.fType = if item.radio {
                        MFT_STRING | MFT_RADIOCHECK
                    } else {
                        MFT_STRING
                    };
                    info.fState = (if item.checked { MFS_CHECKED } else { 0 })
                        | (if item.enabled { 0 } else { MFS_DISABLED });
                    info.wID = ids.len() as u32;
                    info.dwTypeData = text.as_ptr() as *mut u16;
                }
                Entry::Submenu { label, entries } => {
                    text = wide(label);
                    info.fMask = MIIM_STRING | MIIM_SUBMENU;
                    info.hSubMenu = build_menu(entries, ids);
                    info.dwTypeData = text.as_ptr() as *mut u16;
                }
            }
            InsertMenuItemW(hmenu, pos as u32, 1, &info);
        }
        hmenu
    }
}
