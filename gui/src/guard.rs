// Copyright (c) 2026 Nember developers
// Distributed under the MIT software license, see the accompanying
// file LICENSE or http://www.opensource.org/licenses/mit-license.php.

//! How long to wait before something is tried again: a miner that stopped or went quiet, and
//! a server that did not answer. Only the arithmetic, so the tests can run whole nights.

use crate::miner::Stats;
use std::collections::VecDeque;
use std::hash::{BuildHasher, Hasher};
use std::time::{Duration, Instant};

const TEST: bool = cfg!(feature = "test-hooks");

/// The pause before each new start of the miner.
const PAUSES: [Duration; 4] = if TEST { [secs(5), secs(8), secs(10), secs(12)] } else { [secs(15), secs(60), secs(5 * 60), secs(30 * 60)] };
/// Only the falls of this long count.
const WINDOW: Duration = secs(6 * 3600);
/// A miner that worked this long before it stopped is worth trying again and again.
pub const WORKED: Duration = secs(10 * 60);
/// The miner runs, but does nothing. Preparing the card takes a minute or two.
pub const QUIET: Duration = if TEST { secs(20) } else { secs(10 * 60) };
/// The window looks at the miner every few seconds. After a longer gap the computer was asleep.
const GAP: Duration = if TEST { secs(20) } else { secs(90) };
/// After a pool stopped sending work this many times in a row the wait is no longer doubled.
const DOUBLED: u32 = 2;

const fn secs(s: u64) -> Duration {
    Duration::from_secs(s)
}

/// The times the miner stopped by itself.
#[derive(Default)]
pub struct Falls(VecDeque<Instant>);

impl Falls {
    pub const MOST: usize = PAUSES.len();

    /// The miner stopped now. How long to wait before the next start; None: give up.
    /// `worked`: how long it had really mined.
    pub fn fell(&mut self, now: Instant, worked: Duration) -> Option<Duration> {
        self.0.retain(|t| now.duration_since(*t) < WINDOW);
        if self.0.len() == Self::MOST {
            if worked < WORKED {
                return None;
            }
            self.0.pop_front();
        }
        self.0.push_back(now);
        Some(PAUSES[self.0.len() - 1])
    }

    pub fn count(&self) -> usize {
        self.0.len()
    }

    pub fn clear(&mut self) {
        self.0.clear();
    }
}

/// The miner gives no status, or it is connected and calculates nothing without saying why.
/// Without a pool, or paused for heat, it has a reason.
pub fn quiet(stats: Option<&Stats>) -> bool {
    stats.is_none_or(|s| s.connected && s.hashrate <= 0.0 && s.devices.iter().all(|d| d.paused.is_none()))
}

/// Was the computer asleep between two looks?
pub fn slept(before: Instant, now: Instant) -> bool {
    now.duration_since(before) > GAP
}

/// How long a pool may be silent, after it was already changed `row` times in a row for that.
pub fn patience(base: Duration, row: u32) -> Duration {
    base * (1 << row.min(DOUBLED))
}

/// The wait after a question to a server failed `failed` times in a row.
pub fn again(failed: u32) -> Duration {
    let unit = if TEST { secs(3) } else { secs(60) };
    spread(unit * [1, 2, 5, 10, 30][(failed.max(1) as usize - 1).min(4)])
}

/// Up to a fifth more, by chance: when a server comes back, not everybody asks at once.
pub fn spread(d: Duration) -> Duration {
    let chance = std::hash::RandomState::new().build_hasher().finish() % 1000;
    d + d.mul_f64(chance as f64 / 5000.0)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::miner::Device;

    #[test]
    fn a_miner_that_never_works_is_given_up() {
        let (mut f, t) = (Falls::default(), Instant::now());
        let waits: Vec<_> = (0..4).map(|i| f.fell(t + secs(i * 60), Duration::ZERO).unwrap()).collect();
        assert_eq!(waits, PAUSES);
        assert_eq!((f.fell(t + secs(3600), Duration::ZERO), f.count()), (None, Falls::MOST));
        // the next evening it counts from the beginning
        assert_eq!((f.fell(t + WINDOW * 2, Duration::ZERO), f.count()), (Some(PAUSES[0]), 1));
    }

    #[test]
    fn a_miner_that_works_in_between_is_started_all_night_but_slowly() {
        let (mut f, mut t) = (Falls::default(), Instant::now());
        for n in 0..20 {
            t += secs(11 * 60);
            let wait = f.fell(t, secs(11 * 60)).unwrap();
            assert_eq!(wait, PAUSES[n.min(3)]);
            t += wait;
        }
        // a single crash now and then is mended at once
        let (mut f, mut t) = (Falls::default(), Instant::now());
        for _ in 0..5 {
            t += secs(7 * 3600);
            assert_eq!(f.fell(t, secs(7 * 3600)), Some(PAUSES[0]));
        }
    }

    #[test]
    fn only_silence_without_a_reason_is_quiet() {
        let s = |connected, hashrate, paused: Option<&str>| Stats { connected, hashrate, devices: vec![Device { paused: paused.map(String::from), ..Default::default() }], ..Default::default() };
        assert!(quiet(None) && quiet(Some(&s(true, 0.0, None))));
        assert!(!quiet(Some(&s(true, 7e6, None))));
        assert!(!quiet(Some(&s(true, 0.0, Some("Overheating")))));
        assert!(!quiet(Some(&s(false, 0.0, None))));
    }

    #[test]
    fn sleep_and_patience() {
        let t = Instant::now();
        assert!(!slept(t, t + secs(10)) && slept(t, t + secs(3600)));
        assert_eq!([0, 1, 2, 9].map(|r| patience(secs(900), r).as_secs()), [900, 1800, 3600, 3600]);
    }

    #[test]
    fn a_server_in_trouble_is_asked_less_and_less() {
        let unit = if TEST { 3.0 } else { 60.0 };
        for (failed, minutes) in [(1, 1.0), (2, 2.0), (3, 5.0), (4, 10.0), (5, 30.0), (500, 30.0)] {
            for _ in 0..50 {
                let w = again(failed).as_secs_f64() / unit;
                assert!((minutes..=minutes * 1.2 + 0.001).contains(&w), "{failed}: {w}");
            }
        }
        let many: std::collections::HashSet<_> = (0..50).map(|_| again(5)).collect();
        assert!(many.len() > 10);
    }
}
