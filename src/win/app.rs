//! The window and its message loop.
//!
//! Startup order is tuned for speed: the shell is launched *before* the
//! window is created, so both start up at the same time.

use super::fonts::Fonts;
use super::gpu::Device;
use super::pty::Pty;
use super::render::Renderer;
use crate::cli::{self, Args};
use crate::config::{self, Config, RendererChoice};
use crate::keys::{self, Key, Mods, Utf16Joiner};
use crate::shell::Probe;
use crate::term::{Action, GridSize, Terminal};
use crate::theme::Theme;
use alacritty_terminal::term::TermMode;
use std::cell::RefCell;
use std::ptr::{null, null_mut};
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, AtomicIsize, AtomicU64, Ordering::SeqCst};
use std::sync::mpsc::{self, Receiver};
use std::thread::JoinHandle;
use std::time::{Duration, Instant};
use windows_sys::Win32::Foundation::*;
use windows_sys::Win32::Graphics::Dwm::{DWMWA_USE_IMMERSIVE_DARK_MODE, DwmSetWindowAttribute};
use windows_sys::Win32::Graphics::Gdi::*;
use windows_sys::Win32::System::Console::{ATTACH_PARENT_PROCESS, AttachConsole};
use windows_sys::Win32::System::DataExchange::{CloseClipboard, GetClipboardData, OpenClipboard};
use windows_sys::Win32::System::LibraryLoader::{GetModuleHandleW, GetProcAddress};
use windows_sys::Win32::System::Memory::{GlobalLock, GlobalUnlock};
use windows_sys::Win32::System::Ole::CF_UNICODETEXT;
use windows_sys::Win32::UI::HiDpi::{
    AdjustWindowRectExForDpi, DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2, GetDpiForSystem,
    GetDpiForWindow, SetProcessDpiAwarenessContext,
};
use windows_sys::Win32::UI::Input::KeyboardAndMouse::*;
use windows_sys::Win32::UI::WindowsAndMessaging::*;

/// Shell output is waiting in the channel.
const WM_APP_PTY: u32 = WM_APP + 1;
/// The shell exited; `wparam` is its exit code.
const WM_APP_EXIT: u32 = WM_APP + 2;
/// The GPU helper thread finished (successfully or not).
const WM_APP_GPU: u32 = WM_APP + 3;
const TIMER_SYNC: usize = 1;
/// One extra repaint shortly after the window first appears.
const TIMER_REPAINT: usize = 2;
/// A frame that was held back (see `App::paint`) is due.
const TIMER_FRAME: usize = 3;
/// The GPU took too long: give up on it and draw with GDI.
const TIMER_GPU_DEADLINE: usize = 4;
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
        let h = self.hwnd.load(SeqCst);
        if h != 0 {
            unsafe { PostMessageW(h as HWND, msg, wparam, 0) };
        }
    }
}

