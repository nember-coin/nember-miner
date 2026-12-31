// Copyright (c) 2026 Nember developers
// Distributed under the MIT software license, see the accompanying
// file LICENSE or http://www.opensource.org/licenses/mit-license.php.

//! The five readings of the home (room, grid, battery, price, switch) and the thread that
//! fetches them. Each reading comes from Home Assistant (`homeassistant`) or from a web
//! address of its own (`web`). This program only ever reads.
//!
//! The rules every source keeps:
//! - plain `http://` only goes to an address in the home network, checked on every connection
//!   for the very address that is then used;
//! - redirects and proxies are not followed, certificates are always checked;
//! - a missing, odd or old reading is "unknown", never 0, and then the card rests.

use crate::heater::{Gone, Reading};
use crate::homeassistant::{Client, Key, Sensor};
use crate::prices::{self, Row};
use crate::web::{self, Web};
use std::collections::HashMap;
use std::net::IpAddr;
use std::sync::{Arc, Condvar, Mutex};
use std::time::{Duration, Instant};
use ureq::unversioned::resolver::{DefaultResolver, ResolvedSocketAddrs, Resolver};
use ureq::unversioned::transport::{DefaultConnector, NextTimeout};

const POLL: Duration = Duration::from_secs(if cfg!(feature = "test-hooks") { 3 } else { 30 });
/// A price at an address of its own: such an address may belong to somebody else.
const POLL_PRICE: Duration = Duration::from_secs(if cfg!(feature = "test-hooks") { 6 } else { 300 });
/// A sensor or the connection may be away this long (a restart, bad Wi-Fi) before it counts.
const GRACE: Duration = Duration::from_secs(if cfg!(feature = "test-hooks") { 6 } else { 180 });

// ------------------------------------------------------------------ the readings

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Slot {
    Room,
    Grid,
    Battery,
    Price,
    Switch,
}

impl Slot {
    pub const ALL: [Slot; 5] = [Slot::Room, Slot::Grid, Slot::Battery, Slot::Price, Slot::Switch];

    /// The name in the settings file.
    pub fn name(self) -> &'static str {
        ["room", "grid", "battery", "price", "switch"][self as usize]
    }

    /// How long a sensor with this value may be silent, seconds. Home Assistant does not
    /// renew the time of a helper or an own sensor (template) while its value stays the
    /// same. A switch only speaks when it is turned.
    pub fn max_age(self, value: f64) -> f64 {
        match self {
            // Small battery sensors speak rarely while nothing changes.
            Slot::Room => 90.0 * 60.0,
            // A full battery stands at exactly 0 through a sunny afternoon.
            Slot::Battery if value == 0.0 => 12.0 * 3600.0,
            Slot::Grid | Slot::Battery => 5.0 * 60.0,
            // A night tariff is the same number for many hours.
            Slot::Price => 24.0 * 3600.0,
            Slot::Switch => f64::INFINITY,
        }
    }

    /// The same for an answer without a time: how long the number may stay exactly the same.
    /// A frozen meter must not keep the card running, but a tariff does stand still, and a
    /// room for a while: near a working card it warms, near a resting one it cools.
    fn max_still(self, value: f64) -> f64 {
        match self {
            Slot::Room => 3.0 * 3600.0,
            // one tariff through a long weekend
            Slot::Price => 4.0 * 86_400.0,
            _ => self.max_age(value),
        }
    }
}

pub fn watts(v: f64, unit: &str) -> Option<f64> {
    let k = match unit {
        "mW" => 1e-3,
        "W" => 1.0,
        "kW" => 1e3,
        "MW" => 1e6,
        _ => return None,
    };
    Some(v * k)
}

pub fn celsius(v: f64, unit: &str) -> Option<f64> {
    match unit {
        "°C" => Some(v),
        "°F" => Some((v - 32.0) / 1.8),
        "K" => Some(v - 273.15),
        _ => None,
    }
}

