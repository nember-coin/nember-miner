// Copyright (c) 2026 Nember developers
// Distributed under the MIT software license, see the accompanying
// file LICENSE or http://www.opensource.org/licenses/mit-license.php.

//! Runs nember-miner as a child process: the same program and arguments as
//! start-mining.bat. The log is read from its output, the status from its
//! read-only API on 127.0.0.1. The miner is tied to this program (a Windows
//! job object), so it never keeps running after the window is closed.

use std::collections::VecDeque;
use std::io::{BufRead, BufReader, Read, Write};
use std::net::{TcpListener, TcpStream};
use std::path::Path;
use std::process::{Child, Command, Stdio};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

pub const LOG_LINES: usize = 1000;
pub const MINER_EXE: &str = if cfg!(windows) { "nember-miner.exe" } else { "nember-miner" };

/// Something the log says that a beginner should be told in plain words.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Hint {
    NoGpu,
    Driver,
    Memory,
    NoNet,
    Auth,
    WrongResults,
}

impl Hint {
    pub fn key(self) -> &'static str {
        match self {
            Hint::NoGpu => "hint_no_gpu",
            Hint::Driver => "hint_driver",
            Hint::Memory => "hint_memory",
            Hint::NoNet => "hint_no_net",
            Hint::Auth => "hint_auth",
            Hint::WrongResults => "hint_wrong_results",
        }
    }
    /// Restarting cannot help with these.
    pub fn fatal(self) -> bool {
        matches!(self, Hint::NoGpu | Hint::Driver | Hint::Auth)
    }
}

/// This many wrong results in a row mean the card's work is lost, although the speed looks
/// normal. A single one now and then is harmless.
const WRONG_IN_A_ROW: u32 = 5;

/// The miner checks each result of the card on the CPU (libethcore/Farm.cpp) and never sends
/// a wrong one to the pool, so neither the speed nor the share numbers show it.
fn is_wrong_result(line: &str) -> bool {
    line.contains("gave incorrect result")
}

/// The pool answered a share. It passed the check on the CPU, so the card calculates right.
fn is_share_answer(line: &str) -> bool {
    line.contains("**Accepted") || line.contains("**Rejected")
}

/// Maps a miner log line to a hint. The texts come from the miner's own sources
/// (kawpowminer/main.cpp, libethash-cuda/CUDAMiner.cpp, EthStratumClient.cpp).
pub fn hint_for(line: &str) -> Option<Hint> {
    let l = line.to_ascii_lowercase();
    if l.contains("no usable mining devices") {
        Some(Hint::NoGpu)
    } else if l.contains("insufficient cuda driver") || l.contains("unsupported_ptx_version") {
        // the second: a driver of the same CUDA generation, but older than the kernel compiler
        Some(Hint::Driver)
    } else if l.contains("insufficient gpu memory") || l.contains("insufficient memory") || l.contains("out of memory") {
        Some(Hint::Memory)
    } else if l.contains("worker ") && l.contains("not authorized") {
        Some(Hint::Auth)
    } else if l.contains("could not resolve host") || l.contains("no more ip addresses") || l.contains("no connection. suspend") {
        Some(Hint::NoNet)
    } else {
        None
    }
}

/// True for a line that shows the pool reached again: the miner logged in or a share was
/// accepted. A short network break ("No connection. Suspend mining ...") is then over, and
/// its hint goes away instead of staying until the next start.
pub fn pool_reached(line: &str) -> bool {
    let l = line.to_ascii_lowercase();
    l.contains("authorized worker") || l.contains("**accepted") || l.contains("share accepted")
}

/// The two lines the miner writes each time this launcher asks for its status (every 2 s).
/// A plain miner window has none of them, so they are left out of the details and the
/// copied log. Any other API line (another address, a bad password) is kept.
pub fn is_own_status_poll(line: &str) -> bool {
    line.contains("New API session from 127.0.0.1:") || line.trim_end().ends_with("API : Method miner_getstatdetail requested")
}