struct App {
    hwnd: HWND,
    theme: Theme,
    terminal: Terminal,
    renderer: Renderer,
    pty: Option<Pty>,
    rx: Receiver<Vec<u8>>,
    shared: Arc<Shared>,
    focused: bool,
    joiner: Utf16Joiner,
    wheel_rest: i32,
    base_font_size: f32,
    title: String,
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

impl App {
    fn cell_px(&self) -> (u16, u16) {
        (
            self.renderer.fonts.cell_w as u16,
            self.renderer.fonts.cell_h as u16,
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

    /// Bytes typed by the user: jump back to the live screen and send them.
    fn send_input(&mut self, bytes: &[u8]) {
        if self.terminal.term.grid().display_offset() != 0 {
            self.terminal.scroll_to_bottom();
            self.redraw_now();
        }
        self.note_typing();
        self.shared.log("key  ->", bytes);
        if let Some(pty) = &mut self.pty {
            pty.write(bytes);
        }
    }

    fn handle_actions(&mut self, actions: Vec<Action>) {
        for action in actions {
            match action {
                Action::Reply(bytes) => {
                    self.shared.log("reply->", &bytes);
                    if let Some(pty) = &mut self.pty {
                        pty.write(&bytes);
                    }
                }
                Action::Title(t) if !self.bench => set_title(self.hwnd, &t),
                Action::ResetTitle if !self.bench => set_title(self.hwnd, &self.title),
                _ => {}
            }
        }
    }

    /// Parse whatever the shell printed. Returns true if a frame is due now.
    fn on_pty_output(&mut self) -> bool {
        // Clear the flag first so output arriving during parsing posts a new message.
        self.shared.pending.store(false, SeqCst);
        // Read before draining: the reader thread sets it after queueing the
        // chunk, so if it's set now, that chunk gets parsed below.
        let reply_queued = self.shared.reply_us.load(SeqCst) != 0;
        let mut parsed = 0;
        let mut actions = Vec::new();
        while parsed < BATCH_BYTES {
            let Ok(chunk) = self.rx.try_recv() else { break };
            parsed += chunk.len();
            actions.extend(self.terminal.feed(&chunk, &self.theme, self.cell_px()));
        }
        if parsed >= BATCH_BYTES && !self.shared.pending.swap(true, SeqCst) {
            self.shared.post(WM_APP_PTY, 0); // more is waiting; let the window breathe first
        }
        self.handle_actions(actions);
        if let Some(deadline) = self.terminal.sync_deadline() {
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
        match self.terminal.sync_deadline() {
            Some(d) if d <= Instant::now() => self.terminal.flush_sync(),
            // Windows timers can fire a little early: wait for the rest.
            Some(d) => {
                let ms = d.saturating_duration_since(Instant::now()).as_millis() as u32 + 1;
                unsafe { SetTimer(self.hwnd, TIMER_SYNC, ms, None) };
            }
            None => {}
        }
        self.invalidate();
    }

    fn on_exit(&mut self, code: u32) -> bool {
        self.on_pty_output(); // show anything printed right before exiting
        // A shell that dies right away usually failed: keep the window so the error is readable.
        if code != 0 && self.shared.start.elapsed() < Duration::from_secs(3) {
            let msg = format!("\r\n\x1b[31m[shell exited with code {code}]\x1b[0m");
            self.terminal
                .feed(msg.as_bytes(), &self.theme, self.cell_px());
            self.pty = None;
            self.invalidate();
            return false;
        }
        true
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
        unsafe {
            let mut ps: PAINTSTRUCT = std::mem::zeroed();
            let hdc = BeginPaint(self.hwnd, &mut ps);
            let (w, h) = client_size(self.hwnd);
            self.renderer
                .draw(hdc, w, h, &self.terminal.term, &self.theme, self.focused);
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

    /// The GPU helper thread is done: switch to the GPU, or stay on GDI.
    /// The GPU didn't make it in time: draw with GDI from now on.
    fn give_up_on_gpu(&mut self) {
        if self.gpu_thread.take().is_none() {
            return; // it made it after all
        }
        // Its WM_APP_GPU will find nothing to do.
        if self.renderer_choice == RendererChoice::Gpu {
            let note =
                "\x1b[33mmittens: the GPU took too long to start, drawing with GDI\x1b[0m\r\n";
            let actions = self
                .terminal
                .feed(note.as_bytes(), &self.theme, self.cell_px());
            self.handle_actions(actions);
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
            // Only mention it when the GPU was asked for explicitly.
            Err(e) if self.renderer_choice == RendererChoice::Gpu => {
                let note = format!(
                    "\r\n\x1b[33mmittens: can't use the GPU ({e}), drawing with GDI\x1b[0m\r\n"
                );
                let actions = self
                    .terminal
                    .feed(note.as_bytes(), &self.theme, self.cell_px());
                self.handle_actions(actions);
                self.invalidate();
            }
            Err(_) => self.redraw_now(),
        }
        if self.bench {
            self.bench_title();
        }
    }

    fn on_resize(&mut self) {
        let (w, h) = client_size(self.hwnd);
        if w <= 0 || h <= 0 {
            return;
        }
        let (cols, rows) = self.renderer.fonts.grid_for(w, h);
        let size = GridSize { cols, rows };
        if size != self.terminal.size {
            self.terminal.resize(size);
            if let Some(pty) = &self.pty {
                pty.resize(cols as u16, rows as u16);
            }
        }
        self.redraw_now();
    }

    fn zoom(&mut self, size: f32) {
        self.renderer.fonts.set_font_size(size);
        self.on_resize();
    }

    fn paste(&mut self) {
        if let Some(text) = clipboard_text(self.hwnd) {
            let bracketed = self.terminal.mode().contains(TermMode::BRACKETED_PASTE);
            self.send_input(&keys::encode_paste(&text, bracketed));
        }
    }

    /// Keys handled before Windows turns them into characters.
    /// Returns true if the key was used (so no WM_CHAR is generated).
    fn on_keydown(&mut self, vk: VIRTUAL_KEY) -> bool {
        let mods = current_mods();
        let shortcut = mods.ctrl && !mods.alt; // Ctrl+Alt is AltGr on many layouts: leave it alone

        // Built-in shortcuts.
        if (shortcut && mods.shift && vk == VK_V) || (mods.shift && !mods.ctrl && vk == VK_INSERT) {
            self.paste();
            return true;
        }
        if shortcut && (vk == VK_OEM_PLUS || vk == VK_ADD) {
            self.zoom(self.renderer.fonts.font_size + 1.0);
            return true;
        }
        if shortcut && (vk == VK_OEM_MINUS || vk == VK_SUBTRACT) {
            self.zoom(self.renderer.fonts.font_size - 1.0);
            return true;
        }
        if shortcut && !mods.shift && (vk == VK_0 || vk == VK_NUMPAD0) {
            self.zoom(self.base_font_size);
            return true;
        }
        let alt_screen = self.terminal.mode().contains(TermMode::ALT_SCREEN);
        if mods.shift && !mods.ctrl && !mods.alt && !alt_screen && (vk == VK_PRIOR || vk == VK_NEXT)
        {
            self.terminal.scroll_page(vk == VK_PRIOR);
            self.redraw_now();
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
        let app_cursor = self.terminal.mode().contains(TermMode::APP_CURSOR);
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

    fn on_wheel(&mut self, delta: i16) {
        // 120 units per notch, 3 lines per notch.
        self.wheel_rest += delta as i32;
        let lines = self.wheel_rest / 40;
        self.wheel_rest -= lines * 40;
        if lines == 0 {
            return;
        }
        let mode = self.terminal.mode();
        if mode.contains(TermMode::ALT_SCREEN) {
            // Full-screen apps (less, vim) get arrow keys instead.
            if mode.contains(TermMode::ALTERNATE_SCROLL) {
                self.typed_at = Some(Instant::now());
                let key = if lines > 0 { Key::Up } else { Key::Down };
                let bytes =
                    keys::encode_key(key, Mods::default(), mode.contains(TermMode::APP_CURSOR))
                        .unwrap_or_default();
                for _ in 0..lines.unsigned_abs() {
                    if let Some(pty) = &mut self.pty {
                        pty.write(&bytes);
                    }
                }
            }
        } else {
            self.terminal.scroll(lines);
            self.redraw_now();
        }
    }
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
                with_app(|a| a.on_wheel(((wp >> 16) & 0xffff) as u16 as i16));
                return 0;
            }
            WM_SETFOCUS | WM_KILLFOCUS => {
                with_app(|a| {
                    a.focused = msg == WM_SETFOCUS;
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
                if with_app(|a| a.on_exit(wp as u32)) != Some(false) {
                    DestroyWindow(hwnd);
                }
                return 0;
            }
            WM_CLOSE => {
                with_app(|a| {
                    if let Some(pty) = &mut a.pty {
                        pty.kill();
                    }
                });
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

    let (cfg, cfg_err) = config::load(args.config.as_deref());
    if args.list_shells {
        return report(&list_shells(&cfg));
    }

    let renderer_choice = args.renderer.unwrap_or(cfg.renderer);

    unsafe { SetProcessDpiAwarenessContext(DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2) };
    let theme = Theme::from_config(&cfg.colors);
    let mut fonts = Fonts::new(&cfg.font_family, cfg.font_size, cfg.padding, unsafe {
        GetDpiForSystem()
    });
    let (cols, rows) = (cfg.columns.max(2) as usize, cfg.rows.max(1) as usize);

    // Messages shown at the top of the screen (config errors, missing shell).
    let mut notes = String::new();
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
    let (tx, rx) = mpsc::channel::<Vec<u8>>();
    let probe = Probe::from_system(&cfg);
    let choice = args.shell.clone().unwrap_or_else(|| cfg.shell.clone());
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
    let pty = if replay.is_some() {
        title = String::from("mittens · replay");
        None
    } else {
        let resolved = match probe.resolve(&choice, cfg.shell_args.as_deref()) {
            Err(e) if !choice.trim().eq_ignore_ascii_case("auto") => {
                match probe.resolve("auto", None) {
                    // The chosen shell is missing: use the first one that exists instead.
                    Ok(spec) => {
                        notes += &format!(
                            "\x1b[33mmittens: {e}\r\n     starting {} instead.\x1b[0m\r\n\r\n",
                            spec.label
                        );
                        Ok(spec)
                    }
                    Err(_) => Err(e),
                }
            }
            other => other,
        };
        match resolved {
            Ok(spec) => {
                title = format!("mittens · {}", spec.label);
                let out_shared = shared.clone();
                let exit_shared = shared.clone();
                let spawned = Pty::spawn(
                    &spec,
                    cols as u16,
                    rows as u16,
                    move |bytes| {
                        out_shared.log("<-shell", &bytes);
                        let us = out_shared.now_us();
                        let _ = out_shared
                            .first_output_us
                            .compare_exchange(0, us, SeqCst, SeqCst);
                        let queued = tx.send(bytes).is_ok();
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
                        exit_shared.post(WM_APP_EXIT, code as usize);
                    },
                );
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

        // The window may be on a monitor with a different scale than the primary one.
        fonts.set_dpi(GetDpiForWindow(hwnd));
        let (cw, ch) = fonts.pixels_for(cols, rows);
        let mut r = RECT {
            left: 0,
            top: 0,
            right: cw,
            bottom: ch,
        };
        AdjustWindowRectExForDpi(&mut r, WS_OVERLAPPEDWINDOW, 0, 0, fonts.dpi);
        SetWindowPos(
            hwnd,
            null_mut(),
            0,
            0,
            r.right - r.left,
            r.bottom - r.top,
            SWP_NOMOVE | SWP_NOZORDER,
        );

        if cfg.dark_title_bar {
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
    let mut terminal = Terminal::new(&cfg, GridSize { cols, rows });
    if !notes.is_empty() {
        let cell = (renderer.fonts.cell_w as u16, renderer.fonts.cell_h as u16);
        terminal.feed(notes.as_bytes(), &theme, cell);
    }
    if let Some(bytes) = &replay {
        let cell = (renderer.fonts.cell_w as u16, renderer.fonts.cell_h as u16);
        terminal.feed(bytes, &theme, cell);
    }
    let app = App {
        hwnd,
        theme,
        terminal,
        renderer,
        pty,
        rx,
        shared: shared.clone(),
        focused: true,
        joiner: Utf16Joiner::default(),
        wheel_rest: 0,
        base_font_size: cfg.font_size,
        title,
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
        if let Some(mut app) = cell.borrow_mut().take()
            && let Some(pty) = &mut app.pty
        {
            pty.kill();
        }
    });
}
