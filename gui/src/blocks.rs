// Copyright (c) 2026 Nember developers
// Distributed under the MIT software license, see the accompanying
// file LICENSE or http://www.opensource.org/licenses/mit-license.php.

//! "Blocks found": how many blocks in the chain paid this address.
//!
//! The miner cannot know this (only the pool sees whether a share solved a
//! block), so the number comes from the explorer's public, read-only API:
//! `https://explorer.nember.org/api/mined/<address>`. It is the same number the
//! explorer shows as "Blocks found" on the address page, and it counts the same
//! blocks a wallet lists as "Mined": blocks in the best chain whose coinbase
//! pays this address. A block that lost the race to another block is not in
//! the chain, so it is not counted anywhere.
//!
//! The coins on the address come from the same place, `/api/address/<address>`, with any
//! pool. Coins a pool still keeps are not among them.
//!
//! The latest blocks of the chain, for the picture on the page of the pool, come from
//! `/api/recent/30` while that page is open. Nothing about the user is in that question.
//!
//! Asked once when a valid address is entered, right after Start, and every
//! 2 minutes while mining; after a question without an answer less and less often, up to
//! 30 minutes (`guard::again`). Nothing is sent except the address, which is public.

use crate::guard;
use crate::scene::Found;
use serde::Deserialize;
use std::sync::{Arc, Condvar, Mutex};
use std::time::{Duration, Instant};

#[cfg(not(feature = "test-hooks"))]
const API: &str = "https://explorer.nember.org/api/";
// The test build (build.sh windows-test) asks a local fake explorer, fixed when it is built.
#[cfg(feature = "test-hooks")]
const API: &str = "http://127.0.0.1:18799/api/";
/// Between two questions while mining. Blocks come once a minute on the whole network.
pub const POLL: Duration = Duration::from_secs(120);
/// The latest blocks on the page of the pool are asked for again after this.
const RECENT_EVERY: Duration = Duration::from_secs(60);
/// Wait this long after the address changed, so a half-typed address is not asked about.
const SETTLE: Duration = Duration::from_secs(2);
/// How long "Block found!" stays: long enough to be seen by someone who looks
/// at the window now and then. A still border and text, nothing blinks.
pub const HIGHLIGHT: Duration = Duration::from_secs(10 * 60);

#[derive(Clone, Debug, PartialEq)]
pub struct Mined {
    pub blocks: u64,
    pub last_height: Option<u64>,
}

#[derive(Deserialize)]
struct Answer {
    address: String,
    blocks: u64,
    last_height: Option<u64>,
}

/// Reads the explorer's answer. An answer about another address is refused.
pub fn parse(json: &str, address: &str) -> Option<Mined> {
    let a: Answer = serde_json::from_str(json).ok()?;
    (a.address == address).then_some(Mined { blocks: a.blocks, last_height: a.last_height.filter(|_| a.blocks > 0) })
}

#[derive(Deserialize)]
struct Coins {
    address: String,
    balance: String,
}

/// The explorer's answer about the coins on an address, ready to show.
pub fn parse_coins(json: &str, address: &str) -> Option<String> {
    let a: Coins = serde_json::from_str(json).ok()?;
    if a.address == address { coins(&a.balance) } else { None }
}

/// "1151.79860045" → "1 151.79": never rounded up. Less than one coin keeps every digit
/// that says something, so a first small payment does not look like nothing.
fn coins(s: &str) -> Option<String> {
    let (whole, part) = s.split_once('.').unwrap_or((s, ""));
    if part.len() > 8 || !part.bytes().all(|b| b.is_ascii_digit()) {
        return None;
    }
    let n: u64 = whole.parse().ok()?;
    let part = if n > 0 { part.get(..2).unwrap_or(part) } else { part }.trim_end_matches('0');
    Some(if part.is_empty() { group(n) } else { format!("{}.{part}", group(n)) })
}

