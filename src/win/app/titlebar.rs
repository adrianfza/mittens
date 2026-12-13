//! The hidden title bar: the window without its frame, the bar that shows when the pointer rests at
//! the top, and its right-click menu.

use super::*;
use crate::config::TitleBarMode;
use crate::menu::{self, Choice, Entry};
use crate::titlebar::{self, BarColors, Button as BarButton, ButtonSpan, Reveal, Spot};
use windows_sys::Win32::UI::HiDpi::GetSystemMetricsForDpi;
use windows_sys::Win32::UI::Shell::ShellExecuteW;

const TITLE_TICK: u32 = 30;
const RESIZE_BORDER: f32 = 5.0;
const EDGE: f32 = 6.0;
const BAR_HEIGHT: f32 = 32.0;
const ICON_SIZE: f32 = 10.0;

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
    timer: bool,
    hover: Option<BarButton>,
    pressed: Option<BarButton>,
    spans: Vec<ButtonSpan>,
}

impl TitleBar {
    pub(super) fn new(cfg: &Config) -> TitleBar {
        TitleBar {
            reveal: Reveal::new(cfg.window.title_bar_delay, cfg.window.title_bar_hide_delay),
            timer: false,
            hover: None,
            pressed: None,
            spans: Vec::new(),
        }
    }

    pub(super) fn visible(&self) -> bool {
        self.reveal.visible()
    }

    pub(super) fn set_delays(&mut self, show_after_ms: u32, hide_after_ms: u32) {
        self.reveal.set_delays(show_after_ms, hide_after_ms);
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
    fn now_ms(&self) -> u64 {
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

    fn bar_px(&self) -> i32 {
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

    pub(super) fn title_visible(&self) -> bool {
        self.title.visible()
    }

    fn spot(&self, x: i32, y: i32) -> Spot {
        let (w, _) = client_size(self.hwnd);
        if x < 0 || x >= w || y < 0 {
            Spot::Away
        } else if self.title.visible() && y < self.bar_px() {
            Spot::Bar
        } else if y < self.edge_px() {
            Spot::Edge
        } else {
            Spot::Away
        }
    }

    pub(super) fn title_update(&mut self, pos: Option<(i32, i32)>) {
        if !frameless() || MENU_OPEN.load(SeqCst) {
            return;
        }
        let at = pos.map_or(Spot::Away, |(x, y)| self.spot(x, y));
        let held = self.pointer.holding() || self.drag.is_some();
        let now = self.now_ms();
        if self.title.reveal.update(now, at, held) {
            self.title.hover = None;
            self.layers.dirty = true;
            self.redraw_now();
        }
        let idle = self.title.reveal.idle();
        if !idle && !self.title.timer {
            self.title.timer = true;
            unsafe { SetTimer(self.hwnd, TIMER_TITLE, TITLE_TICK, None) };
        } else if idle && self.title.timer {
            self.title.timer = false;
            unsafe { KillTimer(self.hwnd, TIMER_TITLE) };
        }
    }

    pub(super) fn on_title_timer(&mut self) {
        let mut pt = POINT { x: 0, y: 0 };
        unsafe {
            GetCursorPos(&mut pt);
            let ours = WindowFromPoint(pt) == self.hwnd;
            ScreenToClient(self.hwnd, &mut pt);
            self.title_update(ours.then_some((pt.x, pt.y)));
        }
    }

    pub(super) fn title_hide_now(&mut self) {
        self.title.reveal.hide();
        self.title.hover = None;
        self.layers.dirty = true;
    }

    fn bar_button_at(&self, x: i32, y: i32) -> Option<BarButton> {
        if !self.title.visible() || y < 0 || y >= self.bar_px() {
            return None;
        }
        let (_, left) = self.bar_cells();
        let cw = self.renderer.fonts.cell_w.max(1);
        titlebar::button_at(&self.title.spans, (x - left).div_euclid(cw))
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
        let Some(pressed) = self.title.pressed.take() else {
            return false;
        };
        if self.bar_button_at(x, y) == Some(pressed) {
            let maximized = unsafe { IsZoomed(self.hwnd) } != 0;
            let command = match pressed {
                BarButton::Minimize => SC_MINIMIZE,
                BarButton::Maximize if maximized => SC_RESTORE,
                BarButton::Maximize => SC_MAXIMIZE,
                BarButton::Close => SC_CLOSE,
            };
            unsafe { PostMessageW(self.hwnd, WM_SYSCOMMAND, command as usize, 0) };
        }
        true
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
        if self.on_title_bar(pt.x, pt.y) && self.bar_button_at(pt.x, pt.y).is_none() {
            return HTCAPTION as LRESULT;
        }
        HTCLIENT as LRESULT
    }

    pub(super) fn on_nc_move(&mut self, sx: i32, sy: i32) {
        let mut pt = POINT { x: sx, y: sy };
        unsafe { ScreenToClient(self.hwnd, &mut pt) };
        self.title_update(Some((pt.x, pt.y)));
        self.title_hover(pt.x, pt.y);
    }

    pub(super) fn build_title_layer(&mut self) {
        self.layers.title = None;
        if !self.title.visible() {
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
        };
        let (cols, left) = self.bar_cells();
        let maximized = unsafe { IsZoomed(self.hwnd) } != 0;
        let (bytes, spans) = titlebar::bar(&self.title_text(), cols, self.title.hover, &colors);
        let (w, _) = client_size(self.hwnd);
        let height = self.bar_px();
        let cw = self.renderer.fonts.cell_w;
        self.layers.fills.push(Fill {
            rect: [0, 0, w, height],
            color: colors.bar,
        });
        if let Some(span) = spans.iter().find(|s| Some(s.button) == self.title.hover) {
            let color = if span.button == BarButton::Close {
                colors.close_hover
            } else {
                colors.hover
            };
            self.layers.fills.push(Fill {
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
            self.layers.top.extend(titlebar::icon(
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
            trail: self.cfg.cursor.trail > 0,
            copy_on_select: self.cfg.mouse.copy_on_select,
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
            Choice::Options => self.open_config(),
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
            Choice::Theme(_) => {}
            Choice::NewTabProfile(n) => self.new_tab_profile(n),
        }
        if let Some((key, value)) = menu::setting(choice, &state) {
            self.save_setting(key, &value);
            if matches!(choice, Choice::Theme(_)) {
                self.reload_config(true);
            }
        }
    }

    pub(super) fn toggle_title_bar(&mut self) {
        let mode = match self.cfg.window.title_bar {
            TitleBarMode::Hover => TitleBarMode::Native,
            TitleBarMode::Native => TitleBarMode::Hover,
        };
        let state = self.menu_state();
        self.run_choice(Choice::TitleBar(mode), state);
    }

    pub(super) fn set_title_mode(&mut self, mode: TitleBarMode) {
        self.cfg.window.title_bar = mode;
        set_frameless(mode == TitleBarMode::Hover);
        self.title_hide_now();
        if self.title.timer {
            self.title.timer = false;
            unsafe { KillTimer(self.hwnd, TIMER_TITLE) };
        }
        unsafe { PostMessageW(self.hwnd, WM_APP_FRAME, 0, 0) };
    }

    fn open_config(&self) {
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
        let _ = cmd.spawn();
    }
}

pub(super) fn pop_up_at_pointer(hwnd: HWND) {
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
    pop_up(hwnd, pt.x, pt.y);
}

pub(super) fn pop_up(hwnd: HWND, x: i32, y: i32) {
    let Some(state) = with_app(|a| a.menu_state()) else {
        return;
    };
    let entries = menu::build(&state);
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