/// "Sat, 26 Dec 2026 10:00:00 GMT" → seconds since 1970.
pub fn http_time(s: &str) -> Option<f64> {
    let p: Vec<&str> = s.split_whitespace().collect();
    let [_, day, month, year, time, "GMT"] = p[..] else { return None };
    let m = "JanFebMarAprMayJunJulAugSepOctNovDec".find(month).filter(|i| month.len() == 3 && i % 3 == 0)? / 3 + 1;
    let t: Vec<i64> = time.split(':').filter_map(|x| x.parse().ok()).collect();
    let [h, min, sec] = t[..] else { return None };
    Some((crate::history::date(year.parse().ok()?, m as i64, day.parse().ok()?) * 86_400 + h * 3600 + min * 60 + sec) as f64)
}

// ------------------------------------------------------------------ the connection

/// How the last question went.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Link {
    /// Not used, or no address or key yet.
    Off,
    Waiting,
    Ok,
    /// 401: the key is wrong or was deleted. Not asked again by itself, as Home
    /// Assistant can block a computer that keeps coming with a wrong key.
    WrongKey,
    /// 403 (and 401 without a key): this computer is not let in.
    Refused,
    /// Plain http to an address outside the home.
    NotHome,
    Certificate,
    NoAnswer,
    /// Something answers, but not what was expected.
    Other,
}

impl Link {
    /// Would asking again bring anything before the user has changed something?
    fn hopeless(self) -> bool {
        matches!(self, Link::Off | Link::WrongKey | Link::Refused)
    }
}

/// An address of a home network or of this computer.
pub fn at_home(ip: IpAddr) -> bool {
    match ip.to_canonical() {
        IpAddr::V4(a) => a.is_private() || a.is_loopback() || a.is_link_local(),
        IpAddr::V6(a) => a.is_loopback() || a.is_unique_local() || a.is_unicast_link_local(),
    }
}

#[derive(Debug)]
struct NotHome;
impl std::fmt::Display for NotHome {
    fn fmt(&self, f: &mut std::fmt::Formatter) -> std::fmt::Result {
        f.write_str("not in the home network")
    }
}
impl std::error::Error for NotHome {}

/// For http, only the addresses of the home network are left to connect to.
#[derive(Debug, Default)]
struct HomeOnly(DefaultResolver);

impl Resolver for HomeOnly {
    fn resolve(&self, uri: &ureq::http::Uri, config: &ureq::config::Config, timeout: NextTimeout) -> Result<ResolvedSocketAddrs, ureq::Error> {
        let all = self.0.resolve(uri, config, timeout)?;
        if uri.scheme_str() == Some("https") {
            return Ok(all);
        }
        let mut home = self.empty();
        for a in all.iter().filter(|a| at_home(a.ip())) {
            home.push(*a);
        }
        if home.is_empty() { Err(ureq::Error::Other(Box::new(NotHome))) } else { Ok(home) }
    }
}

pub fn agent(version: &str) -> ureq::Agent {
    let config = ureq::Agent::config_builder()
        .timeout_global(Some(Duration::from_secs(15)))
        .timeout_connect(Some(Duration::from_secs(5)))
        .proxy(None)
        .max_redirects(0)
        .http_status_as_error(false)
        .user_agent(format!("nember-miner-gui/{version}"))
        .build();
    ureq::Agent::with_parts(config, DefaultConnector::default(), HomeOnly::default())
}

/// The answer, and the time on the other side's own clock. None: 404.
pub fn get(agent: &ureq::Agent, url: &str, key: Option<&str>, limit: u64) -> Result<Option<(String, f64)>, Link> {
    let bad = |e: ureq::Error| match e {
        ureq::Error::Rustls(_) | ureq::Error::Tls(_) => Link::Certificate,
        ureq::Error::Io(e) if e.get_ref().is_some_and(|i| i.to_string().to_ascii_lowercase().contains("certificate")) => Link::Certificate,
        ureq::Error::Other(e) if e.is::<NotHome>() => Link::NotHome,
        ureq::Error::Protocol(_) => Link::Other,
        _ => Link::NoAnswer,
    };
    let mut ask = agent.get(url);
    if let Some(k) = key {
        ask = ask.header("Authorization", format!("Bearer {k}"));
    }
    let mut r = ask.call().map_err(bad)?;
    match r.status().as_u16() {
        200 => {}
        401 if key.is_some() => return Err(Link::WrongKey),
        401 | 403 => return Err(Link::Refused),
        404 => return Ok(None),
        // 429: asked too often, later is fine
        429 | 500..=599 => return Err(Link::NoAnswer),
        _ => return Err(Link::Other),
    }
    let date = r.headers().get("date").and_then(|d| d.to_str().ok()).and_then(http_time);
    let now = date.unwrap_or_else(|| std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0.0, |d| d.as_secs_f64()));
    let body = r.body_mut().with_config().limit(limit).read_to_string().map_err(|_| Link::Other)?;
    Ok(Some((body, now)))
}

