// Copyright (c) 2026 Nember developers
// Distributed under the MIT software license, see the accompanying
// file LICENSE or http://www.opensource.org/licenses/mit-license.php.

//! The pools the launcher knows, whether they answer, and which one to use.
//!
//! The addresses are built into the program on purpose. A file on the web may
//! correct a fee or switch a pool off (`miner-pools.json`), but it can never add
//! an address, so nobody can redirect the mining by changing that file.
//!
//! "Choose for me" takes the lowest fee among pools that answer and that do not
//! already find a large part of all blocks. It does not look at yesterday's luck:
//! pool size and luck change how even the payouts are, not the long-run average.
//! A running miner only moves to a backup when its pool stops answering.

use crate::guard;
use serde::Deserialize;
use std::collections::HashMap;
use std::io::{Read, Write};
use std::net::{TcpStream, ToSocketAddrs};
use std::sync::{Arc, Condvar, Mutex};
use std::time::{Duration, Instant};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Kind {
    /// The pool's blocks are divided among its miners (PPLNS or PROP).
    Shared,
    /// The finder of a block gets the whole block.
    Solo,
}

#[derive(Debug, PartialEq)]
pub struct Pool {
    pub id: &'static str,
    pub name: &'static str,
    pub kind: Kind,
    /// host:port
    pub host: &'static str,
    /// Most pools need none.
    pub password: &'static str,
    /// Percent.
    pub fee: f64,
    /// Smallest payout in NEMB; 0 = paid straight to the miner's address in the block.
    pub min_payout: f64,
    /// "Choose for me" may use it. False: see `note`, or it has not found blocks yet.
    pub auto: bool,
    pub page: &'static str,
    /// Text key of something the user should know first.
    pub note: &'static str,
    /// How the explorer recognises the pool's blocks; empty = it cannot.
    pub tag: &'static str,
    pub payee: &'static str,
}

const SHARED: Pool = Pool { id: "", name: "", kind: Kind::Shared, host: "", password: "", fee: 1.0, min_payout: 1.0, auto: true, page: "", note: "", tag: "", payee: "" };
const SOLO: Pool = Pool { kind: Kind::Solo, min_payout: 0.0, ..SHARED };

