//! The program icon, taken from the resource `build.rs` links in.

use super::*;
use crate::resource::ICON_ID;

fn load(width: i32, height: i32) -> HICON {
    unsafe {
        LoadImageW(
            GetModuleHandleW(null()),
            ICON_ID as usize as *const u16,
            IMAGE_ICON,
            width,
            height,
            LR_SHARED,
        )
    }
}

/// The large and the small icon for a window shown at `dpi`; null when the exe has none.
pub(super) fn pair(dpi: u32) -> (HICON, HICON) {
    let (big, small) = unsafe {
        (
            (
                GetSystemMetricsForDpi(SM_CXICON, dpi),
                GetSystemMetricsForDpi(SM_CYICON, dpi),
            ),
            (
                GetSystemMetricsForDpi(SM_CXSMICON, dpi),
                GetSystemMetricsForDpi(SM_CYSMICON, dpi),
            ),
        )
    };
    (load(big.0, big.1), load(small.0, small.1))
}

pub(super) fn apply(hwnd: HWND, dpi: u32) {
    let (big, small) = pair(dpi);
    for (kind, icon) in [(ICON_BIG, big), (ICON_SMALL, small)] {
        if !icon.is_null() {
            unsafe { SendMessageW(hwnd, WM_SETICON, kind as usize, icon as isize) };
        }
    }
}