// ------------------------------------------------------------------ in the background

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Setup {
    /// Address and key; None: Home Assistant is not used.
    pub door: Option<(String, Key)>,
    /// The sensors to read from Home Assistant, by `Slot::ALL`; empty: not needed.
    pub ids: [String; 5],
    /// The readings with a web address of their own.
    pub webs: [Option<Web>; 5],
    pub price_unit: String,
}

impl Setup {
    fn asks_ha(&self) -> bool {
        self.door.is_some() && self.ids.iter().any(|x| !x.is_empty())
    }
}

#[derive(Clone, Debug, PartialEq)]
struct Good {
    value: f64,
    age: f64,
    /// The oldest it may become.
    limit: f64,
    /// Its time is not known, only that the number stood still.
    still: bool,
    got: Instant,
    /// How long it holds without a new answer.
    grace: Duration,
}

#[derive(Clone, Debug, Default, PartialEq)]
struct Seat {
    good: Option<Good>,
    /// What went wrong the last time, if anything.
    bad: Option<Gone>,
    /// An answer without a time: this number, unchanged since then.
    still: Option<(f64, Instant)>,
    /// The prices of a whole day. They carry their own times, so nothing else ages them.
    list: Option<Arc<Vec<Row>>>,
}

impl Seat {
    /// A new reading and its age in seconds; None: the source does not tell the age.
    fn take(&mut self, slot: Slot, answer: Result<(f64, Option<f64>), Gone>, grace: Duration, now: Instant) {
        match answer {
            Ok((value, age)) => {
                let still = age.is_none();
                let (age, limit) = match age {
                    Some(a) => (a, slot.max_age(value)),
                    None => {
                        let since = self.still.filter(|(v, _)| *v == value).map_or(now, |(_, t)| t);
                        self.still = Some((value, since));
                        (now.saturating_duration_since(since).as_secs_f64(), slot.max_still(value))
                    }
                };
                (self.good, self.bad) = (Some(Good { value, age, limit, still, got: now, grace }), None);
            }
            Err(g) => {
                self.bad = Some(g);
                if g == Gone::Unit {
                    self.good = None;
                }
            }
        }
    }

    fn reading(&self, now: Instant) -> Reading {
        if let Some(l) = &self.list {
            return prices::price_at(l, prices::epoch()).ok_or(Gone::Hour);
        }
        let Some(g) = &self.good else { return Err(self.bad.unwrap_or(Gone::Waiting)) };
        let held = now.saturating_duration_since(g.got);
        if held > g.grace {
            return Err(self.bad.unwrap_or(Gone::Link));
        }
        match g.age + held.as_secs_f64() > g.limit {
            false => Ok(g.value),
            true => Err(if g.still { Gone::Still } else { Gone::Old }),
        }
    }
}

/// One web address: how it went and what it offers.
#[derive(Clone, Default)]
struct Side {
    link: Option<Link>,
    next: Option<Instant>,
    found: Option<Arc<Vec<Sensor>>>,
    /// The unit the source itself names (evcc's price).
    unit: String,
}

struct Inner {
    setup: Setup,
    /// Counts changes of the setup: an answer to an older question is thrown away.
    round: u64,
    /// When Home Assistant is asked next.
    next: Option<Instant>,
    want_list: bool,
    link: Link,
    list: Option<Arc<Vec<Sensor>>>,
    listing: bool,
    seats: [Seat; 5],
    sides: [Side; 5],
}