/// The miner's status line ends each card with its sensors, `67C 69%` (fan) and sometimes the
/// power glued on (`67C 69%130.017000`). The window shows the temperature in its own box,
/// so the log keeps speed and shares only. Other lines are left as they are.
pub fn without_sensors(line: &str) -> String {
    let body = line.trim_start();
    if !body.starts_with("m ") {
        return line.to_string();
    }
    let digits = |t: &str| !t.is_empty() && t.chars().all(|c| c.is_ascii_digit());
    let is_temp = |t: &str| t.strip_suffix('C').is_some_and(|n| digits(n.strip_prefix('-').unwrap_or(n)));
    let is_fan = |t: &str| t.split_once('%').is_some_and(|(a, b)| digits(a) && b.chars().all(|c| c.is_ascii_digit() || c == '.'));
    let words: Vec<&str> = body.split(' ').collect();
    let mut kept = Vec::with_capacity(words.len());
    let mut i = 0;
    while i < words.len() {
        if is_temp(words[i]) && words.get(i + 1).is_some_and(|w| is_fan(w)) {
            i += 2;
            // From 1.2.9 the power is a word of its own: `67C 69% 130W`
            if words.get(i).is_some_and(|w| w.strip_suffix('W').is_some_and(digits)) {
                i += 1;
            }
            continue;
        }
        kept.push(words[i]);
        i += 1;
    }
    let indent = &line[..line.len() - body.len()];
    format!("{indent}{}", kept.join(" ").trim_end())
}

/// Removes colour codes in case a line still has them.
pub fn strip_ansi(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    let mut it = s.chars().peekable();
    while let Some(c) = it.next() {
        if c == '\u{1b}' {
            if it.peek() == Some(&'[') {
                it.next();
                for c2 in it.by_ref() {
                    if c2.is_ascii_alphabetic() {
                        break;
                    }
                }
            }
        } else {
            out.push(c);
        }
    }
    out
}

#[derive(Default)]
pub struct LogBuf {
    pub lines: VecDeque<String>,
    /// Grows with every line, so the window knows when to redraw.
    pub serial: u64,
    pub hint: Option<Hint>,
    /// When the pool last sent work.
    pub last_job: Option<Instant>,
    wrong_in_a_row: u32,
    /// The log is on the screen, so each new line is worth drawing.
    pub watched: bool,
}

/// "Job: 6ed950df… block 28327 …" from PoolManager. A found share ("Sol: … Job: …") is not new work.
pub fn is_new_job(line: &str) -> bool {
    line.contains("Job: ") && !line.contains("Sol: ")
}

impl LogBuf {
    pub fn push(&mut self, line: String) {
        let line = strip_ansi(&line);
        if is_own_status_poll(&line) {
            return;
        }
        let line = without_sensors(&line);
        if is_new_job(&line) {
            self.last_job = Some(Instant::now());
        }
        // Also a refused login: with backup pools the next pool may accept it.
        if matches!(self.hint, Some(Hint::NoNet | Hint::Auth)) && pool_reached(&line) {
            self.hint = None;
        }
        if is_wrong_result(&line) {
            self.wrong_in_a_row += 1;
        } else if is_share_answer(&line) {
            self.wrong_in_a_row = 0;
            if self.hint == Some(Hint::WrongResults) {
                self.hint = None;
            }
        }
        let wrong = (self.wrong_in_a_row >= WRONG_IN_A_ROW).then_some(Hint::WrongResults);
        if let Some(h) = hint_for(&line).or(wrong) {
            // the more serious hint wins
            if self.hint.is_none_or(|old| !old.fatal()) {
                self.hint = Some(h);
            }
        }
        if self.lines.len() == LOG_LINES {
            self.lines.pop_front();
        }
        self.lines.push_back(line);
        self.serial += 1;
    }

    /// The log as text, with the address shortened so it can be pasted in public.
    pub fn export(&self, address: &str) -> String {
        let mut s = String::new();
        for l in &self.lines {
            s.push_str(l);
            s.push('\n');
        }
        if address.len() >= 12 { s.replace(address, &crate::conf::short_address(address)) } else { s }
    }
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Device {
    pub name: String,
    pub temp_c: u32,
    pub fan_pct: u32,
    pub power_w: f64,
    pub hashrate: f64,
    pub paused: Option<String>,
}

/// At this card temperature the miner pauses mining (`--tstop`) and the window shows it in red.
pub const HOT_C: u32 = 85;
/// The paused card mines again once it has cooled to this (`--tstart`).
pub const COOL_C: u32 = 70;

impl Device {
    /// The miner paused this card because it reached `HOT_C` (libethcore/Miner.cpp, "Overheating").
    pub fn overheated(&self) -> bool {
        self.paused.as_deref().is_some_and(|r| r.contains("Overheating"))
    }

