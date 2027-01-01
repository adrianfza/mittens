//! Whole-window transparency: the window is "layered" and Windows blends all of it.

use super::*;

pub(super) fn set_alpha(hwnd: HWND, alpha: u8) {
    unsafe { SetLayeredWindowAttributes(hwnd, 0, alpha, LWA_ALPHA) };
}

impl App {
    /// Makes the window as see-through as the settings ask. False when this window can't be made
    /// see-through any more, because Direct3D already draws into it the fast way.
    pub(super) fn apply_opacity(&mut self) -> bool {
        if !self.layered {
            if self.cfg.window.opacity >= 100 {
                return true;
            }
            if self.renderer.used_flip() {
                return false;
            }
            unsafe {
                let style = GetWindowLongW(self.hwnd, GWL_EXSTYLE);
                SetWindowLongW(self.hwnd, GWL_EXSTYLE, style | WS_EX_LAYERED as i32);
            }
            self.layered = true;
            self.renderer.set_layered();
        }
        set_alpha(self.hwnd, self.cfg.window.alpha(self.focused));
        true
    }

    pub(super) fn apply_opacity_or_say(&mut self) {
        if !self.apply_opacity() {
            self.notify_for("Transparency shows in new windows", 5000);
        }
    }
}
