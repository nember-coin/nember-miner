// Copyright (c) 2026 Nember developers
// Distributed under the MIT software license, see the accompanying
// file LICENSE or http://www.opensource.org/licenses/mit-license.php.

//! Settings. The miner settings live in `nember-miner.conf`, the same file
//! `start-mining.bat` and `start-mining.sh` read and write, so both ways of
//! starting the miner share one setup. The GUI's own settings live in
//! `nember-miner-gui.conf`. Both sit next to the program: the folder can be
//! moved as a whole.

use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use std::path::Path;

pub const MINER_CONF: &str = "nember-miner.conf";
pub const GUI_CONF: &str = "nember-miner-gui.conf";
pub const PUBLIC_POOL: &str = "pool.nember.org:6364";

/// Address version bytes (CLAUDE.md §4): mainnet `N` = 53, testnet `T` = 65.
const VER_MAIN: u8 = 53;
const VER_TEST: u8 = 65;

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct MinerConf {
    pub address: String,
    pub pool: String,
    pub worker: String,
    pub load: u8,
}

impl Default for MinerConf {
    fn default() -> Self {
        MinerConf { address: String::new(), pool: PUBLIC_POOL.into(), worker: String::new(), load: 100 }
    }
}

/// Reads `nember-miner.conf` the way start-mining.bat does: `#` lines are
/// comments, keys are case-insensitive, the value is everything after the first `=`.
pub fn parse_miner_conf(text: &str) -> MinerConf {
    let mut c = MinerConf { pool: String::new(), ..Default::default() };
    for line in text.lines() {
        let line = line.trim_end_matches('\r');
        if line.starts_with('#') {
            continue;
        }
        let Some((k, v)) = line.split_once('=') else { continue };
        match k.trim().to_ascii_uppercase().as_str() {
            "ADDRESS" => c.address = v.trim().to_string(),
            "POOL" => c.pool = v.trim().to_string(),
            "WORKER" => c.worker = v.trim().to_string(),
            "LOAD" => c.load = check_load(v),
            _ => {}
        }
    }
    if c.pool.is_empty() {
        c.pool = PUBLIC_POOL.into();
    }
    c
}

/// The same text start-mining.bat writes, with Windows line endings.
pub fn format_miner_conf(c: &MinerConf) -> String {
    format!(
        "# Nember miner settings. Delete this file or run \"start-mining.bat setup\" to change them.\r\n\
         ADDRESS={}\r\nPOOL={}\r\nWORKER={}\r\nLOAD={}\r\n",
        c.address, c.pool, c.worker, c.load
    )
}

pub fn read_miner_conf(dir: &Path) -> Option<MinerConf> {
    std::fs::read_to_string(dir.join(MINER_CONF)).ok().map(|t| parse_miner_conf(&t))
}

pub fn write_miner_conf(dir: &Path, c: &MinerConf) -> std::io::Result<()> {
    write_atomic(&dir.join(MINER_CONF), format_miner_conf(c).as_bytes())
}

