//! The window and its message loop.

mod pointer;
mod reload;
mod titlebar;

use self::pointer::{Down, Pointer};
use self::reload::{RELOAD_TICK, Reload};
use self::titlebar::TitleBar;
use super::fonts::Fonts;
use super::gpu::Device;
use super::pty::Pty;
use super::render::{PaneView, Renderer, Scene, TrailShape};
use super::tabs::{Pane, Session, Tab, find_pane};
use crate::chrome::{self, Fill, Metrics, Span, TabColors};
use crate::cli::{self, Args};
use crate::config::{self, Config, RendererChoice, TabBarMode};
use crate::keymap::{Combo, Command, KeyId, Keymap, parse_command};
use crate::keys::{self, Key, Mods, Utf16Joiner};
use crate::layout::{Axis, PaneId, Rect};
use crate::mouse;
use crate::padding;
use crate::select;
use crate::session::{Closed, Focused};
use crate::shell::{Probe, ShellSpec};
use crate::term::{Action, GridSize, Terminal};
use crate::theme::{Theme, mix};
use crate::trail::{CursorTrail, PxRect, TrailConfig, fill as trail_fill};
use alacritty_terminal::grid::Dimensions;
use alacritty_terminal::term::TermMode;
use alacritty_terminal::term::cell::Flags;
use alacritty_terminal::vte::ansi::{CursorShape, Rgb};
use std::cell::RefCell;
use std::ptr::{null, null_mut};
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, AtomicIsize, AtomicU64, Ordering::SeqCst};
use std::sync::mpsc::{self, Receiver, Sender};
use std::thread::JoinHandle;
use std::time::{Duration, Instant};
use windows_sys::Win32::Foundation::*;
use windows_sys::Win32::Graphics::Dwm::{DWMWA_USE_IMMERSIVE_DARK_MODE, DwmSetWindowAttribute};
use windows_sys::Win32::Graphics::Gdi::*;
use windows_sys::Win32::System::Console::{ATTACH_PARENT_PROCESS, AttachConsole};
use windows_sys::Win32::System::DataExchange::{
    CloseClipboard, EmptyClipboard, GetClipboardData, OpenClipboard, SetClipboardData,
};
use windows_sys::Win32::System::Diagnostics::Debug::MessageBeep;
use windows_sys::Win32::System::LibraryLoader::{GetModuleHandleW, GetProcAddress};
use windows_sys::Win32::System::Memory::{GMEM_MOVEABLE, GlobalAlloc, GlobalLock, GlobalUnlock};
use windows_sys::Win32::System::Ole::CF_UNICODETEXT;
use windows_sys::Win32::UI::HiDpi::{
    AdjustWindowRectExForDpi, DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2, GetDpiForSystem,
    GetDpiForWindow, SetProcessDpiAwarenessContext,
};
use windows_sys::Win32::UI::Input::KeyboardAndMouse::*;
use windows_sys::Win32::UI::WindowsAndMessaging::*;

const WM_APP_PTY: u32 = WM_APP + 1;
const WM_APP_EXIT: u32 = WM_APP + 2;
const WM_APP_GPU: u32 = WM_APP + 3;
const WM_APP_FRAME: u32 = WM_APP + 4;
const WM_APP_MENU: u32 = WM_APP + 5;
const TIMER_SYNC: usize = 1;
const TIMER_REPAINT: usize = 2;
const TIMER_FRAME: usize = 3;
const TIMER_GPU_DEADLINE: usize = 4;
const TIMER_EXIT: usize = 5;
const TIMER_TRAIL: usize = 6;
const TRAIL_TICK: u32 = 8;
const TIMER_SELECT: usize = 7;
const TIMER_TITLE: usize = 8;
const TIMER_RELOAD: usize = 9;
const BATCH_BYTES: usize = 2 * 1024 * 1024;
const FRAME: Duration = Duration::from_millis(16);
const INPUT_WINDOW: Duration = Duration::from_millis(50);
const GPU_WAIT: Duration = Duration::from_millis(500);
const FORCED_GPU_WAIT: Duration = Duration::from_millis(2000);
const TYPING_SAMPLES: usize = 32;

fn wide(s: &str) -> Vec<u16> {
    s.encode_utf16().chain(std::iter::once(0)).collect()
}

struct Shared {
    start: Instant,
    hwnd: AtomicIsize,
    pending: AtomicBool,
    first_output_us: AtomicU64,
    key_us: AtomicU64,
    reply_us: AtomicU64,
    gpu_done_us: AtomicU64,
    log: Option<Log>,
}

struct Log {
    path: std::path::PathBuf,
    file: std::sync::Mutex<std::fs::File>,
}

impl Log {
    fn create() -> Option<Log> {
        let path = std::env::temp_dir().join("mittens.log");
        let file = std::fs::File::create(&path).ok()?;
        Some(Log {
            path,
            file: std::sync::Mutex::new(file),
        })
    }

    fn write(&self, start: Instant, what: &str, bytes: &[u8]) {
        use std::io::Write;
        if let Ok(mut f) = self.file.lock() {
            let t = start.elapsed().as_secs_f64();
            let _ = writeln!(f, "{t:9.3}s {what} {}", bytes.escape_ascii());
        }
    }
}

impl Shared {
    fn now_us(&self) -> u64 {
        self.start.elapsed().as_micros().max(1) as u64
    }

    fn log(&self, what: &str, bytes: &[u8]) {
        if let Some(log) = &self.log {
            log.write(self.start, what, bytes);
        }
    }

    fn post(&self, msg: u32, wparam: usize) {
        self.post_with(msg, wparam, 0);
    }

    fn post_with(&self, msg: u32, wparam: usize, lparam: isize) {
        let h = self.hwnd.load(SeqCst);
        if h != 0 {
            unsafe { PostMessageW(h as HWND, msg, wparam, lparam) };
        }
    }
}

struct Layers {
    fills: Vec<Fill>,
    top: Vec<Fill>,
    bar: Option<Terminal>,
    title: Option<Terminal>,
    spans: Vec<Span>,
    dirty: bool,
}

struct Geom {
    pad: i32,
    cell_w: i32,
    cell_h: i32,
    area: Rect,
    bar: bool,
    title: Option<i32>,
    title_top: i32,
    window: (i32, i32),
}

struct App {
    hwnd: HWND,
    theme: Theme,
    cfg: Config,
    keymap: Keymap,
    session: Session,
    rx: Receiver<(PaneId, Vec<u8>)>,
    tx: Sender<(PaneId, Vec<u8>)>,
    spec: Option<ShellSpec>,
    replay: Option<Vec<u8>>,
    layers: Layers,
    cells: (i32, i32),
    bar_override: Option<bool>,
    drag: Option<Vec<bool>>,
    renderer: Renderer,
    trail: Option<CursorTrail>,
    trail_key: (usize, i32, i32, i32, i32),
    trail_timer: bool,
    last_bell: Option<Instant>,
    screenshot: Option<std::path::PathBuf>,
    shared: Arc<Shared>,
    focused: bool,
    joiner: Utf16Joiner,
    wheel_rest: i32,
    pointer: Pointer,
    title: TitleBar,
    cli_config: Option<std::path::PathBuf>,
    config_path: Option<std::path::PathBuf>,
    reload: Reload,
    cli_shell: Option<String>,
    cli_profile: Option<String>,
    base_font_size: f32,
    bench: bool,
    first_frame_ms: Option<f64>,
    last_paint: Instant,
    urgent: bool,
    typed_at: Option<Instant>,
    frame_timer: bool,
    renderer_choice: RendererChoice,
    gpu_thread: Option<JoinHandle<Result<Device, String>>>,
    shown_ms: Option<f64>,
    conpty: String,
    reply_parsed: bool,
    typing: std::collections::VecDeque<(f64, f64)>,
}

thread_local! {
    static APP: RefCell<Option<App>> = const { RefCell::new(None) };
}

fn with_app<R>(f: impl FnOnce(&mut App) -> R) -> Option<R> {
    APP.with(|cell| {
        let mut slot = cell.try_borrow_mut().ok()?;
        slot.as_mut().map(f)
    })
}

fn wait_for_gpu(limit: Duration) -> bool {
    let deadline = Instant::now() + limit;
    loop {
        if with_app(|a| a.gpu_thread.is_none()) != Some(false) {
            return false;
        }
        let left = deadline.saturating_duration_since(Instant::now());
        if left.is_zero() {
            return false;
        }
        unsafe {
            MsgWaitForMultipleObjects(0, null(), 0, left.as_millis() as u32, QS_ALLINPUT);
            let mut msg: MSG = std::mem::zeroed();
            while PeekMessageW(&mut msg, null_mut(), 0, 0, PM_REMOVE) != 0 {
                if msg.message == WM_QUIT {
                    return true;
                }
                TranslateMessage(&msg);
                DispatchMessageW(&msg);
            }
        }
    }
}

fn key_down(vk: VIRTUAL_KEY) -> bool {
    unsafe { (GetKeyState(vk as i32) as u16 & 0x8000) != 0 }
}

