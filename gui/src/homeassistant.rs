// Copyright (c) 2026 Nember developers
// Distributed under the MIT software license, see the accompanying
// file LICENSE or http://www.opensource.org/licenses/mit-license.php.

//! Reads a few sensors from the user's own Home Assistant (its REST API). It only ever
//! reads: `GET /api/states` for the list to choose from, `GET /api/states/<sensor>` for
//! the chosen ones every 30 seconds.
//!
//! The access key opens the whole home, so:
//! - it is kept encrypted for this Windows user (`platform::protect`), in the user's own
//!   folder, never in the settings file next to the program;
//! - it is stored together with the address it was given for, and goes nowhere else;
//! - redirects and proxies are not followed, certificates are always checked;
//! - over plain `http://` it is only sent to an address in the home network, checked on
//!   every connection for the very address that is then used.

use crate::heater::{Gone, Reading};
use crate::readings::{self, Link, Slot, celsius, watts};
use serde::Deserialize;
use std::path::Path;

const ONE: u64 = 64 * 1024;
const LIST: u64 = 16 * 1024 * 1024;
const KEY_FILE: &str = "home-assistant.key";

// ------------------------------------------------------------------ address and key

/// What the user typed → "http://homeassistant.local:8123". Anything after the port is
/// left out: people copy the address from the browser.
pub fn check_url(typed: &str) -> Option<String> {
    let t = typed.trim();
    let lower = t.to_ascii_lowercase();
    let (scheme, rest) = match (lower.strip_prefix("http://"), lower.strip_prefix("https://")) {
        (Some(r), _) => ("http", r),
        (_, Some(r)) => ("https", r),
        _ if lower.contains("://") => return None,
        _ => ("http", lower.as_str()),
    };
    let host_port = rest.split(['/', '?', '#']).next()?;
    let (host, port) = if let Some(v6) = host_port.strip_prefix('[') {
        let (ip, after) = v6.split_once(']')?;
        ip.parse::<std::net::Ipv6Addr>().ok()?;
        (format!("[{ip}]"), after.strip_prefix(':').or(after.is_empty().then_some(""))?)
    } else {
        let (h, p) = host_port.split_once(':').unwrap_or((host_port, ""));
        if h.is_empty() || h.starts_with(['.', '-']) || !h.chars().all(|c| c.is_ascii_alphanumeric() || ".-_".contains(c)) {
            return None;
        }
        (h.to_string(), p)
    };
    if port.is_empty() {
        // Home Assistant's own port, unless a full address was typed.
        let default = if lower.contains("://") { "" } else { ":8123" };
        return Some(format!("{scheme}://{host}{default}"));
    }
    let port: u16 = port.parse().ok().filter(|p| *p > 0)?;
    Some(format!("{scheme}://{host}:{port}"))
}

/// The access key. Never printed.
#[derive(Clone, PartialEq, Eq)]
pub struct Key(String);

impl std::fmt::Debug for Key {
    fn fmt(&self, f: &mut std::fmt::Formatter) -> std::fmt::Result {
        f.write_str("Key(…)")
    }
}

impl Key {
    pub fn check(typed: &str) -> Option<Key> {
        let k = typed.trim();
        ((20..=2000).contains(&k.len()) && k.chars().all(|c| c.is_ascii_graphic())).then(|| Key(k.to_string()))
    }
}

pub fn save_key(dir: &Path, url: &str, key: &Key) -> std::io::Result<()> {
    std::fs::create_dir_all(dir)?;
    let sealed = crate::platform::protect(format!("{url}\n{}", key.0).as_bytes()).ok_or_else(|| std::io::Error::other("the key could not be encrypted"))?;
    crate::platform::write_private(&dir.join(KEY_FILE), &sealed)
}

/// The key, only if it was given for this address.
pub fn load_key(dir: &Path, url: &str) -> Option<Key> {
    let open = crate::platform::unprotect(&std::fs::read(dir.join(KEY_FILE)).ok()?)?;
    let text = String::from_utf8(open).ok()?;
    let (saved, key) = text.split_once('\n')?;
    if saved == url { Key::check(key) } else { None }
}

pub fn forget_key(dir: &Path) -> std::io::Result<()> {
    match std::fs::remove_file(dir.join(KEY_FILE)) {
        Err(e) if e.kind() != std::io::ErrorKind::NotFound => Err(e),
        _ => Ok(()),
    }
}

// ------------------------------------------------------------------ the sensors

#[derive(Clone, Debug, PartialEq)]
pub struct Sensor {
    pub id: String,
    pub name: String,
    pub state: String,
    pub unit: String,
    /// When it last spoke, seconds since 1970.
    seen: Option<f64>,
}

