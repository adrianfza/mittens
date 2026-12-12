//! The hidden title bar: the window without its frame, the bar that shows
//! when the pointer rests at the top, and its right-click menu.
//!
//! The timing, the look of the bar and the list of menu entries are in
//! `crate::titlebar` and `crate::menu`, where they are tested. This file is
//! the Windows part:
//!
//! - **No frame.** With `title_bar = "hover"` the window keeps the normal
//!   overlapped style (so it still has a shadow, snaps to screen edges and
//!   minimizes with the usual animation), but `WM_NCCALCSIZE` says the client
//!   area is the whole window. Then `WM_NCHITTEST` gives back what the frame
//!   would have done: resize borders, and the bar as the part you drag the
//!   window by.
//! - **The bar** is drawn like the tab bar: a one-row hidden terminal drawn
//!   over the first row of the window, so it's the same font and the same code.
//! - **The menu** is a normal Windows pop-up menu. It's shown outside of the
//!   app borrow (its message loop would otherwise find the app busy).

use super::*;
use crate::config::TitleBarMode;
use crate::menu::{self, Choice, Entry};
use crate::titlebar::{self, BarColors, Button as BarButton, ButtonSpan, Reveal, Spot};
use windows_sys::Win32::UI::HiDpi::GetSystemMetricsForDpi;
use windows_sys::Win32::UI::Shell::ShellExecuteW;

/// How often the pointer is looked at while the bar waits to show or hide (ms).
const TITLE_TICK: u32 = 30;
/// Resize border around a frameless window, in pixels at 96 DPI.
const RESIZE_BORDER: f32 = 5.0;
/// The strip along the top edge that asks for the bar, at 96 DPI.
const EDGE: f32 = 6.0;

/// True while the window has no frame of its own (`title_bar = "hover"`).
/// A static because `WM_NCCALCSIZE` already arrives while the window is being
/// created, before there is an `App`.
static FRAMELESS: AtomicBool = AtomicBool::new(false);
/// A pop-up menu is open: the bar stays as it is until it's closed.
static MENU_OPEN: AtomicBool = AtomicBool::new(false);

pub(super) fn set_frameless(on: bool) {
    FRAMELESS.store(on, SeqCst);
}

pub(super) fn frameless() -> bool {
    FRAMELESS.load(SeqCst)
}

/// What the window has to do for the bar between messages.
pub(super) struct TitleBar {
    reveal: Reveal,
    /// TIMER_TITLE runs.
    timer: bool,
    /// The button under the pointer, and the one a press started on.
    hover: Option<BarButton>,
    pressed: Option<BarButton>,
    /// Where the buttons are in the bar, in cells.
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

    /// New delays (the config was reloaded).
    pub(super) fn set_delays(&mut self, show_after_ms: u32, hide_after_ms: u32) {
        self.reveal.set_delays(show_after_ms, hide_after_ms);
    }
}

/// The frame changed (title bar mode): ask Windows to compute it again.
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

