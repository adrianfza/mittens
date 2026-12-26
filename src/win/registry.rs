//! Writes and removes the "Open mittens here" entry of Explorer, for this user only.

use crate::explorer;
use windows_sys::Win32::Foundation::{ERROR_FILE_NOT_FOUND, ERROR_SUCCESS, WIN32_ERROR};
use windows_sys::Win32::System::Registry::{
    HKEY_CURRENT_USER, REG_SZ, RegDeleteTreeW, RegSetKeyValueW,
};

fn wide(text: &str) -> Vec<u16> {
    text.encode_utf16().chain(Some(0)).collect()
}

fn check(code: WIN32_ERROR) -> Result<(), String> {
    match code {
        ERROR_SUCCESS => Ok(()),
        code => Err(std::io::Error::from_raw_os_error(code as i32).to_string()),
    }
}

pub(super) fn add_menu(exe: &str) -> Result<(), String> {
    for (key, name, value) in explorer::values(exe) {
        let (key, name, value) = (wide(&key), wide(name), wide(&value));
        check(unsafe {
            RegSetKeyValueW(
                HKEY_CURRENT_USER,
                key.as_ptr(),
                name.as_ptr(),
                REG_SZ,
                value.as_ptr().cast(),
                (value.len() * 2) as u32,
            )
        })?;
    }
    Ok(())
}

pub(super) fn remove_menu() -> Result<(), String> {
    for key in explorer::KEYS {
        let key = wide(key);
        match unsafe { RegDeleteTreeW(HKEY_CURRENT_USER, key.as_ptr()) } {
            ERROR_FILE_NOT_FOUND => {}
            code => check(code)?,
        }
    }
    Ok(())
}