#[derive(Deserialize)]
struct Raw {
    entity_id: String,
    state: String,
    #[serde(default)]
    attributes: serde_json::Map<String, serde_json::Value>,
    last_reported: Option<String>,
    last_updated: Option<String>,
}

impl Sensor {
    /// A value found at a web address (`web`): its path is its name.
    pub fn plain(path: &str, value: &str) -> Sensor {
        let short = |s: &str| s.chars().filter(|c| !c.is_control()).take(80).collect();
        Sensor { id: path.into(), name: short(path), state: short(value), unit: String::new(), seen: None }
    }
}

impl From<Raw> for Sensor {
    fn from(r: Raw) -> Sensor {
        let text = |k: &str| r.attributes.get(k).and_then(|v| v.as_str()).unwrap_or("");
        let short = |s: &str| s.chars().filter(|c| !c.is_control()).take(80).collect::<String>();
        let name = short(text("friendly_name"));
        Sensor {
            name: if name.trim().is_empty() { short(&r.entity_id) } else { name },
            unit: short(text("unit_of_measurement")),
            state: short(&r.state),
            seen: r.last_reported.as_deref().or(r.last_updated.as_deref()).and_then(iso_time),
            id: r.entity_id,
        }
    }
}

impl Slot {
    /// Can this sensor be chosen here?
    pub fn takes(self, s: &Sensor) -> bool {
        let domain = s.id.split('.').next().unwrap_or("");
        let number = matches!(domain, "sensor" | "input_number" | "number");
        match self {
            Slot::Room => number && celsius(0.0, &s.unit).is_some(),
            Slot::Grid | Slot::Battery => number && watts(0.0, &s.unit).is_some(),
            Slot::Price => number && s.unit.contains('/') && s.unit.to_ascii_lowercase().ends_with("wh"),
            Slot::Switch => matches!(domain, "input_boolean" | "binary_sensor" | "switch" | "schedule"),
        }
    }

    /// The number in °C, W, the price's own unit, or 1 and 0.
    pub fn number(self, s: &Sensor, price_unit: &str) -> Reading {
        if self == Slot::Switch {
            return match s.state.as_str() {
                "on" => Ok(1.0),
                "off" => Ok(0.0),
                _ => Err(Gone::Sensor),
            };
        }
        let v: f64 = s.state.trim().parse().ok().filter(|v: &f64| v.is_finite()).ok_or(Gone::Sensor)?;
        match self {
            Slot::Room => celsius(v, &s.unit),
            Slot::Grid | Slot::Battery => watts(v, &s.unit),
            _ => (s.unit == price_unit).then_some(v),
        }
        .ok_or(Gone::Unit)
    }
}

/// "sensor.grid_power": also keeps anything else out of the web address.
pub fn valid_id(id: &str) -> bool {
    let part = |p: &str| !p.is_empty() && p.chars().all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '_');
    id.len() < 256 && id.split_once('.').is_some_and(|(a, b)| part(a) && part(b))
}

/// "2026-12-26T10:00:00.123456+00:00" → seconds since 1970.
fn iso_time(s: &str) -> Option<f64> {
    let n = |a: usize, b: usize| s.get(a..b)?.parse::<i64>().ok();
    let base = crate::history::date(n(0, 4)?, n(5, 7)?, n(8, 10)?) * 86_400 + n(11, 13)? * 3600 + n(14, 16)? * 60 + n(17, 19)?;
    let rest = s.get(19..)?;
    let at = rest.find(['+', '-', 'Z', 'z']).unwrap_or(rest.len());
    let (frac, zone) = rest.split_at(at);
    let frac: f64 = if frac.is_empty() { 0.0 } else { format!("0{frac}").parse().ok()? };
    let shift = match zone.as_bytes().first() {
        Some(c @ (b'+' | b'-')) => {
            let z = zone.get(1..)?.replace(':', "");
            let secs = z.get(0..2)?.parse::<i64>().ok()? * 3600 + z.get(2..4)?.parse::<i64>().ok()? * 60;
            if *c == b'+' { secs } else { -secs }
        }
        _ => 0,
    };
    Some((base - shift) as f64 + frac)
}

// ------------------------------------------------------------------ the connection

pub struct Client {
    agent: ureq::Agent,
    url: String,
    key: Key,
}

impl Client {
    pub fn new(url: &str, key: &Key, version: &str) -> Client {
        Client { agent: readings::agent(version), url: url.into(), key: key.clone() }
    }

    /// The answer, and the time on Home Assistant's own clock. None: no such sensor.
    fn get(&self, path: &str, limit: u64) -> Result<Option<(String, f64)>, Link> {
        readings::get(&self.agent, &format!("{}{path}", self.url), Some(&self.key.0), limit)
    }