    /// The temperature is at the limit, or the card is paused for heat. A 0 means no sensor.
    pub fn hot(&self) -> bool {
        self.temp_c >= HOT_C || self.overheated()
    }
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Stats {
    pub connected: bool,
    pub hashrate: f64,
    pub accepted: u64,
    pub rejected: u64,
    pub runtime_s: u64,
    pub devices: Vec<Device>,
    /// The pool in use now, as the miner names it (`stratum+tcp://login@host:port`).
    pub uri: String,
}

fn hex(v: &serde_json::Value) -> f64 {
    v.as_str().and_then(|s| u64::from_str_radix(s.trim_start_matches("0x"), 16).ok()).unwrap_or(0) as f64
}

/// Reads the answer of `miner_getstatdetail` (libapicore/ApiServer.cpp).
pub fn parse_stats(json: &str) -> Option<Stats> {
    let v: serde_json::Value = serde_json::from_str(json).ok()?;
    let r = v.get("result")?;
    let shares = &r["mining"]["shares"];
    let devices = r["devices"]
        .as_array()
        .map(|a| {
            a.iter()
                .map(|d| {
                    let s = &d["hardware"]["sensors"];
                    Device {
                        name: d["hardware"]["name"].as_str().unwrap_or("").trim().to_string(),
                        temp_c: s[0].as_u64().unwrap_or(0) as u32,
                        fan_pct: s[1].as_u64().unwrap_or(0) as u32,
                        power_w: s[2].as_f64().unwrap_or(0.0),
                        hashrate: hex(&d["mining"]["hashrate"]),
                        paused: if d["mining"]["paused"].as_bool() == Some(true) {
                            Some(d["mining"]["pause_reason"].as_str().unwrap_or("").to_string())
                        } else {
                            None
                        },
                    }
                })
                .collect()
        })
        .unwrap_or_default();
    Some(Stats {
        connected: r["connection"]["connected"].as_bool().unwrap_or(false),
        hashrate: hex(&r["mining"]["hashrate"]),
        accepted: shares[0].as_u64().unwrap_or(0),
        rejected: shares[1].as_u64().unwrap_or(0),
        runtime_s: r["host"]["runtime"].as_u64().unwrap_or(0),
        devices,
        uri: r["connection"]["uri"].as_str().unwrap_or("").to_string(),
    })
}

fn query_api(port: u16) -> Option<Stats> {
    let mut s = TcpStream::connect_timeout(&std::net::SocketAddr::from(([127, 0, 0, 1], port)), Duration::from_millis(500)).ok()?;
    s.set_read_timeout(Some(Duration::from_secs(2))).ok()?;
    s.write_all(b"{\"id\":1,\"jsonrpc\":\"2.0\",\"method\":\"miner_getstatdetail\"}\n").ok()?;
    let mut line = String::new();
    BufReader::new(s.take(1 << 20)).read_line(&mut line).ok()?;
    parse_stats(&line)
}

/// A free local port for the miner's API.
fn free_port() -> u16 {
    TcpListener::bind("127.0.0.1:0").ok().and_then(|l| l.local_addr().ok()).map(|a| a.port()).unwrap_or(46365)
}

/// `nember-miner --version` prints "nember-miner X.Y.Z"; returns X.Y.Z.
pub fn miner_version(dir: &Path) -> Option<String> {
    if missing_file(dir).is_some() {
        return None;
    }
    let mut cmd = Command::new(dir.join(MINER_EXE));
    cmd.arg("--version").stdin(Stdio::null()).stderr(Stdio::null());
    crate::platform::hide_window(&mut cmd);
    // A miner that never answers (a hanging driver, an antivirus) must not stay behind for ever.
    let mut child = cmd.stdout(Stdio::piped()).spawn().ok()?;
    let _job = crate::platform::Job::kill_on_close(&child);
    if !ends_within(&mut child, VERSION_WAIT) {
        let _ = child.kill();
        return None;
    }
    let mut out = Vec::new();
    child.stdout.take()?.take(4096).read_to_end(&mut out).ok()?;
    let text = String::from_utf8_lossy(&out);
    text.split_whitespace().skip_while(|w| *w != "nember-miner").nth(1).map(|v| v.to_string())
}

pub struct Miner {
    child: Child,
    ended: bool,
    _job: crate::platform::Job,
    stop: Arc<AtomicBool>,
    pub stats: Arc<Mutex<Option<Stats>>>,
    pub started: Instant,
    pub classic: bool,
}

/// The first file the miner in this folder cannot start without. Windows would only say so in its
/// own box, in its own language, and the miner would wait behind that box.
pub fn missing_file(dir: &Path) -> Option<String> {
    let Ok(exe) = std::fs::read(dir.join(MINER_EXE)) else {
        // held by an antivirus is not the same as gone: starting it tells the reason
        return (!dir.join(MINER_EXE).is_file()).then(|| MINER_EXE.to_string());
    };
    missing_library(dir, &exe, &std::env::var_os("PATH").unwrap_or_default())
}

/// NVIDIA's run-time compiler comes in the miner's package. Its name is read from the miner itself,
/// so a miner without it, or with another version, is judged right. A copy on the PATH will do.
fn missing_library(dir: &Path, exe: &[u8], path: &std::ffi::OsStr) -> Option<String> {
    const START: &[u8] = b"nvrtc64_";
    let at = exe.windows(START.len()).position(|w| w == START)?;
    let name = exe[at..].iter().take(40).take_while(|b| b.is_ascii_alphanumeric() || **b == b'_' || **b == b'.').map(|b| *b as char).collect::<String>();
    if !name.ends_with(".dll") {
        return None;
    }
    if !dir.join(&name).is_file() {
        return (!std::env::split_paths(path).any(|p| p.join(&name).is_file())).then_some(name);
    }
    // It loads this one from its own folder; the miner's file does not name it.
    let builtins = std::fs::read_dir(dir).ok()?.flatten().any(|f| {
        let n = f.file_name().to_string_lossy().to_ascii_lowercase();
        n.starts_with("nvrtc-builtins64_") && n.ends_with(".dll")
    });
    (!builtins).then(|| "nvrtc-builtins64_*.dll".to_string())
}

pub enum StartError {
    /// The name of a file the miner needs.
    Missing(String),
    Spawn(String),
}

/// How long a miner may take to finish by itself (it takes about 0.1 s).
const STOP_WAIT: Duration = Duration::from_millis(1500);
/// How long the window waits for a killed miner to be gone. A hanging driver can hold it longer.
const KILL_WAIT: Duration = Duration::from_secs(2);
const VERSION_WAIT: Duration = Duration::from_secs(10);

/// False when the program still runs after that time.
fn ends_within(child: &mut Child, time: Duration) -> bool {
    let asked = Instant::now();
    loop {
        if !matches!(child.try_wait(), Ok(None)) {
            return true;
        }
        if asked.elapsed() >= time {
            return false;
        }
        std::thread::sleep(Duration::from_millis(20));
    }
}

impl Miner {
    pub fn start(dir: &Path, args: &[String], port: u16, classic: bool, log: Arc<Mutex<LogBuf>>, repaint: impl Fn() + Send + Sync + Clone + 'static) -> Result<Miner, StartError> {
        let exe = dir.join(MINER_EXE);
        if let Some(file) = missing_file(dir) {
            return Err(StartError::Missing(file));
        }
        let mut cmd = Command::new(&exe);
        cmd.args(args).current_dir(dir).stdin(Stdio::null());
        // AMD drivers may refuse the 2.5 GB DAG in one buffer without these; NVIDIA ignores them (start-mining.bat).
        cmd.env("GPU_MAX_ALLOC_PERCENT", "100").env("GPU_SINGLE_ALLOC_PERCENT", "100").env("GPU_FORCE_64BIT_PTR", "1");
        if classic {
            crate::platform::new_console(&mut cmd);
        } else {
            cmd.stdout(Stdio::piped()).stderr(Stdio::piped());
            crate::platform::hide_window(&mut cmd);
        }
        crate::platform::ignore_ctrl_c(false);
        let mut child = cmd.spawn().map_err(|e| StartError::Spawn(e.to_string()))?;
        let job = crate::platform::Job::kill_on_close(&child);
        if !job.holds() {
            log.lock().unwrap().push("--- Windows did not tie the miner to this program: if the program crashes, close nember-miner yourself ---".into());
        }
        let stop = Arc::new(AtomicBool::new(false));
        let stats = Arc::new(Mutex::new(None));

        // Log readers: one per output stream. A redraw is asked at most 4 times a second.
        let last_repaint = Arc::new(Mutex::new(Instant::now() - Duration::from_secs(1)));
        let streams: Vec<Box<dyn Read + Send>> = [
            child.stdout.take().map(|s| Box::new(s) as Box<dyn Read + Send>),
            child.stderr.take().map(|s| Box::new(s) as Box<dyn Read + Send>),
        ]
        .into_iter()
        .flatten()
        .collect();
        for stream in streams {
            let log = log.clone();
            let repaint = repaint.clone();
            let last = last_repaint.clone();
            std::thread::spawn(move || {
                let mut r = BufReader::new(stream);
                let mut buf = Vec::new();
                loop {
                    buf.clear();
                    match r.read_until(b'\n', &mut buf) {
                        Ok(0) | Err(_) => break,
                        Ok(_) => {
                            let line = String::from_utf8_lossy(&buf).trim_end().to_string();
                            if line.is_empty() {
                                continue;
                            }
                            {
                                let mut l = log.lock().unwrap();
                                let hint = l.hint;
                                l.push(line);
                                if !l.watched && l.hint == hint {
                                    continue;
                                }
                            }
                            let mut l = last.lock().unwrap();
                            if l.elapsed() >= Duration::from_millis(250) {
                                *l = Instant::now();
                                repaint();
                            }
                        }
                    }
                }
            });
        }

        // Status from the API every 2 seconds.
        {
            let stop = stop.clone();
            let stats = stats.clone();
            std::thread::spawn(move || {
                while !stop.load(Ordering::Relaxed) {
                    let s = query_api(port);
                    let changed = {
                        let mut cur = stats.lock().unwrap();
                        // the running time alone is not news, nor is a part of a watt
                        let still = |s: &Option<Stats>| {
                            s.clone().map(|mut s| {
                                s.runtime_s = 0;
                                s.devices.iter_mut().for_each(|d| d.power_w = d.power_w.round());
                                s
                            })
                        };
                        let changed = still(&cur) != still(&s);
                        if s.is_some() || cur.is_some() {
                            *cur = s;
                        }
                        changed
                    };
                    if changed {
                        repaint();
                    }
                    for _ in 0..20 {
                        if stop.load(Ordering::Relaxed) {
                            return;
                        }
                        std::thread::sleep(Duration::from_millis(100));
                    }
                }
            });
        }

        Ok(Miner { child, ended: false, _job: job, stop, stats, started: Instant::now(), classic })
    }

