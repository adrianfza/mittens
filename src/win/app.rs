//! The window and its message loop.
//!
//! Startup order is tuned for speed: the shell is launched *before* the
//! window is created, so both start up at the same time.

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

/// Shell output is waiting in the channel.
const WM_APP_PTY: u32 = WM_APP + 1;
/// A shell exited; `wparam` is its pane, `lparam` its exit code.
const WM_APP_EXIT: u32 = WM_APP + 2;
/// The GPU helper thread finished (successfully or not).
const WM_APP_GPU: u32 = WM_APP + 3;
/// The title bar mode changed: compute the window frame again.
const WM_APP_FRAME: u32 = WM_APP + 4;
/// Show the mittens menu (the `menu` command; posted, because the menu runs
/// its own message loop and the app is borrowed while a command runs).
const WM_APP_MENU: u32 = WM_APP + 5;
const TIMER_SYNC: usize = 1;
/// One extra repaint shortly after the window first appears.
const TIMER_REPAINT: usize = 2;
/// A frame that was held back (see `App::paint`) is due.
const TIMER_FRAME: usize = 3;
/// The GPU took too long: give up on it and draw with GDI.
const TIMER_GPU_DEADLINE: usize = 4;
/// `--exit-after`: time to close the window.
const TIMER_EXIT: usize = 5;
/// The cursor trail is moving: draw the next step.
const TIMER_TRAIL: usize = 6;
/// How often (ms) the trail is redrawn. Windows rounds this up to its timer
/// tick, so in practice it is one frame per tick, about 60 a second.
const TRAIL_TICK: u32 = 8;
/// While a selection is dragged past the edge of a pane the view scrolls on this.
const TIMER_SELECT: usize = 7;
/// The title bar is waiting to show or hide: look where the pointer is.
const TIMER_TITLE: usize = 8;
const TIMER_RELOAD: usize = 9;
/// Max bytes parsed per message, so a flood (`cat huge.log`) can't freeze the window.
const BATCH_BYTES: usize = 2 * 1024 * 1024;
/// Output that isn't answering a keypress is drawn at most once per FRAME.
const FRAME: Duration = Duration::from_millis(16);
/// Output this soon after a keypress counts as the answer to it, and is drawn
/// at once (even when it comes in several pieces).
const INPUT_WINDOW: Duration = Duration::from_millis(50);
/// How long the window waits for the GPU before drawing with GDI instead.
const GPU_WAIT: Duration = Duration::from_millis(500);
/// The same with `renderer = "gpu"`.
const FORCED_GPU_WAIT: Duration = Duration::from_millis(2000);
/// `--bench`: how many keypresses the typing delay is averaged over.
const TYPING_SAMPLES: usize = 32;

fn wide(s: &str) -> Vec<u16> {
    s.encode_utf16().chain(std::iter::once(0)).collect()
}

/// State shared with the reader thread.
struct Shared {
    start: Instant,
    hwnd: AtomicIsize,
    /// A WM_APP_PTY message is already queued.
    pending: AtomicBool,
    first_output_us: AtomicU64,
    /// `--bench`: when a keypress was sent to the shell (0 = none pending)...
    key_us: AtomicU64,
    /// ...and when the shell's first output after it arrived (0 = not yet).
    reply_us: AtomicU64,
    /// When the GPU helper thread finished (0 = not yet).
    gpu_done_us: AtomicU64,
    log: Option<Log>,
}

/// `--log`: every byte to and from the shell, escaped, with timestamps.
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
    /// Microseconds since mittens started (never 0, which means "not set").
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

/// The hidden terminals that draw the lines between panes and the tab bar.
struct Layers {
    fills: Vec<Fill>,
    bar: Option<Terminal>,
    /// The title bar, drawn over the first row while it is shown.
    title: Option<Terminal>,
    /// Where each tab is in the bar, for clicks.
    spans: Vec<Span>,
    /// Needs rebuilding before the next frame.
    dirty: bool,
}

/// Where things are, in pixels and cells.
struct Geom {
    pad: i32,
    cell_w: i32,
    cell_h: i32,
    /// Where the panes go: everything below the tab bar.
    area: Rect,
    bar: bool,
    /// Left side of the title bar when it is shown (see `App::bar_cells`).
    title: Option<i32>,
    /// Top of the title bar's terminal (`App::bar_top`).
    title_top: i32,
}