    /// One sensor and the seconds since it last spoke.
    pub fn sensor(&self, id: &str) -> Result<Option<(Sensor, f64)>, Link> {
        if !valid_id(id) {
            return Ok(None);
        }
        let Some((body, now)) = self.get(&format!("/api/states/{id}"), ONE)? else { return Ok(None) };
        let s: Sensor = serde_json::from_str::<Raw>(&body).map_err(|_| Link::Other)?.into();
        let age = s.seen.map_or(f64::INFINITY, |t| (now - t).max(0.0));
        Ok(Some((s, age)))
    }

    pub fn list(&self) -> Result<Vec<Sensor>, Link> {
        let (body, _) = self.get("/api/states", LIST)?.ok_or(Link::Other)?;
        let raw: Vec<serde_json::Value> = serde_json::from_str(&body).map_err(|_| Link::Other)?;
        // one odd entry must not hide the others
        let mut all: Vec<Sensor> = raw.into_iter().filter_map(|v| serde_json::from_value::<Raw>(v).ok()).map(Sensor::from).filter(|s| valid_id(&s.id)).collect();
        all.retain(|s| Slot::ALL.iter().any(|slot| slot.takes(s)));
        all.sort_by_cached_key(|s| (s.name.to_lowercase(), s.id.clone()));
        Ok(all)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::readings::{Home, Setup, http_time, tests::*};
    use std::time::{Duration, Instant};

    const KEY: &str = "test-key-for-a-fake-server-0123456789";

    fn sensor(id: &str, state: &str, unit: &str) -> Sensor {
        Sensor { id: id.into(), name: id.into(), state: state.into(), unit: unit.into(), seen: None }
    }

    #[test]
    fn addresses() {
        let ok = |a: &str, b: &str| assert_eq!(check_url(a).as_deref(), Some(b), "{a}");
        ok("homeassistant.local", "http://homeassistant.local:8123");
        ok(" 192.168.1.10:8123 ", "http://192.168.1.10:8123");
        ok("http://192.168.1.10:8123/lovelace/0?x=1#y", "http://192.168.1.10:8123");
        ok("HTTPS://Home.Example.org/", "https://home.example.org");
        ok("https://home.example.org:8443", "https://home.example.org:8443");
        ok("http://[fd00::1]:8123", "http://[fd00::1]:8123");
        ok("[::1]", "http://[::1]:8123");
        for bad in ["", "http://", "ftp://x", "http://user@home", "http://home:0", "http://home:99999", "home:x", "a b", "http://x\r\ny", "[x]", "http://[::1]x", "-x", "http://a\\b"] {
            assert_eq!(check_url(bad), None, "{bad}");
        }
    }

    #[test]
    fn units_and_odd_values() {
        let n = |slot: Slot, state: &str, unit: &str| slot.number(&sensor("sensor.x", state, unit), "€/kWh");
        assert_eq!(n(Slot::Grid, "1.5", "kW"), Ok(1500.0));
        assert_eq!(n(Slot::Grid, "-300", "W"), Ok(-300.0));
        assert_eq!(n(Slot::Grid, "3", "kWh"), Err(Gone::Unit));
        assert!((n(Slot::Room, "71.6", "°F").unwrap() - 22.0).abs() < 1e-9);
        assert_eq!(n(Slot::Room, "21.5", "°C"), Ok(21.5));
        for s in ["unavailable", "unknown", "", "nan", "inf", "1,5"] {
            assert_eq!(n(Slot::Grid, s, "W"), Err(Gone::Sensor), "{s}");
        }
        assert_eq!(n(Slot::Price, "-0.01", "€/kWh"), Ok(-0.01));
        assert_eq!(n(Slot::Price, "80", "€/MWh"), Err(Gone::Unit));
        assert_eq!((n(Slot::Switch, "on", ""), n(Slot::Switch, "off", ""), n(Slot::Switch, "unavailable", "")), (Ok(1.0), Ok(0.0), Err(Gone::Sensor)));
    }

    #[test]
    fn times() {
        assert_eq!(iso_time("1970-01-02T00:00:01+00:00"), Some(86_401.0));
        assert_eq!(iso_time("2026-12-26T12:00:00.5+02:00"), iso_time("2026-12-26T10:00:00.500000Z"));
        assert_eq!(iso_time("2026-12-26T10:00:00+00:00"), http_time("Sat, 26 Dec 2026 10:00:00 GMT"));
        for bad in ["", "yesterday", "2026-12-26", "äääääääääääääää"] {
            assert_eq!(iso_time(bad), None);
            assert_eq!(http_time(bad), None);
        }
    }

    #[test]
    fn the_key_is_kept_for_one_address_and_forgotten() {
        let d = std::env::temp_dir().join(format!("nember-key-{}", std::process::id()));
        let k = Key::check(KEY).unwrap();
        save_key(&d, "http://192.168.1.10:8123", &k).unwrap();
        assert!(load_key(&d, "http://192.168.1.10:8123").as_ref() == Some(&k));
        assert!(load_key(&d, "https://elsewhere.example").is_none());
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            assert_eq!(std::fs::metadata(d.join(KEY_FILE)).unwrap().permissions().mode() & 0o777, 0o600);
        }
        forget_key(&d).unwrap();
        forget_key(&d).unwrap();
        assert!(load_key(&d, "http://192.168.1.10:8123").is_none());
        let _ = std::fs::remove_dir_all(&d);
        assert_eq!(format!("{k:?}"), "Key(…)");
        assert!(Key::check("short").is_none() && Key::check(&format!("{KEY}\r\nX: y")).is_none());
    }

