#![cfg(windows)]

use std::ffi::OsStr;
use std::os::windows::ffi::OsStrExt;
use std::ptr::null_mut;
use windows_sys::Win32::UI::Shell::ExtractIconExW;
use windows_sys::Win32::UI::WindowsAndMessaging::DestroyIcon;

fn exe_path() -> Vec<u16> {
    OsStr::new(env!("CARGO_BIN_EXE_mittens"))
        .encode_wide()
        .chain(Some(0))
        .collect()
}

#[test]
fn the_program_carries_exactly_one_icon() {
    let count = unsafe { ExtractIconExW(exe_path().as_ptr(), -1, null_mut(), null_mut(), 0) };
    assert_eq!(count, 1);
}

#[test]
fn the_icon_can_be_read_at_the_large_and_the_small_size() {
    let (mut large, mut small) = (null_mut(), null_mut());
    unsafe { ExtractIconExW(exe_path().as_ptr(), 0, &mut large, &mut small, 1) };
    assert!(!large.is_null(), "no large icon");
    assert!(!small.is_null(), "no small icon");
    unsafe {
        DestroyIcon(large);
        DestroyIcon(small);
    }
}
