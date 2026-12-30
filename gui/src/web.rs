// Copyright (c) 2026 Nember developers
// Distributed under the MIT software license, see the accompanying
// file LICENSE or http://www.opensource.org/licenses/mit-license.php.

//! A reading from a web address of its own, without Home Assistant: any device or program
//! that answers a plain GET with JSON or a bare number, and evcc, whose fields are known.
//! No password or key is ever sent there.

use crate::heater::{Gone, Reading};
use crate::homeassistant::{Sensor, check_url};
use crate::prices::{self, Place, Row};
use crate::readings::{self, Link, Slot, celsius, watts};
use serde_json::Value;

/// evcc's whole state is about 100 kB.
const PAGE: u64 = 2 * 1024 * 1024;
/// More than this nobody can choose from.
const FOUND: usize = 5000;
/// The path of an answer that is one bare value.
const WHOLE: &str = ".";

/// One reading: where, which value in the answer, and its unit.
#[derive(Clone, Debug, PartialEq)]
pub struct Web {
    pub evcc: bool,
    pub url: String,
    /// "Body.Data.Site.P_Grid", "meters.0.power"; empty: not chosen yet.
    pub path: String,
    pub unit: String,
}

pub type Page = Value;

/// What the user typed → a full address. The path and what follows "?" are kept.
pub fn check_address(typed: &str) -> Option<String> {
    let t = typed.trim().split('#').next()?;
    // the names of dates may stand after the computer's name
    let plain = prices::DATES.iter().fold(t.to_string(), |t, d| t.replace(d, "0"));
    if !plain.chars().all(|c| c.is_ascii_graphic()) || plain.contains(['\\', '"', '<', '>', '^', '`', '{', '}', '|']) {
        return None;
    }
    let full = if t.contains("://") { t.to_string() } else { format!("http://{t}") };
    let start = full.find("://")? + 3;
    let end = full[start..].find(['/', '?']).map_or(full.len(), |i| start + i);
    let door = check_url(&full[..end]).filter(|d| !d.contains('{'))?;
    let rest = &full[end..];
    Some(format!("{door}{}{rest}", if rest.starts_with('?') { "/" } else { "" }))
}

/// evcc: only the computer matters, 7070 is its own port.
pub fn check_evcc(typed: &str) -> Option<String> {
    let t = typed.trim();
    let door = check_url(&if t.contains("://") { t.to_string() } else { format!("http://{t}") })?;
    let has_port = door.rsplit_once(':').is_some_and(|(_, p)| p.parse::<u16>().is_ok());
    Some(if has_port || t.contains("://") { door } else { format!("{door}:7070") })
}

pub fn fetch(agent: &ureq::Agent, url: &str) -> Result<Page, Link> {
    let (body, _) = readings::get(agent, url, None, PAGE)?.ok_or(Link::Other)?;
    let t = body.trim().trim_start_matches('\u{feff}');
    if let Ok(v) = serde_json::from_str(t) {
        return Ok(v);
    }
    // one bare word or "21.5 °C"
    let plain = !t.is_empty() && t.len() <= 40 && !t.contains(['<', '{', '\n']);
    if plain { Ok(Value::String(t.into())) } else { Err(Link::Other) }
}

/// The value at a path. Names may have dots in them, so every way to split is tried.
pub fn at<'a>(v: &'a Value, path: &str) -> Option<&'a Value> {
    if path.is_empty() {
        return Some(v);
    }
    let rest = |name: &str| path.strip_prefix(name).and_then(|r| if r.is_empty() { Some(r) } else { r.strip_prefix('.').filter(|r| !r.is_empty()) });
    match v {
        Value::Object(m) => m.iter().find_map(|(k, x)| at(x, rest(k)?)),
        Value::Array(a) => {
            let (n, r) = path.split_once('.').unwrap_or((path, ""));
            at(a.get(n.parse::<usize>().ok()?)?, r)
        }
        _ => None,
    }
}

/// A number and the unit written behind it, if any: 21.5, "21.5", "21.5 °C".
pub fn number(v: &Value) -> Option<(f64, &str)> {
    let (n, unit) = match v {
        Value::Number(n) => (n.as_f64()?, ""),
        Value::String(s) => {
            let s = s.trim();
            let (n, unit) = s.split_once(char::is_whitespace).unwrap_or((s, ""));
            (n.parse().ok()?, unit.trim())
        }
        _ => return None,
    };
    n.is_finite().then_some((n, unit))
}

fn on_off(v: &Value) -> Option<bool> {
    match v {
        Value::Bool(b) => Some(*b),
        Value::Number(n) => [(0.0, false), (1.0, true)].iter().find(|(x, _)| n.as_f64() == Some(*x)).map(|(_, b)| *b),
        Value::String(s) => match s.trim().to_ascii_lowercase().as_str() {
            "on" | "true" | "1" => Some(true),
            "off" | "false" | "0" => Some(false),
            _ => None,
        },
        _ => None,
    }
}