/// Checked on nember.org/pools, 5-21 Dec 2026. MineFleet is left out: it needs an
/// account, an address alone is not enough there.
#[cfg(not(feature = "test-hooks"))]
pub const POOLS: &[Pool] = &[
    Pool { id: "kobold", name: "Kobold Pool", host: "nemb.koboldpool.com:4080", fee: 0.0, min_payout: 5.0, page: "https://koboldpool.com/nemb/", tag: "/koboldpool.com/", ..SHARED },
    Pool { id: "science", name: "miners.science", host: "stratum.miners.science:2345", fee: 0.85, page: "https://miners.science/coin/nemb", tag: "/miners.science/", ..SHARED },
    Pool { id: "vein", name: "VeinPool", host: "veinpool.fr:3541", page: "https://veinpool.fr/en/coin/nemb", payee: "NZkWuBVyZVNpoCzm51vhXFFi7pu8CEUU5B", ..SHARED },
    Pool { id: "aethel", name: "AethelBlock", host: "nemb-pool.aethelblock.com:3086", page: "https://aethelblock.com/nember/guide.html?lang=en", tag: "/aethelblock-nemb/", ..SHARED },
    Pool { id: "mconline", name: "MiningCrypto.Online", host: "de.miningcrypto.online:17520", page: "https://miningcrypto.online/coin.html?c=nemb", ..SHARED },
    Pool { id: "poolmn", name: "pool.mn", host: "pool.mn:6601", min_payout: 0.1, page: "https://pool.mn/nemb", tag: "/pool.mn/", ..SHARED },
    Pool { id: "rplant", name: "Rplant pool", host: "eu.rplant.xyz:7000", page: "https://pool.rplant.xyz/#nember", payee: "NU8218xnnttzwx2k2QFKCjgNkqduyWsz99", ..SHARED },
    Pool { id: "nfire", name: "nfire pool", host: "nfire.nixfort.com:6364", fee: 0.0, min_payout: 0.0, auto: false, page: "https://nfire.nixfort.com/pool", note: "pool_note_anonymous", tag: "/nfire-pool/", ..SHARED },
    Pool { id: "hashsmith", name: "Hashsmith", host: "hashsmith.duckdns.org:3654", password: "c=NEMB,mc=NEMB", fee: 0.5, min_payout: 0.001, auto: false, page: "https://hashsmith.duckdns.org/coins/NEMB", ..SHARED },
    Pool { id: "fogle", name: "FoglePool", host: "nemb-stratum.fogletech.net:43354", fee: 0.0, min_payout: 0.01, auto: false, page: "https://pool.fogletech.net/pools/nember", note: "pool_note_by_hand", tag: "/FoglePool/", ..SHARED },
    Pool { id: "haven", name: "The Miners Haven", host: "theminershaven.org:3891", fee: 2.0, auto: false, page: "https://theminershaven.org/#/connect/nemb-pplns", ..SHARED },
    Pool { id: "nember-solo", name: "Nember solo pool", host: crate::conf::PUBLIC_POOL, fee: 0.0, page: "https://nember.org/pools", note: "pool_note_ours", tag: "/pool.nember.org/", ..SOLO },
    Pool { id: "kobold-solo", name: "Kobold Pool", host: "nemb.koboldpool.com:4090", fee: 0.0, min_payout: 5.0, page: "https://koboldpool.com/nemb/", tag: "/koboldpool.com/", ..SOLO },
    Pool { id: "science-solo", name: "miners.science", host: "stratum.miners.science:2335", fee: 0.35, page: "https://miners.science/coin/nemb", tag: "/miners.science/", ..SOLO },
    Pool { id: "vein-solo", name: "VeinPool", host: "veinpool.fr:3540", page: "https://veinpool.fr/en/coin/nemb", ..SOLO },
    Pool { id: "aethel-solo", name: "AethelBlock", host: "nemb-solo.aethelblock.com:3087", min_payout: 1.0, page: "https://aethelblock.com/nember/guide.html?lang=en", tag: "/aethelblock-nemb/", ..SOLO },
    Pool { id: "mconline-solo", name: "MiningCrypto.Online", host: "de.miningcrypto.online:17525", page: "https://miningcrypto.online/coin.html?c=nemb", ..SOLO },
    Pool { id: "poolmn-solo", name: "pool.mn", host: "pool.mn:6602", min_payout: 0.1, page: "https://pool.mn/nemb", tag: "/pool.mn/", ..SOLO },
    Pool { id: "haven-solo", name: "The Miners Haven", host: "theminershaven.org:3902", fee: 2.0, min_payout: 1.0, auto: false, page: "https://theminershaven.org/#/connect/nemb-pplns", ..SOLO },
];
/// The test build only knows pools on this computer (tools/fake-explorer.py).
#[cfg(feature = "test-hooks")]
pub const POOLS: &[Pool] = &[
    Pool { id: "a", name: "Alpha Pool", host: "127.0.0.1:18801", fee: 0.0, min_payout: 5.0, page: "https://nember.org/pools", tag: "/alpha/", ..SHARED },
    Pool { id: "b", name: "Beta Pool", host: "127.0.0.1:18802", fee: 0.85, page: "https://nember.org/pools", tag: "/beta/", password: "c=NEMB,mc=NEMB", ..SHARED },
    Pool { id: "big", name: "Big Pool", host: "127.0.0.1:18803", fee: 0.0, page: "https://nember.org/pools", payee: "NBig", ..SHARED },
    Pool { id: "dead", name: "Dead Pool", host: "127.0.0.1:18809", fee: 0.0, page: "https://nember.org/pools", tag: "/dead/", ..SHARED },
    Pool { id: "nember-solo", name: "Nember solo pool", host: crate::conf::PUBLIC_POOL, fee: 0.0, page: "https://nember.org/pools", note: "pool_note_ours", tag: "/pool.nember.org/", ..SOLO },
];

#[cfg(not(feature = "test-hooks"))]
const EXPLORER_API: &str = "https://explorer.nember.org/api/";
#[cfg(feature = "test-hooks")]
const EXPLORER_API: &str = "http://127.0.0.1:18799/api/";
#[cfg(not(feature = "test-hooks"))]
const OVERRIDES_URL: &str = "https://nember.org/miner-pools.json";
#[cfg(feature = "test-hooks")]
const OVERRIDES_URL: &str = "http://127.0.0.1:18799/miner-pools.json";

