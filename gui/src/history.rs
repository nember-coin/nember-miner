// Copyright (c) 2026 Nember developers
// Distributed under the MIT software license, see the accompanying
// file LICENSE or http://www.opensource.org/licenses/mit-license.php.

//! What the card did: for each day the seconds worked in every quarter of an hour, the
//! card's energy, the shares and the events. Kept in the user's app data folder, so a new
//! version in a new folder goes on with it. It holds no address and is sent nowhere.
//! The temperature of the last three hours is kept in memory only.

use crate::schedule::Clock;
use serde::{Deserialize, Serialize};
use std::collections::VecDeque;
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

const FILE: &str = "history.toml";
pub const QUARTERS: usize = 96;
/// Days shown on the History page.
pub const SHOWN: i64 = 14;
const KEEP_DAYS: usize = 60;
const MAX_EVENTS: usize = 200;
/// A crash of the computer loses at most this much.
const SAVE_EVERY: Duration = Duration::from_secs(5 * 60);

/// The clock on the wall.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Time {
    /// Days since 1.1.1970.
    pub date: i64,
    /// Since midnight.
    pub minute: u16,
}

impl Time {
    pub fn clock(self) -> Clock {
        // 1.1.1970 was a Thursday
        Clock { day: (self.date + 3).rem_euclid(7) as usize, hour: self.minute as usize / 60 }
    }

    pub fn quarter(self) -> usize {
        self.minute as usize / 15
    }
}

/// "13:05"; minutes before midnight count back from it.
pub fn minute_text(m: i64) -> String {
    let m = m.rem_euclid(24 * 60);
    format!("{}:{:02}", m / 60, m % 60)
}

/// Days since 1.1.1970 (Howard Hinnant's algorithm).
pub fn date(y: i64, m: i64, d: i64) -> i64 {
    let y = if m <= 2 { y - 1 } else { y };
    let era = y.div_euclid(400);
    let yoe = y - era * 400;
    let doy = (153 * ((m + 9) % 12) + 2) / 5 + d - 1;
    era * 146_097 + yoe * 365 + yoe / 4 - yoe / 100 + doy - 719_468
}