fn read(slot: Slot, v: &Value, unit: &str) -> Reading {
    if slot == Slot::Switch {
        return on_off(v).map(|b| b as u8 as f64).ok_or(Gone::Sensor);
    }
    let (n, own) = number(v).ok_or(Gone::Sensor)?;
    let unit = if own.is_empty() { unit } else { own };
    match slot {
        Slot::Room => celsius(n, unit),
        Slot::Grid | Slot::Battery => watts(n, unit),
        _ => Some(n),
    }
    .ok_or(Gone::Unit)
}

/// Every value of the answer that could be this reading.
fn leaves(slot: Slot, v: &Value, path: &str, out: &mut Vec<Sensor>) {
    if out.len() >= FOUND {
        return;
    }
    let join = |k: &str| if path.is_empty() { k.to_string() } else { format!("{path}.{k}") };
    match v {
        Value::Object(m) => m.iter().for_each(|(k, x)| leaves(slot, x, &join(k), out)),
        Value::Array(a) => a.iter().enumerate().for_each(|(n, x)| leaves(slot, x, &join(&n.to_string()), out)),
        _ => {
            if if slot == Slot::Switch { on_off(v).is_some() } else { number(v).is_some() } {
                let text = v.as_str().map_or_else(|| v.to_string(), |s| s.trim().to_string());
                let path = if path.is_empty() { WHOLE } else { path };
                out.push(Sensor::plain(path, &text));
            }
        }
    }
}

impl Web {
    pub fn reading(&self, slot: Slot, page: &Page, price_unit: &str) -> Reading {
        if self.evcc {
            // before version 0.207 everything was inside "result"
            let s = page.get("result").unwrap_or(page);
            let (path, unit) = match slot {
                Slot::Grid => ("grid.power", "W"),
                Slot::Battery => ("battery.power", "W"),
                Slot::Price => ("tariffGrid", ""),
                _ => return Err(Gone::Sensor),
            };
            let now = self.currency(page);
            if slot == Slot::Price && !price_unit.is_empty() && !now.is_empty() && now != price_unit {
                return Err(Gone::Unit);
            }
            return read(slot, at(s, path).ok_or(Gone::Sensor)?, unit);
        }
        let v = match self.path.as_str() {
            "" => return Err(Gone::Waiting),
            WHOLE => page,
            p => at(page, p).ok_or(Gone::Sensor)?,
        };
        read(slot, v, &self.unit)
    }

    /// The prices of a whole day, when the page is such a list. `Err`: it is one, but which row
    /// is about now cannot be told.
    pub fn prices(&self, page: &Page) -> Result<Option<Vec<Row>>, Gone> {
        if self.evcc || self.path.is_empty() {
            return Ok(None);
        }
        match prices::place(page, &self.path, prices::epoch()) {
            Place::Fixed => Ok(None),
            Place::List(l) => Ok(Some(l)),
            Place::Nowhere => Err(Gone::Hour),
        }
    }

    /// The unit of evcc's price: "EUR/kWh".
    pub fn currency(&self, page: &Page) -> String {
        let c = page.get("result").unwrap_or(page).get("currency").and_then(Value::as_str).unwrap_or("");
        let fine = self.evcc && c.len() == 3 && c.chars().all(|c| c.is_ascii_uppercase());
        if fine { format!("{c}/kWh") } else { String::new() }
    }