/// A pool finding more than this part of all blocks (day or week) is not chosen automatically.
pub const SHARE_LIMIT: f64 = 33.0;
/// A shared pool below this part of the blocks pays too rarely to be a first choice.
const SHARE_ACTIVE: f64 = 1.0;
/// Keep the pool used last while its fee is at most this much above the best one,
/// so small unpaid amounts do not end up spread over many pools.
const KEEP_WITHIN: f64 = 0.5;
pub const BACKUPS: usize = 2;
/// A pool that stopped sending work is avoided for this long.
pub const AVOID: Duration = Duration::from_secs(30 * 60);

pub fn by_id(id: &str) -> Option<&'static Pool> {
    POOLS.iter().find(|p| p.id == id)
}

pub fn by_host(host: &str) -> Option<&'static Pool> {
    POOLS.iter().find(|p| p.host.eq_ignore_ascii_case(host))
}

/// "stratum+tcp://NQ7x.pc1:x@pool.mn:6601" → the pool it leads to.
pub fn by_uri(uri: &str) -> Option<&'static Pool> {
    by_host(uri.rsplit('@').next()?.trim_start_matches("stratum+tcp://").trim_end_matches('/'))
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Status {
    Unknown,
    Up,
    Down,
}

/// What the web file may change about a pool.
#[derive(Clone, Debug, Default, Deserialize, PartialEq)]
#[serde(default)]
pub struct Override {
    pub fee: Option<f64>,
    pub auto: Option<bool>,
    pub off: bool,
}

/// What the explorer and the web file say.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Net {
    /// H/s of the whole network.
    pub hashrate: f64,
    pub reward: f64,
    /// Per window (day, week): tag → percent, payee → percent.
    pub tags: Vec<HashMap<String, f64>>,
    pub payees: Vec<HashMap<String, f64>>,
    pub overrides: HashMap<String, Override>,
}

#[derive(Deserialize)]
struct NetworkAnswer {
    windows: Vec<Window>,
}
#[derive(Deserialize)]
struct Window {
    builders: Vec<Builder>,
    addresses: Addresses,
}
#[derive(Deserialize)]
struct Builder {
    tag: String,
    percent: f64,
}
#[derive(Deserialize)]
struct Addresses {
    top: Vec<TopAddress>,
}
#[derive(Deserialize)]
struct TopAddress {
    address: String,
    percent: f64,
}

impl Net {
    pub fn read_network(&mut self, json: &str) -> Option<()> {
        let a: NetworkAnswer = serde_json::from_str(json).ok()?;
        self.tags = a.windows.iter().map(|w| w.builders.iter().map(|b| (b.tag.clone(), b.percent)).collect()).collect();
        self.payees = a.windows.iter().map(|w| w.addresses.top.iter().map(|t| (t.address.clone(), t.percent)).collect()).collect();
        Some(())
    }

    pub fn read_status(&mut self, json: &str) -> Option<()> {
        let v: serde_json::Value = serde_json::from_str(json).ok()?;
        let h = v["networkhashps"].as_f64().filter(|h| h.is_finite() && *h > 0.0)?;
        let r = v["next_block_reward"].as_str()?.parse::<f64>().ok().filter(|r| r.is_finite() && *r > 0.0)?;
        (self.hashrate, self.reward) = (h, r);
        Some(())
    }

    pub fn read_overrides(&mut self, json: &str) -> Option<()> {
        #[derive(Deserialize)]
        struct File {
            pools: HashMap<String, Override>,
        }
        self.overrides = serde_json::from_str::<File>(json).ok()?.pools;
        Some(())
    }

    /// The pool's part of all blocks in percent, the larger of day and week. None = not known.
    pub fn share(&self, p: &Pool) -> Option<f64> {
        let mut best: Option<f64> = None;
        for (tags, payees) in self.tags.iter().zip(&self.payees) {
            let v = if !p.tag.is_empty() {
                // the explorer lists every tag, so a missing one means no blocks
                Some(tags.get(p.tag).copied().unwrap_or(0.0))
            } else if !p.payee.is_empty() {
                // only the largest addresses are listed
                payees.get(p.payee).copied()
            } else {
                None
            };
            best = match (best, v) {
                (Some(a), Some(b)) => Some(a.max(b)),
                (a, b) => a.or(b),
            };
        }
        best
    }

    pub fn fee(&self, p: &Pool) -> f64 {
        self.overrides.get(p.id).and_then(|o| o.fee).filter(|f| (0.0..=100.0).contains(f)).unwrap_or(p.fee)
    }

