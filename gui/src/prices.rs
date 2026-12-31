// Copyright (c) 2026 Nember developers
// Distributed under the MIT software license, see the accompanying
// file LICENSE or http://www.opensource.org/licenses/mit-license.php.

//! A page with the prices of a whole day: which row is about now? No provider is known here,
//! only shapes: rows with a time in them, a list of times beside a list of prices, or times
//! as names. A row counts only for its own time, never for its place in the list; a list whose
//! times cannot be told for certain (no time zone) is not read at all, and the card rests.

use crate::homeassistant::Sensor;
use crate::web::{at, number};
use serde_json::{Map, Value};

/// One price and the time it is for, seconds since 1970.
#[derive(Clone, Debug, PartialEq)]
pub struct Row {
    pub from: i64,
    pub to: i64,
    pub price: f64,
}

/// The next page may come a little after midnight.
const LATE: i64 = 180;
/// One row alone does not tell how long it holds: an hour, and the time to notice the next.
const ALONE: i64 = 75 * 60;
/// A list with this many rows and no times is a list of hours all the same.
const MANY: usize = 12;
/// "*" in a path: the row that is about now.
const NOW: &str = "*";

pub fn epoch() -> i64 {
    std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0, |d| d.as_secs() as i64)
}

/// How far the clock on the wall is ahead of UTC, seconds.
pub fn zone() -> i64 {
    let t = crate::platform::local_time();
    let ahead = (t.date * 1440 + t.minute as i64) * 60 - epoch() + 30;
    (ahead as f64 / 900.0).round() as i64 * 900
}

// ------------------------------------------------------------------ times

/// "2026-12-29T18:45:00.000+01:00" and its relatives. Without a zone only when `utc`.
fn iso(s: &str, utc: bool) -> Option<i64> {
    let b = s.as_bytes();
    let n = |r: std::ops::Range<usize>| s.get(r).filter(|x| x.bytes().all(|c| c.is_ascii_digit())).and_then(|x| x.parse::<i64>().ok());
    if b.len() < 16 || b[4] != b'-' || b[7] != b'-' || !matches!(b[10], b'T' | b' ') || b[13] != b':' {
        return None;
    }
    let (y, mo, d, h, mi) = (n(0..4)?, n(5..7)?, n(8..10)?, n(11..13)?, n(14..16)?);
    let mut rest = &s[16..];
    let mut sec = 0;
    if rest.starts_with(':') {
        sec = n(17..19)?;
        rest = &s[19..];
        if let Some(f) = rest.strip_prefix('.') {
            rest = f.trim_start_matches(|c: char| c.is_ascii_digit());
        }
    }
    let ahead = match rest.trim() {
        "" if utc => 0,
        "Z" | "z" => 0,
        z => {
            let sign = match z.as_bytes().first()? {
                b'+' => 1,
                b'-' => -1,
                _ => return None,
            };
            let digits = z[1..].replacen(':', "", 1);
            if !matches!(digits.len(), 2 | 4) || !digits.bytes().all(|c| c.is_ascii_digit()) {
                return None;
            }
            sign * (digits[..2].parse::<i64>().ok()? * 3600 + digits.get(2..4).and_then(|m| m.parse::<i64>().ok()).unwrap_or(0) * 60)
        }
    };
    let fine = (1..=12).contains(&mo) && (1..=31).contains(&d) && h < 24 && mi < 60 && sec < 61 && ahead.abs() <= 14 * 3600;
    fine.then(|| crate::history::date(y, mo, d) * 86_400 + h * 3600 + mi * 60 + sec - ahead)
}

/// Seconds or milliseconds since 1970 (from 2017 to 2100), or a written time.
fn moment(name: &str, v: &Value) -> Option<i64> {
    let count = |n: f64| match n {
        1.5e9..4.1e9 => Some(n as i64),
        1.5e12..4.1e12 => Some((n / 1000.0) as i64),
        _ => None,
    };
    let name = name.to_ascii_lowercase();
    match v {
        Value::Number(n) => count(n.as_f64()?),
        Value::String(s) => iso(s.trim(), name.contains("utc") || name.contains("gmt")).or_else(|| count(s.trim().parse().ok()?)),
        _ => None,
    }
}