fn current_mods() -> Mods {
    Mods {
        shift: key_down(VK_SHIFT),
        alt: key_down(VK_MENU),
        ctrl: key_down(VK_CONTROL),
    }
}

fn client_size(hwnd: HWND) -> (i32, i32) {
    let mut r = RECT {
        left: 0,
        top: 0,
        right: 0,
        bottom: 0,
    };
    unsafe { GetClientRect(hwnd, &mut r) };
    (r.right - r.left, r.bottom - r.top)
}

fn set_title(hwnd: HWND, title: &str) {
    let w = wide(title);
    unsafe { SetWindowTextW(hwnd, w.as_ptr()) };
}

fn clipboard_text(hwnd: HWND) -> Option<String> {
    unsafe {
        if OpenClipboard(hwnd) == 0 {
            return None;
        }
        let mut out = None;
        let handle = GetClipboardData(CF_UNICODETEXT as u32);
        if !handle.is_null() {
            let ptr = GlobalLock(handle) as *const u16;
            if !ptr.is_null() {
                let mut len = 0;
                while *ptr.add(len) != 0 {
                    len += 1;
                }
                out = Some(String::from_utf16_lossy(std::slice::from_raw_parts(
                    ptr, len,
                )));
                GlobalUnlock(handle);
            }
        }
        CloseClipboard();
        out
    }
}

fn set_clipboard_text(hwnd: HWND, text: &str) -> bool {
    let wide: Vec<u16> = text
        .replace("\r\n", "\n")
        .replace('\n', "\r\n")
        .encode_utf16()
        .chain(std::iter::once(0))
        .collect();
    unsafe {
        let mem = GlobalAlloc(GMEM_MOVEABLE, wide.len() * 2);
        if mem.is_null() {
            return false;
        }
        let ptr = GlobalLock(mem) as *mut u16;
        if ptr.is_null() {
            GlobalFree(mem);
            return false;
        }
        std::ptr::copy_nonoverlapping(wide.as_ptr(), ptr, wide.len());
        GlobalUnlock(mem);
        if OpenClipboard(hwnd) == 0 {
            GlobalFree(mem);
            return false;
        }
        EmptyClipboard();
        let ok = !SetClipboardData(CF_UNICODETEXT as u32, mem).is_null();
        if !ok {
            GlobalFree(mem);
        }
        CloseClipboard();
        ok
    }
}

fn combo_for(vk: VIRTUAL_KEY, mods: Mods) -> Option<Combo> {
    let ch = |c: char| KeyId::Char(c);
    let key = match vk {
        0x30..=0x39 | 0x41..=0x5A => ch((vk as u8 as char).to_ascii_lowercase()),
        VK_OEM_PLUS => ch('='),
        VK_OEM_MINUS => ch('-'),
        VK_OEM_COMMA => ch(','),
        VK_OEM_PERIOD => ch('.'),
        VK_OEM_1 => ch(';'),
        VK_OEM_2 => ch('/'),
        VK_OEM_3 => ch('`'),
        VK_OEM_4 => ch('['),
        VK_OEM_5 => ch('\\'),
        VK_OEM_6 => ch(']'),
        VK_OEM_7 => ch('\''),
        VK_ADD => KeyId::Add,
        VK_SUBTRACT => KeyId::Subtract,
        VK_NUMPAD0 => KeyId::Num0,
        VK_RETURN => KeyId::Enter,
        VK_TAB => KeyId::Tab,
        VK_SPACE => KeyId::Space,
        VK_BACK => KeyId::Backspace,
        VK_ESCAPE => KeyId::Escape,
        VK_LEFT => KeyId::Left,
        VK_RIGHT => KeyId::Right,
        VK_UP => KeyId::Up,
        VK_DOWN => KeyId::Down,
        VK_HOME => KeyId::Home,
        VK_END => KeyId::End,
        VK_PRIOR => KeyId::PageUp,
        VK_NEXT => KeyId::PageDown,
        VK_INSERT => KeyId::Insert,
        VK_DELETE => KeyId::Delete,
        f if (VK_F1..=VK_F24).contains(&f) => KeyId::F((f - VK_F1 + 1) as u8),
        _ => return None,
    };
    Some(Combo::new(mods.ctrl, mods.alt, mods.shift, key))
}

fn spawn_shell(
    spec: &ShellSpec,
    id: PaneId,
    (cols, rows): (u16, u16),
    tx: Sender<(PaneId, Vec<u8>)>,
    shared: &Arc<Shared>,
) -> Result<Pty, String> {
    let out_shared = shared.clone();
    let exit_shared = shared.clone();
    Pty::spawn(
        spec,
        cols,
        rows,
        move |bytes| {
            out_shared.log("<-shell", &bytes);
            let us = out_shared.now_us();
            let _ = out_shared
                .first_output_us
                .compare_exchange(0, us, SeqCst, SeqCst);
            let queued = tx.send((id, bytes)).is_ok();
            if out_shared.key_us.load(SeqCst) != 0 {
                let _ = out_shared.reply_us.compare_exchange(0, us, SeqCst, SeqCst);
            }
            if queued && !out_shared.pending.swap(true, SeqCst) {
                out_shared.post(WM_APP_PTY, 0);
            }
        },
        move |code| {
            for _ in 0..500 {
                if exit_shared.hwnd.load(SeqCst) != 0 {
                    break;
                }
                std::thread::sleep(Duration::from_millis(10));
            }
            exit_shared.post_with(WM_APP_EXIT, id as usize, code as isize);
        },
    )
}

fn cursor_rect(view: &PaneView, fonts: &Fonts) -> Option<PxRect> {
    let content = view.term.renderable_content();
    let cursor = content.cursor;
    if cursor.shape == CursorShape::Hidden {
        return None;
    }
    let row = cursor.point.line.0 + content.display_offset as i32;
    if row < 0 || row >= view.term.grid().screen_lines() as i32 {
        return None;
    }
    let wide = view.term.grid()[cursor.point]
        .flags
        .contains(Flags::WIDE_CHAR);
    let (cw, ch) = (fonts.cell_w, fonts.cell_h);
    let x = view.origin.0 + cursor.point.column.0 as i32 * cw;
    let y = view.origin.1 + row * ch;
    let w = if wide { 2 * cw } else { cw };
    let bar = fonts.beam();
    let (x, y, w, h) = match cursor.shape {
        CursorShape::Beam => (x, y, bar, ch),
        CursorShape::Underline => (x, y + ch - bar, w, bar),
        _ => (x, y, w, ch),
    };
    Some(PxRect {
        x: x as f32,
        y: y as f32,
        w: w as f32,
        h: h as f32,
    })
}

fn build_scene<'a>(
    tabs: &'a [Tab],
    current: usize,
    layers: &'a Layers,
    theme: &Theme,
    g: &Geom,
    window_focused: bool,
    dim: f32,
) -> Scene<'a> {
    let tab = &tabs[current];
    let visible = tab.visible(g.area);
    let several = visible.len() > 1;
    let at = |x: i32, y: i32| (g.pad + x * g.cell_w, g.pad + y * g.cell_h);
    let metrics = Metrics {
        pad: g.pad,
        cell_w: g.cell_w,
        cell_h: g.cell_h,
        window_w: g.window.0,
        window_h: g.window.1,
        thickness: 1,
    };
    let mut panes = Vec::new();
    for (id, r) in &visible {
        let Some(p) = tab.pane(*id) else { continue };
        let active = *id == tab.active;
        panes.push(PaneView {
            term: &p.terminal.term,
            origin: at(r.x, r.y),
            bounds: Some(padding::bounds(*r, g.area, &metrics)),
            focused: window_focused && active,
            dim: if several && !active { dim } else { 0.0 },
            trail: true,
        });
    }
    let mut chrome = false;
    if g.bar
        && let Some(b) = &layers.bar
    {
        chrome = true;
        panes.push(PaneView {
            term: &b.term,
            origin: at(0, 0),
            bounds: None,
            focused: false,
            dim: 0.0,
            trail: false,
        });
    }
    // The title bar goes over everything. It doesn't count as chrome: it comes
    // and goes, and the window's background mustn't change with it.
    let mut overlays = Vec::new();
    if let (Some(x), Some(t)) = (g.title, &layers.title) {
        overlays.push(PaneView {
            term: &t.term,
            origin: (x, g.title_top),
            bounds: None,
            focused: false,
            dim: 0.0,
            trail: false,
        });
    }
    let bg = if several || chrome {
        theme.bg
    } else {
        theme.background(tab.active_pane().terminal.term.colors())
    };
    Scene {
        bg,
        panes,
        fills: &layers.fills,
        top: &layers.top,
        overlays,
        trail: None,
    }
}

impl App {
    fn cell_px(&self) -> (u16, u16) {
        (
            self.renderer.fonts.cell_w as u16,
            self.renderer.fonts.cell_h as u16,
        )
    }

    fn tab(&self) -> &Tab {
        self.session.tab()
    }

    fn tab_mut(&mut self) -> &mut Tab {
        self.session.tab_mut()
    }

