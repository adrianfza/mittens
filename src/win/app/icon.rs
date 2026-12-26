//! The program icon, taken from the resource `build.rs` links in.

use super::*;
use crate::resource::ICON_ID;
use alacritty_terminal::vte::ansi::Rgb;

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

/// The program icon `size` pixels square on a `back` colored ground, as `0xRRGGBB` values row
/// by row; empty when the exe has no icon.
pub(super) fn pixels(size: i32, back: Rgb) -> Vec<u32> {
    let mut out = Vec::new();
    let size = size.clamp(1, 256);
    unsafe {
        let icon = LoadImageW(
            GetModuleHandleW(null()),
            ICON_ID as usize as *const u16,
            IMAGE_ICON,
            size,
            size,
            0,
        );
        if icon.is_null() {
            return out;
        }
        let dc = CreateCompatibleDC(null_mut());
        let mut info: BITMAPINFO = std::mem::zeroed();
        info.bmiHeader.biSize = size_of::<BITMAPINFOHEADER>() as u32;
        info.bmiHeader.biWidth = size;
        info.bmiHeader.biHeight = -size;
        info.bmiHeader.biPlanes = 1;
        info.bmiHeader.biBitCount = 32;
        info.bmiHeader.biCompression = BI_RGB;
        let mut bits = null_mut();
        let bitmap = CreateDIBSection(dc, &info, DIB_RGB_COLORS, &mut bits, null_mut(), 0);
        if !bitmap.is_null() && !bits.is_null() {
            let buffer = std::slice::from_raw_parts_mut(bits as *mut u32, (size * size) as usize);
            buffer.fill(u32::from(back.r) << 16 | u32::from(back.g) << 8 | u32::from(back.b));
            let old = SelectObject(dc, bitmap);
            if DrawIconEx(dc, 0, 0, icon, size, size, 0, null_mut(), DI_NORMAL) != 0 {
                GdiFlush();
                out = buffer.iter().map(|p| p & 0x00ff_ffff).collect();
            }
            SelectObject(dc, old);
            DeleteObject(bitmap);
        }
        DeleteDC(dc);
        DestroyIcon(icon);
    }
    out
}

pub(super) fn apply(hwnd: HWND, dpi: u32) {
    let (big, small) = pair(dpi);
    for (kind, icon) in [(ICON_BIG, big), (ICON_SMALL, small)] {
        if !icon.is_null() {
            unsafe { SendMessageW(hwnd, WM_SETICON, kind as usize, icon as isize) };
        }
    }
}