/// The month and the day of the month.
pub fn month_day(date: i64) -> (i64, i64) {
    let z = date + 719_468;
    let doe = z.rem_euclid(146_097);
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    (if mp < 10 { mp + 3 } else { mp - 9 }, doy - (153 * mp + 2) / 5 + 1)
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Event {
    pub minute: u16,
    /// The text is `ev_<what>` in the language files.
    pub what: String,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Day {
    pub date: i64,
    /// Seconds worked in each quarter of an hour.
    pub quarters: Vec<u16>,
    /// What the card itself reported, in watt-hours; the rest of the computer is not in it.
    pub wh: f64,
    pub accepted: u64,
    pub rejected: u64,
    pub events: Vec<Event>,
}

impl Day {
    pub fn worked(&self, quarter: usize) -> u16 {
        self.quarters.get(quarter).copied().unwrap_or(0).min(900)
    }

    pub fn seconds(&self) -> u64 {
        (0..QUARTERS).map(|q| self.worked(q) as u64).sum()
    }
}

#[derive(Default, Serialize, Deserialize)]
struct Saved {
    days: Vec<Day>,
}

pub struct Log {
    path: Option<PathBuf>,
    days: Vec<Day>,
    /// Parts of a second not yet written to a quarter.
    rest: f64,
    unsaved: Option<Instant>,
}

impl Log {
    pub fn load(dir: Option<&Path>) -> Log {
        let path = dir.map(|d| d.join(FILE));
        let text = path.as_ref().and_then(|p| std::fs::read_to_string(p).ok());
        let saved = text.as_ref().and_then(|t| toml::from_str::<Saved>(t).ok());
        // A file that cannot be read is put aside, not written over.
        if let (Some(_), None, Some(p)) = (&text, &saved, &path) {
            let _ = std::fs::rename(p, p.with_extension("unreadable"));
        }
        let mut days = saved.unwrap_or_default().days;
        days.sort_by_key(|d| d.date);
        Log { path, days, rest: 0.0, unsaved: None }
    }

    pub fn day(&self, date: i64) -> Option<&Day> {
        self.days.iter().find(|d| d.date == date)
    }

    fn day_mut(&mut self, date: i64) -> &mut Day {
        self.unsaved.get_or_insert_with(Instant::now);
        if let Err(i) = self.days.binary_search_by_key(&date, |d| d.date) {
            self.days.insert(i, Day { date, ..Default::default() });
            // By number, not by age: a computer whose clock was wrong once must not lose them all.
            if self.days.len() > KEEP_DAYS {
                self.days.remove(if i == 0 { 1 } else { 0 });
            }
        }
        let at = self.days.iter().position(|d| d.date == date).unwrap_or(0);
        &mut self.days[at]
    }

    /// The card worked for this long.
    pub fn work(&mut self, now: Time, seconds: f64, watts: f64) {
        self.rest += seconds;
        let whole = self.rest.floor();
        self.rest -= whole;
        let day = self.day_mut(now.date);
        day.quarters.resize(QUARTERS, 0);
        let q = &mut day.quarters[now.quarter().min(QUARTERS - 1)];
        *q = q.saturating_add(whole as u16);
        day.wh += watts * seconds / 3600.0;
    }

    pub fn shares(&mut self, now: Time, accepted: u64, rejected: u64) {
        if accepted + rejected > 0 {
            let day = self.day_mut(now.date);
            day.accepted += accepted;
            day.rejected += rejected;
        }
    }

    pub fn event(&mut self, now: Time, what: &str) {
        let day = self.day_mut(now.date);
        // A card that keeps crashing must not fill the file.
        if day.events.len() < MAX_EVENTS {
            day.events.push(Event { minute: now.minute, what: what.into() });
        }
        self.save();
    }

    /// Seconds worked and watt-hours in the days shown.
    pub fn sums(&self, today: i64) -> (u64, f64) {
        self.days.iter().filter(|d| d.date > today - SHOWN && d.date <= today).fold((0, 0.0), |(s, wh), d| (s + d.seconds(), wh + d.wh))
    }

    pub fn save_sometimes(&mut self) {
        if self.unsaved.is_some_and(|t| t.elapsed() > SAVE_EVERY) {
            self.save();
        }
    }

    pub fn save(&mut self) {
        let Some(path) = self.path.as_ref().filter(|_| self.unsaved.is_some()) else { return };
        let saved = Saved { days: std::mem::take(&mut self.days) };
        if let Ok(text) = toml::to_string(&saved) {
            if let Some(dir) = path.parent() {
                let _ = std::fs::create_dir_all(dir);
            }
            let _ = crate::conf::write_atomic(path, text.as_bytes());
        }
        self.days = saved.days;
        self.unsaved = None;
    }
}

/// The card's temperature over the last three hours, one value for every half a minute.
pub struct Temps {
    values: VecDeque<Option<u32>>,
    last: Instant,
    /// When somebody last looked.
    looked: Instant,
}

pub const TEMP_VALUES: usize = 360;

impl Temps {
    pub fn new() -> Temps {
        Temps { values: VecDeque::new(), last: Instant::now(), looked: Instant::now() }
    }

    /// `hour`: how long an hour takes (shorter only in the test build). None: not known now.
    pub fn add(&mut self, now: Instant, hour: Duration, temp: Option<u32>) {
        let step = hour * 3 / TEMP_VALUES as u32;
        let known = now.saturating_duration_since(self.looked) < Duration::from_secs(10);
        self.looked = now;
        let steps = (now.saturating_duration_since(self.last).as_nanos() / step.as_nanos().max(1)).min(TEMP_VALUES as u128) as u32;
        if steps == 0 {
            // the first value shows at once
            if self.values.back() == Some(&None) || self.values.is_empty() {
                self.values.pop_back();
                self.values.push_back(temp);
            }
            return;
        }
        for i in 1..=steps {
            // a gap while nobody looked
            self.values.push_back(temp.filter(|_| i == steps || known));
        }
        while self.values.len() > TEMP_VALUES {
            self.values.pop_front();
        }
        self.last = if steps as usize == TEMP_VALUES { now } else { self.last + step * steps };
    }

    /// Oldest first; the last one is now.
    pub fn values(&self) -> impl ExactSizeIterator<Item = Option<u32>> + '_ {
        self.values.iter().copied()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn at(date: i64, minute: u16) -> Time {
        Time { date, minute }
    }

    #[test]
    fn dates() {
        assert_eq!(date(1970, 1, 1), 0);
        // the mainnet started on Wednesday 2.12.2026
        let d = date(2026, 12, 2);
        assert_eq!((at(d, 0).clock().day, month_day(d)), (2, (12, 2)));
        for (y, m, n) in [(2028, 2, 29), (2027, 3, 1), (2026, 12, 31), (2027, 1, 1)] {
            assert_eq!(month_day(date(y, m, n)), (m, n));
        }
        assert_eq!(date(2027, 1, 1) - date(2026, 12, 31), 1);
        assert_eq!((minute_text(785), minute_text(-30)), ("13:05".into(), "23:30".into()));
    }

    #[test]
    fn a_day_is_counted_saved_and_read_again() {
        let dir = std::env::temp_dir().join(format!("nember-history-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        let mut l = Log::load(Some(&dir));
        // half seconds add up; midnight belongs to the new day
        for _ in 0..240 {
            l.work(at(100, 1439), 0.5, 120.0);
        }
        l.work(at(101, 0), 60.0, 0.0);
        l.shares(at(101, 0), 3, 1);
        l.event(at(101, 1), "stop");
        let l = Log::load(Some(&dir));
        let (a, b) = (l.day(100).unwrap(), l.day(101).unwrap());
        assert_eq!((a.worked(95), a.seconds(), b.worked(0)), (120, 120, 60));
        assert!((a.wh - 4.0).abs() < 1e-6 && b.wh == 0.0);
        assert_eq!((b.accepted, b.rejected, b.events.clone()), (3, 1, vec![Event { minute: 1, what: "stop".into() }]));
        assert_eq!((l.sums(101).0, l.sums(100).0, l.sums(114).0, l.sums(115).0), (180, 120, 60, 0));
        std::fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn old_days_go_and_a_broken_file_is_kept_aside() {
        let mut l = Log::load(None);
        for d in 0..=KEEP_DAYS as i64 {
            l.work(at(d, 0), 5.0, 0.0);
        }
        assert!(l.day(0).is_none() && l.day(1).is_some() && l.day(KEEP_DAYS as i64).is_some());
        // a wrong clock, far ahead and then far back
        for d in [40_000, -5] {
            l.work(at(d, 0), 7.0, 0.0);
            assert_eq!((l.day(d).unwrap().seconds(), l.days.len()), (7, KEEP_DAYS));
        }
        assert!(l.day(50).unwrap().seconds() == 5);
        // the clock went back an hour: never more than a quarter in a quarter
        l.work(at(70, 0), 60_000.0, 0.0);
        assert_eq!(l.day(70).unwrap().seconds(), 900);

        let dir = std::env::temp_dir().join(format!("nember-history-bad-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(dir.join(FILE), "days = 7").unwrap();
        let l = Log::load(Some(&dir));
        assert!(l.day(0).is_none());
        assert_eq!(std::fs::read_to_string(dir.join("history.unreadable")).unwrap(), "days = 7");
        std::fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn temperatures_leave_gaps_while_nobody_looked() {
        let mut t = Temps::new();
        let start = t.last;
        let (hour, step) = (Duration::from_secs(3600), Duration::from_secs(30));
        t.add(start, hour, Some(40));
        t.add(start + step, hour, Some(50));
        t.add(start + step * 4, hour, Some(60));
        assert_eq!(t.values().collect::<Vec<_>>(), [Some(40), Some(50), None, None, Some(60)]);
        t.add(start + hour * 9, hour, None);
        assert_eq!((t.values().len(), t.values().flatten().count()), (TEMP_VALUES, 0));
    }
}