    fn active(&self) -> &Pane {
        self.tab().active_pane()
    }

    fn bar_for(&self, tabs: usize) -> bool {
        match (self.bar_override, self.cfg.window.tab_bar) {
            (Some(shown), _) => shown,
            (None, TabBarMode::Always) => true,
            (None, TabBarMode::Never) => false,
            (None, TabBarMode::Auto) => tabs > 1,
        }
    }

    fn area_for(&self, tabs: usize) -> Rect {
        let bar = self.bar_for(tabs) as i32;
        Rect::new(0, bar, self.cells.0, (self.cells.1 - bar).max(1))
    }

    fn area(&self) -> Rect {
        self.area_for(self.session.tabs.len())
    }

    fn geom(&self) -> Geom {
        let f = &self.renderer.fonts;
        Geom {
            pad: f.pad,
            cell_w: f.cell_w,
            cell_h: f.cell_h,
            area: self.area(),
            bar: self.bar_for(self.session.tabs.len()),
            title: self.title_visible().then(|| self.bar_cells().1),
            title_top: self.bar_top(),
            window: client_size(self.hwnd),
        }
    }

    fn cell_at(&self, x: i32, y: i32) -> (i32, i32) {
        let f = &self.renderer.fonts;
        (
            (x - f.pad).div_euclid(f.cell_w.max(1)),
            (y - f.pad).div_euclid(f.cell_h.max(1)),
        )
    }

    fn invalidate(&self) {
        unsafe { InvalidateRect(self.hwnd, null(), 0) };
    }

    fn redraw_now(&mut self) {
        self.urgent = true;
        self.invalidate();
    }

    fn answering_input(&self) -> bool {
        self.typed_at.is_some_and(|t| t.elapsed() < INPUT_WINDOW)
    }

    fn note_typing(&mut self) {
        self.typed_at = Some(Instant::now());
        if self.bench && self.shared.key_us.load(SeqCst) == 0 {
            self.shared.reply_us.store(0, SeqCst);
            self.reply_parsed = false;
            self.shared.key_us.store(self.shared.now_us(), SeqCst);
        }
    }

    fn update_window_title(&self) {
        if self.bench {
            return;
        }
        set_title(self.hwnd, &self.title_text());
    }

    fn send_input(&mut self, bytes: &[u8]) {
        let tab = &mut self.session.tabs[self.session.current];
        let pane = tab.active_pane_mut();
        let scrolled = pane.terminal.term.grid().display_offset() != 0;
        if scrolled {
            pane.terminal.scroll_to_bottom();
        }
        let selected = select::clear(&mut pane.terminal.term);
        if let Some(pty) = &mut pane.pty {
            pty.write(bytes);
        }
        if scrolled || selected {
            self.redraw_now();
        }
        self.note_typing();
        self.shared.log("key  ->", bytes);
    }

    fn handle_actions(&mut self, actions: Vec<(PaneId, Action)>) {
        let mut titles = false;
        for (id, action) in actions {
            match action {
                Action::Reply(bytes) => {
                    self.shared.log("reply->", &bytes);
                    if let Some(p) = find_pane(&mut self.session.tabs, id)
                        && let Some(pty) = &mut p.pty
                    {
                        pty.write(&bytes);
                    }
                }
                Action::Title(t) => {
                    if let Some(p) = find_pane(&mut self.session.tabs, id) {
                        p.title = Some(t);
                    }
                    titles = true;
                }
                Action::ResetTitle => {
                    if let Some(p) = find_pane(&mut self.session.tabs, id) {
                        p.title = None;
                    }
                    titles = true;
                }
                Action::Bell => self.ring_bell(),
                Action::ClipboardStore(text) => {
                    set_clipboard_text(self.hwnd, &text);
                }
                Action::ClipboardLoad(reply) => {
                    let text = clipboard_text(self.hwnd).unwrap_or_default();
                    if let Some(p) = find_pane(&mut self.session.tabs, id)
                        && let Some(pty) = &mut p.pty
                    {
                        pty.write(&reply.bytes(&text));
                    }
                }
            }
        }
        if titles {
            self.layers.dirty = true;
            self.update_window_title();
        }
    }

    fn ring_bell(&mut self) {
        use crate::config::BellMode;
        let now = Instant::now();
        if self
            .last_bell
            .is_some_and(|t| now.duration_since(t) < Duration::from_millis(250))
        {
            return;
        }
        self.last_bell = Some(now);
        let (flash, sound) = match self.cfg.terminal.bell {
            BellMode::None => (false, false),
            BellMode::Flash => (true, false),
            BellMode::Sound => (false, true),
            BellMode::Both => (true, true),
        };
        if flash && !self.focused {
            let info = FLASHWINFO {
                cbSize: std::mem::size_of::<FLASHWINFO>() as u32,
                hwnd: self.hwnd,
                dwFlags: FLASHW_TRAY | FLASHW_TIMERNOFG,
                uCount: 0,
                dwTimeout: 0,
            };
            unsafe { FlashWindowEx(&info) };
        }
        if sound {
            unsafe { MessageBeep(MB_OK) };
        }
    }

    fn feed_active(&mut self, text: &str) {
        let cell = self.cell_px();
        let tab = &mut self.session.tabs[self.session.current];
        let id = tab.active;
        let actions = tab
            .active_pane_mut()
            .terminal
            .feed(text.as_bytes(), &self.theme, cell);
        self.handle_actions(actions.into_iter().map(|a| (id, a)).collect());
    }

    fn on_pty_output(&mut self) -> bool {
        self.shared.pending.store(false, SeqCst);
        let reply_queued = self.shared.reply_us.load(SeqCst) != 0;
        let cell = self.cell_px();
        let mut parsed = 0;
        let mut actions = Vec::new();
        while parsed < BATCH_BYTES {
            let Ok((id, chunk)) = self.rx.try_recv() else {
                break;
            };
            parsed += chunk.len();
            if let Some(p) = find_pane(&mut self.session.tabs, id) {
                let out = p.terminal.feed(&chunk, &self.theme, cell);
                actions.extend(out.into_iter().map(|a| (id, a)));
            }
        }
        if parsed >= BATCH_BYTES && !self.shared.pending.swap(true, SeqCst) {
            self.shared.post(WM_APP_PTY, 0);
        }
        self.handle_actions(actions);
        let deadline = self
            .session
            .tabs
            .iter()
            .flat_map(|t| &t.panes)
            .filter_map(|p| p.terminal.sync_deadline())
            .min();
        if let Some(deadline) = deadline {
            let ms = deadline
                .saturating_duration_since(Instant::now())
                .as_millis() as u32;
            unsafe { SetTimer(self.hwnd, TIMER_SYNC, ms.max(1), None) };
        }
        if reply_queued && self.shared.key_us.load(SeqCst) != 0 {
            self.reply_parsed = true;
        }
        self.invalidate();
        self.answering_input() || self.last_paint.elapsed() >= FRAME
    }

    fn on_sync_timer(&mut self) {
        unsafe { KillTimer(self.hwnd, TIMER_SYNC) };
        let now = Instant::now();
        let mut next: Option<Instant> = None;
        for p in self
            .session
            .tabs
            .iter_mut()
            .flat_map(|t| t.panes.iter_mut())
        {
            match p.terminal.sync_deadline() {
                Some(d) if d <= now => p.terminal.flush_sync(),
                Some(d) => next = Some(next.map_or(d, |n| n.min(d))),
                None => {}
            }
        }
        if let Some(d) = next {
            let ms = d.saturating_duration_since(now).as_millis() as u32 + 1;
            unsafe { SetTimer(self.hwnd, TIMER_SYNC, ms, None) };
        }
        self.invalidate();
    }

    fn on_exit(&mut self, id: PaneId, code: u32) -> bool {
        self.on_pty_output();
        let Some(tab) = self.session.tabs.iter().position(|t| t.pane(id).is_some()) else {
            return false;
        };
        let early = self.session.tabs[tab]
            .pane(id)
            .is_some_and(|p| p.started.elapsed() < Duration::from_secs(3));
        if code != 0 && early {
            let msg = format!("\r\n\x1b[31m[shell exited with code {code}]\x1b[0m");
            let cell = self.cell_px();
            if let Some(p) = find_pane(&mut self.session.tabs, id) {
                p.terminal.feed(msg.as_bytes(), &self.theme, cell);
                p.pty = None;
            }
            self.invalidate();
            return false;
        }
        self.close_pane(tab, id)
    }