/// Something with a date in it, even if it cannot be told which moment it is.
fn dated(v: &Value) -> bool {
    v.as_str().is_some_and(|s| {
        let b = s.trim().as_bytes();
        b.len() >= 8 && (b[..4].iter().all(u8::is_ascii_digit) && matches!(b[4], b'-' | b'/') || b[2] == b'.' && b[5] == b'.' || b[2] == b'/' && b[5] == b'/')
    })
}

/// When a row begins and, if it says so, ends.
fn span(row: &Map<String, Value>) -> Option<(i64, Option<i64>)> {
    let mut best: Option<(u8, i64)> = None;
    let mut end = None;
    for (k, v) in row {
        let Some(t) = moment(k, v) else { continue };
        let name = k.to_ascii_lowercase();
        let has = |words: &[&str]| words.iter().any(|w| name.contains(w));
        if has(&["creat", "updat", "publish", "modif"]) {
            continue;
        }
        if has(&["end", "until", "till", "stop"]) || name == "to" || name.ends_with("_to") || k.ends_with("To") {
            end = Some(t);
            continue;
        }
        let rank = if has(&["start", "from", "begin"]) { 0 } else if has(&["time", "stamp"]) { 1 } else { 2 };
        if best.is_none_or(|b| (rank, t) < b) {
            best = Some((rank, t));
        }
    }
    best.map(|(_, from)| (from, end.filter(|e| *e > from)))
}

// ------------------------------------------------------------------ shapes