impl Inner {
    fn wake(&self) -> Option<Instant> {
        self.sides.iter().map(|s| s.next).chain([self.next]).flatten().min()
    }
}

fn pace(slot: Slot, w: &Web) -> Duration {
    if slot == Slot::Price && !w.evcc { POLL_PRICE } else { POLL }
}

pub struct Home {
    shared: Arc<(Mutex<Inner>, Condvar)>,
}

impl Home {
    pub fn new(version: &'static str, repaint: impl Fn() + Send + 'static) -> Home {
        let inner = Inner {
            setup: Setup::default(),
            round: 0,
            next: None,
            want_list: false,
            link: Link::Off,
            list: None,
            listing: false,
            seats: Default::default(),
            sides: Default::default(),
        };
        let shared = Arc::new((Mutex::new(inner), Condvar::new()));
        let s = shared.clone();
        std::thread::spawn(move || {
            let agent = agent(version);
            loop {
                let (setup, round, ha, want_list, due) = {
                    let mut i = s.0.lock().unwrap();
                    let now = loop {
                        let now = Instant::now();
                        match i.wake() {
                            Some(t) if t <= now => break now,
                            Some(t) => i = s.1.wait_timeout(i, t - now).unwrap().0,
                            None => i = s.1.wait(i).unwrap(),
                        }
                    };
                    let ha = i.next.is_some_and(|t| t <= now);
                    if ha {
                        i.next = None;
                        i.listing = i.want_list;
                    }
                    let due: Vec<usize> = (0..5).filter(|n| i.sides[*n].next.is_some_and(|t| t <= now)).collect();
                    due.iter().for_each(|n| i.sides[*n].next = None);
                    (i.setup.clone(), i.round, ha, ha && std::mem::take(&mut i.want_list), due)
                };
                if ha && let Some((url, key)) = &setup.door {
                    ask_ha(&s.0, &Client::new(url, key, version), &setup, round, want_list);
                }
                // evcc gives several readings at one address: asked once
                let mut pages: HashMap<String, Result<web::Page, Link>> = HashMap::new();
                for n in due {
                    let Some(w) = &setup.webs[n] else { continue };
                    let slot = Slot::ALL[n];
                    let known = s.0.lock().unwrap().seats[n].list.clone();
                    let url = prices::fill(&w.url, prices::page_day(known.as_ref().map(|l| &l[..]), prices::epoch(), prices::zone()));
                    let page = pages.entry(url.clone()).or_insert_with(|| web::fetch(&agent, &url));
                    let answer = match page {
                        Ok(p) => {
                            let list = if slot == Slot::Price { w.prices(p) } else { Ok(None) };
                            let one = list.as_ref().map_err(|g| *g).and_then(|_| w.reading(slot, p, &setup.price_unit));
                            Ok((one, w.offers(slot, p), w.currency(p), list.unwrap_or(None)))
                        }
                        Err(l) => Err(*l),
                    };
                    let mut i = s.0.lock().unwrap();
                    if i.round != round {
                        continue;
                    }
                    let (now, mut pace) = (Instant::now(), pace(slot, w));
                    let link = match answer {
                        Ok((r, found, unit, list)) => {
                            i.seats[n].take(slot, r.map(|v| (v, None)), GRACE.max(pace * 3), now);
                            let t = prices::epoch();
                            i.seats[n].list = list.map(|l| Arc::new(prices::merge(known.as_ref().map_or(&[], |k| &k[..]), l, t)));
                            if let Some(l) = i.seats[n].list.as_ref().filter(|_| !cfg!(feature = "test-hooks")) {
                                pace = Duration::from_secs(prices::wait(l, t) as u64);
                            }
                            (i.sides[n].found, i.sides[n].unit) = (Some(Arc::new(found)), unit);
                            Link::Ok
                        }
                        Err(l) => {
                            i.seats[n].bad = Some(Gone::Link);
                            l
                        }
                    };
                    i.sides[n].link = Some(link);
                    i.sides[n].next = (!link.hopeless()).then(|| now + pace);
                }
                repaint();
            }
        });
        Home { shared }
    }