    #[test]
    fn no_key_leaves_the_home_unencrypted() {
        // nothing is sent anything anywhere
        let c = Client::new("http://203.0.113.5:8123", &Key::check(KEY).unwrap(), "test");
        assert_eq!(c.list().unwrap_err(), Link::NotHome);
    }

    #[test]
    fn the_whole_conversation() {
        let one = r#"{"entity_id":"sensor.grid","state":"1.2","attributes":{"unit_of_measurement":"kW","friendly_name":"Grid\u0007 power"},"last_reported":"2026-12-26T10:00:30.000000+00:00","context":{}}"#;
        let list = format!(r#"[{one},{{"entity_id":"light.x","state":"on","attributes":{{}}}},{{"odd":1}},{{"entity_id":"sensor.a/../b","state":"1","attributes":{{"unit_of_measurement":"W"}}}}]"#);
        let (url, h) = serve(vec![
            answer("200 OK", one),
            answer("200 OK", &list),
            answer("401 Unauthorized", ""),
            answer("302 Found", ""),
            answer("404 Not Found", ""),
            answer("200 OK", "<html>a router</html>"),
            answer("200 OK", &"x".repeat(ONE as usize + 1)),
            answer("503 Service Unavailable", ""),
        ]);
        let c = Client::new(&url, &Key::check(KEY).unwrap(), "test");
        let (s, age) = c.sensor("sensor.grid").unwrap().unwrap();
        assert_eq!((s.name.as_str(), s.state.as_str(), s.unit.as_str(), age), ("Grid power", "1.2", "kW", 30.0));
        assert_eq!(c.list().unwrap().iter().map(|s| s.id.as_str()).collect::<Vec<_>>(), ["sensor.grid"]);
        assert_eq!(c.sensor("sensor.grid").unwrap_err(), Link::WrongKey);
        // not followed: the key would go somewhere else
        assert_eq!(c.sensor("sensor.grid").unwrap_err(), Link::Other);
        assert!(c.sensor("sensor.grid").unwrap().is_none());
        assert_eq!(c.sensor("sensor.grid").unwrap_err(), Link::Other);
        assert_eq!(c.sensor("sensor.grid").unwrap_err(), Link::Other);
        assert_eq!(c.sensor("sensor.grid").unwrap_err(), Link::NoAnswer);
        // never leaves this computer
        assert!(c.sensor("sensor.grid/../../config").unwrap().is_none());
        let asked = h.join().unwrap();
        assert!(asked[0].starts_with("GET /api/states/sensor.grid HTTP/1.1\n"), "{}", asked[0]);
        assert!(asked[1].starts_with("GET /api/states HTTP/1.1\n"));
        assert!(asked.iter().all(|a| a.to_lowercase().contains(&format!("authorization: bearer {KEY}"))));
        assert_eq!(c.sensor("sensor.grid").unwrap_err(), Link::NoAnswer);
    }

    #[test]
    fn a_wrong_key_is_tried_once() {
        let (url, h) = serve(vec![answer("401 Unauthorized", "")]);
        let home = Home::new("test", || ());
        let mut setup = Setup { door: Some((url, Key::check(KEY).unwrap())), ..Setup::default() };
        setup.ids[Slot::Grid as usize] = "sensor.grid".into();
        home.set(setup.clone());
        assert_eq!(h.join().unwrap().len(), 1);
        let until = Instant::now() + Duration::from_secs(5);
        while home.link() != Link::WrongKey && Instant::now() < until {
            std::thread::sleep(Duration::from_millis(10));
        }
        assert_eq!(home.link(), Link::WrongKey);
        assert_eq!(home.reading(Slot::Grid), Err(Gone::Link));
        assert!(!home.will_ask());
        // another sensor with the same wrong key: still not
        setup.ids[Slot::Room as usize] = "sensor.room".into();
        home.set(setup);
        assert!(!home.will_ask());
    }
}
