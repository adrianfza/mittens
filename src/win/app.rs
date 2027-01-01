//! The window and its message loop.

mod find;
mod hints;
mod icon;
mod ime;
mod input;
mod opacity;
mod output;
mod pacer;
mod paint;
mod place;
mod pointer;
mod proc;
mod quake;
mod reload;
mod saved;
mod settings;
mod startup;
mod titlebar;
pub use startup::run;
mod system;
mod tabs;

use self::find::SearchState;
use self::hints::HintState;
use self::input::current_mods;
use self::pacer::Pacer;
use self::place::reported_folder;
use self::pointer::{Down, Pointer};
use self::proc::wndproc;
use self::quake::Quake;
use self::reload::{RELOAD_TICK, Reload};
use self::system::{
    client_size, clipboard_text, mouse_pos, save_screenshot, set_clipboard_text, set_title,
};
use self::tabs::spawn_shell;
use self::titlebar::TitleBar;
use super::fonts::Fonts;
use super::gpu::Device;
use super::pty::Pty;
use super::render::{PaneView, Renderer, Scene, TrailShape};
use super::tabs::{Pane, Place, Session, Tab, find_pane};
use crate::chrome::{self, Fill, Metrics, SearchColors, Span, TabColors};
use crate::cli::{self, Args};
use crate::config::{self, Config, RendererChoice, TabBarMode};
use crate::keymap::{Combo, Command, KeyId, Keymap, parse_command};
use crate::keys::{self, Key, Mods, Utf16Joiner};
use crate::kitty_keys::{self, Code, Enhancements, Event, Kind};
use crate::layout::{Axis, PaneId, Rect};
use crate::mouse;
use crate::padding;
use crate::scroll::Wheel;
use crate::search::{self, Search};
use crate::select;
use crate::session::{Closed, Focused};
use crate::shell::{Probe, ShellSpec};
use crate::term::{Action, GridSize, Terminal};
use crate::theme::{ProfileThemes, Theme, mix};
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
    GetDpiForWindow, GetSystemMetricsForDpi, SetProcessDpiAwarenessContext,
};
use windows_sys::Win32::UI::Input::Ime::*;
use windows_sys::Win32::UI::Input::KeyboardAndMouse::*;
use windows_sys::Win32::UI::WindowsAndMessaging::*;

const WM_APP_PTY: u32 = WM_APP + 1;
const WM_APP_EXIT: u32 = WM_APP + 2;
const WM_APP_GPU: u32 = WM_APP + 3;
const WM_APP_FRAME: u32 = WM_APP + 4;
const WM_APP_MENU: u32 = WM_APP + 5;
const WM_APP_PACE: u32 = WM_APP + 6;
const WM_APP_SETTINGS: u32 = WM_APP + 7;
const WM_APP_NORMAL: u32 = WM_APP + 8;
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
const TIMER_PLACE: usize = 10;
const TIMER_NOTICE: usize = 11;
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
    title_fills: Vec<Fill>,
    title_top: Vec<Fill>,
    bar: Option<Terminal>,
    title: Option<Terminal>,
    search: Option<Terminal>,
    notice: Option<Terminal>,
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
    title_shift: i32,
    title_bottom: i32,
    window: (i32, i32),
}

struct App {
    hwnd: HWND,
    theme: Theme,
    profile_themes: ProfileThemes,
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
    place_armed: bool,
    screenshot: Option<std::path::PathBuf>,
    shared: Arc<Shared>,
    focused: bool,
    joiner: Utf16Joiner,
    kitty_down: [bool; 512],
    wheel: Wheel,
    pointer: Pointer,
    title: TitleBar,
    cli_config: Option<std::path::PathBuf>,
    config_path: Option<std::path::PathBuf>,
    reload: Reload,
    cli_shell: Option<String>,
    cli_profile: Option<String>,
    cli_directory: Option<std::path::PathBuf>,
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
    search: Option<SearchState>,
    hints: Option<HintState>,
    notice: Option<String>,
    quake: Option<Quake>,
    layered: bool,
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
        let shift = self.title_shift();
        let drawn = self.title_drawn();
        Geom {
            pad: f.pad,
            cell_w: f.cell_w,
            cell_h: f.cell_h,
            area: self.area(),
            bar: self.bar_for(self.session.tabs.len()),
            title: drawn.then(|| self.bar_cells().1),
            title_top: self.bar_top(),
            title_shift: shift,
            title_bottom: if drawn { self.bar_px() + shift } else { 0 },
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
}