enum Shape<'a> {
    /// Rows with their times.
    Timed(Vec<(i64, Option<i64>, &'a Value)>),
    /// Looks like the hours of a day, but which row is now is not certain.
    Unclear,
    Plain,
}

fn shape<'a>(v: &'a Value, parent: Option<&'a Value>) -> Shape<'a> {
    match v {
        Value::Array(a) => {
            let rows: Vec<_> = a.iter().map_while(|x| x.as_object().and_then(span).map(|(f, t)| (f, t, x))).collect();
            if !a.is_empty() && rows.len() == a.len() {
                return Shape::Timed(rows);
            }
            if !a.is_empty() && a.iter().all(|x| !x.is_object() && !x.is_array()) {
                // times beside prices
                let beside = parent.and_then(Value::as_object).and_then(|m| {
                    m.iter().filter(|(_, x)| !std::ptr::eq(*x, v)).find_map(|(k, x)| {
                        let x = x.as_array().filter(|x| x.len() == a.len())?;
                        x.iter().map(|t| moment(k, t)).collect::<Option<Vec<_>>>()
                    })
                });
                if let Some(times) = beside {
                    return Shape::Timed(times.into_iter().zip(a).map(|(t, x)| (t, None, x)).collect());
                }
            }
            let hours = a.len() >= MANY || a.iter().any(|x| x.as_object().is_some_and(|m| m.iter().any(|(k, v)| dated(v) || moment(k, v).is_some())));
            if a.len() > 1 && hours { Shape::Unclear } else { Shape::Plain }
        }
        Value::Object(m) if m.len() > 1 => {
            let rows: Vec<_> = m.iter().map_while(|(k, x)| Some((moment("", &Value::String(k.clone()))?, None, x))).collect();
            if rows.len() == m.len() {
                Shape::Timed(rows)
            } else if m.len() >= MANY && m.keys().all(|k| k.starts_with(|c: char| c.is_ascii_digit())) {
                Shape::Unclear
            } else {
                Shape::Plain
            }
        }
        _ => Shape::Plain,
    }
}

fn join(path: &str, name: &str) -> String {
    if path.is_empty() { name.into() } else { format!("{path}.{name}") }
}

/// Every value that could be a price; of a list with times only one, the price now.
fn leaves(v: &Value, parent: Option<&Value>, path: &str, now: i64, most: usize, out: &mut Vec<Sensor>) {
    if out.len() >= most {
        return;
    }
    match shape(v, parent) {
        Shape::Unclear => return,
        Shape::Timed(rows) => {
            let row = rows.iter().filter(|r| r.0 <= now).max_by_key(|r| r.0).or(rows.first());
            if let Some((_, _, x)) = row {
                leaves(x, None, &join(path, NOW), now, most, out);
            }
            return;
        }
        Shape::Plain => {}
    }
    match v {
        Value::Object(m) => {
            let first = out.len();
            for (k, x) in m.iter().filter(|(k, x)| moment(k, x).is_none()) {
                leaves(x, Some(v), &join(path, k), now, most, out);
            }
            // a unit written beside the numbers
            if let Some(u) = m.get("unit").and_then(Value::as_str).filter(|u| u.len() <= 16) {
                out[first..].iter_mut().filter(|s| s.unit.is_empty()).for_each(|s| s.unit = u.into());
            }
        }
        Value::Array(a) => a.iter().enumerate().for_each(|(n, x)| leaves(x, None, &join(path, &n.to_string()), now, most, out)),
        _ if number(v).is_some() => {
            let text = v.as_str().map_or_else(|| v.to_string(), |s| s.trim().to_string());
            out.push(Sensor::plain(if path.is_empty() { "." } else { path }, &text));
        }
        _ => {}
    }
}

pub fn offers(page: &Value, now: i64, most: usize) -> Vec<Sensor> {
    let mut out = Vec::new();
    leaves(page, None, "", now, most, &mut out);
    out
}

/// What a path means on this page.
pub enum Place {
    Fixed,
    List(Vec<Row>),
    /// Not there, or a row whose time is not certain.
    Nowhere,
}

pub fn place(page: &Value, path: &str, now: i64) -> Place {
    if path.split('.').any(|p| p == NOW) {
        return Place::List(list(page, path));
    }
    let offered = offers(page, now, usize::MAX);
    if offered.iter().any(|s| s.id == path) {
        return Place::Fixed;
    }
    // a row chosen by its number means the row of now
    let parts: Vec<&str> = path.split('.').collect();
    for i in (0..parts.len()).filter(|i| parts[*i].parse::<usize>().is_ok()) {
        let mut p = parts.clone();
        p[i] = NOW;
        let p = p.join(".");
        if offered.iter().any(|s| s.id == p) {
            return Place::List(list(page, &p));
        }
    }
    Place::Nowhere
}

fn list(page: &Value, path: &str) -> Vec<Row> {
    let whole = format!(".{path}.");
    let Some((before, after)) = whole.split_once(".*.") else { return Vec::new() };
    let (before, after) = (before.trim_start_matches('.'), after.trim_end_matches('.'));
    let parent = before.rsplit_once('.').map_or(Some(page), |(p, _)| at(page, p)).filter(|_| !before.is_empty());
    let Some(Shape::Timed(mut rows)) = at(page, before).map(|v| shape(v, parent)) else { return Vec::new() };
    rows.sort_by_key(|r| r.0);
    let gaps = rows.windows(2).map(|w| w[1].0 - w[0].0).filter(|g| *g > 0);
    let step = gaps.min().map_or(ALONE, |g| g.min(86_400));
    // a page of the last minutes is always a little behind
    let slack = if step < 600 { 900 } else { 0 };
    let mut out: Vec<Row> = Vec::new();
    for (i, (from, to, x)) in rows.iter().enumerate() {
        let next = rows[i + 1..].iter().map(|r| r.0).find(|t| t > from);
        let to = to.unwrap_or(from + step + if next.is_none() { slack } else { 0 });
        let Some(price) = at(x, after).and_then(number).map(|n| n.0) else { continue };
        match out.last() {
            // two prices for the same time (two areas or two tariffs in one list)
            Some(r) if r.from == *from && r.price != price => return Vec::new(),
            Some(r) if r.from == *from => {}
            _ => out.push(Row { from: *from, to, price }),
        }
    }
    out
}

// ------------------------------------------------------------------ reading a list

pub fn price_at(rows: &[Row], t: i64) -> Option<f64> {
    let last = rows.last()?;
    let row = rows.iter().rev().find(|r| r.from <= t && t < r.to);
    row.or(Some(last).filter(|r| (r.to..r.to + LATE).contains(&t))).map(|r| r.price)
}

/// The row that comes after now.
pub fn next(rows: &[Row], t: i64) -> Option<&Row> {
    rows.iter().find(|r| r.from > t)
}

/// A new page, and what an older one still knows about the time before it.
pub fn merge(old: &[Row], new: Vec<Row>, now: i64) -> Vec<Row> {
    let first = new.first().map_or(i64::MAX, |r| r.from);
    let mut all: Vec<Row> = old.iter().filter(|r| r.to <= first && r.to > now - 86_400).cloned().collect();
    all.extend(new);
    all
}

/// Seconds until the page is asked again. Tomorrow's prices do not change every minute, and the
/// address belongs to somebody else.
pub fn wait(rows: &[Row], now: i64) -> i64 {
    let left = rows.last().map_or(0, |r| r.to - now);
    if left <= 0 {
        return 300;
    }
    // not every computer at the same second
    let late = 5 + std::process::id() as i64 % 60;
    (if left > 7200 { 1800 } else { 300 }).min(left + late)
}

// ------------------------------------------------------------------ a date in the address

/// What may stand in an address in the place of a date.
pub const DATES: [&str; 5] = ["{date}", "{tomorrow}", "{yyyy}", "{mm}", "{dd}"];

fn parts(date: i64) -> [String; 3] {
    let (m, d) = crate::history::month_day(date);
    let y = (1970..).find(|y| crate::history::date(y + 1, 1, 1) > date).unwrap_or(1970);
    [format!("{y:04}"), format!("{m:02}"), format!("{d:02}")]
}

/// The day the page is asked for: today, and just before the prices end, the next one.
pub fn page_day(rows: Option<&[Row]>, now: i64, zone: i64) -> i64 {
    let end = rows.and_then(|r| r.last()).map(|r| r.to).filter(|e| (0..1800).contains(&(e - now)));
    (end.map_or(now, |e| e + 60) + zone).div_euclid(86_400)
}

pub fn fill(url: &str, date: i64) -> String {
    let [y, m, d] = parts(date);
    let values = [format!("{y}-{m}-{d}"), parts(date + 1).join("-"), y, m, d];
    DATES.iter().zip(values).fold(url.into(), |u, (name, v)| u.replace(name, &v))
}

/// Today's and tomorrow's date in an address that was copied from a browser → their names.
pub fn unfill(url: &str, today: i64) -> String {
    let [y, m, d] = parts(today);
    url.replace(&format!("{y}-{m}-{d}"), "{date}")
        .replace(&parts(today + 1).join("-"), "{tomorrow}")
        .replace(&format!("{y}/{m}-{d}"), "{yyyy}/{mm}-{dd}")
        .replace(&format!("{y}/{m}/{d}"), "{yyyy}/{mm}/{dd}")
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    /// 29.12.2026 18:50 UTC
    const T: i64 = 1_798_570_200;

    #[test]
    fn times() {
        for (s, utc, want) in [
            ("2026-12-29T18:50:00Z", false, Some(T)),
            ("2026-12-29T19:50:00.000+01:00", false, Some(T)),
            ("2026-12-29 13:20-0530", false, Some(T)),
            ("2026-12-29T18:50:00", true, Some(T)),
            ("2026-12-29T18:50:00", false, None),
            ("2026-12-29", true, None),
            ("2026-13-29T18:50Z", false, None),
            ("2026-12-29T18:50+1", false, None),
            ("2026-12-29T18:50é", false, None),
            ("ä026-12-29T18:50Z", false, None),
        ] {
            assert_eq!(iso(s, utc), want, "{s}");
        }
        assert_eq!([json!(T), json!(T * 1000), json!((T * 1000).to_string()), json!(102.4), json!(null)].map(|v| moment("x", &v)), [Some(T), Some(T), Some(T), None, None]);
        assert_eq!(moment("TimeUTC", &json!("2026-12-29T18:50:00")), Some(T));
    }

    fn read(page: &Value, path: &str, t: i64) -> Option<f64> {
        match place(page, path, t) {
            Place::List(l) => price_at(&l, t),
            Place::Fixed => number(at(page, path)?).map(|n| n.0),
            Place::Nowhere => None,
        }
    }

    fn ids(page: &Value) -> Vec<String> {
        offers(page, T, 100).into_iter().map(|s| s.id).collect()
    }

    /// The shapes of public price pages, each with 1 for the hour from 18:00 UTC, 2 for the next.
    #[test]
    fn the_row_of_now() {
        let h = T - 50 * 60;
        let pages = [
            ("data.*.p", json!({"object": "list", "data": [{"start_timestamp": h * 1000, "end_timestamp": (h + 3600) * 1000, "p": 1, "unit": "Eur/MWh"}, {"start_timestamp": (h + 3600) * 1000, "end_timestamp": (h + 7200) * 1000, "p": 2}]})),
            ("data.ee.*.p", json!({"success": true, "data": {"ee": [{"timestamp": h, "p": 1}, {"timestamp": h + 3600, "p": 2}]}})),
            // the newest first
            ("results.*.p", json!({"count": 9, "results": [{"p": 2, "valid_from": "2026-12-29T19:00:00Z", "valid_to": "2026-12-29T20:00:00Z"}, {"p": 1, "valid_from": "2026-12-29T18:00:00Z", "valid_to": "2026-12-29T19:00:00Z"}]})),
            ("*.p", json!([{"p": 1, "time_start": "2026-12-29T19:00:00+01:00", "time_end": "2026-12-29T20:00:00+01:00"}, {"p": 2, "time_start": "2026-12-29T20:00:00+01:00", "time_end": "2026-12-29T21:00:00+01:00"}])),
            ("in.0.values.*.p", json!({"in": [{"title": "x", "values": [{"p": "1", "datetime": "2026-12-29T19:00:00.000+01:00"}, {"p": "2", "datetime": "2026-12-29T20:00:00.000+01:00"}]}]})),
            ("price.*", json!({"unix_seconds": [h, h + 3600], "price": [1, 2], "unit": "EUR / MWh"})),
            ("*", json!({"2026-12-29T18:00:00Z": 1, "2026-12-29T19:00:00Z": 2})),
            ("records.*.p", json!({"records": [{"TimeUTC": "2026-12-29T19:00:00", "TimeDK": "2026-12-29T20:00:00", "p": 2}, {"TimeUTC": "2026-12-29T18:00:00", "TimeDK": "2026-12-29T19:00:00", "p": 1}]})),
            ("a.*.per.EE", json!({"a": [{"deliveryStart": "2026-12-29T18:00:00Z", "deliveryEnd": "2026-12-29T19:00:00Z", "per": {"EE": 1}}, {"deliveryStart": "2026-12-29T19:00:00Z", "deliveryEnd": "2026-12-29T20:00:00Z", "per": {"EE": 2}}]})),
        ];
        for (path, page) in &pages {
            assert!(ids(page).iter().any(|i| i == path), "{path} {:?}", ids(page));
            let at = |t| read(page, path, t);
            assert_eq!([at(T), at(T + 599), at(T + 600), at(T + 4199 + 170)], [Some(1.0), Some(1.0), Some(2.0), Some(2.0)], "{path}");
            // before the first and after the last there is no price
            assert_eq!([at(h - 1), at(h + 7200 + LATE)], [None, None], "{path}");
        }
        assert_eq!((offers(&pages[0].1, T, 9)[0].unit.as_str(), offers(&pages[5].1, T, 9)[0].unit.as_str()), ("Eur/MWh", "EUR / MWh"));
        // chosen by its number in an earlier version: the row of now, not that row
        assert_eq!((read(&pages[0].1, "data.0.p", T + 700), read(&pages[0].1, "data.1.p", T)), (Some(2.0), Some(1.0)));
    }

    #[test]
    fn an_uncertain_list_is_not_read() {
        let hours: Vec<Value> = (0..24).map(|h| json!({"hour": h, "p": 0.1})).collect();
        let named: Map<String, Value> = (0..24).map(|h| (format!("{h:02}-{:02}", h + 1), json!({"p": 1}))).collect();
        for page in [
            json!([{"t": "2026-12-29T18:00:00", "p": 1}, {"t": "2026-12-29T19:00:00", "p": 2}]),
            json!([{"d": "29.12.2026", "p": 1}, {"d": "30.12.2026", "p": 2}]),
            json!({"prices": vec![0.1; 24]}),
            json!(hours),
            Value::Object(named),
        ] {
            assert!(ids(&page).iter().all(|i| !i.contains('p')), "{:?}", ids(&page));
            for path in ["0.p", "prices.3", "3.p", "18-19.p"] {
                assert_eq!(read(&page, path, T), None);
            }
        }
        // two areas in one list, and a page of yesterday
        let two = json!([{"from": T, "area": "A", "p": 1}, {"from": T, "area": "B", "p": 2}]);
        assert_eq!(read(&two, "*.p", T), None);
        let old = json!([{"from": T - 90_000, "p": 1}, {"from": T - 86_400, "p": 2}]);
        assert_eq!((read(&old, "*.p", T), read(&old, "0.p", T)), (None, None));
        // an hour without a price has none
        let hole = json!([{"from": T - 3600, "p": 1}, {"from": T, "p": null}, {"from": T + 3600, "p": 3}]);
        assert_eq!([T - 1, T, T + 3600].map(|t| read(&hole, "*.p", t)), [Some(1.0), None, Some(3.0)]);
    }

    #[test]
    fn single_prices_and_the_last_minutes() {
        assert_eq!(read(&json!({"price": 7.2}), "price", T), Some(7.2));
        assert_eq!(ids(&json!({"DateTime": "2026-12-29T18:45:00Z", "PriceNoTax": 0.05, "a": {"b": "x"}})), ["PriceNoTax"]);
        assert_eq!(ids(&json!({"tariffs": [{"name": "day", "p": 1}, {"name": "night", "p": 2}]})), ["tariffs.0.p", "tariffs.1.p"]);
        // one row: it holds for its hour
        let one = json!({"data": [{"timestamp": T, "p": 5}]});
        assert_eq!([0, 3600, 5000].map(|s| read(&one, "data.0.p", T + s)), [Some(5.0), Some(5.0), None]);
        // every five minutes, a little behind
        let live = json!([{"millisUTC": (T * 1000).to_string(), "price": "3.1"}, {"millisUTC": ((T - 300) * 1000).to_string(), "price": "2.9"}]);
        assert_eq!([0, 600, 1500].map(|s| read(&live, "*.price", T + s)), [Some(3.1), Some(3.1), None]);
    }

    #[test]
    fn pages_follow_each_other() {
        let day = |from: i64, p: f64| (0..24).map(|h| Row { from: from + h * 3600, to: from + (h + 1) * 3600, price: p }).collect::<Vec<_>>();
        let (a, b) = (day(T, 1.0), day(T + 86_400, 2.0));
        let both = merge(&a, b.clone(), T + 86_000);
        assert_eq!((price_at(&both, T + 86_399), price_at(&both, T + 86_400), both.len()), (Some(1.0), Some(2.0), 48));
        // the new page wins where both know
        assert_eq!(merge(&a, day(T, 3.0), T).len(), 24);
        // nothing came: what is known holds until it ends
        assert_eq!(price_at(&merge(&a, vec![], T), T + 60), Some(1.0));
        assert_eq!(next(&a, T).map(|r| r.from), Some(T + 3600));
        assert_eq!((wait(&a, T), wait(&a, T + 80_000), wait(&[], T)), (1800, 300, 300));
        assert!((65..=124).contains(&wait(&a, T + 86_340)));
        // shortly before the end the page of the next day is asked for
        let date = |t, zone| fill("{date} {yyyy}/{mm}-{dd} {tomorrow}", page_day(Some(&a), t, zone));
        let end = T + 86_400;
        assert_eq!(date(T, 7200), "2026-12-29 2026/12-29 2026-12-30");
        assert_eq!((page_day(Some(&a), end - 1900, 0), page_day(Some(&a), end - 100, 18_600)), (T / 86_400 + 1, T / 86_400 + 2));
        assert_eq!(fill("{date} {tomorrow}", crate::history::date(2026, 12, 31)), "2026-12-31 2027-01-01");
        let url = "https://x.example/2026/12-29_A.json?start=2026-12-29T00:00&end=2026-12-30T00:00";
        let named = unfill(url, T / 86_400);
        assert_eq!(named, "https://x.example/{yyyy}/{mm}-{dd}_A.json?start={date}T00:00&end={tomorrow}T00:00");
        assert_eq!(fill(&named, T / 86_400), url);
        assert!(zone().abs() <= 14 * 3600);
    }
}