    /// Called every frame; asks at once when something changed.
    pub fn set(&self, setup: Setup) {
        let mut i = self.shared.0.lock().unwrap();
        if i.setup == setup {
            return;
        }
        if i.setup.door != setup.door {
            i.link = if setup.door.is_some() { Link::Waiting } else { Link::Off };
            i.list = None;
            for n in (0..5).filter(|n| setup.webs[*n].is_none()) {
                i.seats[n] = Seat::default();
            }
        }
        let now = Instant::now();
        for n in 0..5 {
            if i.setup.ids[n] != setup.ids[n] || i.setup.webs[n] != setup.webs[n] || i.setup.price_unit != setup.price_unit && n == Slot::Price as usize {
                i.seats[n] = Seat::default();
            }
            let address = |s: &Setup| s.webs[n].as_ref().map(|w| w.url.clone());
            if address(&i.setup) != address(&setup) {
                i.sides[n] = Side { link: setup.webs[n].is_some().then_some(Link::Waiting), ..Side::default() };
            }
            let ask = setup.webs[n].is_some() && !i.sides[n].link.is_some_and(Link::hopeless);
            i.sides[n].next = ask.then_some(now);
        }
        i.round += 1;
        i.setup = setup;
        let ask = i.want_list && i.setup.door.is_some() || i.setup.asks_ha() && !i.link.hopeless();
        i.next = ask.then_some(now);
        self.shared.1.notify_all();
    }

    /// "Connect" and "Try again": reads the list, whatever happened before.
    pub fn ask_list(&self) {
        let mut i = self.shared.0.lock().unwrap();
        if i.setup.door.is_some() {
            (i.want_list, i.next, i.link) = (true, Some(Instant::now()), Link::Waiting);
            self.shared.1.notify_all();
        }
    }

    /// "Try again" for a reading with an address of its own.
    pub fn ask_web(&self, slot: Slot) {
        let mut i = self.shared.0.lock().unwrap();
        let n = slot as usize;
        if i.setup.webs[n].is_some() {
            (i.sides[n].next, i.sides[n].link) = (Some(Instant::now()), Some(Link::Waiting));
            self.shared.1.notify_all();
        }
    }

    pub fn link(&self) -> Link {
        self.shared.0.lock().unwrap().link
    }

    pub fn web_link(&self, slot: Slot) -> Link {
        self.shared.0.lock().unwrap().sides[slot as usize].link.unwrap_or(Link::Off)
    }

    /// Does everything that is being read answer?
    #[cfg(test)]
    pub fn all_ok(&self) -> bool {
        let i = self.shared.0.lock().unwrap();
        (!i.setup.asks_ha() || i.link == Link::Ok) && i.sides.iter().all(|s| s.link.is_none_or(|l| l == Link::Ok))
    }

    pub fn listing(&self) -> bool {
        let i = self.shared.0.lock().unwrap();
        i.listing || i.want_list
    }

    pub fn list(&self) -> Option<Arc<Vec<Sensor>>> {
        self.shared.0.lock().unwrap().list.clone()
    }

    /// The readings found at the address, to choose from.
    pub fn found(&self, slot: Slot) -> Option<Arc<Vec<Sensor>>> {
        self.shared.0.lock().unwrap().sides[slot as usize].found.clone()
    }

    /// The price unit named by evcc; empty: not known.
    pub fn web_unit(&self, slot: Slot) -> String {
        self.shared.0.lock().unwrap().sides[slot as usize].unit.clone()
    }

    /// The prices known ahead.
    pub fn prices(&self) -> Option<Arc<Vec<Row>>> {
        self.shared.0.lock().unwrap().seats[Slot::Price as usize].list.clone()
    }

    pub fn reading(&self, slot: Slot) -> Reading {
        self.shared.0.lock().unwrap().seats[slot as usize].reading(Instant::now())
    }
}

