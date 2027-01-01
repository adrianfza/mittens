//! The drop-down window on Windows: its system-wide key, and showing, sliding and hiding it.

use super::titlebar::set_frameless;
use super::{settings, *};
use crate::config::TitleBarMode;
use crate::dropdown::{self, Hotkey, Step};
use windows_sys::Win32::Graphics::Dwm::DwmFlush;

const HOTKEY_ID: i32 = 1;
const SCAN_BELOW_ESC: u32 = 0x29;
const SHORTEST_STEP: Duration = Duration::from_millis(4);

pub(super) struct Quake {
    hotkey: Hotkey,
    back: HWND,
}

impl Quake {
    pub(super) fn new(hotkey: Hotkey) -> Quake {
        Quake {
            hotkey,
            back: null_mut(),
        }
    }
}

pub(super) struct Screen {
    pub(super) area: Rect,
    above: bool,
}

fn screen(monitor: HMONITOR) -> Screen {
    let mut info: MONITORINFO = unsafe { std::mem::zeroed() };
    info.cbSize = std::mem::size_of::<MONITORINFO>() as u32;
    unsafe { GetMonitorInfoW(monitor, &mut info) };
    let w = info.rcWork;
    let area = Rect::new(w.left, w.top, w.right - w.left, w.bottom - w.top);
    let over = POINT {
        x: area.x + area.w / 2,
        y: info.rcMonitor.top - 1,
    };
    Screen {
        area,
        above: !unsafe { MonitorFromPoint(over, MONITOR_DEFAULTTONULL) }.is_null(),
    }
}

pub(super) fn screen_under_pointer() -> Screen {
    let mut pt = POINT { x: 0, y: 0 };
    unsafe { GetCursorPos(&mut pt) };
    screen(unsafe { MonitorFromPoint(pt, MONITOR_DEFAULTTOPRIMARY) })
}

fn key_code(hotkey: Hotkey) -> u32 {
    if hotkey.key == KeyId::Char('`') {
        let printed_there = unsafe { MapVirtualKeyW(SCAN_BELOW_ESC, MAPVK_VSC_TO_VK) };
        if printed_there != 0 {
            return printed_there;
        }
    }
    dropdown::virtual_key(hotkey.key)
}

pub(super) fn register(hwnd: HWND, hotkey: Hotkey) -> bool {
    unsafe { RegisterHotKey(hwnd, HOTKEY_ID, hotkey.modifiers(), key_code(hotkey)) != 0 }
}

fn unregister(hwnd: HWND) {
    unsafe { UnregisterHotKey(hwnd, HOTKEY_ID) };
}

pub(super) fn is_free(hotkey: Hotkey) -> bool {
    let free = register(null_mut(), hotkey);
    if free {
        unregister(null_mut());
    }
    free
}

fn move_to(hwnd: HWND, rect: Rect, above: i32) {
    unsafe {
        SetWindowPos(
            hwnd,
            HWND_TOPMOST,
            rect.x,
            rect.y - above.min(rect.h - 1),
            rect.w,
            rect.h,
            SWP_NOACTIVATE,
        )
    };
}

fn slide(hwnd: HWND, rect: Rect, duration: u32, showing: bool) {
    let start = Instant::now();
    loop {
        let step = Instant::now();
        let elapsed = start.elapsed().as_millis() as u32;
        let above = dropdown::above(rect.h, elapsed, duration, showing);
        move_to(hwnd, rect, above);
        if elapsed >= duration {
            break;
        }
        unsafe { DwmFlush() };
        std::thread::sleep(SHORTEST_STEP.saturating_sub(step.elapsed()));
    }
}

fn show(hwnd: HWND, percent: u32, duration: u32) {
    let screen = screen_under_pointer();
    let rect = dropdown::place(screen.area, percent);
    let animate = duration > 0 && !screen.above;
    unsafe {
        if IsIconic(hwnd) != 0 {
            ShowWindow(hwnd, SW_RESTORE);
        }
        move_to(hwnd, rect, 0);
        if animate {
            move_to(hwnd, rect, rect.h);
        }
        ShowWindow(hwnd, SW_SHOWNA);
        SetForegroundWindow(hwnd);
        with_app(|a| a.redraw_now());
        UpdateWindow(hwnd);
    }
    if animate {
        slide(hwnd, rect, duration, true);
    }
    unsafe { ShowOwnedPopups(hwnd, 1) };
}

