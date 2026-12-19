//! Reads the current folder of another process from its own memory.

use crate::cwd;
use std::path::PathBuf;
use windows_sys::Wdk::System::Threading::{NtQueryInformationProcess, ProcessBasicInformation};
use windows_sys::Win32::Foundation::{CloseHandle, HANDLE};
use windows_sys::Win32::System::Diagnostics::Debug::ReadProcessMemory;
use windows_sys::Win32::System::Threading::{
    OpenProcess, PROCESS_QUERY_LIMITED_INFORMATION, PROCESS_VM_READ,
};

const PROCESS_WOW64_INFORMATION: i32 = 26;
const PEB_PROCESS_PARAMETERS: usize = 0x20;
const PARAMETERS_CURRENT_DIRECTORY: usize = 0x38;
const MAX_BYTES: usize = 32 * 1024;

#[repr(C)]
#[derive(Default)]
struct BasicInformation {
    exit_status: i32,
    peb: usize,
    affinity: usize,
    priority: i32,
    id: usize,
    parent: usize,
}

struct Process(HANDLE);

impl Drop for Process {
    fn drop(&mut self) {
        unsafe { CloseHandle(self.0) };
    }
}

impl Process {
    fn open(pid: u32) -> Option<Process> {
        let handle =
            unsafe { OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION | PROCESS_VM_READ, 0, pid) };
        (!handle.is_null()).then_some(Process(handle))
    }

    fn read(&self, address: usize, out: &mut [u8]) -> Option<()> {
        let mut got = 0usize;
        let ok = unsafe {
            ReadProcessMemory(
                self.0,
                address as *const _,
                out.as_mut_ptr().cast(),
                out.len(),
                &mut got,
            )
        };
        (ok != 0 && got == out.len()).then_some(())
    }

    fn read_pointer(&self, address: usize) -> Option<usize> {
        let mut raw = [0u8; 8];
        self.read(address, &mut raw)?;
        usize::try_from(u64::from_le_bytes(raw)).ok()
    }

    fn query<T: Default>(&self, class: i32) -> Option<T> {
        let mut value = T::default();
        let mut returned = 0u32;
        let status = unsafe {
            NtQueryInformationProcess(
                self.0,
                class,
                (&mut value as *mut T).cast(),
                size_of::<T>() as u32,
                &mut returned,
            )
        };
        (status >= 0).then_some(value)
    }

    fn is_32_bit(&self) -> bool {
        self.query::<usize>(PROCESS_WOW64_INFORMATION)
            .is_none_or(|peb32| peb32 != 0)
    }
}

/// The folder process `pid` is in, as Windows keeps it for that process; `None` when it cannot
/// be read (the process is gone, runs as someone else, or is 32-bit).
pub fn current_dir(pid: u32) -> Option<PathBuf> {
    if cfg!(not(target_pointer_width = "64")) {
        return None;
    }
    let process = Process::open(pid)?;
    if process.is_32_bit() {
        return None;
    }
    let info = process.query::<BasicInformation>(ProcessBasicInformation)?;
    let parameters = process.read_pointer(info.peb + PEB_PROCESS_PARAMETERS)?;
    let mut header = [0u8; 16];
    process.read(parameters + PARAMETERS_CURRENT_DIRECTORY, &mut header)?;
    let (length, address) = cwd::unicode_string(&header)?;
    if length > MAX_BYTES {
        return None;
    }
    let mut text = vec![0u8; length];
    process.read(address, &mut text)?;
    cwd::from_utf16_le(&text)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::process::{Command, Stdio};

    fn same_folder(a: &std::path::Path, b: &std::path::Path) -> bool {
        let spelled = |p: &std::path::Path| {
            let real = std::fs::canonicalize(p).unwrap_or_else(|_| p.to_path_buf());
            real.to_string_lossy()
                .trim_start_matches(r"\\?\")
                .trim_end_matches('\\')
                .to_ascii_lowercase()
        };
        spelled(a) == spelled(b)
    }

    #[test]
    fn it_reads_its_own_folder() {
        let ours = std::env::current_dir().unwrap();
        let read = current_dir(std::process::id()).expect("own folder");
        assert!(same_folder(&read, &ours), "{read:?} vs {ours:?}");
    }

    #[test]
    fn it_reads_the_folder_of_a_child() {
        let dir = std::env::temp_dir();
        let mut child = Command::new("cmd")
            .args(["/C", "pause"])
            .current_dir(&dir)
            .stdin(Stdio::piped())
            .stdout(Stdio::null())
            .spawn()
            .expect("cmd starts");
        let mut read = None;
        for _ in 0..50 {
            read = current_dir(child.id());
            if read.is_some() {
                break;
            }
            std::thread::sleep(std::time::Duration::from_millis(40));
        }
        let _ = child.kill();
        let _ = child.wait();
        let read = read.expect("child folder");
        assert!(same_folder(&read, &dir), "{read:?} vs {dir:?}");
    }

    #[test]
    fn a_process_that_is_gone_gives_nothing() {
        let mut child = Command::new("cmd").args(["/C", "exit"]).spawn().unwrap();
        let pid = child.id();
        child.wait().unwrap();
        assert_eq!(current_dir(pid), None);
    }

    #[test]
    fn a_made_up_process_gives_nothing() {
        assert_eq!(current_dir(0xffff_fff0), None);
    }
}