/// "48210" → "48 210".
pub fn group(n: u64) -> String {
    let s = n.to_string();
    let mut out = String::new();
    for (i, c) in s.chars().enumerate() {
        if i > 0 && (s.len() - i) % 3 == 0 {
            out.push(' ');
        }
        out.push(c);
    }
    out
}

/// What the launcher shows. `None` from `address_for` means: no row at all.
#[derive(Clone, Debug, Default)]
pub struct State {
    /// The address these numbers belong to.
    pub address: String,
    pub total: Option<u64>,
    pub last_height: Option<u64>,
    /// The coins on the address now, ready to show.
    pub coins: Option<String>,
    /// The total at the last Start. "This session" = total − base.
    pub base: Option<u64>,
    /// Start was pressed; the next answer becomes the base.
    pub want_base: bool,
    pub updated: Option<Instant>,
    /// The last question failed; the numbers shown are from `updated`.
    pub stale: bool,
    /// A block was added since the previous answer: (when, height, total then).
    pub new_block: Option<(Instant, Option<u64>, u64)>,
}

impl State {
    fn reset(&mut self, address: &str) {
        *self = State { address: address.to_string(), ..State::default() };
    }

    /// Start pressed: count this session from the next answer on.
    pub fn start_session(&mut self) {
        self.base = None;
        self.want_base = true;
    }

    pub fn apply(&mut self, m: &Mined, now: Instant) {
        if let Some(prev) = self.total {
            if m.blocks > prev {
                self.new_block = Some((now, m.last_height, m.blocks));
            }
        }
        // The celebrated block left the chain (a reorganisation): do not keep saying "found".
        if self.new_block.is_some_and(|(_, _, n)| m.blocks < n) {
            self.new_block = None;
        }
        if self.want_base {
            self.base = Some(m.blocks);
            self.want_base = false;
        }
        self.total = Some(m.blocks);
        self.last_height = m.last_height;
        self.updated = Some(now);
        self.stale = false;
    }

    pub fn failed(&mut self) {
        self.stale = true;
    }

    /// Blocks since the last Start; never below zero (a chain reorganisation can take one away).
    pub fn session(&self) -> Option<u64> {
        Some(self.total?.saturating_sub(self.base?))
    }

    pub fn highlight(&self, now: Instant) -> Option<Option<u64>> {
        self.new_block.filter(|(t, _, _)| now.duration_since(*t) < HIGHLIGHT).map(|(_, h, _)| h)
    }
}

/// Only a main-network address is asked about. Its blocks are counted only with Nember's
/// public pool: that pool pays each block straight to the miner's address, so the count is
/// exact. Another pool may pay later in a normal transaction, and "0" would mislead.
pub fn address_for(check: &crate::conf::AddressCheck) -> Option<String> {
    match check {
        crate::conf::AddressCheck::Mainnet(a) => Some(a.clone()),
        _ => None,
    }
}

/// The test build asks every 5 s, so a test does not wait 2 minutes per step.
fn poll() -> Duration {
    if cfg!(feature = "test-hooks") { Duration::from_secs(5) } else { POLL }
}

fn fetch(what: &str, address: &str, gui_version: &str) -> Option<String> {
    let agent: ureq::Agent = ureq::Agent::config_builder()
        .timeout_global(Some(Duration::from_secs(15)))
        .user_agent(format!("nember-miner-gui/{gui_version}"))
        .build()
        .into();
    agent.get(format!("{API}{what}/{address}")).call().ok()?.body_mut().with_config().limit(64 * 1024).read_to_string().ok()
}

#[derive(Deserialize)]
struct Row {
    height: u64,
    time: i64,
    #[serde(default)]
    payee: String,
}

/// The explorer's latest blocks, the newest last, each with the time since the one before it.
pub fn parse_recent(json: &str, address: &str) -> Option<Vec<Found>> {
    let mut rows: Vec<Row> = serde_json::from_str(json).ok()?;
    rows.sort_by_key(|r| r.height);
    let next = |w: &[Row]| w[1].height == w[0].height + 1;
    // the clocks of the miners differ a little, so a block can seem older than the one before
    Some(rows.windows(2).filter(|w| next(w)).map(|w| Found { height: w[1].height, seconds: (w[1].time - w[0].time).max(0) as u64, yours: !address.is_empty() && w[1].payee == address }).collect())
}