struct App {
    hwnd: HWND,
    theme: Theme,
    cfg: Config,
    keymap: Keymap,
    /// The tabs and their panes: the backend (`crate::session`).
    session: Session,
    /// Shell output from every pane, tagged with the pane.
    rx: Receiver<(PaneId, Vec<u8>)>,
    tx: Sender<(PaneId, Vec<u8>)>,
    /// What new panes run (`None` with --replay).
    spec: Option<ShellSpec>,
    /// --replay: every new pane shows this.
    replay: Option<Vec<u8>>,
    layers: Layers,
    /// The whole window, in cells.
    cells: (i32, i32),
    /// Set by `toggle_tab_bar`.
    bar_override: Option<bool>,
    /// Dragging the divider of the split at this path.
    drag: Option<Vec<bool>>,
    renderer: Renderer,
    /// The cursor trail (`None` when switched off in the config).
    trail: Option<CursorTrail>,
    /// What the trail was last drawn for; when it changes (other tab,
    /// resize, new font size) the cursor jumps without a trail.
    trail_key: (usize, i32, i32, i32, i32),
    trail_timer: bool,
    /// When the bell last rang (it is rate limited).
    last_bell: Option<Instant>,
    /// `--screenshot`: where to save the picture when closing.
    screenshot: Option<std::path::PathBuf>,
    shared: Arc<Shared>,
    focused: bool,
    joiner: Utf16Joiner,
    wheel_rest: i32,
    /// Mouse buttons, selection and reports to programs.
    pointer: Pointer,
    /// The hidden title bar (`title_bar = "hover"`).
    title: TitleBar,
    /// The config file given with `--config`, if any.
    cli_config: Option<std::path::PathBuf>,
    /// The config file in use (`--config` or the default one).
    config_path: Option<std::path::PathBuf>,
    /// Live reload of the config file.
    reload: Reload,
    /// `--shell` and `--profile`: they keep winning when the config changes.
    cli_shell: Option<String>,
    cli_profile: Option<String>,
    base_font_size: f32,
    bench: bool,
    /// `--bench`: when the first frame with shell output was drawn, in ms.
    first_frame_ms: Option<f64>,
    last_paint: Instant,
    /// Draw the next frame at once, without pacing (resize, scroll, focus).
    urgent: bool,
    /// When the user last typed (or pasted, or scrolled a full-screen app).
    typed_at: Option<Instant>,
    /// A held-back frame is waiting for TIMER_FRAME.
    frame_timer: bool,
    renderer_choice: RendererChoice,
    gpu_thread: Option<JoinHandle<Result<Device, String>>>,
    /// `--bench`: when the window appeared, in ms.
    shown_ms: Option<f64>,
    /// `--bench`: which ConPTY runs the shell.
    conpty: String,
    /// `--bench`: the shell's reply to the pending keypress has been parsed.
    reply_parsed: bool,
    /// `--bench`: recent keypresses as (shell's reply, on screen) in ms.
    typing: std::collections::VecDeque<(f64, f64)>,
}

thread_local! {
    static APP: RefCell<Option<App>> = const { RefCell::new(None) };
}

/// Run `f` on the app. Returns `None` if the app doesn't exist yet or is
/// already busy (Windows sometimes calls back into the window procedure
/// while we're handling a message; those nested calls get default handling).
fn with_app<R>(f: impl FnOnce(&mut App) -> R) -> Option<R> {
    APP.with(|cell| {
        let mut slot = cell.try_borrow_mut().ok()?;
        slot.as_mut().map(f)
    })
}

/// Handle messages until the GPU helper thread has reported back (the app's
/// `gpu_thread` is gone) or `limit` has passed. Returns true if the app quit
/// meanwhile (the shell exited right away).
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

/// Put `text` on the clipboard (with Windows line endings, which is what
/// other programs expect). Returns whether it worked.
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
        // On success the clipboard owns the memory.
        let ok = !SetClipboardData(CF_UNICODETEXT as u32, mem).is_null();
        if !ok {
            GlobalFree(mem);
        }
        CloseClipboard();
        ok
    }
}