    fn paint(&mut self) {
        let skip = |hwnd| unsafe {
            let mut ps: PAINTSTRUCT = std::mem::zeroed();
            BeginPaint(hwnd, &mut ps);
            EndPaint(hwnd, &ps);
        };
        if self.gpu_thread.is_some() {
            // Waiting for the GPU (a fraction of a second): draw nothing yet.
            // Drawing with GDI now would be pointless anyway, and on some
            // setups a window GDI has drawn on can't switch to the GPU.
            return skip(self.hwnd);
        }
        let since = self.last_paint.elapsed();
        if !self.urgent && !self.answering_input() && since < FRAME {
            if !self.frame_timer {
                self.frame_timer = true;
                let ms = (FRAME - since).as_millis() as u32 + 1;
                unsafe { SetTimer(self.hwnd, TIMER_FRAME, ms, None) };
            }
            return skip(self.hwnd);
        }
        self.urgent = false;
        if self.layers.dirty {
            self.rebuild_layers();
        }
        let geom = self.geom();
        let mut scene = build_scene(
            &self.session.tabs,
            self.session.current,
            &self.layers,
            &self.theme,
            &geom,
            self.focused,
            self.cfg.window.inactive_pane_dim,
        );
        let (w, h) = client_size(self.hwnd);
        let mut animating = false;
        if let Some(trail) = &mut self.trail {
            let fonts = &self.renderer.fonts;
            let key = (self.session.current, fonts.cell_w, fonts.cell_h, w, h);
            if key != self.trail_key {
                self.trail_key = key;
                trail.snap();
            }
            let view = scene.panes.iter().find(|v| v.focused && v.trail);
            let now = self.shared.start.elapsed().as_secs_f64();
            let cell = (fonts.cell_w as f32, fonts.cell_h as f32);
            let cursor = view.and_then(|v| cursor_rect(v, fonts));
            let thickness = trail.config().thickness;
            let follow = cursor.map(|c| {
                if thickness > 0.0 {
                    c.thin(fonts.scale(thickness) as f32)
                } else {
                    c
                }
            });
            let pane = self.session.tabs[self.session.current].active as u64;
            trail.observe(follow, pane, cell, now);
            trail.step(now);
            animating = trail.animating();
            if let (Some(quad), Some(view)) = (trail.quad(), view) {
                let color = match trail.config().color {
                    Some((r, g, b)) => Rgb { r, g, b },
                    None => self.theme.cursor_color(view.term.colors()),
                };
                scene.trail = Some(TrailShape {
                    rects: trail_fill(&quad, (w, h), cursor.map(|c| c.pixels())),
                    color,
                });
            }
        }
        if animating && !self.trail_timer {
            self.trail_timer = true;
            unsafe { SetTimer(self.hwnd, TIMER_TRAIL, TRAIL_TICK, None) };
        } else if !animating && self.trail_timer {
            self.trail_timer = false;
            unsafe { KillTimer(self.hwnd, TIMER_TRAIL) };
        }
        unsafe {
            let mut ps: PAINTSTRUCT = std::mem::zeroed();
            let hdc = BeginPaint(self.hwnd, &mut ps);
            self.renderer.draw(hdc, w, h, &scene, &self.theme);
            EndPaint(self.hwnd, &ps);
        }
        self.last_paint = Instant::now();

        if self.bench {
            if self.first_frame_ms.is_none() && self.shared.first_output_us.load(SeqCst) != 0 {
                self.first_frame_ms = Some(self.shared.start.elapsed().as_secs_f64() * 1000.0);
                self.bench_title();
            }
            self.record_typing();
        }
    }

    fn rebuild_layers(&mut self) {
        self.layers.dirty = false;
        let area = self.area();
        let cell = self.cell_px();
        let mut cfg = self.cfg.clone();
        cfg.terminal.scrollback = 0;
        let theme = &self.theme;
        let tab = &self.session.tabs[self.session.current];

        self.layers.fills.clear();
        self.layers.top.clear();
        if tab.zoomed.is_none() && tab.layout.len() > 1 {
            let active = tab
                .layout
                .rects(area)
                .into_iter()
                .find(|(id, _)| *id == tab.active)
                .map(|(_, r)| r);
            let f = &self.renderer.fonts;
            let (window_w, window_h) = client_size(self.hwnd);
            let metrics = Metrics {
                pad: f.pad,
                cell_w: f.cell_w,
                cell_h: f.cell_h,
                window_w,
                window_h,
                thickness: f.scale(1.0).max(1),
            };
            self.layers.fills = chrome::divider_fills(
                area,
                &tab.layout.dividers(area),
                active,
                &metrics,
                mix(theme.fg, theme.bg, 0.55),
                theme.accent,
            );
        }

        self.layers.bar = None;
        self.layers.spans.clear();
        if self.bar_for(self.session.tabs.len()) {
            let titles: Vec<String> = self
                .session
                .tabs
                .iter()
                .map(|t| t.title().to_string())
                .collect();
            let colors = TabColors {
                bar: mix(theme.bg, theme.fg, 0.10),
                inactive_text: mix(theme.fg, theme.bg, 0.40),
                active: theme.accent,
                active_text: theme.bg,
            };
            let (bytes, spans) =
                chrome::tab_bar(&titles, self.session.current, self.cells.0, &colors);
            let size = GridSize {
                cols: self.cells.0.max(1) as usize,
                rows: 1,
            };
            let mut t = Terminal::new(&cfg, size);
            t.feed(&bytes, theme, cell);
            self.layers.bar = Some(t);
            self.layers.spans = spans;
        }
        self.build_title_layer();
    }

    fn record_typing(&mut self) {
        let key = self.shared.key_us.load(SeqCst);
        if key == 0 {
            return;
        }
        let now = self.shared.now_us();
        if !self.reply_parsed {
            if now.saturating_sub(key) > 1_000_000 {
                self.shared.key_us.store(0, SeqCst);
            }
            return;
        }
        let reply = self.shared.reply_us.load(SeqCst).max(key);
        let ms = |us: u64| us as f64 / 1000.0;
        if self.typing.len() == TYPING_SAMPLES {
            self.typing.pop_front();
        }
        self.typing.push_back((ms(reply - key), ms(now - key)));
        self.shared.key_us.store(0, SeqCst);
        self.reply_parsed = false;
        self.bench_title();
    }

    fn bench_title(&self) {
        let median = |pick: fn(&(f64, f64)) -> f64| {
            let mut v: Vec<f64> = self.typing.iter().map(pick).collect();
            v.sort_by(f64::total_cmp);
            v.get(v.len() / 2).copied().unwrap_or(0.0)
        };
        let mut parts = Vec::new();
        if self.typing.is_empty() {
            parts.push("typing: press some keys".to_string());
        } else {
            let (reply, total) = (median(|s| s.0), median(|s| s.1));
            parts.push(format!(
                "typing {total:.1} ms (shell {reply:.1} + mittens {:.1})",
                (total - reply).max(0.0)
            ));
        }
        if let Some(ms) = self.shown_ms {
            parts.push(format!("window {ms:.0} ms"));
        }
        if let Some(ms) = self.first_frame_ms {
            parts.push(format!("shell output {ms:.0} ms"));
        }
        parts.push(self.renderer.describe());
        let gpu = self.shared.gpu_done_us.load(SeqCst);
        if gpu != 0 {
            parts.push(format!("GPU ready {:.0} ms", gpu as f64 / 1000.0));
        }
        if !self.conpty.is_empty() {
            parts.push(self.conpty.clone());
        }
        set_title(self.hwnd, &format!("mittens · {}", parts.join(" · ")));
    }

    fn give_up_on_gpu(&mut self) {
        if self.gpu_thread.take().is_none() {
            return;
        }
        if self.renderer_choice == RendererChoice::Gpu {
            self.feed_active(
                "\x1b[33mmittens: the GPU took too long to start, drawing with GDI\x1b[0m\r\n",
            );
        }
        self.redraw_now();
        if self.bench {
            self.bench_title();
        }
    }

    fn on_gpu_ready(&mut self) {
        let Some(thread) = self.gpu_thread.take() else {
            return;
        };
        unsafe { KillTimer(self.hwnd, TIMER_GPU_DEADLINE) };
        let device = thread
            .join()
            .unwrap_or_else(|_| Err("the GPU setup crashed".into()));
        match self.renderer.use_gpu(device) {
            Ok(()) => unsafe {
                // The wndproc draws the first frame right after this returns.
                // Some setups (seen under Wine) drop a new swap chain's first
                // frame: one more, shortly.
                self.redraw_now();
                SetTimer(self.hwnd, TIMER_REPAINT, 50, None);
            },
            Err(e) if self.renderer_choice == RendererChoice::Gpu => {
                self.feed_active(&format!(
                    "\r\n\x1b[33mmittens: can't use the GPU ({e}), drawing with GDI\x1b[0m\r\n"
                ));
                self.invalidate();
            }
            Err(_) => self.redraw_now(),
        }
        if self.bench {
            self.bench_title();
        }
    }

    fn relayout(&mut self) {
        let area = self.area();
        for tab in &mut self.session.tabs {
            for (id, r) in tab.visible(area) {
                let Some(p) = tab.pane_mut(id) else { continue };
                let size = GridSize {
                    cols: r.w.max(1) as usize,
                    rows: r.h.max(1) as usize,
                };
                if size != p.terminal.size {
                    p.terminal.resize(size);
                    if let Some(pty) = &p.pty {
                        pty.resize(size.cols as u16, size.rows as u16);
                    }
                }
            }
        }
        self.layers.dirty = true;
        self.redraw_now();
    }