/// `WM_NCCALCSIZE` for a window without a frame: all of it is client area.
/// (A maximized window is made bigger than the screen by the size of the
/// frame that is no longer there, so that part is cut off again.)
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

    /// What the bar and the window caption say.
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

    /// The bar covers the padding above the first row and the row itself.
    fn bar_px(&self) -> i32 {
        self.renderer.fonts.pad + self.renderer.fonts.cell_h
    }

    /// Is there padding above the first row to cover? Then the bar's terminal
    /// has a filler row, and starts above the window (`bar_top`).
    fn bar_filler(&self) -> bool {
        self.renderer.fonts.pad > 0
    }

    /// Top of the bar's terminal, in window pixels.
    pub(super) fn bar_top(&self) -> i32 {
        if self.bar_filler() {
            self.renderer.fonts.pad - self.renderer.fonts.cell_h
        } else {
            0
        }
    }

    /// How many cells the bar needs to cover the window's width, and where
    /// its left side is (at most one cell off the window, so that the buttons
    /// end exactly at the right edge).
    pub(super) fn bar_cells(&self) -> (i32, i32) {
        let (w, _) = client_size(self.hwnd);
        let cw = self.renderer.fonts.cell_w.max(1);
        let cols = (w + cw - 1) / cw;
        (cols.max(1), w - cols.max(1) * cw)
    }

    pub(super) fn title_visible(&self) -> bool {
        self.title.visible()
    }

    // ---- when it shows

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

    /// The pointer is at `pos` (window pixels), or somewhere else (`None`).
    /// Shows or hides the bar when it's time, and keeps the timer running
    /// for as long as there is something to wait for.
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

    /// TIMER_TITLE: look where the pointer is now.
    pub(super) fn on_title_timer(&mut self) {
        let mut pt = POINT { x: 0, y: 0 };
        unsafe {
            GetCursorPos(&mut pt);
            // Over another window that covers ours: same as being away.
            let ours = WindowFromPoint(pt) == self.hwnd;
            ScreenToClient(self.hwnd, &mut pt);
            self.title_update(ours.then_some((pt.x, pt.y)));
        }
    }

    /// Show the bar for as long as it takes to hide again (the user asked
    /// for it from the keyboard or a menu).
    pub(super) fn title_hide_now(&mut self) {
        self.title.reveal.hide();
        self.title.hover = None;
        self.layers.dirty = true;
    }

    // ---- buttons

    /// The button of the visible bar under a window pixel.
    fn bar_button_at(&self, x: i32, y: i32) -> Option<BarButton> {
        if !self.title.visible() || y < 0 || y >= self.bar_px() {
            return None;
        }
        let (_, left) = self.bar_cells();
        let cw = self.renderer.fonts.cell_w.max(1);
        titlebar::button_at(&self.title.spans, (x - left).div_euclid(cw))
    }

    /// Is this pixel on the visible bar?
    pub(super) fn on_title_bar(&self, x: i32, y: i32) -> bool {
        let (w, _) = client_size(self.hwnd);
        self.title.visible() && y >= 0 && y < self.bar_px() && x >= 0 && x < w
    }

    /// A button went down on the bar. Returns what the window must do.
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

    /// The left button went up: a press that started on a button and ends on
    /// the same button does what the button says.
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
            // Posted, not done here: the window changes size and that
            // message needs the app, which is borrowed right now.
            unsafe { PostMessageW(self.hwnd, WM_SYSCOMMAND, command as usize, 0) };
        }
        true
    }

    pub(super) fn title_capture_lost(&mut self) {
        self.title.pressed = None;
    }

    /// The pointer moved over the bar: light up the button under it.
    pub(super) fn title_hover(&mut self, x: i32, y: i32) {
        let hover = self.bar_button_at(x, y);
        if hover != self.title.hover {
            self.title.hover = hover;
            self.layers.dirty = true;
            self.redraw_now();
        }
    }

    // ---- hit testing

    /// `WM_NCHITTEST` for the frameless window: the edges resize it, the bar
    /// moves it, everything else is the terminal.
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

    /// The pointer moved over the part of the bar that moves the window.
    pub(super) fn on_nc_move(&mut self, sx: i32, sy: i32) {
        let mut pt = POINT { x: sx, y: sy };
        unsafe { ScreenToClient(self.hwnd, &mut pt) };
        self.title_update(Some((pt.x, pt.y)));
        self.title_hover(pt.x, pt.y);
    }

    // ---- the layer

    /// Redraw the bar's hidden terminal (called from `rebuild_layers`).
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
        let (cols, _) = self.bar_cells();
        let maximized = unsafe { IsZoomed(self.hwnd) } != 0;
        let (bytes, spans) = titlebar::bar(
            &self.title_text(),
            cols,
            maximized,
            self.title.hover,
            self.bar_filler(),
            &colors,
        );
        let mut cfg = self.cfg.clone();
        cfg.terminal.scrollback = 0;
        let size = GridSize {
            cols: cols as usize,
            rows: 1 + self.bar_filler() as usize,
        };
        let cell = self.cell_px();
        let mut t = Terminal::new(&cfg, size);
        t.feed(&bytes, &self.theme, cell);
        self.layers.title = Some(t);
        self.title.spans = spans;
    }

    // ---- the menu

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

    /// Where the config file is (`--config` or the default place).
    pub(super) fn config_file(&self) -> Option<std::path::PathBuf> {
        self.config_path.clone().or_else(config::default_path)
    }

    /// Save one setting in the config file. A file that can't be changed
    /// (not valid, read-only) only gets a beep: the change still applies to
    /// the window that is open.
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

    /// Do what a menu entry says.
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
            // Applied by reading the file back (below): the theme is a
            // setting like the others, with the [colors] on top of it.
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

    /// Switch between the Windows title bar and the hidden one while running.
    pub(super) fn set_title_mode(&mut self, mode: TitleBarMode) {
        self.cfg.window.title_bar = mode;
        set_frameless(mode == TitleBarMode::Hover);
        self.title_hide_now();
        if self.title.timer {
            self.title.timer = false;
            unsafe { KillTimer(self.hwnd, TIMER_TITLE) };
        }
        // Posted: changing the frame resizes the window, and the resize
        // message needs the app, which is borrowed right now.
        unsafe { PostMessageW(self.hwnd, WM_APP_FRAME, 0, 0) };
    }

    /// `Options…`: open the config file (written from the template first if
    /// it isn't there yet) in whatever opens `.toml`, else in Notepad.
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

    /// `New Window`: another mittens, with the same config file.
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

/// Show the menu at a screen position and wait for a choice. Called from the
/// window procedure with the app *not* borrowed: the menu runs its own
/// message loop, and the window has to keep painting meanwhile.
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
    // The pointer may be anywhere now: let the bar decide again.
    with_app(|a| a.title_update(None));
}

/// A Windows menu for `entries`. The command id of the n-th item (counting
/// from 1) is `n`; `ids[n - 1]` says what it does.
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