/// Write to a temporary file first, so a crash never leaves half a file behind.
fn write_atomic(path: &Path, data: &[u8]) -> std::io::Result<()> {
    let tmp = path.with_extension("tmp");
    std::fs::write(&tmp, data)?;
    std::fs::rename(&tmp, path)
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum AddressCheck {
    Empty,
    /// Not base58, wrong first letter or wrong length.
    NotAnAddress,
    /// Looks right but the checksum does not match: a typo.
    Typo,
    Mainnet(String),
    Testnet(String),
}

/// Checks a Nember address. Spaces are removed, as start-mining.bat does.
/// Unlike the script it also checks the checksum, so a mistyped letter is caught.
pub fn check_address(raw: &str) -> AddressCheck {
    let a: String = raw.chars().filter(|c| !c.is_whitespace()).collect();
    if a.is_empty() {
        return AddressCheck::Empty;
    }
    if a.len() != 34 || !(a.starts_with('N') || a.starts_with('T')) {
        return AddressCheck::NotAnAddress;
    }
    let Some(bytes) = base58_decode(&a) else { return AddressCheck::NotAnAddress };
    if bytes.len() != 25 {
        return AddressCheck::NotAnAddress;
    }
    let (body, sum) = bytes.split_at(21);
    let h = Sha256::digest(Sha256::digest(body));
    if h[..4] != *sum {
        return AddressCheck::Typo;
    }
    match body[0] {
        VER_MAIN => AddressCheck::Mainnet(a),
        VER_TEST => AddressCheck::Testnet(a),
        _ => AddressCheck::NotAnAddress,
    }
}

fn base58_decode(s: &str) -> Option<Vec<u8>> {
    const ALPHA: &[u8] = b"123456789ABCDEFGHJKLMNPQRSTUVWXYZabcdefghijkmnopqrstuvwxyz";
    let mut out: Vec<u8> = Vec::new(); // little-endian base-256 number
    for ch in s.bytes() {
        let mut carry = ALPHA.iter().position(|&x| x == ch)? as u32;
        for b in out.iter_mut() {
            carry += (*b as u32) * 58;
            *b = (carry & 0xff) as u8;
            carry >>= 8;
        }
        while carry > 0 {
            out.push((carry & 0xff) as u8);
            carry >>= 8;
        }
    }
    let zeros = s.bytes().take_while(|&c| c == b'1').count();
    out.extend(std::iter::repeat_n(0, zeros));
    out.reverse();
    Some(out)
}

/// `host:port`, as start-mining.bat accepts it: spaces and a leading
/// `stratum+tcp://` are removed. Returns None when it is not usable.
pub fn check_pool(raw: &str) -> Option<String> {
    let p: String = raw.chars().filter(|c| !c.is_whitespace()).collect();
    let p = p.strip_prefix("stratum+tcp://").unwrap_or(&p).to_string();
    let (host, port) = p.rsplit_once(':')?;
    let host_ok = !host.is_empty() && host.chars().all(|c| c.is_ascii_alphanumeric() || c == '.' || c == '-');
    let port_ok = !port.is_empty() && port.chars().all(|c| c.is_ascii_digit()) && port.parse::<u32>().is_ok_and(|n| (1..=65535).contains(&n));
    (host_ok && port_ok).then_some(p)
}

/// Optional computer name: letters, digits, `_` and `-`; anything else is dropped (as the script does).
pub fn check_worker(raw: &str) -> String {
    let w: String = raw.chars().filter(|c| !c.is_whitespace()).collect();
    if w.len() <= 32 && w.chars().all(|c| c.is_ascii_alphanumeric() || c == '_' || c == '-') { w } else { String::new() }
}

/// GPU load: a whole number 10..100, anything else means 100 (as the script does).
pub fn check_load(raw: &str) -> u8 {
    let s: String = raw.chars().filter(|c| !c.is_whitespace() && *c != '%').collect();
    match s.parse::<u32>() {
        Ok(n) if (10..=100).contains(&n) && !s.starts_with('0') => n as u8,
        _ => 100,
    }
}

/// The miner's command-line arguments, matching start-mining.bat line by line
/// plus the read-only local API (for the status), the GUI's own update check and a
/// longer wait for the pool's answer. `pools` are (host:port, password): the first one
/// is mined on, the others take over in this order when it stops answering.
pub fn miner_args(c: &MinerConf, pools: &[(&str, &str)], api_port: u16, classic: bool) -> Vec<String> {
    let login = if c.worker.is_empty() { c.address.clone() } else { format!("{}.{}", c.address, c.worker) };
    let mut a = Vec::new();
    for (host, password) in pools {
        let colon = if password.is_empty() { "" } else { ":" };
        a.push("-P".to_string());
        a.push(format!("stratum+tcp://{login}{colon}{password}@{host}"));
    }
    if pools.len() > 1 {
        // Without this the miner tries a dead pool 9000 times before the next one
        // (libpoolprotocols/PoolManager.h). Back to the first pool after 30 minutes.
        a.push("--farm-retries".into());
        a.push("3".into());
        a.push("--failover-timeout".into());
        a.push("30".into());
    }
    if c.load < 100 {
        a.push("--gpu-load".into());
        a.push(c.load.to_string());
    }
    // Negative port = read-only API: it can report, it cannot change anything.
    a.push("--api-bind".into());
    a.push(format!("127.0.0.1:-{api_port}"));
    a.push("--no-update-check".into());
    // Read the card's temperature and fan (NVML / ADL), and with level 2 its power. Read-only,
    // changes nothing on the card. Level 2 prints the power without a unit in the status line
    // (`65C 65%130.017000`); the launcher's log leaves the sensors out, but a classic window
    // shows the miner's own lines, so it stays at level 1.
    a.push("--HWMON".into());
    a.push(if classic { "1" } else { "2" }.into());
    // Protects a card nobody watches: pause at HOT_C, mine again at COOL_C (needs --HWMON).
    a.push("--tstop".into());
    a.push(crate::miner::HOT_C.to_string());
    a.push("--tstart".into());
    a.push(crate::miner::COOL_C.to_string());
    // The miner drops the pool when an answer takes over 2 s (its default). A busy solo pool
    // checks each share on the node, so an answer now and then takes longer, and each drop
    // costs a reconnect and a "no connection" line. 10 s still notices a dead pool quickly.
    a.push("--response-timeout".into());
    a.push(RESPONSE_TIMEOUT_S.to_string());
    if !classic {
        a.push("--nocolor".into());
    }
    a
}

/// Seconds the miner waits for the pool's answer before it reconnects.
pub const RESPONSE_TIMEOUT_S: u32 = 10;

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
#[serde(default)]
pub struct GuiConf {
    pub language: String,
    pub classic_window: bool,
    pub start_with_windows: bool,
    pub custom_pool: String,
    pub show_details: bool,
    pub window_width: f32,
    pub window_height: f32,
    /// "auto", "pick" or "own"; empty in settings from before 0.2.0.
    pub pool_mode: String,
    /// Solo instead of shared, for "auto" and the list.
    pub pool_solo: bool,
    /// The pool "auto" used last (`pools::Pool::id`).
    pub pool_last: String,
    /// The pool chosen in the list.
    pub pool_pick: String,
    pub pool_backup: bool,
    /// The card's speed when it last mined, in H/s, for the estimate.
    pub last_hashrate: f64,
    pub widget: bool,
    pub widget_on_top: bool,
    pub widget_large: bool,
    /// Where the widget was left, in points. None = not moved yet.
    pub widget_x: Option<f32>,
    pub widget_y: Option<f32>,
}

impl Default for GuiConf {
    fn default() -> Self {
        GuiConf {
            language: String::new(),
            classic_window: false,
            start_with_windows: false,
            custom_pool: String::new(),
            show_details: false,
            window_width: 480.0,
            window_height: 800.0,
            pool_mode: String::new(),
            pool_solo: false,
            pool_last: String::new(),
            pool_pick: String::new(),
            pool_backup: true,
            last_hashrate: 0.0,
            widget: false,
            widget_on_top: true,
            widget_large: false,
            widget_x: None,
            widget_y: None,
        }
    }
}

/// The window settings, or None when this folder has none yet.
pub fn read_gui_conf(dir: &Path) -> Option<GuiConf> {
    std::fs::read_to_string(dir.join(GUI_CONF)).ok().and_then(|t| toml::from_str(&t).ok())
}

pub fn write_gui_conf(dir: &Path, c: &GuiConf) -> std::io::Result<()> {
    let body = toml::to_string(c).map_err(std::io::Error::other)?;
    write_atomic(&dir.join(GUI_CONF), format!("# Nember Miner window settings\n{body}").as_bytes())
}

// ------------------------------------------------------------------ memory
// A copy of the last settings is kept in the user's app data folder, so a new
// version unpacked into a new folder starts with the same address instead of
// an empty form. It holds nothing secret: an address, a pool, a name, a load.

/// Copy of the last miner settings (same format as `nember-miner.conf`).
pub const LAST_MINER_CONF: &str = "last-used.conf";
/// Copy of the last window settings (same format as `nember-miner-gui.conf`).
pub const LAST_GUI_CONF: &str = "last-used-gui.conf";

/// `%APPDATA%\Nember Miner` on Windows, `~/.config/nember-miner` elsewhere.
pub fn memory_dir() -> Option<std::path::PathBuf> {
    let base = if cfg!(windows) {
        std::env::var_os("APPDATA").map(std::path::PathBuf::from)?.join("Nember Miner")
    } else {
        let cfg = std::env::var_os("XDG_CONFIG_HOME").map(std::path::PathBuf::from).or_else(|| std::env::var_os("HOME").map(|h| std::path::PathBuf::from(h).join(".config")))?;
        cfg.join("nember-miner")
    };
    Some(base)
}

/// Miner settings remembered from an earlier folder. Only used when the
/// address in it is still a valid address.
pub fn read_last_miner_conf(mem: &Path) -> Option<MinerConf> {
    let c = read_miner_conf_file(&mem.join(LAST_MINER_CONF))?;
    match check_address(&c.address) {
        AddressCheck::Mainnet(_) | AddressCheck::Testnet(_) => Some(c),
        _ => None,
    }
}

pub fn write_last_miner_conf(mem: &Path, c: &MinerConf) -> std::io::Result<()> {
    std::fs::create_dir_all(mem)?;
    write_atomic(&mem.join(LAST_MINER_CONF), format_miner_conf(c).as_bytes())
}

pub fn read_last_gui_conf(mem: &Path) -> Option<GuiConf> {
    std::fs::read_to_string(mem.join(LAST_GUI_CONF)).ok().and_then(|t| toml::from_str(&t).ok())
}

pub fn write_last_gui_conf(mem: &Path, c: &GuiConf) -> std::io::Result<()> {
    std::fs::create_dir_all(mem)?;
    let body = toml::to_string(c).map_err(std::io::Error::other)?;
    write_atomic(&mem.join(LAST_GUI_CONF), format!("# Nember Miner: last window settings (copy)\n{body}").as_bytes())
}

/// A mainnet or testnet address with a correct checksum.
pub fn valid_address(a: &str) -> bool {
    matches!(check_address(a), AddressCheck::Mainnet(_) | AddressCheck::Testnet(_))
}

fn read_miner_conf_file(path: &Path) -> Option<MinerConf> {
    std::fs::read_to_string(path).ok().map(|t| parse_miner_conf(&t))
}

/// Shortens an address for logs that people paste in public: `NQ7x…k3Fa`.
pub fn short_address(a: &str) -> String {
    if a.len() < 12 { a.to_string() } else { format!("{}…{}", &a[..4], &a[a.len() - 4..]) }
}

#[cfg(test)]
mod tests {
    use super::*;

    // A real mainnet address format: version 53 + 20 zero bytes, checksum computed.
    fn make(ver: u8, fill: u8) -> String {
        let mut b = vec![ver];
        b.extend([fill; 20]);
        let h = Sha256::digest(Sha256::digest(&b));
        b.extend(&h[..4]);
        base58_encode(&b)
    }
    fn base58_encode(b: &[u8]) -> String {
        const A: &[u8] = b"123456789ABCDEFGHJKLMNPQRSTUVWXYZabcdefghijkmnopqrstuvwxyz";
        let mut digits: Vec<u8> = vec![];
        for &byte in b {
            let mut carry = byte as u32;
            for d in digits.iter_mut() {
                carry += (*d as u32) << 8;
                *d = (carry % 58) as u8;
                carry /= 58;
            }
            while carry > 0 {
                digits.push((carry % 58) as u8);
                carry /= 58;
            }
        }
        let mut s: String = b.iter().take_while(|&&x| x == 0).map(|_| '1').collect();
        s.extend(digits.iter().rev().map(|&d| A[d as usize] as char));
        s
    }

    #[test]
    fn address_ok_typo_and_network() {
        let a = make(VER_MAIN, 7);
        assert!(a.starts_with('N') && a.len() == 34, "{a}");
        assert_eq!(check_address(&format!("  {a} ")), AddressCheck::Mainnet(a.clone()));
        let t = make(VER_TEST, 7);
        assert!(t.starts_with('T'));
        assert_eq!(check_address(&t), AddressCheck::Testnet(t.clone()));
        // one changed letter = typo
        let mut chars: Vec<char> = a.chars().collect();
        chars[10] = if chars[10] == 'a' { 'b' } else { 'a' };
        let typo: String = chars.into_iter().collect();
        assert_eq!(check_address(&typo), AddressCheck::Typo);
        assert_eq!(check_address(""), AddressCheck::Empty);
        assert_eq!(check_address("hello"), AddressCheck::NotAnAddress);
        assert_eq!(check_address(&a[..33]), AddressCheck::NotAnAddress);
        // 0, O, I, l are not base58
        assert_eq!(check_address(&format!("N{}", "0".repeat(33))), AddressCheck::NotAnAddress);
        // a Ravencoin-style R address is refused
        assert_eq!(check_address(&format!("R{}", &a[1..])), AddressCheck::NotAnAddress);
    }

    #[test]
    fn pool_like_the_script() {
        assert_eq!(check_pool("pool.nember.org:6364").as_deref(), Some("pool.nember.org:6364"));
        assert_eq!(check_pool(" stratum+tcp://192.168.1.10:6364 ").as_deref(), Some("192.168.1.10:6364"));
        assert_eq!(check_pool("pool.nember.org"), None);
        assert_eq!(check_pool("pool.nember.org:"), None);
        assert_eq!(check_pool(":6364"), None);
        assert_eq!(check_pool("pool.nember.org:99999"), None);
        // spaces are removed, as the script does
        assert_eq!(check_pool("pool.nember .org:6364").as_deref(), Some("pool.nember.org:6364"));
        assert_eq!(check_pool("bad_host:6364"), None);
    }

    #[test]
    fn worker_and_load() {
        assert_eq!(check_worker("living room"), "livingroom");
        assert_eq!(check_worker("pc#1"), "");
        assert_eq!(check_load("70"), 70);
        assert_eq!(check_load("70%"), 70);
        assert_eq!(check_load("5"), 100);
        assert_eq!(check_load("101"), 100);
        assert_eq!(check_load("abc"), 100);
        assert_eq!(check_load("070"), 100);
        assert_eq!(check_load(""), 100);
    }

    #[test]
    fn conf_round_trip_with_the_script_format() {
        // exactly what start-mining.bat writes (echo adds CRLF)
        let bat = "# Nember miner settings. Delete this file or run \"start-mining.bat setup\" to change them.\r\n\
                   ADDRESS=NabcdefghijkmnopqrstuvwxyzABCDEFGH\r\nPOOL=pool.nember.org:6364\r\nWORKER=\r\nLOAD=70\r\n";
        let c = parse_miner_conf(bat);
        assert_eq!(c.address, "NabcdefghijkmnopqrstuvwxyzABCDEFGH");
        assert_eq!(c.pool, "pool.nember.org:6364");
        assert_eq!(c.worker, "");
        assert_eq!(c.load, 70);
        assert_eq!(format_miner_conf(&c), bat);
        // older files without LOAD, lowercase keys
        let c = parse_miner_conf("address=Nx\npool=1.2.3.4:6364\n");
        assert_eq!((c.address.as_str(), c.load), ("Nx", 100));
    }

    #[test]
    fn args_match_the_script() {
        let c = MinerConf { address: "Naddr".into(), pool: "pool.nember.org:6364".into(), worker: "pc1".into(), load: 70 };
        assert_eq!(
            miner_args(&c, &[(&c.pool, "")], 4321, false).join(" "),
            "-P stratum+tcp://Naddr.pc1@pool.nember.org:6364 --gpu-load 70 --api-bind 127.0.0.1:-4321 --no-update-check --HWMON 2 --tstop 85 --tstart 70 --response-timeout 10 --nocolor"
        );
        let c = MinerConf { worker: String::new(), load: 100, ..c };
        assert_eq!(
            miner_args(&c, &[(&c.pool, "")], 1, true).join(" "),
            "-P stratum+tcp://Naddr@pool.nember.org:6364 --api-bind 127.0.0.1:-1 --no-update-check --HWMON 1 --tstop 85 --tstart 70 --response-timeout 10"
        );
        // backups, and a pool that wants a password
        let a = miner_args(&c, &[("pool.mn:6601", ""), ("hashsmith.duckdns.org:3654", "c=NEMB,mc=NEMB")], 1, false).join(" ");
        assert!(a.starts_with("-P stratum+tcp://Naddr@pool.mn:6601 -P stratum+tcp://Naddr:c=NEMB,mc=NEMB@hashsmith.duckdns.org:3654 --farm-retries 3 --failover-timeout 30 "), "{a}");
    }

    #[test]
    fn gui_conf_defaults_and_short_address() {
        let c: GuiConf = toml::from_str("language = \"et\"").unwrap();
        assert_eq!(c.language, "et");
        assert!(!c.classic_window && c.pool_backup && c.pool_mode.is_empty() && !c.widget);
        // settings with a saved widget position survive a round trip
        let w = GuiConf { widget: true, widget_x: Some(-20.5), widget_y: Some(3.0), ..c.clone() };
        assert_eq!(toml::from_str::<GuiConf>(&toml::to_string(&w).unwrap()).unwrap(), w);
        assert_eq!(short_address("NQ7xR2abcdefghijkmnopqrstuvwxWk3Fa"), "NQ7x…k3Fa");
    }

    #[test]
    fn last_settings_are_remembered_and_checked() {
        let dir = std::env::temp_dir().join(format!("nember-gui-test-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        assert_eq!(read_last_miner_conf(&dir), None);
        let good = MinerConf { address: make(VER_MAIN, 7), pool: PUBLIC_POOL.into(), worker: "pc1".into(), load: 80 };
        write_last_miner_conf(&dir, &good).unwrap();
        assert_eq!(read_last_miner_conf(&dir), Some(good.clone()));
        // a broken or edited copy is not offered
        let bad = MinerConf { address: format!("{}x", &good.address[..33]), ..good };
        write_last_miner_conf(&dir, &bad).unwrap();
        assert_eq!(read_last_miner_conf(&dir), None);
        let g = GuiConf { language: "de".into(), ..Default::default() };
        write_last_gui_conf(&dir, &g).unwrap();
        assert_eq!(read_last_gui_conf(&dir), Some(g));
        let _ = std::fs::remove_dir_all(&dir);
    }
}
