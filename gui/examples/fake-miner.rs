// Copyright (c) 2026 Nember developers
// Distributed under the MIT software license, see the accompanying
// file LICENSE or http://www.opensource.org/licenses/mit-license.php.

//! A stand-in for nember-miner, for testing the GUI without a graphics card.
//! Copy it as `nember-miner.exe` into a test folder next to `Nember Miner GUI.exe`.
//! It prints log lines like the real miner and answers `miner_getstatdetail`
//! on the API port it is given. The computer name chooses what it does:
//!   (anything)  normal: connect, prepare, mine, a share every 5 s
//!   nogpu       "No usable mining devices found", exit 1
//!   driver      "Insufficient CUDA driver", exit 1
//!   crash       mines for 8 s, then exits with code 3
//!   nonet       "Could not resolve host", stays unconnected
//!   auth        "Worker not authorized", stays unconnected
//!   memory      device paused: insufficient memory
//!   hot         80 °C, then 87 °C and paused for heat (8–20 s), cooling at 75 °C
//!               still paused (20–26 s), then 68 °C and mining again
//!   frozen      connected and mining, but no new job after the first
//!   mute        works for 8 s, then gives no status any more
//!   zero        works for 8 s, then calculates nothing
//!   notemp      mines, but tells no temperature
//!   failover    changes to the second pool of its command line after 12 s
//!   spam        200 log lines a second (load test)

use std::io::{BufRead, BufReader, Write};
use std::net::TcpListener;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::Arc;
use std::time::{Duration, Instant};

