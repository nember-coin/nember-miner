// Copyright (c) 2026 Nember developers
// Distributed under the MIT software license, see the accompanying
// file LICENSE or http://www.opensource.org/licenses/mit-license.php.

//! The few things that differ per system: hiding the miner's console,
//! tying the miner to this program, one window at a time, start with Windows,
//! and opening links in the browser.

use crate::history::{Time, date};
use std::process::{Child, Command};

/// Where a too old graphics driver is replaced. NVIDIA sends on to the user's own country.
pub const DRIVER_PAGE: &str = "https://www.nvidia.com/drivers/";

/// Links open only to Nember's own sites, even if a downloaded file asked otherwise.
pub fn allowed_url(url: &str) -> bool {
    // the driver page and the pages of the pools in the built-in list, exactly as written there
    if url == DRIVER_PAGE || crate::pools::POOLS.iter().any(|p| p.page == url) {
        return true;
    }
    // where a Telegram bot is made, and the chat with the user's own bot
    if url == crate::phone::BOTFATHER {
        return true;
    }
    if let Some((bot, code)) = url.strip_prefix("https://t.me/").and_then(|r| r.split_once("?start=")) {
        return [bot, code].iter().all(|w| !w.is_empty() && w.chars().all(|c| c.is_ascii_alphanumeric() || c == '_'));
    }
    ["https://nember.org/", "https://explorer.nember.org/", "https://github.com/nember-coin/", "https://discord.gg/"]
        .iter()
        .any(|p| url.starts_with(p))
        && !url.chars().any(|c| c.is_whitespace() || c == '"' || c == '\\' || c.is_control())
        // "/nember-coin/../someone-else" would leave the allowed path once the browser tidies it.
        && !url.contains("..")
        && !url.to_ascii_lowercase().contains("%2e")
}