/// A key as the keymap names it. `None` for keys the keymap doesn't know.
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

/// Start `spec` in a new pty for pane `id`. Its output goes to `tx`.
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
            // --bench: the first output after a keypress is its answer.
            // Set after queueing, see `on_pty_output`.
            if out_shared.key_us.load(SeqCst) != 0 {
                let _ = out_shared.reply_us.compare_exchange(0, us, SeqCst, SeqCst);
            }
            if queued && !out_shared.pending.swap(true, SeqCst) {
                out_shared.post(WM_APP_PTY, 0);
            }
        },
        move |code| {
            // The window might not exist yet if the shell died instantly.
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

/// Where the cursor of a pane is, in window pixels (what the trail follows).
fn cursor_rect(view: &PaneView, fonts: &Fonts) -> Option<PxRect> {
    let content = view.term.renderable_content();
    let cursor = content.cursor;
    if cursor.shape == CursorShape::Hidden {
        return None;
    }
    let row = cursor.point.line.0 + content.display_offset as i32;
    if row < 0 || row >= view.term.grid().screen_lines() as i32 {
        return None; // scrolled out of view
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

/// What to draw for the current tab.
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
    let mut panes = Vec::new();
    for (id, r) in &visible {
        let Some(p) = tab.pane(*id) else { continue };
        let active = *id == tab.active;
        panes.push(PaneView {
            term: &p.terminal.term,
            origin: at(r.x, r.y),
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
            focused: false,
            dim: 0.0,
            trail: false,
        });
    }
    // A lone pane may change the window's background (OSC 11); with several
    // panes, or lines and a tab bar around it, the window keeps the theme's.
    let bg = if several || chrome {
        theme.bg
    } else {
        theme.background(tab.active_pane().terminal.term.colors())
    };
    Scene {
        bg,
        panes,
        fills: &layers.fills,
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

    // ---- geometry

    /// Is the tab bar shown when there are `tabs` tabs?
    fn bar_for(&self, tabs: usize) -> bool {
        match (self.bar_override, self.cfg.window.tab_bar) {
            (Some(shown), _) => shown,
            (None, TabBarMode::Always) => true,
            (None, TabBarMode::Never) => false,
            (None, TabBarMode::Auto) => tabs > 1,
        }
    }

    /// Where the panes go, in cells, when there are `tabs` tabs.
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
        }
    }

    /// The cell under a pixel of the window (can be outside the grid).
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

    /// Redraw for something the user did in mittens itself (resize, scroll,
    /// zoom, focus): never held back.
    fn redraw_now(&mut self) {
        self.urgent = true;
        self.invalidate();
    }

    /// Output arriving now probably answers a keypress.
    fn answering_input(&self) -> bool {
        self.typed_at.is_some_and(|t| t.elapsed() < INPUT_WINDOW)
    }

    /// A keypress, paste or scroll is about to go to the shell.
    fn note_typing(&mut self) {
        self.typed_at = Some(Instant::now());
        if self.bench && self.shared.key_us.load(SeqCst) == 0 {
            self.shared.reply_us.store(0, SeqCst);
            self.reply_parsed = false;
            self.shared.key_us.store(self.shared.now_us(), SeqCst);
        }
    }

    /// The window title follows the focused pane.
    fn update_window_title(&self) {
        if self.bench {
            return;
        }
        set_title(self.hwnd, &self.title_text());
    }

    /// Bytes typed by the user: jump back to the live screen and send them.
    fn send_input(&mut self, bytes: &[u8]) {
        let tab = &mut self.session.tabs[self.session.current];
        let pane = tab.active_pane_mut();
        let scrolled = pane.terminal.term.grid().display_offset() != 0;
        if scrolled {
            pane.terminal.scroll_to_bottom();
        }
        // Typing lets go of the selection, like in other terminals.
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

    /// A program rang the bell: flash the taskbar button while we're in the
    /// background and/or beep, as `bell` in the config says.
    fn ring_bell(&mut self) {
        use crate::config::BellMode;
        // A program can ring it in a loop: at most a few times a second.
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
                // Until the window is brought to the front.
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

    /// Show `text` in the focused pane (notes from mittens itself).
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

    /// Parse whatever the shells printed. Returns true if a frame is due now.
    fn on_pty_output(&mut self) -> bool {
        // Clear the flag first so output arriving during parsing posts a new message.
        self.shared.pending.store(false, SeqCst);
        // Read before draining: the reader thread sets it after queueing the
        // chunk, so if it's set now, that chunk gets parsed below.
        let reply_queued = self.shared.reply_us.load(SeqCst) != 0;
        let cell = self.cell_px();
        let mut parsed = 0;
        let mut actions = Vec::new();
        while parsed < BATCH_BYTES {
            let Ok((id, chunk)) = self.rx.try_recv() else {
                break;
            };
            parsed += chunk.len();
            // Output of a pane that was closed in the meantime is dropped.
            if let Some(p) = find_pane(&mut self.session.tabs, id) {
                let out = p.terminal.feed(&chunk, &self.theme, cell);
                actions.extend(out.into_iter().map(|a| (id, a)));
            }
        }
        if parsed >= BATCH_BYTES && !self.shared.pending.swap(true, SeqCst) {
            self.shared.post(WM_APP_PTY, 0); // more is waiting; let the window breathe first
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
                // Windows timers can fire a little early: wait for the rest.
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

    /// A shell exited. Returns true if that was the last pane: close the window.
    fn on_exit(&mut self, id: PaneId, code: u32) -> bool {
        self.on_pty_output(); // show anything printed right before exiting
        let Some(tab) = self.session.tabs.iter().position(|t| t.pane(id).is_some()) else {
            return false; // closed already
        };
        let early = self.session.tabs[tab]
            .pane(id)
            .is_some_and(|p| p.started.elapsed() < Duration::from_secs(3));
        // A shell that dies right away usually failed: keep the pane so the error is readable.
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
        // Pacing. A frame that answers a keypress (or a resize, scroll...) is
        // drawn at once. Other output, like a flood from `cat`, is drawn at
        // most once per FRAME: nobody can read faster, and drawing thousands
        // of frames a second would only cost battery.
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
            // A thin trail follows the middle of the cursor, not all of it.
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
                    // Not over the cursor itself, which stays as it is.
                    rects: trail_fill(&quad, (w, h), cursor.map(|c| c.pixels())),
                    color,
                });
            }
        }
        // Keep drawing while the trail moves, and stop the clock when it's done.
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

    /// Remake the lines between panes and the tab bar.
    fn rebuild_layers(&mut self) {
        self.layers.dirty = false;
        let area = self.area();
        let cell = self.cell_px();
        let mut cfg = self.cfg.clone();
        cfg.terminal.scrollback = 0;
        let theme = &self.theme;
        let tab = &self.session.tabs[self.session.current];

        self.layers.fills.clear();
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

    /// `--bench`: if this frame shows the shell's answer to a keypress,
    /// remember how long that took.
    fn record_typing(&mut self) {
        let key = self.shared.key_us.load(SeqCst);
        if key == 0 {
            return;
        }
        let now = self.shared.now_us();
        if !self.reply_parsed {
            if now.saturating_sub(key) > 1_000_000 {
                self.shared.key_us.store(0, SeqCst); // no echo: a key the program ignored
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

    /// `--bench`: timings in the title bar, most useful first (titles get cut off).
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

    /// The GPU didn't make it in time: draw with GDI from now on.
    fn give_up_on_gpu(&mut self) {
        if self.gpu_thread.take().is_none() {
            return; // it made it after all
        }
        // Its WM_APP_GPU will find nothing to do.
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

    /// The GPU helper thread is done: switch to the GPU, or stay on GDI.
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
            // Only mention it when the GPU was asked for explicitly.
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

    // ---- panes, tabs and layout

    /// Give every pane the size its place in the layout calls for.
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

    /// A new pane of `cols` x `rows` cells running the shell.
    fn new_pane(&mut self, cols: i32, rows: i32) -> Pane {
        let spec = self.spec.clone();
        self.new_pane_with(spec.as_ref(), cols, rows)
    }

    /// A new pane running `spec` (a profile, say) instead of the usual shell.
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

    /// A new tab running profile number `n` (1 to 9) of `[[profiles]]`.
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

    /// Split the focused pane: `None` splits across its longer side.
    fn split(&mut self, axis: Option<Axis>) {
        if self.session.unzoom() {
            self.relayout();
        }
        let cell = (self.renderer.fonts.cell_w, self.renderer.fonts.cell_h);
        let Some(plan) = self.session.plan_split(axis, self.area(), cell) else {
            return; // no room
        };
        // The new pane starts at the size it will have.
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

    /// Remove tab `i` and stop its shells. Returns true if it was the only
    /// tab, which is left alone: the window should close instead.
    fn remove_tab(&mut self, i: usize) -> bool {
        if self.session.remove_tab(i) == Closed::Window {
            return true;
        }
        self.relayout();
        self.update_window_title();
        false
    }

    /// Remove a pane (and its tab if it was the last pane there). Returns
    /// true if it was the very last pane, which is left alone: the window
    /// should close instead.
    fn close_pane(&mut self, tab_index: usize, id: PaneId) -> bool {
        if self.session.close_pane(tab_index, id) == Closed::Window {
            return true;
        }
        self.relayout();
        self.update_window_title();
        false
    }

    /// Close the window the usual way (stops the shells).
    fn request_close(&self) {
        unsafe { PostMessageW(self.hwnd, WM_CLOSE, 0, 0) };
    }

    fn kill_all(&mut self) {
        self.session.kill_all();
    }

    /// Run a command from the keymap (or `--commands`). Returns false if
    /// there was nothing to do and the key should go to the program instead.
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
            // Always used up, even with nothing selected: Ctrl+Shift+C must
            // not reach the shell as Ctrl+C.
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

    // ---- keyboard

    /// Keys handled before Windows turns them into characters.
    /// Returns true if the key was used (so no WM_CHAR is generated).
    fn on_keydown(&mut self, vk: VIRTUAL_KEY) -> bool {
        let mods = current_mods();
        // AltGr is reported as Ctrl+Alt on many layouts: leave those keys alone.
        let alt_gr = mods.ctrl && mods.alt && key_down(VK_RMENU);
        if !alt_gr
            && let Some(combo) = combo_for(vk, mods)
            && let Some(cmd) = self.keymap.get(combo)
            && self.run_command(cmd)
        {
            return true;
        }
        if mods.alt && vk == VK_F4 {
            return false; // let Windows close the window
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

/// Save the window, frame and all, as a .bmp file (`--screenshot`).
fn save_screenshot(hwnd: HWND, path: &std::path::Path) -> Result<(), String> {
    use windows_sys::Win32::Storage::Xps::{PRINT_WINDOW_FLAGS, PrintWindow};
    // PW_RENDERFULLCONTENT: also gets windows drawn by Direct3D.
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
            biHeight: -h, // top-down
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
        // What's on screen, if the window is in view: this also gets what
        // Direct3D drew, once the desktop compositor has it.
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
        file.extend_from_slice(&[0; 24]); // no compression, default size and resolution, no palette
        file.extend_from_slice(pixels);
        SelectObject(dc, old);
        DeleteObject(bitmap);
        DeleteDC(dc);
        ReleaseDC(hwnd, window_dc);
        std::fs::write(path, file).map_err(|e| format!("{}: {e}", path.display()))
    }
}

/// Mouse position (window pixels) from a mouse message's `lparam`.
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
            WM_ERASEBKGND => return 1, // we paint every pixel ourselves
            WM_SIZE => {
                if wp != SIZE_MINIMIZED as usize {
                    with_app(|a| a.on_resize());
                }
                return 0;
            }
            WM_APP_PTY => {
                match with_app(|a| a.on_pty_output()) {
                    Some(true) => {
                        UpdateWindow(hwnd); // paint now if the last frame is old enough
                    }
                    Some(false) => {}
                    // App busy: try again, or the "pending" flag would stay set
                    // and no more output would ever be shown.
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
                // Wait for the GPU first so the picture shows the real thing.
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
                // The position is in screen coordinates.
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
            // The hidden title bar's window frame (see win/app/titlebar.rs).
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
            // The default for a right click on the caption is the system menu;
            // the press is swallowed so that the release is ours.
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
                // Outside the borrow: this sends WM_CAPTURECHANGED.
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
                // Outside the borrow: this triggers WM_SIZE, which needs the app.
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
            // The entries mittens added to the system menu (see `titlebar::add_system_menu`).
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
                    PostMessageW(hwnd, WM_APP_GPU, 0, 0); // app busy: try again
                } else {
                    // First GPU frame now, not whenever WM_PAINT comes. (Not
                    // from inside on_gpu_ready: the app is borrowed there.)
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
                    // App busy: try again.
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

/// Print to the console mittens was started from (or a message box if there is none).
fn report(text: &str) {
    if unsafe { AttachConsole(ATTACH_PARENT_PROCESS) } != 0 || cfg!(debug_assertions) {
        println!("\n{text}");
    } else {
        let body = wide(text);
        let caption = wide("mittens");
        unsafe { MessageBoxW(null_mut(), body.as_ptr(), caption.as_ptr(), MB_OK) };
    }
}

/// Running on Linux or macOS through Wine?
fn under_wine() -> bool {
    unsafe {
        let ntdll = GetModuleHandleW(wide("ntdll.dll").as_ptr());
        !ntdll.is_null() && GetProcAddress(ntdll, c"wine_get_version".as_ptr().cast()).is_some()
    }
}

/// `--bench`: which ConPTY runs the shell.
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

/// `--init-config`: make the config file if it isn't there (see `config::init`).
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
        // No message box here: the installer runs this without anyone looking.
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

    // Messages shown at the top of the screen (config errors, missing shell).
    let mut notes = String::new();
    if let Some(note) = &upgraded {
        notes += &format!("\x1b[33mmittens: {note}\x1b[0m\r\n\r\n");
    }
    if let Some(e) = &cfg_err {
        notes +=
            &format!("\x1b[33mmittens: config problem, using defaults:\r\n  {e}\x1b[0m\r\n\r\n");
    }

    // 1. Start the shell first, so it boots while the window is being created.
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
    // --replay: show a file instead of running a shell (for testing rendering).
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

    // 2. Create the window (hidden until it has the right size).
    // (Before the window exists: it asks for its frame while it is created.)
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

        // The window may be on a monitor with a different scale than the primary one.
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

    // 3. Wire everything together. Drawing starts with GDI (ready instantly);
    //    the GPU takes over when its helper thread is done (step 4).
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
    // --commands: like pressing the keys.
    for name in &args.commands {
        if let Some(Some(cmd)) = parse_command(name) {
            with_app(|a| a.run_command(cmd));
        }
    }

    // --exit-after / --screenshot: close by itself (checked again every 200 ms
    // until the GPU is ready, see TIMER_EXIT).
    if let Some(ms) = args.exit_after.or(args.screenshot.as_ref().map(|_| 4000)) {
        unsafe { SetTimer(hwnd, TIMER_EXIT, ms.clamp(1, u32::MAX as u64) as u32, None) };
    }

    // Anything the shell printed while the window was being made is waiting.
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

    // 5. Show the window.
    //    - auto (the default): right away. Its first frame comes from the GPU
    //      a moment later, usually before the shell has even printed its
    //      prompt. If the GPU isn't ready within GPU_WAIT, GDI draws instead.
    //    - "gpu": hidden until the GPU is ready (FORCED_GPU_WAIT at most).
    //      This thread keeps handling messages meanwhile, since some drivers
    //      need that.
    //    Either way GDI never draws on the window before the GPU has had its
    //    chance: on some setups a window GDI has drawn on can't switch to it.
    //    Under Wine, a swap chain made for a window that's already showing
    //    stays invisible until the window is resized, so there auto waits
    //    hidden too.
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
            // Special keys are handled before TranslateMessage so they don't
            // also produce a character (Shift+Tab would send ESC[Z *and* a tab).
            if (msg.message == WM_KEYDOWN || msg.message == WM_SYSKEYDOWN)
                && with_app(|a| a.on_keydown(msg.wParam as VIRTUAL_KEY)) == Some(true)
            {
                continue;
            }
            TranslateMessage(&msg);
            DispatchMessageW(&msg);
        }
    }

    // Kill the shell (if still running) and release GDI objects.
    APP.with(|cell| {
        if let Some(mut app) = cell.borrow_mut().take() {
            app.kill_all();
        }
    });
}