fn ask_ha(shared: &Mutex<Inner>, c: &Client, setup: &Setup, round: u64, want_list: bool) {
    let mut link = None;
    let mut list = None;
    if want_list {
        match c.list() {
            Ok(l) => (link, list) = (Some(Link::Ok), Some(Arc::new(l))),
            Err(l) => link = Some(l),
        }
    }
    let mut answers = Vec::new();
    let used = || setup.ids.iter().enumerate().filter(|(_, id)| !id.is_empty());
    for (n, id) in used() {
        if link.is_some_and(|l| l != Link::Ok) {
            break;
        }
        match c.sensor(id) {
            Ok(a) => {
                link = Some(Link::Ok);
                answers.push((n, a));
            }
            Err(l) => link = Some(l),
        }
    }
    let mut i = shared.lock().unwrap();
    i.listing = false;
    if i.round != round {
        return;
    }
    let now = Instant::now();
    for (n, a) in answers {
        let slot = Slot::ALL[n];
        let r = a.ok_or(Gone::Sensor).and_then(|(s, age)| slot.number(&s, &setup.price_unit).map(|v| (v, Some(age))));
        i.seats[n].take(slot, r, GRACE, now);
    }
    if let Some(l) = link {
        i.link = l;
        if l != Link::Ok {
            used().for_each(|(n, _)| i.seats[n].bad = Some(Gone::Link));
        }
    }
    if list.is_some() {
        i.list = list;
    }
    if i.next.is_none() && !i.link.hopeless() && setup.asks_ha() {
        i.next = Some(now + POLL);
    }
}

#[cfg(test)]
pub mod tests {
    use super::*;
    use std::io::{BufRead, BufReader, Write};
    use std::net::TcpListener;

    impl Home {
        pub fn will_ask(&self) -> bool {
            self.shared.0.lock().unwrap().wake().is_some()
        }
    }

    fn sensor(id: &str, state: &str, unit: &str) -> Sensor {
        let mut s = Sensor::plain(id, state);
        s.unit = unit.into();
        s
    }

    /// Answers each request with the next of `answers`; returns what was asked.
    pub fn serve(answers: Vec<String>) -> (String, std::thread::JoinHandle<Vec<String>>) {
        let l = TcpListener::bind("127.0.0.1:0").unwrap();
        let url = format!("http://{}", l.local_addr().unwrap());
        let h = std::thread::spawn(move || {
            let mut asked = Vec::new();
            for a in answers {
                let (mut s, _) = l.accept().unwrap();
                let mut head = String::new();
                for line in BufReader::new(s.try_clone().unwrap()).lines().map_while(Result::ok) {
                    if line.is_empty() {
                        break;
                    }
                    head += &(line + "\n");
                }
                let _ = s.write_all(a.as_bytes());
                asked.push(head);
            }
            asked
        });
        (url, h)
    }

    pub fn answer(status: &str, body: &str) -> String {
        format!("HTTP/1.1 {status}\r\nDate: Sat, 26 Dec 2026 10:01:00 GMT\r\nLocation: http://127.0.0.1:1/\r\nConnection: close\r\nContent-Length: {}\r\n\r\n{body}", body.len())
    }

    #[test]
    fn only_home_addresses_without_encryption() {
        for ip in ["192.168.1.10", "10.1.2.3", "172.16.0.1", "172.31.9.9", "127.0.0.1", "169.254.1.1", "::1", "fd12::1", "fe80::1", "::ffff:192.168.1.10"] {
            assert!(at_home(ip.parse().unwrap()), "{ip}");
        }
        for ip in ["8.8.8.8", "172.32.0.1", "100.64.0.1", "192.169.1.1", "0.0.0.0", "2001:db8::1", "::ffff:8.8.8.8", "255.255.255.255"] {
            assert!(!at_home(ip.parse().unwrap()), "{ip}");
        }
    }