/// `"C:\\Folder\\Nember Miner GUI.exe" --autostart` → the program in it.
#[cfg_attr(not(windows), allow(dead_code))]
fn started_by(entry: &str) -> String {
    let e = entry.trim();
    match e.strip_prefix('"') {
        Some(rest) => rest.split('"').next().unwrap_or_default().to_string(),
        None => e.trim_end_matches("--autostart").trim_end().to_string(),
    }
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
    // The test build must not touch the entry of a real one.
    const RUN_NAME: &str = if cfg!(feature = "test-hooks") { "Nember Miner test" } else { "Nember Miner" };

    fn wide(s: &str) -> Vec<u16> {
        std::ffi::OsStr::new(s).encode_wide().chain(std::iter::once(0)).collect()
    }

    pub fn hide_window(cmd: &mut Command) {
        cmd.creation_flags(CREATE_NO_WINDOW);
    }

    pub fn new_console(cmd: &mut Command) {
        cmd.creation_flags(CREATE_NEW_CONSOLE);
    }

    /// Presses Ctrl+C in the miner's own console. False when that was not possible.
    pub fn ask_to_stop(child: &Child) -> bool {
        use windows_sys::Win32::System::Console::{AttachConsole, CTRL_C_EVENT, FreeConsole, GenerateConsoleCtrlEvent};
        unsafe {
            if AttachConsole(child.id()) == 0 {
                return false;
            }
            // The key press reaches this program too, perhaps a moment later, and would close it.
            // FreeConsole forgets handler functions, so only this setting is safe here.
            ignore_ctrl_c(true);
            let asked = GenerateConsoleCtrlEvent(CTRL_C_EVENT, 0) != 0;
            FreeConsole();
            asked
        }
    }

    /// A program started while this is on ignores Ctrl+C too: turn it off before starting the miner.
    pub fn ignore_ctrl_c(on: bool) {
        unsafe {
            windows_sys::Win32::System::Console::SetConsoleCtrlHandler(None, on as i32);
        }
    }

    /// When this handle closes (the window closes, or the program crashes),
    /// Windows ends the miner too.
    pub struct Job(HANDLE, bool);
    unsafe impl Send for Job {}

    impl Job {
        pub fn kill_on_close(child: &Child) -> Job {
            unsafe {
                let job = CreateJobObjectW(std::ptr::null(), std::ptr::null());
                if job.is_null() {
                    return Job(job, false);
                }
                let mut info: JOBOBJECT_EXTENDED_LIMIT_INFORMATION = std::mem::zeroed();
                info.BasicLimitInformation.LimitFlags = JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE;
                let set = SetInformationJobObject(
                    job,
                    JobObjectExtendedLimitInformation,
                    &info as *const _ as *const c_void,
                    std::mem::size_of::<JOBOBJECT_EXTENDED_LIMIT_INFORMATION>() as u32,
                ) != 0;
                Job(job, set && AssignProcessToJobObject(job, child.as_raw_handle() as HANDLE) != 0)
            }
        }

        /// False: Windows refused, so after a crash of this program the miner would go on alone.
        pub fn holds(&self) -> bool {
            self.1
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
    // The test build may run next to a real one.
    const SINGLE: &str = if cfg!(feature = "test-hooks") { "Local\\NemberMinerGUItest" } else { "Local\\NemberMinerGUI" };
    pub fn single_instance() -> Option<Single> {
        unsafe {
            let h = CreateMutexW(std::ptr::null(), 0, wide(SINGLE).as_ptr());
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

    /// The clock on the wall.
    pub fn local_time() -> Time {
        use windows_sys::Win32::System::SystemInformation::GetLocalTime;
        let t = unsafe {
            let mut t = std::mem::zeroed();
            GetLocalTime(&mut t);
            t
        };
        Time { date: date(t.wYear as i64, t.wMonth as i64, t.wDay as i64), minute: t.wHour * 60 + t.wMinute }
    }

    pub const KEEPS_AWAKE: bool = true;

    /// False when the user turned animations off in Windows.
    pub fn animations() -> bool {
        use windows_sys::Win32::UI::WindowsAndMessaging::{SPI_GETCLIENTAREAANIMATION, SystemParametersInfoW};
        let mut on: windows_sys::core::BOOL = 1;
        let ok = unsafe { SystemParametersInfoW(SPI_GETCLIENTAREAANIMATION, 0, (&raw mut on).cast(), 0) };
        ok == 0 || on != 0
    }

    /// Gives the bar above the window the colours of the page. Left to itself, Windows 11 can
    /// keep a light bar with white buttons on it. Older systems do not know the colours and
    /// ignore them. For all windows of the calling thread.
    pub fn title_bar(light: bool, back: [u8; 3], ink: [u8; 3]) {
        use windows_sys::Win32::Foundation::{HWND, LPARAM};
        use windows_sys::Win32::Graphics::Dwm::{DWMWA_CAPTION_COLOR, DWMWA_TEXT_COLOR, DWMWA_USE_IMMERSIVE_DARK_MODE, DwmSetWindowAttribute};
        use windows_sys::Win32::System::Threading::GetCurrentThreadId;
        use windows_sys::Win32::UI::WindowsAndMessaging::EnumThreadWindows;
        unsafe extern "system" fn paint(window: HWND, values: LPARAM) -> windows_sys::core::BOOL {
            unsafe {
                for (name, value) in &*(values as *const [(i32, u32); 3]) {
                    DwmSetWindowAttribute(window, *name as _, (value as *const u32).cast(), 4);
                }
            }
            1
        }
        let color = |[r, g, b]: [u8; 3]| u32::from_le_bytes([r, g, b, 0]);
        let values = [
            (DWMWA_USE_IMMERSIVE_DARK_MODE as i32, u32::from(!light)),
            (DWMWA_CAPTION_COLOR as i32, color(back)),
            (DWMWA_TEXT_COLOR as i32, color(ink)),
        ];
        unsafe { EnumThreadWindows(GetCurrentThreadId(), Some(paint), &raw const values as LPARAM) };
    }

    /// Cuts this thread's window of that name to a circle: what is behind its corners can be
    /// clicked, and Windows draws no square shadow around it. Does nothing when it is cut already.
    pub fn round_window(name: &str) {
        use windows_sys::Win32::Foundation::{HWND, LPARAM, POINT, RECT};
        use windows_sys::Win32::Graphics::Gdi::{ClientToScreen, CreateEllipticRgn, DeleteObject, GetWindowRgnBox, SetWindowRgn};
        use windows_sys::Win32::System::Threading::GetCurrentThreadId;
        use windows_sys::Win32::UI::WindowsAndMessaging::{EnumThreadWindows, GetClientRect, GetWindowRect, GetWindowTextW};
        unsafe extern "system" fn cut(window: HWND, name: LPARAM) -> windows_sys::core::BOOL {
            unsafe {
                let mut text = [0u16; 64];
                let n = GetWindowTextW(window, text.as_mut_ptr(), text.len() as i32).max(0) as usize;
                if String::from_utf16_lossy(&text[..n]) != *(name as *const &str) {
                    return 1;
                }
                let (mut outer, mut inner, mut old): (RECT, RECT, RECT) = std::mem::zeroed();
                let mut at = POINT { x: 0, y: 0 };
                if GetWindowRect(window, &mut outer) == 0 || GetClientRect(window, &mut inner) == 0 || inner.right < 1 || ClientToScreen(window, &mut at) == 0 {
                    return 0;
                }
                let (x, y) = (at.x - outer.left, at.y - outer.top);
                let want = [x, y, x + inner.right, y + inner.bottom];
                let had = GetWindowRgnBox(window, &mut old) != 0;
                if had && want.iter().zip([old.left, old.top, old.right, old.bottom]).all(|(a, b)| (a - b).abs() <= 2) {
                    return 0;
                }
                let region = CreateEllipticRgn(want[0], want[1], want[2] + 1, want[3] + 1);
                // from then on the region belongs to Windows
                if !region.is_null() && SetWindowRgn(window, region, 1) == 0 {
                    DeleteObject(region);
                }
                0
            }
        }
        unsafe { EnumThreadWindows(GetCurrentThreadId(), Some(cut), &raw const name as LPARAM) };
    }

    /// While on, the computer does not go to sleep by itself; the screen still may.
    /// Belongs to the calling thread and ends with it, so a crash cannot leave it on.
    pub fn keep_awake(on: bool) {
        use windows_sys::Win32::System::Power::{ES_CONTINUOUS, ES_SYSTEM_REQUIRED, SetThreadExecutionState};
        unsafe { SetThreadExecutionState(if on { ES_CONTINUOUS | ES_SYSTEM_REQUIRED } else { ES_CONTINUOUS }) };
    }

    /// Encrypted by Windows for this user on this computer (DPAPI).
    pub fn protect(data: &[u8]) -> Option<Vec<u8>> {
        dpapi(data, true)
    }

    pub fn unprotect(data: &[u8]) -> Option<Vec<u8>> {
        dpapi(data, false)
    }

    fn dpapi(data: &[u8], seal: bool) -> Option<Vec<u8>> {
        use windows_sys::Win32::Foundation::LocalFree;
        use windows_sys::Win32::Security::Cryptography::{CRYPT_INTEGER_BLOB, CRYPTPROTECT_UI_FORBIDDEN, CryptProtectData, CryptUnprotectData};
        let input = CRYPT_INTEGER_BLOB { cbData: data.len().try_into().ok()?, pbData: data.as_ptr() as *mut u8 };
        let mut out = CRYPT_INTEGER_BLOB { cbData: 0, pbData: std::ptr::null_mut() };
        let null = std::ptr::null();
        unsafe {
            let ok = if seal {
                CryptProtectData(&input, null, null as *const _, null as *const _, null as *const _, CRYPTPROTECT_UI_FORBIDDEN, &mut out)
            } else {
                CryptUnprotectData(&input, std::ptr::null_mut(), null as *const _, null as *const _, null as *const _, CRYPTPROTECT_UI_FORBIDDEN, &mut out)
            };
            if ok == 0 || out.pbData.is_null() {
                return None;
            }
            let v = std::slice::from_raw_parts(out.pbData, out.cbData as usize).to_vec();
            LocalFree(out.pbData as _);
            Some(v)
        }
    }

    pub fn write_private(path: &std::path::Path, data: &[u8]) -> std::io::Result<()> {
        crate::conf::write_atomic(path, data)
    }

    pub const AUTOSTART_SUPPORTED: bool = true;
    pub const CLASSIC_SUPPORTED: bool = true;

    pub fn autostart_enabled() -> bool {
        let mut size: u32 = 0;
        unsafe {
            RegGetValueW(HKEY_CURRENT_USER, wide(RUN_KEY).as_ptr(), wide(RUN_NAME).as_ptr(), RRF_RT_REG_SZ, std::ptr::null_mut(), std::ptr::null_mut(), &mut size) == 0
        }
    }

    /// The other copy of the program when "start with Windows" is on but starts that one
    /// (often an older version that was unpacked somewhere else).
    pub fn autostart_elsewhere() -> Option<std::path::PathBuf> {
        let exe = std::env::current_exe().ok()?;
        let mut buf = vec![0u16; 2048];
        let mut size = (buf.len() * 2) as u32;
        let ok = unsafe {
            RegGetValueW(HKEY_CURRENT_USER, wide(RUN_KEY).as_ptr(), wide(RUN_NAME).as_ptr(), RRF_RT_REG_SZ, std::ptr::null_mut(), buf.as_mut_ptr() as *mut c_void, &mut size) == 0
        };
        let len = buf.iter().position(|&c| c == 0).unwrap_or(buf.len());
        let other = started_by(&String::from_utf16_lossy(&buf[..len]));
        (ok && other.to_lowercase() != exe.to_string_lossy().to_lowercase()).then(|| other.into())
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

    /// There is no window to hide. The miner ends when this program ends, also when it crashes,
    /// as the job object does on Windows. Start it from the main thread: the kernel sends the
    /// signal when the thread that started it is gone.
    pub fn hide_window(cmd: &mut Command) {
        use std::os::unix::process::CommandExt;
        unsafe extern "C" {
            fn prctl(option: i32, ...) -> i32;
        }
        const PR_SET_PDEATHSIG: i32 = 1;
        const SIGTERM: std::ffi::c_ulong = 15;
        unsafe {
            cmd.pre_exec(|| {
                prctl(PR_SET_PDEATHSIG, SIGTERM);
                Ok(())
            });
        }
    }
    pub fn new_console(cmd: &mut Command) {
        hide_window(cmd);
    }
    pub fn ignore_ctrl_c(_: bool) {}
    pub fn ask_to_stop(child: &Child) -> bool {
        unsafe extern "C" {
            fn kill(pid: i32, signal: i32) -> i32;
        }
        const SIGINT: i32 = 2;
        unsafe { kill(child.id() as i32, SIGINT) == 0 }
    }
    pub fn round_window(_: &str) {}
    pub struct Job;
    impl Job {
        pub fn kill_on_close(_: &Child) -> Job {
            Job
        }
        pub fn holds(&self) -> bool {
            true
        }
    }
    /// The system lets go of the lock when the program ends, also after a crash.
    pub struct Single(#[allow(dead_code)] Option<std::fs::File>);
    pub fn single_instance() -> Option<Single> {
        let name = if cfg!(feature = "test-hooks") { "window-test.lock" } else { "window.lock" };
        lock(crate::conf::memory_dir().map(|d| d.join(name)))
    }
    /// None only when another program holds the lock: a folder that cannot be written must not keep the window shut.
    pub(super) fn lock(path: Option<std::path::PathBuf>) -> Option<Single> {
        let file = path.and_then(|p| {
            std::fs::create_dir_all(p.parent()?).ok()?;
            std::fs::OpenOptions::new().create(true).truncate(false).write(true).open(p).ok()
        });
        match file.as_ref().map(|f| f.try_lock()) {
            Some(Err(std::fs::TryLockError::WouldBlock)) => None,
            _ => Some(Single(file)),
        }
    }
    pub fn message(text: &str) {
        eprintln!("{text}");
        // started from an icon, nobody sees the line above
        let _ = Command::new("notify-send").args(["Nember Miner", text]).status();
    }
    pub fn open_url(url: &str) {
        if allowed_url(url) {
            let _ = Command::new("xdg-open").arg(url).spawn();
        }
    }
    pub fn on_screen(_: i32, _: i32) -> bool {
        true
    }
    /// The clock on the wall, from the C library (its `struct tm`).
    pub fn local_time() -> Time {
        use std::ffi::{c_char, c_int, c_long};
        #[repr(C)]
        struct Tm {
            sec: c_int,
            min: c_int,
            hour: c_int,
            mday: c_int,
            mon: c_int,
            year: c_int,
            wday: c_int,
            yday: c_int,
            isdst: c_int,
            gmtoff: c_long,
            zone: *const c_char,
        }
        unsafe extern "C" {
            fn tzset();
            fn localtime_r(time: *const i64, out: *mut Tm) -> *mut Tm;
        }
        let now = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0, |d| d.as_secs() as i64);
        let t = unsafe {
            let mut t: Tm = std::mem::zeroed();
            tzset();
            localtime_r(&now, &mut t);
            t
        };
        Time { date: date(t.year as i64 + 1900, t.mon as i64 + 1, t.mday as i64), minute: (t.hour * 60 + t.min) as u16 }
    }

    /// Not encrypted: the file can be read by this user only (`write_private`).
    pub fn protect(data: &[u8]) -> Option<Vec<u8>> {
        Some(data.to_vec())
    }

    pub fn unprotect(data: &[u8]) -> Option<Vec<u8>> {
        Some(data.to_vec())
    }

    pub fn write_private(path: &std::path::Path, data: &[u8]) -> std::io::Result<()> {
        use std::io::Write;
        use std::os::unix::fs::OpenOptionsExt;
        let tmp = path.with_extension("tmp");
        let _ = std::fs::remove_file(&tmp);
        std::fs::OpenOptions::new().write(true).create_new(true).mode(0o600).open(&tmp)?.write_all(data)?;
        std::fs::rename(&tmp, path)
    }

    pub const KEEPS_AWAKE: bool = false;
    pub fn keep_awake(_: bool) {}
    pub fn animations() -> bool {
        true
    }
    pub fn title_bar(_: bool, _: [u8; 3], _: [u8; 3]) {}

    pub const AUTOSTART_SUPPORTED: bool = false;
    /// The miner gets no window of its own here.
    pub const CLASSIC_SUPPORTED: bool = false;
    pub fn autostart_enabled() -> bool {
        false
    }
    pub fn set_autostart(_: bool) -> bool {
        false
    }
    pub fn autostart_elsewhere() -> Option<std::path::PathBuf> {
        None
    }
}

pub use imp::*;

#[cfg(test)]
mod tests {
    use super::allowed_url;

    #[test]
    fn the_clock_reads_a_real_hour() {
        let c = super::local_time().clock();
        assert!(c.day < 7 && c.hour < 24, "{c:?}");
    }

    #[cfg(not(windows))]
    #[test]
    fn one_window_at_a_time() {
        let p = std::env::temp_dir().join(format!("nember-lock-{}", std::process::id()));
        let first = super::imp::lock(Some(p.clone()));
        assert!(first.is_some());
        assert!(super::imp::lock(Some(p.clone())).is_none());
        drop(first);
        assert!(super::imp::lock(Some(p.clone())).is_some());
        assert!(super::imp::lock(Some("/proc/no/such.lock".into())).is_some());
        let _ = std::fs::remove_file(p);
    }

    #[test]
    fn the_program_in_an_autostart_entry() {
        for entry in [r#""C:\A b\Nember Miner GUI.exe" --autostart"#, r"C:\A b\Nember Miner GUI.exe --autostart", r#" "C:\A b\Nember Miner GUI.exe""#] {
            assert_eq!(super::started_by(entry), r"C:\A b\Nember Miner GUI.exe");
        }
        assert_eq!(super::started_by(""), "");
    }

    #[test]
    fn only_nember_links_open() {
        assert!(allowed_url("https://nember.org/docs/mining/"));
        assert!(allowed_url("https://github.com/nember-coin/nember-miner/releases/latest"));
        assert!(allowed_url("https://explorer.nember.org/address/Nabc"));
        assert!(allowed_url(super::DRIVER_PAGE));
        assert!(!allowed_url("https://www.nvidia.com/drivers/other"));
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

    /// The program connects only to addresses that are built in or typed by the user. It
    /// never looks around in the network for devices: that needs one of these words.
    #[test]
    fn nothing_searches_the_network() {
        let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR"));
        let mut talks = Vec::new();
        for f in std::fs::read_dir(root.join("src")).unwrap() {
            let f = f.unwrap();
            let name = f.file_name().into_string().unwrap();
            let text = std::fs::read_to_string(f.path()).unwrap();
            let code = text.split("\nmod tests").next().unwrap().split("\npub mod tests").next().unwrap();
            for word in ["UdpSocket", "socket2", "multicast", "broadcast", "mdns", "ssdp", "0.0.0.0", "255.255", "arp.exe"] {
                assert!(!code.to_ascii_lowercase().contains(&word.to_ascii_lowercase()), "{name}: {word}");
            }
            if ["TcpStream::", "TcpListener::", "ureq::Agent", "to_socket_addrs"].iter().any(|w| code.contains(w)) {
                talks.push(name);
            }
        }
        talks.sort();
        // a new file here: write into the privacy text (privacy_* in lang/) what it sends
        assert_eq!(talks, ["blocks.rs", "homeassistant.rs", "miner.rs", "notify.rs", "pools.rs", "readings.rs", "update.rs", "web.rs"]);
        let lock = std::fs::read_to_string(root.join("Cargo.lock")).unwrap();
        for name in lock.lines().filter_map(|l| l.strip_prefix("name = ")) {
            assert!(!["mdns", "zeroconf", "ssdp", "upnp", "igd", "pcap", "pnet"].iter().any(|w| name.contains(w)), "{name}");
        }
    }
}