    pub fn off(&self, p: &Pool) -> bool {
        self.overrides.get(p.id).is_some_and(|o| o.off)
    }

    pub fn auto(&self, p: &Pool) -> bool {
        self.overrides.get(p.id).and_then(|o| o.auto).unwrap_or(p.auto) && !self.off(p)
    }

    /// Blocks a day this speed finds on average (one block a minute on the network).
    pub fn blocks_per_day(&self, hashrate: f64) -> Option<f64> {
        // The network figure already contains this card; max() keeps a tiny test network sane.
        (self.hashrate > 0.0 && hashrate > 0.0).then(|| hashrate / self.hashrate.max(hashrate) * 1440.0)
    }

    /// NEMB a day on average after the fee.
    pub fn nemb_per_day(&self, p: &Pool, hashrate: f64) -> Option<f64> {
        Some(self.blocks_per_day(hashrate)? * self.reward * (1.0 - self.fee(p) / 100.0))
    }
}

/// Pools for "Choose for me", best first. `last` is the pool used before; `avoid` is one
/// that stopped sending work. When nothing answers (no internet) the status is ignored,
/// so the miner can start and keep trying. Never empty: when the web file or the explorer
/// speaks against every pool, the built-in list holds, or nobody would mine without a word.
pub fn ranked(kind: Kind, net: &Net, status: &dyn Fn(&str) -> Status, last: &str, avoid: Option<&str>) -> Vec<&'static Pool> {
    let pick = |ok: &dyn Fn(&Pool) -> bool| POOLS.iter().filter(|p| p.kind == kind && ok(p)).collect::<Vec<&'static Pool>>();
    let mut all = pick(&|p| net.auto(p) && net.share(p).is_none_or(|s| s <= SHARE_LIMIT));
    if all.is_empty() {
        all = pick(&|p| net.auto(p));
    }
    if all.is_empty() {
        all = pick(&|p| !net.off(p));
    }
    if all.is_empty() {
        all = pick(&|p| p.auto);
    }
    let mut v: Vec<&'static Pool> = all.iter().copied().filter(|p| status(p.id) != Status::Down && Some(p.id) != avoid).collect();
    if v.is_empty() {
        v = all;
    }
    let quiet = |p: &Pool| kind == Kind::Shared && !net.tags.is_empty() && net.share(p).unwrap_or(0.0) < SHARE_ACTIVE;
    v.sort_by(|a, b| {
        quiet(a)
            .cmp(&quiet(b))
            .then(net.fee(a).total_cmp(&net.fee(b)))
            // the same fee: the smaller one, which spreads the mining out
            .then(net.share(a).unwrap_or(0.0).total_cmp(&net.share(b).unwrap_or(0.0)))
    });
    if let Some(i) = v.iter().position(|p| p.id == last) {
        if i > 0 && !quiet(v[i]) && net.fee(v[i]) <= net.fee(v[0]) + KEEP_WITHIN {
            let p = v.remove(i);
            v.insert(0, p);
        }
    }
    v
}

/// The pools for one start: the first one and its backups, all of the same kind.
pub fn plan(first: &'static Pool, ranked: &[&'static Pool], backups: bool) -> Vec<&'static Pool> {
    let mut v = vec![first];
    if backups {
        v.extend(ranked.iter().copied().filter(|p| p.id != first.id).take(BACKUPS));
    }
    v
}

// ------------------------------------------------------------------ checking

const CHECK_EVERY: Duration = Duration::from_secs(5 * 60);
const CHECK_EVERY_MINING: Duration = Duration::from_secs(15 * 60);
const NET_EVERY: Duration = Duration::from_secs(10 * 60);
const TIMEOUT: Duration = Duration::from_secs(5);

/// Asks the pool for a stratum subscription, as every miner does first. No address is
/// sent, nothing is mined. An open port alone is not enough: the pool has to answer.
fn answers(host: &str) -> bool {
    let Ok(addrs) = host.to_socket_addrs() else { return false };
    for a in addrs.take(3) {
        let Ok(mut s) = TcpStream::connect_timeout(&a, TIMEOUT) else { continue };
        let _ = s.set_read_timeout(Some(TIMEOUT));
        let _ = s.set_write_timeout(Some(TIMEOUT));
        if s.write_all(b"{\"id\":1,\"method\":\"mining.subscribe\",\"params\":[\"nember-miner-gui\"]}\n").is_err() {
            continue;
        }
        // the whole answer in this time: one letter now and then must not hold the check
        let (end, mut line, mut part) = (Instant::now() + TIMEOUT, Vec::new(), [0; 2048]);
        while Instant::now() < end && line.len() < 16 * 1024 && !line.contains(&b'\n') {
            match s.read(&mut part) {
                Ok(n) if n > 0 => line.extend(&part[..n]),
                _ => break,
            }
        }
        let line = line.split(|b| *b == b'\n').next().unwrap_or_default();
        if is_stratum(&String::from_utf8_lossy(line)) {
            return true;
        }
    }
    false
}