    pub fn offers(&self, slot: Slot, page: &Page) -> Vec<Sensor> {
        let mut out = Vec::new();
        if !self.evcc {
            if slot == Slot::Price {
                return prices::offers(page, prices::epoch(), FOUND);
            }
            leaves(slot, page, "", &mut out);
        }
        out
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::readings::tests::{answer, serve};
    use serde_json::json;

    #[test]
    fn addresses() {
        let ok = |a: &str, b: &str| assert_eq!(check_address(a).as_deref(), Some(b), "{a}");
        ok("192.168.1.10/status", "http://192.168.1.10/status");
        ok(" http://Meter.local/rpc/EM.GetStatus?id=0#top ", "http://meter.local/rpc/EM.GetStatus?id=0");
        ok("http://192.168.1.10?x=1", "http://192.168.1.10/?x=1");
        ok("https://prices.example/Now", "https://prices.example/Now");
        ok("https://p.example/{yyyy}/{mm}-{dd}?a={date}&b={tomorrow}", "https://p.example/{yyyy}/{mm}-{dd}?a={date}&b={tomorrow}");
        ok("[fd00::1]:81/a", "http://[fd00::1]:81/a");
        for bad in ["", "/x", "http://user:word@home/x", "ftp://x/y", "file:///etc/passwd", "http://home/a b", "http://home/\r\nX: y", "http://home:0/x", "http://{dd}.home/x", "http://home/{day}", "http://home/ä"] {
            assert_eq!(check_address(bad), None, "{bad}");
        }
        let ok = |a: &str, b: &str| assert_eq!(check_evcc(a).as_deref(), Some(b), "{a}");
        ok("evcc.local", "http://evcc.local:7070");
        ok("192.168.1.10:7071/#/config", "http://192.168.1.10:7071");
        ok("http://evcc.local:7070/", "http://evcc.local:7070");
        ok("https://evcc.example.org", "https://evcc.example.org");
        ok("[::1]", "http://[::1]:7070");
        assert_eq!(check_evcc("me@home"), None);
    }

    fn web(path: &str, unit: &str) -> Web {
        Web { evcc: false, url: String::new(), path: path.into(), unit: unit.into() }
    }

    #[test]
    fn values_at_a_path() {
        // the shapes of a Fronius inverter, a Shelly meter and ioBroker
        let p = json!({"Body": {"Data": {"Site": {"P_Grid": -511.99, "P_Akku": null}}}, "emeters": [{"power": 1.5}, {"power": "2"}], "a.b.0": {"val": 7, "ok": true}, "t": "71.6 °F", "u": "3 kWh", "x": "NaN"});
        let r = |slot, path: &str, unit: &str| web(path, unit).reading(slot, &p, "");
        assert_eq!(r(Slot::Grid, "Body.Data.Site.P_Grid", "W"), Ok(-511.99));
        assert_eq!(r(Slot::Grid, "emeters.0.power", "kW"), Ok(1500.0));
        assert_eq!(r(Slot::Grid, "emeters.1.power", "W"), Ok(2.0));
        assert_eq!(r(Slot::Grid, "a.b.0.val", "W"), Ok(7.0));
        // its own unit counts, not the chosen one
        assert!((r(Slot::Room, "t", "°C").unwrap() - 22.0).abs() < 1e-9);
        assert_eq!(r(Slot::Grid, "u", "W"), Err(Gone::Unit));
        // never 0 for something that is not there
        for path in ["Body.Data.Site.P_Akku", "Body.Data.Site", "Body.Data.Site.P", "emeters.2.power", "emeters.x", "a.b.0.val.z", "x", "nothing", "a.b.0.ok"] {
            assert_eq!(r(Slot::Battery, path, "W"), Err(Gone::Sensor), "{path}");
        }
        assert_eq!(r(Slot::Battery, "", "W"), Err(Gone::Waiting));
        assert_eq!((r(Slot::Switch, "a.b.0.ok", ""), r(Slot::Switch, "a.b.0.val", "")), (Ok(1.0), Err(Gone::Sensor)));
        assert_eq!(web(".", "").reading(Slot::Price, &json!(-0.01), ""), Ok(-0.01));
        // what is offered can also be read
        for slot in [Slot::Grid, Slot::Switch] {
            let found = web("", "").offers(slot, &p);
            assert!(!found.is_empty());
            for s in found {
                assert_ne!(web(&s.id, "W").reading(slot, &p, ""), Err(Gone::Sensor), "{}", s.id);
            }
        }
        assert_eq!(web("", "").offers(Slot::Grid, &json!(5))[0].id, ".");
    }

    #[test]
    fn evcc_old_and_new() {
        let e = Web { evcc: true, ..web("", "") };
        let new = json!({"currency": "EUR", "tariffGrid": 0.353, "grid": {"power": 0}, "battery": {"power": 3183.1}});
        for p in [json!({"result": new}), new] {
            assert_eq!((e.reading(Slot::Grid, &p, ""), e.reading(Slot::Battery, &p, "")), (Ok(0.0), Ok(3183.1)));
            assert_eq!((e.reading(Slot::Price, &p, "EUR/kWh"), e.reading(Slot::Price, &p, "SEK/kWh")), (Ok(0.353), Err(Gone::Unit)));
            assert_eq!((e.currency(&p).as_str(), e.offers(Slot::Grid, &p).len()), ("EUR/kWh", 0));
            assert_eq!(e.reading(Slot::Room, &p, ""), Err(Gone::Sensor));
        }
        assert_eq!(e.reading(Slot::Battery, &json!({"grid": {"power": 1}}), ""), Err(Gone::Sensor));
    }

    #[test]
    fn odd_answers() {
        let (url, h) = serve(vec![
            answer("200 OK", " 21.5 °C\n"),
            answer("200 OK", "on"),
            answer("200 OK", "<html>a router</html>"),
            answer("200 OK", ""),
            answer("302 Found", ""),
            answer("403 Forbidden", ""),
            answer("404 Not Found", "{}"),
            answer("429 Too Many Requests", ""),
            answer("200 OK", &"1".repeat(PAGE as usize + 1)),
        ]);
        let a = readings::agent("test");
        let get = || fetch(&a, &url);
        assert_eq!(web(".", "°C").reading(Slot::Room, &get().unwrap(), ""), Ok(21.5));
        assert_eq!(web(".", "").reading(Slot::Switch, &get().unwrap(), ""), Ok(1.0));
        for link in [Link::Other, Link::Other, Link::Other, Link::Refused, Link::Other, Link::NoAnswer, Link::Other] {
            assert_eq!(get().unwrap_err(), link);
        }
        // no key, no password, whatever the answer was
        assert!(h.join().unwrap().iter().all(|q| q.starts_with("GET / HTTP/1.1\n") && !q.to_lowercase().contains("authorization")));
        assert_eq!(fetch(&a, "http://203.0.113.5/x").unwrap_err(), Link::NotHome);
    }
}