    #[test]
    fn a_short_absence_is_forgiven_a_long_one_is_not() {
        let t = Instant::now();
        let mut s = Seat::default();
        assert_eq!(s.reading(t), Err(Gone::Waiting));
        s.take(Slot::Grid, Slot::Grid.number(&sensor("sensor.x", "200", "W"), "").map(|v| (v, Some(10.0))), GRACE, t);
        assert_eq!(s.reading(t), Ok(200.0));
        s.take(Slot::Grid, Slot::Grid.number(&sensor("sensor.x", "unavailable", "W"), "").map(|v| (v, Some(0.0))), GRACE, t);
        assert_eq!(s.reading(t + GRACE), Ok(200.0));
        assert_eq!(s.reading(t + GRACE + Duration::from_secs(1)), Err(Gone::Sensor));
        // it answers, but has said nothing new for long
        s.take(Slot::Grid, Slot::Grid.number(&sensor("sensor.x", "200", "W"), "").map(|v| (v, Some(301.0))), GRACE, t);
        assert_eq!(s.reading(t), Err(Gone::Old));
        s.take(Slot::Switch, Slot::Switch.number(&sensor("switch.x", "on", ""), "").map(|v| (v, Some(1e9))), GRACE, t);
        assert_eq!(s.reading(t), Ok(1.0));
        // a full battery and a night tariff stay the same for hours
        let mut silent = |slot, state, unit, unit_price, age| {
            s.take(slot, slot.number(&sensor("sensor.x", state, unit), unit_price).map(|v| (v, Some(age))), GRACE, t);
            s.reading(t)
        };
        assert_eq!(silent(Slot::Battery, "0.0", "kW", "", 6.0 * 3600.0), Ok(0.0));
        assert_eq!(silent(Slot::Battery, "0.0", "kW", "", 13.0 * 3600.0), Err(Gone::Old));
        assert_eq!(silent(Slot::Battery, "-0.4", "kW", "", 301.0), Err(Gone::Old));
        assert_eq!(silent(Slot::Price, "0.05", "EUR/kWh", "EUR/kWh", 9.0 * 3600.0), Ok(0.05));
        assert_eq!(silent(Slot::Price, "0.05", "EUR/kWh", "EUR/kWh", 25.0 * 3600.0), Err(Gone::Old));
        // another unit is never read as the old one
        s.take(Slot::Grid, Slot::Grid.number(&sensor("sensor.x", "200", "kWh"), "").map(|v| (v, Some(0.0))), GRACE, t);
        assert_eq!(s.reading(t), Err(Gone::Unit));
    }

    #[test]
    fn a_number_that_stands_still_without_a_time_grows_old() {
        let t = Instant::now();
        let at = |s: f64| t + Duration::from_secs_f64(s);
        let mut s = Seat::default();
        let mut see = |slot, v: f64, sec: f64| {
            s.take(slot, Ok((v, None)), GRACE, at(sec));
            s.reading(at(sec))
        };
        assert_eq!(see(Slot::Grid, -900.0, 0.0), Ok(-900.0));
        assert_eq!(see(Slot::Grid, -900.0, 299.0), Ok(-900.0));
        assert_eq!(see(Slot::Grid, -900.0, 301.0), Err(Gone::Still));
        // it moves again
        assert_eq!(see(Slot::Grid, -901.0, 330.0), Ok(-901.0));
        assert_eq!(see(Slot::Grid, -901.0, 600.0), Ok(-901.0));
        // a full battery, a room and a tariff may stand still
        assert_eq!(see(Slot::Battery, 0.0, 1000.0), Ok(0.0));
        assert_eq!(see(Slot::Battery, 0.0, 1000.0 + 11.0 * 3600.0), Ok(0.0));
        assert_eq!(see(Slot::Room, 21.0, 50_000.0), Ok(21.0));
        assert_eq!(see(Slot::Room, 21.0, 50_000.0 + 2.9 * 3600.0), Ok(21.0));
        assert_eq!(see(Slot::Room, 21.0, 50_000.0 + 3.1 * 3600.0), Err(Gone::Still));
        assert_eq!(see(Slot::Room, 20.9, 50_000.0 + 3.2 * 3600.0), Ok(20.9));
        assert_eq!(see(Slot::Price, 0.05, 200_000.0), Ok(0.05));
        assert_eq!(see(Slot::Price, 0.05, 200_000.0 + 3.0 * 86_400.0), Ok(0.05));
        assert_eq!(see(Slot::Price, 0.05, 200_000.0 + 5.0 * 86_400.0), Err(Gone::Still));
    }