/// The latest blocks, asked for only while someone looks at them.
#[derive(Clone, Default)]
pub struct Recent {
    state: Arc<Mutex<RecentState>>,
}

#[derive(Default)]
struct RecentState {
    json: Option<String>,
    /// The next question; None: at once.
    next: Option<Instant>,
    busy: bool,
    failed: u32,
}

impl Recent {
    /// None: not known yet. Err: the explorer did not answer.
    pub fn look(&self, ctx: &eframe::egui::Context, address: &str, gui_version: &'static str) -> Option<Result<Vec<Found>, ()>> {
        let mut s = self.state.lock().unwrap();
        let now = Instant::now();
        if !s.busy && s.next.is_none_or(|t| t <= now) {
            s.busy = true;
            let (state, ctx) = (self.state.clone(), ctx.clone());
            std::thread::spawn(move || {
                let json = fetch("recent", "30", gui_version).filter(|j| parse_recent(j, "").is_some());
                let mut s = state.lock().unwrap();
                s.busy = false;
                s.failed = if json.is_some() { 0 } else { s.failed + 1 };
                s.next = Some(Instant::now() + if json.is_some() { RECENT_EVERY.min(poll()) } else { guard::again(s.failed) });
                s.json = json.or(s.json.take());
                drop(s);
                ctx.request_repaint();
            });
        }
        if let Some(t) = s.next.filter(|_| !s.busy) {
            ctx.request_repaint_after(t.saturating_duration_since(now));
        }
        match &s.json {
            Some(j) => parse_recent(j, address).filter(|f| !f.is_empty()).map(Ok),
            None => (s.failed > 0).then_some(Err(())),
        }
    }
}

struct Wish {
    address: Option<String>,
    /// Count the blocks too, not only the coins.
    count: bool,
    running: bool,
    next: Option<Instant>,
    /// A question is on its way; do not start a second one.
    busy: bool,
}

struct Shared {
    wish: Mutex<Wish>,
    wake: Condvar,
    state: Mutex<State>,
}

/// Asks the explorer in its own thread, so a slow answer never holds up the window.
pub struct Poller {
    shared: Arc<Shared>,
}

impl Poller {
    pub fn new(gui_version: &'static str, repaint: impl Fn() + Send + 'static) -> Poller {
        let shared = Arc::new(Shared {
            wish: Mutex::new(Wish { address: None, count: false, running: false, next: None, busy: false }),
            wake: Condvar::new(),
            state: Mutex::new(State::default()),
        });
        let s = shared.clone();
        std::thread::spawn(move || {
            let mut failed = 0;
            loop {
                let (address, count) = {
                    let mut w = s.wish.lock().unwrap();
                    loop {
                        let now = Instant::now();
                        match w.next {
                            Some(t) if t <= now => break,
                            Some(t) => w = s.wake.wait_timeout(w, t - now).unwrap().0,
                            None => w = s.wake.wait(w).unwrap(),
                        }
                    }
                    w.next = None;
                    match w.address.clone() {
                        Some(a) => {
                            w.busy = true;
                            (a, w.count)
                        }
                        None => continue,
                    }
                };
                let coins = fetch("address", &address, gui_version).and_then(|b| parse_coins(&b, &address));
                let mined = if count { fetch("mined", &address, gui_version).and_then(|b| parse(&b, &address)) } else { None };
                let good = coins.is_some() && mined.is_some() == count;
                failed = if good { 0 } else { failed + 1 };
                {
                    let mut st = s.state.lock().unwrap();
                    if st.address == address {
                        if let Some(m) = &mined {
                            st.apply(m, Instant::now());
                        }
                        if coins.is_some() {
                            st.coins = coins;
                        }
                        if good {
                            (st.updated, st.stale) = (Some(Instant::now()), false);
                        } else {
                            st.failed();
                        }
                    }
                }
                {
                    let mut w = s.wish.lock().unwrap();
                    w.busy = false;
                    if w.address.as_deref() == Some(address.as_str()) && w.running && w.next.is_none() {
                        w.next = Some(Instant::now() + if good { poll() } else { guard::again(failed) });
                    }
                }
                repaint();
            }
        });
        Poller { shared }
    }