    fn on_resize(&mut self) {
        let (w, h) = client_size(self.hwnd);
        if w <= 0 || h <= 0 {
            return;
        }
        let (cols, rows) = self.renderer.fonts.grid_for(w, h);
        self.cells = (cols as i32, rows as i32);
        self.relayout();
    }

    fn zoom(&mut self, size: f32) {
        self.renderer.fonts.set_font_size(size);
        self.on_resize();
    }

    fn new_pane(&mut self, cols: i32, rows: i32) -> Pane {
        let spec = self.spec.clone();
        self.new_pane_with(spec.as_ref(), cols, rows)
    }

    fn new_pane_with(&mut self, spec: Option<&ShellSpec>, cols: i32, rows: i32) -> Pane {
        let id = self.session.alloc_id();
        let size = GridSize {
            cols: cols.max(1) as usize,
            rows: rows.max(1) as usize,
        };
        let cell = self.cell_px();
        let mut terminal = Terminal::new(&self.cfg, size);
        let mut pty = None;
        let mut label = String::from("replay");
        if let Some(bytes) = &self.replay {
            terminal.feed(bytes, &self.theme, cell);
        } else if let Some(spec) = spec {
            label = spec.label.clone();
            let shell_size = (size.cols as u16, size.rows as u16);
            match spawn_shell(spec, id, shell_size, self.tx.clone(), &self.shared) {
                Ok(p) => pty = Some(p),
                Err(e) => {
                    let msg = format!("\x1b[31mmittens: {e}\x1b[0m\r\n");
                    terminal.feed(msg.as_bytes(), &self.theme, cell);
                }
            }
        }
        Pane {
            id,
            terminal,
            pty,
            title: None,
            label,
            started: Instant::now(),
        }
    }

    fn new_tab(&mut self) {
        let area = self.area_for(self.session.tabs.len() + 1);
        let pane = self.new_pane(area.w, area.h);
        self.session.push_tab(pane);
        self.relayout();
        self.update_window_title();
    }

    fn new_tab_profile(&mut self, n: u8) {
        let Some(name) = self
            .cfg
            .profiles
            .get(n as usize - 1)
            .map(|p| p.name.clone())
        else {
            let text = format!(
                "\r\n\x1b[33mmittens: there is no profile number {n} ([[profiles]] in the config has {}).\x1b[0m\r\n",
                self.cfg.profiles.len()
            );
            self.feed_active(&text);
            self.redraw_now();
            return;
        };
        let probe = Probe::from_system(&self.cfg);
        match probe.launch(&self.cfg, Some(&name), None) {
            Ok((spec, note)) => {
                let area = self.area_for(self.session.tabs.len() + 1);
                let mut pane = self.new_pane_with(Some(&spec), area.w, area.h);
                if let Some(note) = note {
                    let text =
                        format!("\x1b[33mmittens: {}\x1b[0m\r\n", note.replace('\n', "\r\n"));
                    let cell = self.cell_px();
                    pane.terminal.feed(text.as_bytes(), &self.theme, cell);
                }
                self.session.push_tab(pane);
                self.relayout();
                self.update_window_title();
            }
            Err(e) => {
                let e = e.replace('\n', "\r\n");
                self.feed_active(&format!("\r\n\x1b[31mmittens: {e}\x1b[0m\r\n"));
                self.redraw_now();
            }
        }
    }

    fn split(&mut self, axis: Option<Axis>) {
        if self.session.unzoom() {
            self.relayout();
        }
        let cell = (self.renderer.fonts.cell_w, self.renderer.fonts.cell_h);
        let Some(plan) = self.session.plan_split(axis, self.area(), cell) else {
            return;
        };
        let pane = self.new_pane(plan.size.w, plan.size.h);
        self.session.commit_split(plan, pane);
        self.relayout();
        self.update_window_title();
    }

    fn focus(&mut self, id: PaneId) {
        let Some(Focused { old, zoomed }) = self.session.focus(id) else {
            return;
        };
        if zoomed {
            self.relayout();
        } else {
            self.layers.dirty = true;
            self.redraw_now();
        }
        if self.focused {
            self.report_focus(old, false);
            self.report_focus(id, true);
        }
        self.update_window_title();
    }

    fn switch_tab(&mut self, i: usize) {
        let Some((before, after)) = self.session.switch_tab(i) else {
            return;
        };
        if self.focused {
            self.report_focus(before, false);
            self.report_focus(after, true);
        }
        self.layers.dirty = true;
        self.update_window_title();
        self.redraw_now();
    }

    fn move_tab(&mut self, left: bool) {
        if self.session.move_tab(left) {
            self.layers.dirty = true;
            self.redraw_now();
        }
    }

    fn remove_tab(&mut self, i: usize) -> bool {
        if self.session.remove_tab(i) == Closed::Window {
            return true;
        }
        self.relayout();
        self.update_window_title();
        false
    }

    fn close_pane(&mut self, tab_index: usize, id: PaneId) -> bool {
        if self.session.close_pane(tab_index, id) == Closed::Window {
            return true;
        }
        self.relayout();
        self.update_window_title();
        false
    }

    fn request_close(&self) {
        unsafe { PostMessageW(self.hwnd, WM_CLOSE, 0, 0) };
    }

    fn kill_all(&mut self) {
        self.session.kill_all();
    }

    fn run_command(&mut self, cmd: Command) -> bool {
        match cmd {
            Command::NewTab => self.new_tab(),
            Command::ClosePane => {
                let (tab, id) = (self.session.current, self.tab().active);
                if self.close_pane(tab, id) {
                    self.request_close();
                }
            }
            Command::CloseTab => {
                if self.remove_tab(self.session.current) {
                    self.request_close();
                }
            }
            Command::SplitRight => self.split(Some(Axis::Columns)),
            Command::SplitDown => self.split(Some(Axis::Rows)),
            Command::SplitAuto => self.split(None),
            Command::Focus(dir) => {
                if let Some(id) = self.session.neighbor_pane(dir, self.area()) {
                    self.focus(id);
                }
            }
            Command::NextPane | Command::PrevPane => {
                let id = self.session.cycle_pane(cmd == Command::NextPane);
                self.focus(id);
            }
            Command::Resize(dir) => {
                if self.session.resize(self.area(), dir) {
                    self.relayout();
                }
            }
            Command::ToggleZoom => {
                self.session.toggle_zoom();
                self.relayout();
            }
            Command::NextTab => self.switch_tab(self.session.neighbor_tab(true)),
            Command::PrevTab => self.switch_tab(self.session.neighbor_tab(false)),
            Command::Tab(n) => self.switch_tab(self.session.tab_number(n)),
            Command::NewTabProfile(n) => self.new_tab_profile(n),
            Command::MoveTabLeft => self.move_tab(true),
            Command::MoveTabRight => self.move_tab(false),
            Command::Copy => {
                self.copy_selection();
            }
            Command::SelectAll => self.select_all(),
            Command::Paste => self.paste(),
            Command::FontBigger => self.zoom(self.renderer.fonts.font_size + 1.0),
            Command::FontSmaller => self.zoom(self.renderer.fonts.font_size - 1.0),
            Command::FontReset => self.zoom(self.base_font_size),
            Command::ScrollPageUp | Command::ScrollPageDown => {
                let pane = self.tab_mut().active_pane_mut();
                if pane.terminal.mode().contains(TermMode::ALT_SCREEN) {
                    return false;
                }
                pane.terminal.scroll_page(cmd == Command::ScrollPageUp);
                self.redraw_now();
            }
            Command::ToggleTabBar => {
                self.bar_override = Some(!self.bar_for(self.session.tabs.len()));
                self.relayout();
            }
            Command::ToggleTitleBar => self.toggle_title_bar(),
            Command::Menu => unsafe {
                PostMessageW(self.hwnd, WM_APP_MENU, 0, 0);
            },
        }
        true
    }

    fn paste(&mut self) {
        if let Some(text) = clipboard_text(self.hwnd) {
            let bracketed = self
                .active()
                .terminal
                .mode()
                .contains(TermMode::BRACKETED_PASTE);
            self.send_input(&keys::encode_paste(&text, bracketed));
        }
    }

    fn on_keydown(&mut self, vk: VIRTUAL_KEY) -> bool {
        let mods = current_mods();
        let alt_gr = mods.ctrl && mods.alt && key_down(VK_RMENU);
        if !alt_gr
            && let Some(combo) = combo_for(vk, mods)
            && let Some(cmd) = self.keymap.get(combo)
            && self.run_command(cmd)
        {
            return true;
        }
        if mods.alt && vk == VK_F4 {
            return false;
        }

        let key = match vk {
            VK_UP => Key::Up,
            VK_DOWN => Key::Down,
            VK_LEFT => Key::Left,
            VK_RIGHT => Key::Right,
            VK_HOME => Key::Home,
            VK_END => Key::End,
            VK_PRIOR => Key::PageUp,
            VK_NEXT => Key::PageDown,
            VK_INSERT => Key::Insert,
            VK_DELETE => Key::Delete,
            VK_TAB => Key::Tab,
            VK_SPACE => Key::Space,
            f if (VK_F1..=VK_F12).contains(&f) => Key::F((f - VK_F1 + 1) as u8),
            _ => return false,
        };
        let app_cursor = self.active().terminal.mode().contains(TermMode::APP_CURSOR);
        match keys::encode_key(key, mods, app_cursor) {
            Some(bytes) => {
                self.send_input(&bytes);
                true
            }
            None => false,
        }
    }