    fn until(done: impl Fn() -> bool) {
        let end = Instant::now() + Duration::from_secs(5);
        while !done() {
            assert!(Instant::now() < end, "nothing happened");
            std::thread::sleep(Duration::from_millis(10));
        }
    }

    fn evcc(url: &str) -> Option<Web> {
        Some(Web { evcc: true, url: url.into(), path: String::new(), unit: String::new() })
    }

    #[test]
    fn evcc_is_asked_once_for_all_its_readings() {
        let (url, h) = serve(vec![answer("200 OK", r#"{"currency":"EUR","tariffGrid":0.31,"grid":{"power":-1200.5},"battery":{"power":300}}"#)]);
        let home = Home::new("test", || ());
        let mut setup = Setup::default();
        for s in [Slot::Grid, Slot::Battery, Slot::Price] {
            setup.webs[s as usize] = evcc(&url);
        }
        home.set(setup.clone());
        assert_eq!(h.join().unwrap().len(), 1);
        until(|| home.reading(Slot::Price).is_ok());
        assert_eq!((home.reading(Slot::Grid), home.reading(Slot::Battery), home.reading(Slot::Price)), (Ok(-1200.5), Ok(300.0), Ok(0.31)));
        assert_eq!((home.web_unit(Slot::Price).as_str(), home.all_ok(), home.will_ask()), ("EUR/kWh", true, true));
        // another address: nothing of the old one is left
        setup.webs[Slot::Grid as usize] = evcc("http://127.0.0.1:1");
        home.set(setup);
        assert!(home.reading(Slot::Grid).is_err());
        until(|| home.web_link(Slot::Grid) == Link::NoAnswer);
        assert_eq!((home.reading(Slot::Grid), home.all_ok()), (Err(Gone::Link), false));
    }

    #[test]
    fn a_page_of_the_day_is_read_by_the_clock() {
        let t = prices::epoch();
        let page = |p: f64| answer("200 OK", &format!(r#"[{{"from":{},"p":1.5}},{{"from":{},"p":{p}}},{{"from":{},"p":3.5}}]"#, t - 3700, t - 100, t + 3500));
        let (url, h) = serve(vec![page(2.5), answer("200 OK", "[]"), answer("404 Not Found", "")]);
        let home = Home::new("test", || ());
        let mut setup = Setup::default();
        setup.webs[Slot::Price as usize] = Some(Web { evcc: false, url: format!("{url}/{{date}}"), path: "*.p".into(), unit: String::new() });
        home.set(setup.clone());
        until(|| home.reading(Slot::Price) == Ok(2.5));
        assert_eq!((home.prices().unwrap().len(), home.found(Slot::Price).unwrap()[0].id.as_str()), (3, "*.p"));
        // an empty page, then no page: what is known still holds for its own time
        for link in [Link::Ok, Link::Other] {
            home.ask_web(Slot::Price);
            until(|| home.web_link(Slot::Price) == link);
            assert_eq!(home.reading(Slot::Price), Ok(2.5));
        }
        let asked = h.join().unwrap();
        assert!(asked.iter().all(|q| q.starts_with("GET /20") && !q.contains('{')), "{asked:?}");
        // another address forgets the prices
        setup.webs[Slot::Price as usize] = None;
        home.set(setup);
        assert_eq!(home.prices(), None);
    }

    #[test]
    fn a_closed_door_is_not_asked_again() {
        let (url, h) = serve(vec![answer("401 Unauthorized", ""), answer("200 OK", "1")]);
        let home = Home::new("test", || ());
        let mut setup = Setup::default();
        setup.webs[Slot::Switch as usize] = Some(Web { evcc: false, url, path: ".".into(), unit: String::new() });
        home.set(setup);
        until(|| home.web_link(Slot::Switch) == Link::Refused);
        assert!(!home.will_ask());
        // "Try again"
        home.ask_web(Slot::Switch);
        until(|| home.reading(Slot::Switch) == Ok(1.0));
        assert_eq!(h.join().unwrap().len(), 2);
    }
}