    pub fn api_port() -> u16 {
        free_port()
    }

    /// None while running, Some(exit code) after it stopped by itself.
    pub fn exited(&mut self) -> Option<i32> {
        match self.child.try_wait() {
            Ok(Some(st)) => Some(st.code().unwrap_or(-1)),
            Ok(None) => None,
            Err(_) => Some(-1),
        }
    }

    pub fn stop(mut self) {
        self.stop.store(true, Ordering::Relaxed);
        self.end();
        // the job object closes here too and takes anything the miner started with it
    }

    /// Asks the miner to finish, so it lets go of the card by itself. Killed in the middle of its work,
    /// the NVIDIA driver writes an error to the Windows log every time. A miner that does not answer is killed.
    fn end(&mut self) {
        if std::mem::replace(&mut self.ended, true) {
            return;
        }
        // While it prepares the card it does not listen for several seconds: then there is nothing to wait for.
        let mining = self.stats.lock().unwrap().as_ref().is_some_and(|s| s.hashrate > 0.0);
        if mining && matches!(self.child.try_wait(), Ok(None)) && crate::platform::ask_to_stop(&self.child) {
            if ends_within(&mut self.child, STOP_WAIT) {
                return;
            }
        }
        let _ = self.child.kill();
        let _ = ends_within(&mut self.child, KILL_WAIT);
    }
}

impl Drop for Miner {
    fn drop(&mut self) {
        self.stop.store(true, Ordering::Relaxed);
        self.end();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[cfg(not(windows))]
    #[test]
    fn a_hanging_program_is_not_waited_for() {
        let mut c = Command::new("sleep").arg("30").spawn().unwrap();
        let t = Instant::now();
        assert!(!ends_within(&mut c, Duration::from_millis(200)) && t.elapsed() < Duration::from_secs(5));
        c.kill().unwrap();
        assert!(ends_within(&mut c, Duration::from_secs(5)));
    }

    #[test]
    fn a_missing_library_is_named() {
        let d = std::env::temp_dir().join(format!("nember-missing-{}", std::process::id()));
        let (own, other) = (d.join("own"), d.join("other"));
        std::fs::create_dir_all(&own).unwrap();
        std::fs::create_dir_all(&other).unwrap();
        let exe = b"MZ..\0nvrtc64_120_0.dll\0KERNEL32.dll\0";
        let nothing = std::ffi::OsStr::new("");
        assert_eq!(missing_file(&own).as_deref(), Some(MINER_EXE));
        assert_eq!(missing_library(&own, exe, nothing).as_deref(), Some("nvrtc64_120_0.dll"));
        // a miner that does not use it
        assert_eq!(missing_library(&own, b"MZ..KERNEL32.dll\0", nothing), None);
        // installed elsewhere on the computer
        std::fs::write(other.join("nvrtc64_120_0.dll"), b"x").unwrap();
        assert_eq!(missing_library(&own, exe, other.as_os_str()), None);
        std::fs::write(own.join("nvrtc64_120_0.dll"), b"x").unwrap();
        assert_eq!(missing_library(&own, exe, nothing).as_deref(), Some("nvrtc-builtins64_*.dll"));
        std::fs::write(own.join("nvrtc-builtins64_128.dll"), b"x").unwrap();
        assert_eq!(missing_library(&own, exe, nothing), None);
        std::fs::remove_dir_all(&d).unwrap();
    }

    #[test]
    fn own_status_polls_are_left_out() {
        assert!(is_own_status_poll(" i 00:05:39 <unknown> New API session from 127.0.0.1:60401"));
        assert!(is_own_status_poll(" i 00:05:39 <unknown> API : Method miner_getstatdetail requested"));
        assert!(!is_own_status_poll(" i 00:05:39 <unknown> New API session from 192.168.1.20:60401"));
        assert!(!is_own_status_poll(" i 00:05:39 <unknown> API : Method miner_restart requested"));
        assert!(!is_own_status_poll(" m 00:05:38 <unknown> 0:01 A5 10.44 Mh - cu0 10.44 65C 66%"));
        let mut log = LogBuf::default();
        log.push(" i 00:05:41 <unknown> New API session from 127.0.0.1:60402".into());
        log.push(" i 00:05:41 <unknown> API : Method miner_getstatdetail requested".into());
        log.push(" cu 00:05:40 cuda-0    Job: 6ed950df... Sol: 0xb2a7 found in 7.20 sec".into());
        assert_eq!(log.lines.len(), 1);
    }

    #[test]
    fn heat_is_read_from_the_api_not_guessed() {
        let d = |t: u32, p: Option<&str>| Device { temp_c: t, paused: p.map(String::from), ..Default::default() };
        assert!(!d(84, None).hot());
        assert!(d(85, None).hot());
        assert!(!d(0, None).hot()); // no sensor: never an alarm
        assert!(d(75, Some("Overheating")).overheated()); // still cooling down
        assert!(!d(90, Some("Insufficient GPU memory")).overheated());
        assert!(d(87, Some("Insufficient GPU memory; Overheating")).overheated());
    }

    #[test]
    fn sensors_are_left_out_of_status_lines() {
        assert_eq!(without_sensors(" m 00:12:02 <unknown> 0:03 A22 10.43 Mh - cu0 10.43 67C 69%"), " m 00:12:02 <unknown> 0:03 A22 10.43 Mh - cu0 10.43");
        assert_eq!(without_sensors(" m 14:00 main 0:10 A9:R1 21.1 Mh - cu0 10.5 65C 65%130.017000 cu1 10.6 0C 0%"), " m 14:00 main 0:10 A9:R1 21.1 Mh - cu0 10.5 cu1 10.6");
        // other lines, even with the same words, stay as they are
        assert_eq!(without_sensors(" m 14:00:01 main      0:10 A9 21.1 Mh - cu0 10.5 65C 65% 130W cu1 10.6 0C 0%"), " m 14:00:01 main      0:10 A9 21.1 Mh - cu0 10.5 cu1 10.6");
        assert_eq!(without_sensors(" i 00:12:01 <unknown> Epoch : 0 Difficulty : 84.05 Mh"), " i 00:12:01 <unknown> Epoch : 0 Difficulty : 84.05 Mh");
        assert_eq!(without_sensors(" i 14:00 main GPU0 at 67C 69%"), " i 14:00 main GPU0 at 67C 69%");
        assert_eq!(without_sensors(" m 00:12:02 <unknown> 0:03 A22 10.43 Mh - cu0 10.43"), " m 00:12:02 <unknown> 0:03 A22 10.43 Mh - cu0 10.43");
    }

    #[test]
    fn hints_from_real_miner_lines() {
        assert_eq!(hint_for(" X 14:02:11 main     Error: No usable mining devices found"), Some(Hint::NoGpu));
        assert_eq!(hint_for("CUDA Error : Insufficient CUDA driver 11040"), Some(Hint::Driver));
        assert_eq!(hint_for(" X 14:02 cuda-0 Mining stopped on this device: GPU error: CUDA error in func compileKernel at line 512 calling cuDriver().cuModuleLoadDataEx(&m_module[slot], ptx, 6, jitOpt, jitOptVal) failed with error CUDA_ERROR_UNSUPPORTED_PTX_VERSION"), Some(Hint::Driver));
        assert_eq!(hint_for(" i 14:02 stratum  Worker not authorized : Invalid address"), Some(Hint::Auth));
        assert_eq!(hint_for(" X 14:02 stratum  Could not resolve host pool.nember.org, Host not found"), Some(Hint::NoNet));
        assert_eq!(hint_for(" X 14:02 cuda     GPU0 Insufficient GPU memory, mining paused"), Some(Hint::Memory));
        assert_eq!(hint_for(" i 14:02 stratum  Share accepted 38 ms"), None);
    }

    #[test]
    fn log_buffer_keeps_last_lines_and_hides_address() {
        let mut b = LogBuf::default();
        for i in 0..(LOG_LINES + 5) {
            b.push(format!("\u{1b}[32mline {i}\u{1b}[0m"));
        }
        assert_eq!(b.lines.len(), LOG_LINES);
        assert_eq!(b.lines.front().unwrap(), "line 5");
        let addr = "NQ7xR2abcdefghijkmnopqrstuvwxWk3Fa";
        b.push(format!("Mining to {addr}.pc1"));
        let out = b.export(addr);
        assert!(!out.contains(addr));
        assert!(out.contains("NQ7x…k3Fa.pc1"));
    }

    #[test]
    fn network_hint_goes_when_the_pool_answers_again() {
        // lines from a real log: a 2 s timeout, reconnect, login and shares
        let mut b = LogBuf::default();
        b.push(" X 21:59:47 <unknown> No response received in 2 seconds.".into());
        b.push(" i 21:59:47 <unknown> No connection. Suspend mining ...".into());
        assert_eq!(b.hint, Some(Hint::NoNet));
        b.push(" i 21:59:47 <unknown> Established connection to pool.nember.org [192.168.1.10:6364]".into());
        assert_eq!(b.hint, Some(Hint::NoNet));
        b.push(" i 21:59:48 <unknown> Authorized worker Nabc.pc1".into());
        assert_eq!(b.hint, None);
        b.push(" i 21:59:49 <unknown> No connection. Suspend mining ...".into());
        b.push(" i 21:59:56 <unknown> **Accepted 143 ms. pool.nember.org [192.168.1.10:6364]".into());
        assert_eq!(b.hint, None);
        // a login refusal is not a login, but a login at a backup pool afterwards clears it
        assert!(!pool_reached(" i 14:02 stratum  Worker not authorized : Invalid address"));
        let mut b = LogBuf::default();
        b.push("Worker not authorized : Invalid address".into());
        b.push(" i 21:59:56 <unknown> **Accepted 143 ms.".into());
        assert_eq!(b.hint, None);
        // the miner's own words, with the login in the middle
        assert_eq!(hint_for(" i 14:02:11 <unknown> Worker Nabc.pc1 not authorized : bad"), Some(Hint::Auth));
        // new work, but not a found share
        assert!(is_new_job(" i 14:02:11 <unknown> Job: 6ed950df... block 28327 pool.mn [1.2.3.4:6601]"));
        assert!(!is_new_job(" cu 00:05:40 cuda-0    Job: 6ed950df... Sol: 0xb2a7 found in 7.20 sec"));
    }

    #[test]
    fn wrong_results_in_a_row_are_told() {
        const WRONG: &str = " X 21:05:16 <unknown> GPU 0 gave incorrect result. Lower overclocking values if it happens frequently.";
        const GOOD: &str = " i 21:06:25 <unknown> **Accepted   0 ms. 127.0.0.1:64495";
        let mut b = LogBuf::default();
        // one now and then is no reason to worry anybody
        for _ in 0..20 {
            b.push(WRONG.into());
            b.push(GOOD.into());
        }
        assert_eq!(b.hint, None);
        for _ in 0..WRONG_IN_A_ROW {
            assert_eq!(b.hint, None);
            b.push(WRONG.into());
            b.push(" m 21:05:20 <unknown> 0:01 A20:F20 15.50 Mh - cu0 15.50".into());
        }
        assert_eq!(b.hint, Some(Hint::WrongResults));
        assert!(!Hint::WrongResults.fatal());
        b.push(GOOD.into());
        assert_eq!(b.hint, None);
    }

    #[test]
    fn fatal_hint_is_kept() {
        let mut b = LogBuf::default();
        b.push("No usable mining devices found".into());
        b.push("No connection. Suspend mining ...".into());
        assert_eq!(b.hint, Some(Hint::NoGpu));
    }

    #[test]
    fn stats_from_api_answer() {
        let j = r#"{"id":1,"jsonrpc":"2.0","result":{"connection":{"connected":true,"switches":1,"uri":"stratum+tcp://x@pool.nember.org:6364"},
          "devices":[{"_index":0,"_mode":"CUDA","hardware":{"name":"NVIDIA GeForce RTX 3050 8.00 GB","pci":"01:00.0","sensors":[61,45,68.2],"type":"GPU"},
          "mining":{"hashrate":"0x006c8b10","pause_reason":null,"paused":false,"segment":["0x1","0x2"],"shares":[12,1,0,30]}}],
          "host":{"name":"pc","runtime":3725,"version":"nember-miner-1.2.7"},
          "mining":{"difficulty":0.25,"epoch":0,"epoch_changes":1,"hashrate":"0x006c8b10","shares":[12,1,0,30]},"monitors":{}}}"#;
        let s = parse_stats(j).unwrap();
        assert!(s.connected);
        assert_eq!((s.accepted, s.rejected, s.runtime_s), (12, 1, 3725));
        assert!((s.hashrate - 7_113_488.0).abs() < 1.0);
        assert_eq!(s.devices[0].name, "NVIDIA GeForce RTX 3050 8.00 GB");
        assert_eq!(s.devices[0].temp_c, 61);
        assert!((s.devices[0].power_w - 68.2).abs() < 0.01);
        assert!(parse_stats("garbage").is_none());
    }

    #[test]
    fn hostile_nesting_is_refused_without_crash() {
        // Deeply nested input must be rejected, not overflow the stack.
        let deep = "[".repeat(100_000) + &"]".repeat(100_000);
        assert!(parse_stats(&deep).is_none());
        let deep_obj = "{\"result\":".repeat(50_000) + "1" + &"}".repeat(50_000);
        assert!(parse_stats(&deep_obj).is_none());
        assert!(crate::blocks::parse(&deep, "Nabc").is_none());
    }
}