    fn on_char(&mut self, unit: u16, alt: bool) {
        if let Some(c) = self.joiner.push(unit) {
            self.send_input(&keys::encode_char(c, alt));
        }
    }
}

fn save_screenshot(hwnd: HWND, path: &std::path::Path) -> Result<(), String> {
    use windows_sys::Win32::Storage::Xps::{PRINT_WINDOW_FLAGS, PrintWindow};
    const PW_RENDERFULLCONTENT: PRINT_WINDOW_FLAGS = 2;
    unsafe {
        let mut rect: RECT = std::mem::zeroed();
        GetWindowRect(hwnd, &mut rect);
        let (w, h) = (rect.right - rect.left, rect.bottom - rect.top);
        if w <= 0 || h <= 0 {
            return Err("the window has no size".into());
        }
        let window_dc = GetWindowDC(hwnd);
        let dc = CreateCompatibleDC(window_dc);
        let mut info: BITMAPINFO = std::mem::zeroed();
        info.bmiHeader = BITMAPINFOHEADER {
            biSize: std::mem::size_of::<BITMAPINFOHEADER>() as u32,
            biWidth: w,
            biHeight: -h,
            biPlanes: 1,
            biBitCount: 32,
            biCompression: BI_RGB,
            ..std::mem::zeroed()
        };
        let mut bits: *mut std::ffi::c_void = null_mut();
        let bitmap = CreateDIBSection(window_dc, &info, DIB_RGB_COLORS, &mut bits, null_mut(), 0);
        if bitmap.is_null() || bits.is_null() {
            DeleteDC(dc);
            ReleaseDC(hwnd, window_dc);
            return Err("can't create a bitmap".into());
        }
        let old = SelectObject(dc, bitmap);
        let pixels = std::slice::from_raw_parts_mut(bits as *mut u8, (w * h * 4) as usize);
        SetForegroundWindow(hwnd);
        std::thread::sleep(Duration::from_millis(150));
        let screen_dc = GetDC(null_mut());
        BitBlt(
            dc,
            0,
            0,
            w,
            h,
            screen_dc,
            rect.left,
            rect.top,
            SRCCOPY | CAPTUREBLT,
        );
        ReleaseDC(null_mut(), screen_dc);
        let blank = |p: &[u8]| p.as_chunks::<4>().0.iter().all(|px| px[..3] == [0, 0, 0]);
        if blank(pixels) {
            PrintWindow(hwnd, dc, PW_RENDERFULLCONTENT);
        }
        for px in pixels.as_chunks_mut::<4>().0 {
            px[3] = 255;
        }
        let mut file = Vec::with_capacity(54 + pixels.len());
        file.extend_from_slice(b"BM");
        file.extend_from_slice(&(54 + pixels.len() as u32).to_le_bytes());
        file.extend_from_slice(&[0; 4]);
        file.extend_from_slice(&54u32.to_le_bytes());
        file.extend_from_slice(&40u32.to_le_bytes());
        file.extend_from_slice(&w.to_le_bytes());
        file.extend_from_slice(&(-h).to_le_bytes());
        file.extend_from_slice(&1u16.to_le_bytes());
        file.extend_from_slice(&32u16.to_le_bytes());
        file.extend_from_slice(&[0; 24]);
        file.extend_from_slice(pixels);
        SelectObject(dc, old);
        DeleteObject(bitmap);
        DeleteDC(dc);
        ReleaseDC(hwnd, window_dc);
        std::fs::write(path, file).map_err(|e| format!("{}: {e}", path.display()))
    }
}

fn mouse_pos(lp: LPARAM) -> (i32, i32) {
    (
        (lp & 0xffff) as i16 as i32,
        ((lp >> 16) & 0xffff) as i16 as i32,
    )
}

unsafe extern "system" fn wndproc(hwnd: HWND, msg: u32, wp: WPARAM, lp: LPARAM) -> LRESULT {
    unsafe {
        match msg {
            WM_PAINT => {
                if with_app(|a| a.paint()).is_some() {
                    return 0;
                }
            }
            WM_ERASEBKGND => return 1,
            WM_SIZE => {
                if wp != SIZE_MINIMIZED as usize {
                    with_app(|a| a.on_resize());
                }
                return 0;
            }
            WM_APP_PTY => {
                match with_app(|a| a.on_pty_output()) {
                    Some(true) => {
                        UpdateWindow(hwnd);
                    }
                    Some(false) => {}
                    None => {
                        PostMessageW(hwnd, WM_APP_PTY, 0, 0);
                    }
                }
                return 0;
            }
            WM_TIMER if wp == TIMER_REPAINT => {
                KillTimer(hwnd, TIMER_REPAINT);
                if with_app(|a| a.redraw_now()).is_none() {
                    InvalidateRect(hwnd, null(), 0);
                }
                return 0;
            }
            WM_TIMER if wp == TIMER_SYNC => {
                with_app(|a| a.on_sync_timer());
                return 0;
            }
            WM_TIMER if wp == TIMER_GPU_DEADLINE => {
                KillTimer(hwnd, TIMER_GPU_DEADLINE);
                with_app(|a| a.give_up_on_gpu());
                return 0;
            }
            WM_TIMER if wp == TIMER_EXIT => {
                if with_app(|a| a.gpu_thread.is_some()) == Some(true) {
                    return 0;
                }
                KillTimer(hwnd, TIMER_EXIT);
                with_app(|a| a.redraw_now());
                UpdateWindow(hwnd);
                let path = with_app(|a| a.screenshot.take()).flatten();
                if let Some(path) = path
                    && let Err(e) = save_screenshot(hwnd, &path)
                {
                    eprintln!("mittens: can't save the screenshot: {e}");
                }
                DestroyWindow(hwnd);
                return 0;
            }
            WM_TIMER if wp == TIMER_SELECT => {
                with_app(|a| a.on_select_tick());
                return 0;
            }
            WM_TIMER if wp == TIMER_RELOAD => {
                with_app(|a| a.reload_check());
                return 0;
            }
            WM_TIMER if wp == TIMER_TITLE => {
                with_app(|a| a.on_title_timer());
                return 0;
            }
            WM_TIMER if wp == TIMER_TRAIL => {
                with_app(|a| a.redraw_now());
                return 0;
            }
            WM_TIMER if wp == TIMER_FRAME => {
                KillTimer(hwnd, TIMER_FRAME);
                with_app(|a| {
                    a.frame_timer = false;
                    a.redraw_now();
                });
                return 0;
            }
            WM_CHAR | WM_SYSCHAR => {
                with_app(|a| a.on_char(wp as u16, msg == WM_SYSCHAR));
                return 0;
            }
            WM_MOUSEWHEEL => {
                let mut pt = POINT {
                    x: (lp & 0xffff) as i16 as i32,
                    y: ((lp >> 16) & 0xffff) as i16 as i32,
                };
                ScreenToClient(hwnd, &mut pt);
                let delta = ((wp >> 16) & 0xffff) as u16 as i16;
                with_app(|a| a.on_wheel(delta, pt.x, pt.y));
                return 0;
            }
            WM_LBUTTONDOWN | WM_RBUTTONDOWN | WM_MBUTTONDOWN => {
                let (x, y) = mouse_pos(lp);
                let button = match msg {
                    WM_LBUTTONDOWN => mouse::Button::Left,
                    WM_RBUTTONDOWN => mouse::Button::Right,
                    _ => mouse::Button::Middle,
                };
                match with_app(|a| a.on_button_down(button, x, y)) {
                    Some(Down::Capture) => {
                        SetCapture(hwnd);
                    }
                    Some(Down::CloseWindow) => {
                        PostMessageW(hwnd, WM_CLOSE, 0, 0);
                    }
                    Some(Down::Menu) => {
                        let mut pt = POINT { x, y };
                        ClientToScreen(hwnd, &mut pt);
                        titlebar::pop_up(hwnd, pt.x, pt.y);
                    }
                    _ => {}
                }
                return 0;
            }
            WM_NCCALCSIZE if titlebar::frameless() => {
                return titlebar::calc_size(hwnd, wp, lp);
            }
            WM_NCHITTEST if titlebar::frameless() => {
                let (x, y) = (lp as i16 as i32, (lp >> 16) as i16 as i32);
                if let Some(hit) = with_app(|a| a.nc_hit(x, y)) {
                    return hit;
                }
            }
            WM_NCMOUSEMOVE if titlebar::frameless() => {
                let (x, y) = (lp as i16 as i32, (lp >> 16) as i16 as i32);
                with_app(|a| a.on_nc_move(x, y));
            }
            WM_NCRBUTTONDOWN if titlebar::frameless() && wp == HTCAPTION as usize => {
                return 0;
            }
            WM_NCRBUTTONUP if titlebar::frameless() && wp == HTCAPTION as usize => {
                let (x, y) = (lp as i16 as i32, (lp >> 16) as i16 as i32);
                titlebar::pop_up(hwnd, x, y);
                return 0;
            }
            WM_APP_FRAME => {
                titlebar::refresh_frame(hwnd);
                return 0;
            }
            WM_LBUTTONUP | WM_RBUTTONUP | WM_MBUTTONUP => {
                let (x, y) = mouse_pos(lp);
                let button = match msg {
                    WM_LBUTTONUP => mouse::Button::Left,
                    WM_RBUTTONUP => mouse::Button::Right,
                    _ => mouse::Button::Middle,
                };
                let holding = with_app(|a| {
                    a.on_button_up(button, x, y);
                    a.pointer.holding() || a.drag.is_some()
                })
                .unwrap_or(false);
                if !holding && GetCapture() == hwnd {
                    ReleaseCapture();
                }
                return 0;
            }
            WM_CAPTURECHANGED => {
                with_app(|a| a.on_capture_lost());
                return 0;
            }
            WM_MOUSEMOVE => {
                let (x, y) = mouse_pos(lp);
                with_app(|a| a.on_mouse_move(x, y));
                return 0;
            }
            WM_SETCURSOR if (lp & 0xffff) as u32 == HTCLIENT => {
                let mut pt = POINT { x: 0, y: 0 };
                GetCursorPos(&mut pt);
                ScreenToClient(hwnd, &mut pt);
                let cursor = with_app(|a| a.cursor_at(pt.x, pt.y)).unwrap_or(IDC_IBEAM);
                SetCursor(LoadCursorW(null_mut(), cursor));
                return 1;
            }
            WM_SETFOCUS | WM_KILLFOCUS => {
                with_app(|a| {
                    a.focused = msg == WM_SETFOCUS;
                    let id = a.tab().active;
                    a.report_focus(id, a.focused);
                    a.redraw_now();
                });
                return 0;
            }
            WM_DPICHANGED => {
                let dpi = (wp & 0xffff) as u32;
                with_app(|a| a.renderer.fonts.set_dpi(dpi));
                let r = *(lp as *const RECT);
                SetWindowPos(
                    hwnd,
                    null_mut(),
                    r.left,
                    r.top,
                    r.right - r.left,
                    r.bottom - r.top,
                    SWP_NOZORDER | SWP_NOACTIVATE,
                );
                return 0;
            }
            // A lone Alt press would otherwise open the (invisible) window menu.
            WM_SYSCOMMAND if (wp & 0xfff0) as u32 == SC_KEYMENU && lp == 0 => return 0,
            WM_SYSCOMMAND if (wp & 0xfff0) as u32 == titlebar::IDM_MENU => {
                titlebar::pop_up_at_pointer(hwnd);
                return 0;
            }
            WM_SYSCOMMAND if (wp & 0xfff0) as u32 == titlebar::IDM_TITLE_BAR => {
                with_app(|a| a.toggle_title_bar());
                return 0;
            }
            WM_APP_MENU => {
                titlebar::pop_up_at_pointer(hwnd);
                return 0;
            }
            WM_APP_GPU => {
                if with_app(|a| a.on_gpu_ready()).is_none() {
                    PostMessageW(hwnd, WM_APP_GPU, 0, 0);
                } else {
                    UpdateWindow(hwnd);
                }
                return 0;
            }
            WM_APP_EXIT => {
                match with_app(|a| a.on_exit(wp as PaneId, lp as u32)) {
                    Some(true) => {
                        DestroyWindow(hwnd);
                    }
                    Some(false) => {}
                    None => {
                        PostMessageW(hwnd, WM_APP_EXIT, wp, lp);
                    }
                }
                return 0;
            }
            WM_CLOSE => {
                with_app(|a| a.kill_all());
                DestroyWindow(hwnd);
                return 0;
            }
            WM_DESTROY => {
                PostQuitMessage(0);
                return 0;
            }
            _ => {}
        }
        DefWindowProcW(hwnd, msg, wp, lp)
    }
}