/// A JSON object with an answer or a job in it. An error to our question counts too:
/// the pool is there and talks.
fn is_stratum(line: &str) -> bool {
    serde_json::from_str::<serde_json::Value>(line).is_ok_and(|v| v.get("id").is_some() || v.get("method").is_some())
}

#[derive(Default)]
struct Wish {
    ids: Vec<&'static str>,
    mining: bool,
}

struct Shared {
    wish: Mutex<Wish>,
    wake: Condvar,
    status: Mutex<HashMap<&'static str, (Status, Instant)>>,
    net: Mutex<Net>,
}

/// Checks pools and reads the explorer in the background; the window never waits for it.
pub struct Checker {
    shared: Arc<Shared>,
}

impl Checker {
    pub fn new(gui_version: &'static str, repaint: impl Fn() + Send + Clone + 'static) -> Checker {
        let shared = Arc::new(Shared { wish: Mutex::new(Wish::default()), wake: Condvar::new(), status: Mutex::new(HashMap::new()), net: Mutex::new(Net::default()) });
        {
            let s = shared.clone();
            let repaint = repaint.clone();
            std::thread::spawn(move || {
                // when each of the three is asked next, and how many times in a row it failed
                let mut next = NET_PARTS.map(|_| (Instant::now(), 0));
                loop {
                    for (part, (due, failed)) in NET_PARTS.iter().zip(&mut next) {
                        if *due > Instant::now() {
                            continue;
                        }
                        let ok = read_part(&s.net, part, gui_version);
                        *failed = if ok { 0 } else { *failed + 1 };
                        *due = Instant::now() + if ok { guard::spread(NET_EVERY) } else { guard::again(*failed) };
                    }
                    repaint();
                    let first = next.iter().map(|n| n.0).min().unwrap_or_else(Instant::now);
                    std::thread::sleep(first.saturating_duration_since(Instant::now()).max(Duration::from_secs(1)));
                }
            });
        }
        let s = shared.clone();
        std::thread::spawn(move || {
            loop {
                let due: Vec<&'static str> = {
                    let w = s.wish.lock().unwrap();
                    let (w, _) = s.wake.wait_timeout(w, Duration::from_secs(10)).unwrap();
                    let every = if w.mining { CHECK_EVERY_MINING } else { CHECK_EVERY };
                    let st = s.status.lock().unwrap();
                    w.ids.iter().copied().filter(|id| st.get(id).is_none_or(|(_, t)| t.elapsed() >= every)).collect()
                };
                let threads: Vec<_> = due
                    .into_iter()
                    .filter_map(by_id)
                    .map(|p| {
                        let s = s.clone();
                        let repaint = repaint.clone();
                        std::thread::spawn(move || {
                            // one lost packet is not a dead pool: ask twice
                            let up = answers(p.host) || {
                                std::thread::sleep(Duration::from_secs(3));
                                answers(p.host)
                            };
                            s.status.lock().unwrap().insert(p.id, (if up { Status::Up } else { Status::Down }, Instant::now()));
                            repaint();
                        })
                    })
                    .collect();
                for t in threads {
                    let _ = t.join();
                }
            }
        });
        Checker { shared }
    }

    /// Which pools matter now. Only these are contacted.
    pub fn want(&self, ids: Vec<&'static str>, mining: bool) {
        let mut w = self.shared.wish.lock().unwrap();
        if w.ids != ids {
            w.ids = ids;
            self.shared.wake.notify_all();
        }
        w.mining = mining;
    }

    pub fn status(&self, id: &str) -> Status {
        self.shared.status.lock().unwrap().get(id).map_or(Status::Unknown, |s| s.0)
    }

    pub fn net(&self) -> Net {
        self.shared.net.lock().unwrap().clone()
    }
}