fn main() {
    let args: Vec<String> = std::env::args().collect();
    if args.iter().any(|a| a == "--version") {
        // FAKE_MINER_HANG=1: never tells its version. FAKE_MINER_VERSION=1.2.6 makes the GUI show the "new version" notice
        if std::env::var("FAKE_MINER_HANG").is_ok() {
            std::thread::sleep(Duration::from_secs(120));
        }
        println!("nember-miner {}", std::env::var("FAKE_MINER_VERSION").unwrap_or_else(|_| "1.2.7".into()));
        return;
    }
    let pool = args.iter().position(|a| a == "-P").and_then(|i| args.get(i + 1)).cloned().unwrap_or_default();
    let login = pool.trim_start_matches("stratum+tcp://").split('@').next().unwrap_or("").to_string();
    let worker = login.split_once('.').map(|(_, w)| w.to_string()).unwrap_or_default();
    let host = pool.rsplit('@').next().unwrap_or("").to_string();
    let port: Option<u16> = args
        .iter()
        .position(|a| a == "--api-bind")
        .and_then(|i| args.get(i + 1))
        .and_then(|b| b.rsplit(':').next())
        .and_then(|p| p.trim_start_matches('-').parse().ok());
    let backup = args.iter().enumerate().filter(|(_, a)| *a == "-P").nth(1).and_then(|(i, _)| args.get(i + 1)).cloned();
    let start = Instant::now();
    let accepted = Arc::new(AtomicU64::new(0));
    let t = || format!("{:02}:{:02}:{:02}", 14, (start.elapsed().as_secs() / 60) % 60, start.elapsed().as_secs() % 60);
    let log = |tag: &str, msg: &str| {
        eprintln!(" {tag} {} {msg}", t());
    };

    log("i", "main     nember-miner 1.2.7 (fake miner for GUI tests)");
    log("i", &format!("main     Mining to {login}"));
    match worker.as_str() {
        "nogpu" => {
            log("X", "main     Error: No usable mining devices found");
            std::process::exit(1);
        }
        "driver" => {
            eprintln!("CUDA Error : Insufficient CUDA driver 11040");
            std::process::exit(1);
        }
        // the real line for a driver that is only a little too old; the miner tries again itself
        "ptx" => log("X", "cuda-0   Mining stopped on this device: GPU error: CUDA error in func compileKernel at line 512 calling cuDriver().cuModuleLoadDataEx(&m_module[slot], ptx, 6, jitOpt, jitOptVal) failed with error CUDA_ERROR_UNSUPPORTED_PTX_VERSION"),
        _ => {}
    }
    log("i", "cuda     GPU0 NVIDIA GeForce RTX 3050 8.00 GB (fake)");

    if let Some(port) = port {
        let accepted = accepted.clone();
        let worker = worker.clone();
        let first = pool.clone();
        std::thread::spawn(move || {
            let Ok(l) = TcpListener::bind(("127.0.0.1", port)) else { return };
            for s in l.incoming().flatten() {
                let mut r = BufReader::new(s.try_clone().unwrap());
                let mut line = String::new();
                if r.read_line(&mut line).is_err() || !line.contains("miner_getstatdetail") {
                    continue;
                }
                let up = start.elapsed().as_secs();
                let connected = up >= 2 && !matches!(worker.as_str(), "nonet" | "auth");
                if worker == "mute" && up >= 8 {
                    continue;
                }
                let idle = worker == "zero" && up >= 8;
                let hashrate: u64 = if idle {
                    0
                } else if connected && up >= 6 { 7_113_488 + (up % 7) * 9_000 } else { 0 };
                let hot = worker == "hot";
                let uri = backup.as_ref().filter(|_| worker == "failover" && up >= 12).unwrap_or(&first);
                let overheated = hot && (8..26).contains(&up);
                let paused = (worker == "memory" && up >= 6) || overheated;
                let acc = accepted.load(Ordering::Relaxed);
                let reason = if overheated { "\"Overheating\"" } else if paused { "\"Insufficient GPU memory\"" } else { "null" };
                let temp = if worker == "notemp" { 0 } else if !hot { 55 + (up.min(60) / 10) } else if up < 8 { 80 } else if up < 20 { 87 } else if up < 26 { 75 } else { 68 };
                let body = format!(
                    r#"{{"id":1,"jsonrpc":"2.0","result":{{"connection":{{"connected":{connected},"switches":1,"uri":"{uri}"}},"devices":[{{"_index":0,"_mode":"CUDA","hardware":{{"name":"NVIDIA GeForce RTX 3050 8.00 GB","pci":"01:00.0","sensors":[{temp},45,{power}],"type":"GPU"}},"mining":{{"hashrate":"0x{hashrate:08x}","pause_reason":{reason},"paused":{paused},"segment":["0x0","0x1"],"shares":[{acc},0,0,3]}}}}],"host":{{"name":"test","runtime":{up},"version":"nember-miner-1.2.7"}},"mining":{{"difficulty":0.25,"epoch":0,"epoch_changes":1,"hashrate":"0x{hashrate:08x}","shares":[{acc},0,0,3]}},"monitors":{{}}}}}}"#,
                    power = if hashrate > 0 { 68.2 } else { 12.0 },
                    hashrate = if paused { 0 } else { hashrate },
                );
                let mut s = s;
                let _ = s.write_all(body.as_bytes());
                let _ = s.write_all(b"\n");
            }
        });
    }

    std::thread::sleep(Duration::from_secs(2));
    match worker.as_str() {
        "nonet" => loop {
            log("X", &format!("stratum  Could not resolve host {}, Host not found (authoritative)", host.split(':').next().unwrap_or("")));
            log("i", "stratum  No connection. Suspend mining ...");
            std::thread::sleep(Duration::from_secs(5));
        },
        "auth" => loop {
            log("i", "stratum  Worker not authorized : Invalid address");
            std::thread::sleep(Duration::from_secs(5));
        },
        _ => {}
    }
    log("i", &format!("stratum  Connected to {host}"));
    log("i", "stratum  Job: 1a2f0011 block 100 pool");
    log("i", "cuda     GPU0 Generating DAG + Light (2.50 GB) ...");
    std::thread::sleep(Duration::from_secs(4));
    log("i", "cuda     GPU0 DAG ready");
    if worker == "memory" {
        loop {
            log("X", "cuda     GPU0 Insufficient GPU memory, mining paused");
            std::thread::sleep(Duration::from_secs(5));
        }
    }
    let mut n: u64 = 0;
    loop {
        if worker == "spam" {
            for i in 0..20 {
                log("i", &format!("spam     line {n}-{i} lorem ipsum dolor sit amet"));
            }
            std::thread::sleep(Duration::from_millis(100));
        } else {
            std::thread::sleep(Duration::from_secs(1));
        }
        n += 1;
        if n % 7 == 0 && worker != "frozen" {
            log("i", &format!("stratum  Job: {n:08x} block {} pool", 100 + n));
        }
        if n % 5 == 0 {
            let a = accepted.fetch_add(1, Ordering::Relaxed) + 1;
            log("i", &format!("stratum  **Accepted 38 ms. {host} (share {a})"));
        }
        if n % 10 == 0 {
            log("m", &format!("main     Speed 7.11 Mh/s gpu0 7.11 59C 45% 68W  [A{}:R0]", accepted.load(Ordering::Relaxed)));
        }
        if worker == "crash" && start.elapsed() > Duration::from_secs(8) {
            log("X", "main     Fake crash for the GUI test");
            std::process::exit(3);
        }
    }
}