fn report(text: &str) {
    if unsafe { AttachConsole(ATTACH_PARENT_PROCESS) } != 0 || cfg!(debug_assertions) {
        println!("\n{text}");
    } else {
        let body = wide(text);
        let caption = wide("mittens");
        unsafe { MessageBoxW(null_mut(), body.as_ptr(), caption.as_ptr(), MB_OK) };
    }
}

fn under_wine() -> bool {
    unsafe {
        let ntdll = GetModuleHandleW(wide("ntdll.dll").as_ptr());
        !ntdll.is_null() && GetProcAddress(ntdll, c"wine_get_version".as_ptr().cast()).is_some()
    }
}

fn conpty_label() -> String {
    match portable_pty::win::sideloaded_conpty() {
        Some(dll) => {
            let version = std::fs::read_to_string(dll.with_file_name("VERSION.txt"))
                .map(|v| v.trim().to_string())
                .unwrap_or_default();
            if version.is_empty() {
                "ConPTY: newer one (sideloaded)".into()
            } else {
                format!("ConPTY {version}")
            }
        }
        None => "ConPTY: built into Windows (slower, see README)".into(),
    }
}

fn list_shells(cfg: &Config) -> String {
    let probe = Probe::from_system(cfg);
    let shells = probe.detect();
    if shells.is_empty() {
        return "No shells found.".into();
    }
    let mut out =
        String::from("Shells found on this PC (first one is used for shell = \"auto\"):\n");
    for s in shells {
        out += &format!("  {:<11} {:<20} {}\n", s.id, s.label, s.program.display());
    }
    out
}

fn init_config(args: &Args) -> (bool, String) {
    let Some(path) = args.config.clone().or_else(config::default_path) else {
        return (
            false,
            "mittens: can't tell where the config file goes".into(),
        );
    };
    match config::init(&path, args.shell.as_deref()) {
        Ok(true) => (true, format!("created {}", path.display())),
        Ok(false) => (true, format!("kept {} as it is", path.display())),
        Err(e) => (false, format!("mittens: {e}")),
    }
}

