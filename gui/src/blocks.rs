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
//! Asked once when a valid address is entered, right after Start, and every
//! 2 minutes while mining. Nothing is sent except the address, which is public.

use serde::Deserialize;
use std::sync::{Arc, Condvar, Mutex};
use std::time::{Duration, Instant};

#[cfg(not(feature = "test-hooks"))]
const API: &str = "https://explorer.nember.org/api/mined/";
// The test build (build.sh windows-test) asks a local fake explorer, fixed when it is built.
#[cfg(feature = "test-hooks")]
const API: &str = "http://127.0.0.1:18799/api/mined/";
/// Between two questions while mining. Blocks come once a minute on the whole network.
pub const POLL: Duration = Duration::from_secs(120);
/// After a failed question while mining.
const RETRY: Duration = Duration::from_secs(60);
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

/// The row is shown only for a main-network address on Nember's public pool:
/// that pool pays each block straight to the miner's address, so the count is exact.
/// Another pool may pay later in a normal transaction, and "0" would mislead.
pub fn address_for(check: &crate::conf::AddressCheck, public_pool: bool) -> Option<String> {
    match check {
        crate::conf::AddressCheck::Mainnet(a) if public_pool => Some(a.clone()),
        _ => None,
    }
}

/// The test build asks every 5 s, so a test does not wait 2 minutes per step.
fn poll() -> Duration {
    if cfg!(feature = "test-hooks") { Duration::from_secs(5) } else { POLL }
}

fn fetch(address: &str, gui_version: &str) -> Option<Mined> {
    let agent: ureq::Agent = ureq::Agent::config_builder()
        .timeout_global(Some(Duration::from_secs(15)))
        .user_agent(format!("nember-miner-gui/{gui_version}"))
        .build()
        .into();
    let body = agent.get(format!("{API}{address}")).call().ok()?.body_mut().with_config().limit(64 * 1024).read_to_string().ok()?;
    parse(&body, address)
}

struct Wish {
    address: Option<String>,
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
            wish: Mutex::new(Wish { address: None, running: false, next: None, busy: false }),
            wake: Condvar::new(),
            state: Mutex::new(State::default()),
        });
        let s = shared.clone();
        std::thread::spawn(move || {
            loop {
                let address = {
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
                            a
                        }
                        None => continue,
                    }
                };
                let answer = fetch(&address, gui_version);
                {
                    let mut st = s.state.lock().unwrap();
                    if st.address == address {
                        match &answer {
                            Some(m) => st.apply(m, Instant::now()),
                            None => st.failed(),
                        }
                    }
                }
                {
                    let mut w = s.wish.lock().unwrap();
                    w.busy = false;
                    if w.address.as_deref() == Some(address.as_str()) && w.running && w.next.is_none() {
                        w.next = Some(Instant::now() + if answer.is_some() { poll() } else { RETRY.min(poll()) });
                    }
                }
                repaint();
            }
        });
        Poller { shared }
    }

    /// Called every frame: which address (if any) and whether the miner runs.
    pub fn set(&self, address: Option<String>, running: bool) {
        let mut w = self.shared.wish.lock().unwrap();
        let mut changed = false;
        if w.address != address {
            self.shared.state.lock().unwrap().reset(address.as_deref().unwrap_or(""));
            w.next = address.as_ref().map(|_| Instant::now() + SETTLE);
            w.address = address;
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
    fn shown_only_for_mainnet_on_the_public_pool() {
        let main = AddressCheck::Mainnet(A.into());
        assert_eq!(address_for(&main, true), Some(A.to_string()));
        assert_eq!(address_for(&main, false), None);
        assert_eq!(address_for(&AddressCheck::Testnet("Tx".into()), true), None);
        assert_eq!(address_for(&AddressCheck::Typo, true), None);
        assert_eq!(address_for(&AddressCheck::Empty, true), None);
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
