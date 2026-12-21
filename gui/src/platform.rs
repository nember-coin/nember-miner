// Copyright (c) 2026 Nember developers
// Distributed under the MIT software license, see the accompanying
// file LICENSE or http://www.opensource.org/licenses/mit-license.php.

//! The few things that differ per system: hiding the miner's console,
//! tying the miner to this program, one window at a time, start with Windows,
//! and opening links in the browser.

use std::process::{Child, Command};

/// Links open only to Nember's own sites, even if a downloaded file asked otherwise.
pub fn allowed_url(url: &str) -> bool {
    // the pages of the pools in the built-in list, exactly as written there
    if crate::pools::POOLS.iter().any(|p| p.page == url) {
        return true;
    }
    ["https://nember.org/", "https://explorer.nember.org/", "https://github.com/nember-coin/", "https://discord.gg/"]
        .iter()
        .any(|p| url.starts_with(p))
        && !url.chars().any(|c| c.is_whitespace() || c == '"' || c == '\\' || c.is_control())
        // "/nember-coin/../someone-else" would leave the allowed path once the browser tidies it.
        && !url.contains("..")
        && !url.to_ascii_lowercase().contains("%2e")
}

#[cfg(windows)]
mod imp {
    use super::*;
    use std::ffi::c_void;
    use std::os::windows::ffi::OsStrExt;
    use std::os::windows::io::AsRawHandle;
    use std::os::windows::process::CommandExt;
    use windows_sys::Win32::Foundation::{CloseHandle, ERROR_ALREADY_EXISTS, GetLastError, HANDLE};
    use windows_sys::Win32::System::JobObjects::{
        AssignProcessToJobObject, CreateJobObjectW, JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE, JOBOBJECT_EXTENDED_LIMIT_INFORMATION,
        JobObjectExtendedLimitInformation, SetInformationJobObject,
    };
    use windows_sys::Win32::System::Registry::{HKEY_CURRENT_USER, REG_SZ, RRF_RT_REG_SZ, RegDeleteKeyValueW, RegGetValueW, RegSetKeyValueW};
    use windows_sys::Win32::System::Threading::CreateMutexW;
    use windows_sys::Win32::UI::Shell::ShellExecuteW;
    use windows_sys::Win32::UI::WindowsAndMessaging::{MB_ICONINFORMATION, MB_OK, MessageBoxW, SW_SHOWNORMAL};

    const CREATE_NO_WINDOW: u32 = 0x0800_0000;
    const CREATE_NEW_CONSOLE: u32 = 0x0000_0010;
    const RUN_KEY: &str = r"Software\Microsoft\Windows\CurrentVersion\Run";
    const RUN_NAME: &str = "Nember Miner";

    fn wide(s: &str) -> Vec<u16> {
        std::ffi::OsStr::new(s).encode_wide().chain(std::iter::once(0)).collect()
    }

    pub fn hide_window(cmd: &mut Command) {
        cmd.creation_flags(CREATE_NO_WINDOW);
    }

    pub fn new_console(cmd: &mut Command) {
        cmd.creation_flags(CREATE_NEW_CONSOLE);
    }

    /// When this handle closes (the window closes, or the program crashes),
    /// Windows ends the miner too.
    pub struct Job(HANDLE);
    unsafe impl Send for Job {}

    impl Job {
        pub fn kill_on_close(child: &Child) -> Job {
            unsafe {
                let job = CreateJobObjectW(std::ptr::null(), std::ptr::null());
                if job.is_null() {
                    return Job(job);
                }
                let mut info: JOBOBJECT_EXTENDED_LIMIT_INFORMATION = std::mem::zeroed();
                info.BasicLimitInformation.LimitFlags = JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE;
                SetInformationJobObject(
                    job,
                    JobObjectExtendedLimitInformation,
                    &info as *const _ as *const c_void,
                    std::mem::size_of::<JOBOBJECT_EXTENDED_LIMIT_INFORMATION>() as u32,
                );
                AssignProcessToJobObject(job, child.as_raw_handle() as HANDLE);
                Job(job)
            }
        }
    }

    impl Drop for Job {
        fn drop(&mut self) {
            if !self.0.is_null() {
                unsafe { CloseHandle(self.0) };
            }
        }
    }

    /// Some(guard) for the first window; None when one is already open.
    pub struct Single(HANDLE);
    pub fn single_instance() -> Option<Single> {
        unsafe {
            let h = CreateMutexW(std::ptr::null(), 0, wide("Local\\NemberMinerGUI").as_ptr());
            if GetLastError() == ERROR_ALREADY_EXISTS {
                if !h.is_null() {
                    CloseHandle(h);
                }
                None
            } else {
                Some(Single(h))
            }
        }
    }
    impl Drop for Single {
        fn drop(&mut self) {
            if !self.0.is_null() {
                unsafe { CloseHandle(self.0) };
            }
        }
    }

    pub fn message(text: &str) {
        unsafe {
            MessageBoxW(std::ptr::null_mut(), wide(text).as_ptr(), wide("Nember Miner").as_ptr(), MB_OK | MB_ICONINFORMATION);
        }
    }