pub fn run() {
    let start = Instant::now();
    let args: Args = match cli::parse(std::env::args().skip(1)) {
        Ok(a) => a,
        Err(e) => return report(&e),
    };
    if args.help {
        return report(cli::HELP);
    }
    if args.version {
        return report(concat!("mittens ", env!("CARGO_PKG_VERSION")));
    }

    if args.init_config {
        let (done, text) = init_config(&args);
        if unsafe { AttachConsole(ATTACH_PARENT_PROCESS) } != 0 || cfg!(debug_assertions) {
            println!("{text}");
        }
        std::process::exit(if done { 0 } else { 1 });
    }

    let upgraded = args
        .config
        .clone()
        .or_else(config::default_path)
        .and_then(|path| config::upgrade::old_cursor_default(&path));
    let (cfg, cfg_err) = config::load(args.config.as_deref());
    if args.list_shells {
        return report(&list_shells(&cfg));
    }

    let renderer_choice = args.renderer.unwrap_or(cfg.render.renderer);
    let mut session = Session::new();
    let first_id = session.alloc_id();

    unsafe { SetProcessDpiAwarenessContext(DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2) };
    let theme = Theme::from_config(&cfg.colors);
    let mut fonts = Fonts::new(
        &cfg.font.family,
        cfg.font.size,
        cfg.window.padding,
        unsafe { GetDpiForSystem() },
        (cfg.typography.line_height, cfg.typography.letter_spacing),
    );
    fonts.set_fallbacks(&cfg.font.fallback);
    fonts.set_beam(cfg.cursor.thickness);
    let (cols, rows) = (
        cfg.window.columns.max(2) as usize,
        cfg.window.rows.max(1) as usize,
    );

    let mut notes = String::new();
    if let Some(note) = &upgraded {
        notes += &format!("\x1b[33mmittens: {note}\x1b[0m\r\n\r\n");
    }
    if let Some(e) = &cfg_err {
        notes +=
            &format!("\x1b[33mmittens: config problem, using defaults:\r\n  {e}\x1b[0m\r\n\r\n");
    }

    let shared = Arc::new(Shared {
        start,
        hwnd: AtomicIsize::new(0),
        pending: AtomicBool::new(false),
        first_output_us: AtomicU64::new(0),
        key_us: AtomicU64::new(0),
        reply_us: AtomicU64::new(0),
        gpu_done_us: AtomicU64::new(0),
        log: if args.log { Log::create() } else { None },
    });
    if let Some(log) = &shared.log {
        notes += &format!(
            "\x1b[2mmittens: logging to {}\x1b[0m\r\n",
            log.path.display()
        );
    }
    let (tx, rx) = mpsc::channel::<(PaneId, Vec<u8>)>();
    let probe = Probe::from_system(&cfg);
    let mut title = String::from("mittens");
    let mut conpty = String::new();
    let replay = match &args.replay {
        Some(path) => match std::fs::read(path) {
            Ok(bytes) => Some(bytes),
            Err(e) => return report(&format!("mittens: can't read {}: {e}", path.display())),
        },
        None => None,
    };
    let mut spec = None;
    let mut label = String::from("replay");
    let pty = if replay.is_some() {
        title = String::from("mittens · replay");
        None
    } else {
        let resolved = probe
            .launch(&cfg, args.profile.as_deref(), args.shell.as_deref())
            .map(|(found, note)| {
                if let Some(note) = note {
                    notes += &format!(
                        "\x1b[33mmittens: {}\x1b[0m\r\n\r\n",
                        note.replace('\n', "\r\n")
                    );
                }
                found
            });
        match resolved {
            Ok(found) => {
                title = format!("mittens · {}", found.label);
                label = found.label.clone();
                let spawned = spawn_shell(
                    &found,
                    first_id,
                    (cols as u16, rows as u16),
                    tx.clone(),
                    &shared,
                );
                spec = Some(found);
                match spawned {
                    Ok(p) => {
                        conpty = conpty_label();
                        Some(p)
                    }
                    Err(e) => {
                        notes += &format!("\x1b[31mmittens: {e}\x1b[0m\r\n");
                        None
                    }
                }
            }
            Err(e) => {
                notes += &format!("\x1b[31mmittens: {e}\x1b[0m\r\n\r\n");
                notes += &list_shells(&cfg).replace('\n', "\r\n");
                notes += "\r\nSet `shell` in your config or start with --shell <name>.\r\n";
                None
            }
        }
    };

    let frameless = cfg.window.title_bar == config::TitleBarMode::Hover;
    titlebar::set_frameless(frameless);
    let hwnd = unsafe {
        let hinst = GetModuleHandleW(null());
        let class = wide("mittens-terminal");
        let wc = WNDCLASSEXW {
            cbSize: std::mem::size_of::<WNDCLASSEXW>() as u32,
            style: 0,
            lpfnWndProc: Some(wndproc),
            cbClsExtra: 0,
            cbWndExtra: 0,
            hInstance: hinst,
            hIcon: null_mut(),
            hCursor: LoadCursorW(null_mut(), IDC_IBEAM),
            hbrBackground: null_mut(),
            lpszMenuName: null(),
            lpszClassName: class.as_ptr(),
            hIconSm: null_mut(),
        };
        RegisterClassExW(&wc);
        let wtitle = wide(&title);
        let hwnd = CreateWindowExW(
            0,
            class.as_ptr(),
            wtitle.as_ptr(),
            WS_OVERLAPPEDWINDOW,
            CW_USEDEFAULT,
            CW_USEDEFAULT,
            800,
            600,
            null_mut(),
            null_mut(),
            hinst,
            null(),
        );
        if hwnd.is_null() {
            return report("mittens: could not create the window");
        }

        titlebar::add_system_menu(hwnd);

        fonts.set_dpi(GetDpiForWindow(hwnd));
        let (cw, ch) = fonts.pixels_for(cols, rows);
        let mut r = RECT {
            left: 0,
            top: 0,
            right: cw,
            bottom: ch,
        };
        if !frameless {
            AdjustWindowRectExForDpi(&mut r, WS_OVERLAPPEDWINDOW, 0, 0, fonts.dpi);
        }
        SetWindowPos(
            hwnd,
            null_mut(),
            0,
            0,
            r.right - r.left,
            r.bottom - r.top,
            SWP_NOMOVE | SWP_NOZORDER,
        );

        if cfg.window.dark_title_bar {
            let on: i32 = 1;
            DwmSetWindowAttribute(
                hwnd,
                DWMWA_USE_IMMERSIVE_DARK_MODE as u32,
                &on as *const i32 as _,
                4,
            );
        }
        hwnd
    };

    let renderer = Renderer::new(fonts, hwnd);
    let mut keymap = Keymap::defaults();
    for problem in keymap.apply(&cfg.shortcuts.keys) {
        notes += &format!("\x1b[33mmittens: {problem}\x1b[0m\r\n");
    }
    let mut terminal = Terminal::new(&cfg, GridSize { cols, rows });
    let cell = (renderer.fonts.cell_w as u16, renderer.fonts.cell_h as u16);
    if !notes.is_empty() {
        terminal.feed(notes.as_bytes(), &theme, cell);
    }
    if let Some(bytes) = &replay {
        terminal.feed(bytes, &theme, cell);
    }
    session.push_tab(Pane {
        id: first_id,
        terminal,
        pty,
        title: None,
        label,
        started: start,
    });
    let app = App {
        hwnd,
        theme,
        cfg: cfg.clone(),
        keymap,
        session,
        rx,
        tx,
        spec,
        replay,
        layers: Layers {
            fills: Vec::new(),
            top: Vec::new(),
            bar: None,
            title: None,
            spans: Vec::new(),
            dirty: true,
        },
        cells: (cols as i32, rows as i32),
        bar_override: None,
        drag: None,
        renderer,
        trail: TrailConfig::from_config(&cfg).map(CursorTrail::new),
        trail_key: (0, 0, 0, 0, 0),
        trail_timer: false,
        last_bell: None,
        screenshot: args.screenshot.clone(),
        shared: shared.clone(),
        focused: true,
        joiner: Utf16Joiner::default(),
        wheel_rest: 0,
        pointer: Pointer::default(),
        title: TitleBar::new(&cfg),
        cli_config: args.config.clone(),
        config_path: args.config.clone().or_else(config::default_path),
        reload: Reload::new(args.config.clone().or_else(config::default_path).as_deref()),
        cli_shell: args.shell.clone(),
        cli_profile: args.profile.clone(),
        base_font_size: cfg.font.size,
        bench: args.bench,
        first_frame_ms: None,
        last_paint: Instant::now(),
        urgent: true,
        typed_at: None,
        frame_timer: false,
        renderer_choice,
        gpu_thread: None,
        shown_ms: None,
        conpty,
        reply_parsed: false,
        typing: Default::default(),
    };
    APP.with(|cell| *cell.borrow_mut() = Some(app));
    with_app(|a| a.on_resize());
    for name in &args.commands {
        if let Some(Some(cmd)) = parse_command(name) {
            with_app(|a| a.run_command(cmd));
        }
    }

    if let Some(ms) = args.exit_after.or(args.screenshot.as_ref().map(|_| 4000)) {
        unsafe { SetTimer(hwnd, TIMER_EXIT, ms.clamp(1, u32::MAX as u64) as u32, None) };
    }

    shared.hwnd.store(hwnd as isize, SeqCst);
    shared.pending.store(true, SeqCst);
    shared.post(WM_APP_PTY, 0);

    // 4. Set up Direct3D on a helper thread. The thread starts only now that
    //    the window exists: loading the graphics driver while a window is
    //    being created can deadlock in the DLL loader on some setups.
    let mut quit = false;
    if renderer_choice != RendererChoice::Gdi {
        let done = shared.clone();
        let target = hwnd as isize;
        let thread = std::thread::spawn(move || {
            let device = Device::create(target);
            done.gpu_done_us.store(done.now_us(), SeqCst);
            done.post(WM_APP_GPU, 0);
            device
        });
        with_app(|a| a.gpu_thread = Some(thread));
    }

    if renderer_choice == RendererChoice::Gpu {
        quit = wait_for_gpu(FORCED_GPU_WAIT);
        with_app(|a| a.give_up_on_gpu());
    } else if renderer_choice == RendererChoice::Auto && under_wine() {
        quit = wait_for_gpu(GPU_WAIT);
        with_app(|a| a.give_up_on_gpu());
    } else if renderer_choice == RendererChoice::Auto {
        unsafe { SetTimer(hwnd, TIMER_GPU_DEADLINE, GPU_WAIT.as_millis() as u32, None) };
    }

    unsafe {
        if !quit {
            ShowWindow(hwnd, SW_SHOW);
            UpdateWindow(hwnd);
            // Some setups (seen under Wine) drop the very first frame of a window
            // that was just shown; one more costs about a millisecond.
            SetTimer(hwnd, TIMER_REPAINT, 50, None);
            SetTimer(hwnd, TIMER_RELOAD, RELOAD_TICK, None);
            with_app(|a| {
                if a.bench {
                    a.shown_ms = Some(a.shared.start.elapsed().as_secs_f64() * 1000.0);
                    a.bench_title();
                }
            });
        }

        let mut msg: MSG = std::mem::zeroed();
        while !quit && GetMessageW(&mut msg, null_mut(), 0, 0) > 0 {
            if (msg.message == WM_KEYDOWN || msg.message == WM_SYSKEYDOWN)
                && with_app(|a| a.on_keydown(msg.wParam as VIRTUAL_KEY)) == Some(true)
            {
                continue;
            }
            TranslateMessage(&msg);
            DispatchMessageW(&msg);
        }
    }

    APP.with(|cell| {
        if let Some(mut app) = cell.borrow_mut().take() {
            app.kill_all();
        }
    });
}