fn hide(hwnd: HWND, duration: u32, back: HWND) {
    let mut r: RECT = unsafe { std::mem::zeroed() };
    unsafe { GetWindowRect(hwnd, &mut r) };
    let rect = Rect::new(r.left, r.top, r.right - r.left, r.bottom - r.top);
    let above = screen(unsafe { MonitorFromWindow(hwnd, MONITOR_DEFAULTTONEAREST) }).above;
    unsafe { ShowOwnedPopups(hwnd, 0) };
    if duration > 0 && !above {
        slide(hwnd, rect, duration, false);
    }
    unsafe {
        if !back.is_null() && IsWindowVisible(back) != 0 && IsIconic(back) == 0 {
            SetForegroundWindow(back);
        }
        ShowWindow(hwnd, SW_HIDE);
    }
}

/// Finishes `quake_off` outside the app's borrow: moving the window sends it messages.
pub(super) fn become_normal(hwnd: HWND) {
    unsafe {
        let hidden = IsWindowVisible(hwnd) == 0;
        // A hidden drop-down window waits above the screen.
        let area = screen_under_pointer().area;
        let flags = if hidden {
            SWP_NOSIZE
        } else {
            SWP_NOMOVE | SWP_NOSIZE
        };
        SetWindowPos(
            hwnd,
            HWND_NOTOPMOST,
            area.x,
            area.y,
            0,
            0,
            SWP_FRAMECHANGED | flags,
        );
        if hidden {
            ShowWindow(hwnd, SW_SHOW);
        }
    }
}

pub(super) fn on_hotkey(hwnd: HWND) {
    let Some(Some((percent, duration, back))) = with_app(|a| a.quake_plan()) else {
        return;
    };
    let (visible, front) = unsafe {
        EndMenu();
        (
            IsWindowVisible(hwnd) != 0 && IsIconic(hwnd) == 0,
            GetForegroundWindow(),
        )
    };
    let settings = settings::window();
    let ours = front == hwnd || (!settings.is_null() && front == settings);
    let step = dropdown::step(visible, ours);
    if step != Step::Hide {
        with_app(|a| a.quake_came_from(front));
    }
    match step {
        Step::Show => show(hwnd, percent, duration),
        Step::Focus => unsafe {
            SetForegroundWindow(hwnd);
        },
        Step::Hide => hide(hwnd, duration, back),
    }
}

impl App {
    fn quake_plan(&self) -> Option<(u32, u32, HWND)> {
        let back = self.quake.as_ref()?.back;
        let window = &self.cfg.window;
        Some((window.dropdown_height, window.dropdown_animation, back))
    }

    fn quake_came_from(&mut self, front: HWND) {
        if front != self.hwnd
            && let Some(quake) = &mut self.quake
        {
            quake.back = front;
        }
    }

    /// The drop-down window was turned off: give its key back and become a normal window.
    pub(super) fn quake_off(&mut self) {
        if self.quake.take().is_none() {
            return;
        }
        unregister(self.hwnd);
        set_frameless(self.cfg.window.title_bar != TitleBarMode::Native);
        unsafe {
            let shown = GetWindowLongW(self.hwnd, GWL_STYLE) as u32 & WS_VISIBLE;
            let extended = GetWindowLongW(self.hwnd, GWL_EXSTYLE) as u32;
            SetWindowLongW(self.hwnd, GWL_STYLE, (WS_OVERLAPPEDWINDOW | shown) as i32);
            let extended = extended & !(WS_EX_TOOLWINDOW | WS_EX_TOPMOST);
            SetWindowLongW(self.hwnd, GWL_EXSTYLE, extended as i32);
            PostMessageW(self.hwnd, WM_APP_NORMAL, 0, 0);
        }
    }

    pub(super) fn quake_rebind(&mut self) -> Option<String> {
        let current = self.quake.as_ref()?.hotkey;
        let wanted = dropdown::parse_hotkey(&self.cfg.window.dropdown_hotkey).ok()?;
        if wanted == current {
            return None;
        }
        unregister(self.hwnd);
        if register(self.hwnd, wanted) {
            self.quake = Some(Quake::new(wanted));
            return None;
        }
        register(self.hwnd, current);
        Some(taken(&self.cfg.window.dropdown_hotkey))
    }
}

pub(super) fn taken(hotkey: &str) -> String {
    format!(
        "another program has the drop-down key \"{hotkey}\"; set dropdown_hotkey to another one"
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::win::app::input::combo_for;

    #[test]
    fn a_hotkey_uses_the_same_key_codes_as_the_shortcuts() {
        for text in [
            "a",
            "7",
            "f5",
            "space",
            "enter",
            "comma",
            "bracketleft",
            "pageup",
            "insert",
        ] {
            let key = dropdown::parse_hotkey(&format!("ctrl+{text}")).unwrap().key;
            let vk = dropdown::virtual_key(key) as VIRTUAL_KEY;
            let combo = combo_for(vk, Mods::default()).unwrap();
            assert_eq!(combo.key, key, "{text}");
        }
    }
}