/// What one address on the web says is read into `Net` by this.
type Reader = fn(&mut Net, &str) -> Option<()>;
const NET_PARTS: [(&str, &str, Reader); 3] = [(EXPLORER_API, "status", Net::read_status), (EXPLORER_API, "network", Net::read_network), (OVERRIDES_URL, "", Net::read_overrides)];

/// True when that address answered as it should. Old numbers stay when it did not, and
/// without the file the built-in values hold.
fn read_part(net: &Mutex<Net>, (base, what, read): &(&str, &str, Reader), gui_version: &str) -> bool {
    let agent: ureq::Agent = ureq::Agent::config_builder().timeout_global(Some(Duration::from_secs(15))).user_agent(format!("nember-miner-gui/{gui_version}")).build().into();
    let answer = agent.get(format!("{base}{what}")).call().ok().and_then(|mut a| a.body_mut().with_config().limit(512 * 1024).read_to_string().ok());
    answer.is_some_and(|j| read(&mut net.lock().unwrap(), &j).is_some())
}

#[cfg(all(test, not(feature = "test-hooks")))]
mod tests {
    use super::*;

    const NETWORK: &str = r#"{"windows":[
        {"blocks":1440,"builders":[{"tag":"","blocks":451,"percent":31.3,"shared":false},{"tag":"/koboldpool.com/","blocks":284,"percent":19.7},{"tag":"/pool.nember.org/","blocks":126,"percent":8.8},{"tag":"/miners.science/","blocks":24,"percent":1.7}],
         "addresses":{"count":2,"top":[{"address":"NU8218xnnttzwx2k2QFKCjgNkqduyWsz99","blocks":437,"percent":30.3}]}},
        {"blocks":10080,"builders":[{"tag":"/koboldpool.com/","percent":13.2},{"tag":"/miners.science/","percent":4.1}],
         "addresses":{"top":[{"address":"NU8218xnnttzwx2k2QFKCjgNkqduyWsz99","percent":34.1},{"address":"NZkWuBVyZVNpoCzm51vhXFFi7pu8CEUU5B","percent":6.6}]}}]}"#;

    fn net() -> Net {
        let mut n = Net::default();
        n.read_network(NETWORK).unwrap();
        n.read_status(r#"{"networkhashps":2681401299.3,"next_block_reward":"25.00000000"}"#).unwrap();
        n
    }
    fn ids(v: &[&'static Pool]) -> Vec<&'static str> {
        v.iter().map(|p| p.id).collect()
    }
    const UP: &dyn Fn(&str) -> Status = &|_| Status::Up;

    #[test]
    fn the_list_is_sound() {
        for p in POOLS {
            assert_eq!(crate::conf::check_pool(p.host).as_deref(), Some(p.host), "{}", p.id);
            assert!(crate::platform::allowed_url(p.page), "{}", p.page);
            assert_eq!(by_id(p.id), Some(p));
            assert_eq!(by_host(p.host), Some(p), "the same address twice: {}", p.host);
            assert!(!p.password.contains(['@', ':', ' ', '`', '.']), "the miner could not read it");
        }
        assert_eq!(by_host(crate::conf::PUBLIC_POOL).unwrap().id, "nember-solo");
        assert_eq!(by_uri("stratum+tcp://Nabc.pc1:c=NEMB,mc=NEMB@hashsmith.duckdns.org:3654").unwrap().id, "hashsmith");
        assert_eq!(by_uri("stratum+tcp://Nabc@192.168.1.10:6364"), None);
    }

    #[test]
    fn shares_come_from_the_tag_or_the_address() {
        let n = net();
        assert_eq!(n.share(by_id("kobold").unwrap()), Some(19.7));
        assert_eq!(n.share(by_id("rplant").unwrap()), Some(34.1));
        assert_eq!(n.share(by_id("vein").unwrap()), Some(6.6));
        assert_eq!(n.share(by_id("poolmn").unwrap()), Some(0.0));
        assert_eq!(n.share(by_id("mconline").unwrap()), None);
    }

    #[test]
    fn chooses_low_fee_and_never_the_largest() {
        let n = net();
        let v = ranked(Kind::Shared, &n, UP, "", None);
        assert_eq!(ids(&v)[..3], ["kobold", "science", "vein"]);
        assert!(!ids(&v).contains(&"rplant") && !ids(&v).contains(&"nfire"));
        // solo: two pools without a fee, the smaller one first
        assert_eq!(ids(&ranked(Kind::Solo, &n, UP, "", None))[..2], ["nember-solo", "kobold-solo"]);
        // without the explorer's numbers it still works
        assert_eq!(ranked(Kind::Shared, &Net::default(), UP, "", None)[0].id, "kobold");
    }

    #[test]
    fn dead_and_frozen_pools_are_passed_over() {
        let n = net();
        let kobold_down = |id: &str| if id == "kobold" { Status::Down } else { Status::Up };
        assert_eq!(ranked(Kind::Shared, &n, &kobold_down, "kobold", None)[0].id, "science");
        assert_eq!(ranked(Kind::Shared, &n, UP, "kobold", Some("kobold"))[0].id, "science");
        // no internet: everything looks dead, still offer something
        assert_eq!(ranked(Kind::Shared, &n, &|_| Status::Down, "", None)[0].id, "kobold");
    }

    #[test]
    fn there_is_always_a_pool() {
        // the largest pools have it all: still one of them
        let everywhere = |s: f64| POOLS.iter().map(|p| (p.tag.to_string(), s)).collect::<HashMap<_, _>>();
        let big = Net { tags: vec![everywhere(90.0)], payees: vec![POOLS.iter().map(|p| (p.payee.to_string(), 90.0)).collect()], ..Net::default() };
        // the web file closes every pool, or takes each one out of the choice
        let file = |what: &str| {
            let mut n = Net::default();
            let all: Vec<_> = POOLS.iter().map(|p| format!(r#""{}":{{{what}}}"#, p.id)).collect();
            n.read_overrides(&format!(r#"{{"pools":{{{}}}}}"#, all.join(","))).unwrap();
            n
        };
        for n in [big, file(r#""off":true"#), file(r#""auto":false"#)] {
            for kind in [Kind::Shared, Kind::Solo] {
                assert!(!ranked(kind, &n, UP, "", None).is_empty());
            }
        }
    }

    #[test]
    fn keeps_the_last_pool_when_it_costs_about_the_same() {
        let mut n = net();
        assert_eq!(ranked(Kind::Shared, &n, UP, "vein", None)[0].id, "kobold");
        n.read_overrides(r#"{"pools":{"kobold":{"fee":1.0}}}"#).unwrap();
        assert_eq!(ranked(Kind::Shared, &n, UP, "vein", None)[0].id, "vein");
        assert_eq!(ranked(Kind::Shared, &n, UP, "", None)[0].id, "science");
    }

    #[test]
    fn the_web_file_cannot_add_or_move_a_pool() {
        let mut n = net();
        n.read_overrides(r#"{"pools":{"evil":{"fee":0,"auto":true},"kobold":{"off":true,"host":"evil.example:1"},"vein":{"fee":-5}}}"#).unwrap();
        let v = ranked(Kind::Shared, &n, UP, "", None);
        assert!(v.iter().all(|p| p.id != "evil" && p.id != "kobold" && !p.host.contains("evil")));
        assert_eq!(n.fee(by_id("vein").unwrap()), 1.0);
        assert!(n.read_overrides("<html>").is_none());
    }

    #[test]
    fn plan_has_backups_of_the_same_kind() {
        let n = net();
        let r = ranked(Kind::Shared, &n, UP, "", None);
        assert_eq!(ids(&plan(r[0], &r, true)), ["kobold", "science", "vein"]);
        assert_eq!(ids(&plan(by_id("nfire").unwrap(), &r, true)), ["nfire", "kobold", "science"]);
        assert_eq!(ids(&plan(r[0], &r, false)), ["kobold"]);
    }

    #[test]
    fn estimates() {
        let n = net();
        assert!((n.blocks_per_day(12e6).unwrap() - 6.44).abs() < 0.01);
        assert!((n.nemb_per_day(by_id("vein").unwrap(), 12e6).unwrap() - 159.5).abs() < 0.1);
        assert_eq!(n.blocks_per_day(0.0), None);
        assert_eq!(Net::default().blocks_per_day(12e6), None);
    }

    #[test]
    fn a_pool_has_to_talk_stratum() {
        assert!(is_stratum(r#"{"id":1,"result":[null,"00"],"error":null}"#));
        assert!(is_stratum(r#"{"id":null,"method":"mining.set_target","params":[]}"#));
        assert!(!is_stratum("HTTP/1.1 400 Bad Request"));
        assert!(!is_stratum(""));
    }
}