    pub fn open_url(url: &str) {
        if !allowed_url(url) {
            return;
        }
        unsafe {
            ShellExecuteW(std::ptr::null_mut(), wide("open").as_ptr(), wide(url).as_ptr(), std::ptr::null(), std::ptr::null(), SW_SHOWNORMAL);
        }
    }

    /// Is this point (in physical pixels) on a connected monitor?
    pub fn on_screen(x: i32, y: i32) -> bool {
        use windows_sys::Win32::Foundation::POINT;
        use windows_sys::Win32::Graphics::Gdi::{MONITOR_DEFAULTTONULL, MonitorFromPoint};
        unsafe { !MonitorFromPoint(POINT { x, y }, MONITOR_DEFAULTTONULL).is_null() }
    }

    pub const AUTOSTART_SUPPORTED: bool = true;

    pub fn autostart_enabled() -> bool {
        let mut size: u32 = 0;
        unsafe {
            RegGetValueW(HKEY_CURRENT_USER, wide(RUN_KEY).as_ptr(), wide(RUN_NAME).as_ptr(), RRF_RT_REG_SZ, std::ptr::null_mut(), std::ptr::null_mut(), &mut size) == 0
        }
    }

    /// True when "start with Windows" is on but starts a launcher in another
    /// folder (an older version that was unpacked somewhere else).
    pub fn autostart_points_elsewhere() -> bool {
        let Ok(exe) = std::env::current_exe() else { return false };
        let mut buf = vec![0u16; 2048];
        let mut size = (buf.len() * 2) as u32;
        let ok = unsafe {
            RegGetValueW(HKEY_CURRENT_USER, wide(RUN_KEY).as_ptr(), wide(RUN_NAME).as_ptr(), RRF_RT_REG_SZ, std::ptr::null_mut(), buf.as_mut_ptr() as *mut c_void, &mut size) == 0
        };
        if !ok {
            return false;
        }
        let len = buf.iter().position(|&c| c == 0).unwrap_or(buf.len());
        let value = String::from_utf16_lossy(&buf[..len]);
        let want = format!("\"{}\"", exe.display());
        !value.to_lowercase().starts_with(&want.to_lowercase())
    }

    /// Adds or removes the "start with Windows" entry for this user only.
    pub fn set_autostart(on: bool) -> bool {
        unsafe {
            if on {
                let Ok(exe) = std::env::current_exe() else { return false };
                let value = wide(&format!("\"{}\" --autostart", exe.display()));
                RegSetKeyValueW(
                    HKEY_CURRENT_USER,
                    wide(RUN_KEY).as_ptr(),
                    wide(RUN_NAME).as_ptr(),
                    REG_SZ,
                    value.as_ptr() as *const c_void,
                    (value.len() * 2) as u32,
                ) == 0
            } else {
                let r = RegDeleteKeyValueW(HKEY_CURRENT_USER, wide(RUN_KEY).as_ptr(), wide(RUN_NAME).as_ptr());
                r == 0 || r == 2 // 2 = it was not there
            }
        }
    }
}

#[cfg(not(windows))]
mod imp {
    use super::*;

    pub fn hide_window(_: &mut Command) {}
    pub fn new_console(_: &mut Command) {}
    pub struct Job;
    impl Job {
        pub fn kill_on_close(_: &Child) -> Job {
            Job
        }
    }
    pub struct Single;
    pub fn single_instance() -> Option<Single> {
        Some(Single)
    }
    pub fn message(text: &str) {
        eprintln!("{text}");
    }
    pub fn open_url(url: &str) {
        if allowed_url(url) {
            let _ = Command::new("xdg-open").arg(url).spawn();
        }
    }
    pub fn on_screen(_: i32, _: i32) -> bool {
        true
    }
    pub const AUTOSTART_SUPPORTED: bool = false;
    pub fn autostart_enabled() -> bool {
        false
    }
    pub fn set_autostart(_: bool) -> bool {
        false
    }
    pub fn autostart_points_elsewhere() -> bool {
        false
    }
}

pub use imp::*;

#[cfg(test)]
mod tests {
    use super::allowed_url;

    #[test]
    fn only_nember_links_open() {
        assert!(allowed_url("https://nember.org/docs/mining/"));
        assert!(allowed_url("https://github.com/nember-coin/nember-miner/releases/latest"));
        assert!(allowed_url("https://explorer.nember.org/address/Nabc"));
        assert!(!allowed_url("https://evil.example/nember.org/"));
        assert!(!allowed_url("http://nember.org/"));
        assert!(!allowed_url("https://github.com/someone-else/miner"));
        assert!(!allowed_url("https://nember.org/\" & calc"));
        assert!(!allowed_url("file:///C:/Windows/system32/calc.exe"));
        assert!(!allowed_url("https://github.com/nember-coin/../someone-else/miner"));
        assert!(!allowed_url("https://github.com/nember-coin/%2E%2E/someone-else/miner"));
        assert!(!allowed_url("https://github.com/nember-coin/\\..\\someone-else"));
        assert!(!allowed_url("https://github.com/nember-coinx/miner"));
    }
}