    /// Called every frame: which address (if any), whether its blocks are counted and whether the miner runs.
    pub fn set(&self, address: Option<String>, count: bool, running: bool) {
        let mut w = self.shared.wish.lock().unwrap();
        let mut changed = false;
        if w.address != address || w.count != count {
            self.shared.state.lock().unwrap().reset(address.as_deref().unwrap_or(""));
            w.next = address.as_ref().map(|_| Instant::now() + SETTLE);
            (w.address, w.count) = (address, count);
            changed = true;
        }
        if w.running != running {
            w.running = running;
            if running && w.next.is_none() && !w.busy {
                w.next = Some(Instant::now());
            }
            changed = true;
        }
        if changed {
            self.shared.wake.notify_one();
        }
    }

    /// Start was pressed: a new session, and ask right away.
    pub fn start_session(&self) {
        self.shared.state.lock().unwrap().start_session();
        let mut w = self.shared.wish.lock().unwrap();
        // Start means running; saying so here keeps the next frame's `set` from asking a second time.
        w.running = true;
        if !w.busy {
            w.next = Some(Instant::now());
            self.shared.wake.notify_one();
        }
    }

    pub fn state(&self) -> State {
        self.shared.state.lock().unwrap().clone()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::conf::AddressCheck;

    const A: &str = "NQ7xVfGh3k2Lm9PqRsTuVwXyZaBcDeFk3a";

    #[test]
    fn reads_the_explorer_answer() {
        let j = format!(r#"{{"address":"{A}","blocks":3,"first_height":100,"last_height":48210}}"#);
        assert_eq!(parse(&j, A), Some(Mined { blocks: 3, last_height: Some(48210) }));
        let none = format!(r#"{{"address":"{A}","blocks":0,"first_height":null,"last_height":null}}"#);
        assert_eq!(parse(&none, A), Some(Mined { blocks: 0, last_height: None }));
        // errors, garbage and answers about someone else are not numbers
        assert_eq!(parse(r#"{"error":"not found"}"#, A), None);
        assert_eq!(parse(r#"{"error":"node not reachable: timeout"}"#, A), None);
        assert_eq!(parse("<html>502 Bad Gateway</html>", A), None);
        assert_eq!(parse(&j.replace(A, "NOther"), A), None);
        assert_eq!(parse(&j.replace("3,", "-1,"), A), None);
    }

    #[test]
    fn the_latest_blocks() {
        let j = format!(r#"[{{"height":12,"hash":"c","time":190,"coinbase_tag":"/x/","payee":"{A}"}},{{"height":11,"time":100,"payee":"NOther"}},{{"height":10,"time":105}},{{"height":8,"time":1}}]"#);
        let f = |height, seconds, yours| Found { height, seconds, yours };
        assert_eq!(parse_recent(&j, A), Some(vec![f(11, 0, false), f(12, 90, true)]));
        assert_eq!(parse_recent("[]", A), Some(vec![]));
        assert_eq!(parse_recent(r#"{"error":"not found"}"#, A), None);
        assert_eq!(parse_recent("<html>502</html>", A), None);
    }

    #[test]
    fn coins_on_the_address() {
        let j = |b: &str| parse_coins(&format!(r#"{{"address":"{A}","balance":"{b}"}}"#), A);
        for (from, to) in [("1151.79860045", "1 151.79"), ("25.00000000", "25"), ("3.5", "3.5"), ("0.00000000", "0"), ("0", "0"), ("0.00012300", "0.000123"), ("1.009", "1")] {
            assert_eq!(j(from).as_deref(), Some(to));
        }
        for bad in ["", "-1.5", "1.5e3", "abc", "1.-5", "1.123456789"] {
            assert_eq!(j(bad), None, "{bad}");
        }
        assert_eq!(parse_coins(r#"{"address":"NOther","balance":"1"}"#, A), None);
        assert_eq!(parse_coins(r#"{"error":"not found"}"#, A), None);
    }

    #[test]
    fn session_counts_from_start_and_never_goes_negative() {
        let t = Instant::now();
        let mut s = State::default();
        s.apply(&Mined { blocks: 5, last_height: Some(10) }, t);
        assert_eq!(s.session(), None, "no session before Start");
        s.start_session();
        assert_eq!(s.session(), None, "the base comes from the next answer");
        s.apply(&Mined { blocks: 5, last_height: Some(10) }, t);
        assert_eq!(s.session(), Some(0));
        s.apply(&Mined { blocks: 7, last_height: Some(20) }, t);
        assert_eq!((s.total, s.session()), (Some(7), Some(2)));
        // a reorganisation takes blocks away
        s.apply(&Mined { blocks: 4, last_height: Some(9) }, t);
        assert_eq!((s.total, s.session()), (Some(4), Some(0)));
        // a new Start begins again from zero, the total stays
        s.start_session();
        s.apply(&Mined { blocks: 4, last_height: Some(9) }, t);
        assert_eq!((s.total, s.session()), (Some(4), Some(0)));
    }

    #[test]
    fn explorer_down_at_start() {
        let t = Instant::now();
        let mut s = State::default();
        s.start_session();
        s.failed();
        assert!(s.stale && s.total.is_none() && s.session().is_none());
        s.apply(&Mined { blocks: 2, last_height: Some(5) }, t);
        assert_eq!(s.session(), Some(0), "first answer after the explorer came back is the base");
        assert!(!s.stale);
        s.failed();
        assert_eq!((s.stale, s.total), (true, Some(2)), "old number stays, marked stale");
    }

    #[test]
    fn new_block_is_highlighted_once() {
        let t = Instant::now();
        let mut s = State::default();
        s.apply(&Mined { blocks: 0, last_height: None }, t);
        assert_eq!(s.highlight(t), None, "the first answer is not news");
        s.apply(&Mined { blocks: 1, last_height: Some(48210) }, t);
        assert_eq!(s.highlight(t), Some(Some(48210)));
        assert_eq!(s.highlight(t + HIGHLIGHT), None);
        let mut s2 = State::default();
        s2.apply(&Mined { blocks: 9, last_height: Some(1) }, t);
        assert_eq!(s2.highlight(t), None, "a launcher opened later does not celebrate old blocks");
        // the new block is taken back by a reorganisation: no more "Block found!"
        s.apply(&Mined { blocks: 2, last_height: Some(48300) }, t);
        assert_eq!(s.highlight(t), Some(Some(48300)));
        s.apply(&Mined { blocks: 1, last_height: Some(48210) }, t);
        assert_eq!(s.highlight(t), None);
    }

    #[test]
    fn asked_only_about_mainnet() {
        let main = AddressCheck::Mainnet(A.into());
        assert_eq!(address_for(&main), Some(A.to_string()));
        assert_eq!(address_for(&AddressCheck::Testnet("Tx".into())), None);
        assert_eq!(address_for(&AddressCheck::Typo), None);
        assert_eq!(address_for(&AddressCheck::Empty), None);
    }

    #[test]
    fn numbers_are_grouped() {
        assert_eq!(group(0), "0");
        assert_eq!(group(999), "999");
        assert_eq!(group(1000), "1 000");
        assert_eq!(group(48210), "48 210");
        assert_eq!(group(123456), "123 456");
        assert_eq!(group(1234567), "1 234 567");
    }
}
