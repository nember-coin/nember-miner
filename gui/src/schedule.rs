// Copyright (c) 2026 Nember developers
// Distributed under the MIT software license, see the accompanying
// file LICENSE or http://www.opensource.org/licenses/mit-license.php.

//! "When to mine": a week of whole hours the user marks. Only the rules are here, without
//! the window and without the system clock, so every case can be tested.
//!
//! The hours follow the clock on the wall: when summer time begins one hour does not exist
//! that night, and when it ends one hour comes twice. Nothing has to be computed for that,
//! because only the hour the clock shows now is looked up.

use crate::heater::Why;

/// The clock on the wall. `day` 0 = Monday.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Clock {
    pub day: usize,
    pub hour: usize,
}

/// One bit an hour, Monday first.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Week([u32; 7]);

const DAY: u32 = (1 << 24) - 1;

impl Week {
    /// From the settings file. Missing days are empty, unknown bits are dropped.
    pub fn from_saved(v: &[u32]) -> Week {
        let mut w = Week::default();
        for (d, bits) in w.0.iter_mut().zip(v) {
            *d = bits & DAY;
        }
        w
    }

    pub fn saved(&self) -> Vec<u32> {
        self.0.to_vec()
    }

    /// Every day from 22 to 7.
    pub fn nights() -> Week {
        let mut w = Week::default();
        for d in 0..7 {
            for h in (0..7).chain(22..24) {
                w.set(d, h, true);
            }
        }
        w
    }

    /// Saturday and Sunday, all day.
    pub fn weekend() -> Week {
        Week([0, 0, 0, 0, 0, DAY, DAY])
    }

    pub fn on(&self, day: usize, hour: usize) -> bool {
        self.0[day % 7] >> (hour % 24) & 1 == 1
    }

    pub fn set(&mut self, day: usize, hour: usize, on: bool) {
        let bit = 1 << (hour % 24);
        if on { self.0[day % 7] |= bit } else { self.0[day % 7] &= !bit }
    }

    #[cfg(test)]
    pub fn day_full(&self, day: usize) -> bool {
        self.0[day % 7] == DAY
    }

    /// Marks the whole day, or clears it when it was already full.
    #[cfg(test)]
    pub fn toggle_day(&mut self, day: usize) {
        self.0[day % 7] = if self.day_full(day) { 0 } else { DAY };
    }

    pub fn is_empty(&self) -> bool {
        self.0 == [0; 7]
    }

    pub fn hours(&self) -> u32 {
        self.0.iter().map(|d| d.count_ones()).sum()
    }

    /// "0–7, 22–24", or None for a day without hours.
    #[cfg(test)]
    pub fn day_text(&self, day: usize) -> Option<String> {
        let mut parts = Vec::new();
        let mut h = 0;
        while h < 24 {
            if self.on(day, h) {
                let from = h;
                while h < 24 && self.on(day, h) {
                    h += 1;
                }
                parts.push(format!("{from}–{h}"));
            } else {
                h += 1;
            }
        }
        (!parts.is_empty()).then(|| parts.join(", "))
    }

    /// The next hour at which mining starts or stops. None when it never changes
    /// (no hours chosen, or all of them).
    pub fn next_change(&self, now: Clock) -> Option<Change> {
        let is = self.on(now.day, now.hour);
        (1..=7 * 24).find_map(|ahead| {
            let t = now.hour + ahead;
            let at = Clock { day: (now.day + t / 24) % 7, hour: t % 24 };
            (self.on(at.day, at.hour) != is).then_some(Change { at, within_a_day: ahead <= 24 })
        })
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Change {
    pub at: Clock,
    /// The hour alone says it; otherwise the day is needed too.
    pub within_a_day: bool,
}

/// What the card should do now, and why.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Verdict {
    /// No hours are set: mine as long as the user wants.
    Always,
    /// The user asked to mine now although the hours say rest.
    Extra,
    /// A chosen hour; until then.
    Hour(Option<Change>),
    /// Not a chosen hour; until then. None: no hours are chosen at all.
    Rest(Option<Change>),
    /// The house decides (`heater::Heater`): work or rest, and why.
    Auto(bool, Why),
}

impl Verdict {
    pub fn works(self) -> bool {
        !matches!(self, Verdict::Rest(_) | Verdict::Auto(false, _))
    }
}

/// `week`: None when the user mines always. `extra`: "Mine now for 1 hour" is running.
/// Whether the user pressed Start at all is asked before this: Stop always wins.
pub fn decide(week: Option<&Week>, now: Clock, extra: bool) -> Verdict {
    let Some(w) = week else { return Verdict::Always };
    let next = w.next_change(now);
    if w.on(now.day, now.hour) {
        Verdict::Hour(next)
    } else if extra {
        Verdict::Extra
    } else {
        Verdict::Rest(next)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn at(day: usize, hour: usize) -> Clock {
        Clock { day, hour }
    }
    fn change(day: usize, hour: usize, within_a_day: bool) -> Option<Change> {
        Some(Change { at: at(day, hour), within_a_day })
    }

    #[test]
    fn nights_run_over_midnight() {
        let w = Week::nights();
        assert_eq!(decide(Some(&w), at(0, 21), false), Verdict::Rest(change(0, 22, true)));
        assert_eq!(decide(Some(&w), at(0, 22), false), Verdict::Hour(change(1, 7, true)));
        // Sunday night into Monday
        assert_eq!(decide(Some(&w), at(6, 23), false), Verdict::Hour(change(0, 7, true)));
        assert_eq!(decide(Some(&w), at(0, 6), false), Verdict::Hour(change(0, 7, true)));
        // 7 o'clock means 7 o'clock
        assert_eq!(decide(Some(&w), at(0, 7), false), Verdict::Rest(change(0, 22, true)));
        assert_eq!((w.hours(), w.day_text(3).as_deref()), (63, Some("0–7, 22–24")));
    }

    #[test]
    fn a_change_further_away_names_the_day() {
        let w = Week::weekend();
        assert_eq!(decide(Some(&w), at(2, 12), false), Verdict::Rest(change(5, 0, false)));
        assert_eq!(decide(Some(&w), at(4, 23), false), Verdict::Rest(change(5, 0, true)));
        assert_eq!(decide(Some(&w), at(5, 0), false), Verdict::Hour(change(0, 0, false)));
        // one single hour a week: a full week ahead, on the same hour
        let mut one = Week::default();
        one.set(3, 9, true);
        assert_eq!(decide(Some(&one), at(3, 9), false), Verdict::Hour(change(3, 10, true)));
        assert_eq!(decide(Some(&one), at(3, 10), false), Verdict::Rest(change(3, 9, false)));
        // the same hour tomorrow is less than a day away
        let mut daily = Week::default();
        (0..7).for_each(|d| daily.set(d, 9, true));
        assert_eq!(decide(Some(&daily), at(3, 10), false), Verdict::Rest(change(4, 9, true)));
    }

    #[test]
    fn empty_and_full_weeks_never_change() {
        assert_eq!(decide(Some(&Week::default()), at(1, 1), false), Verdict::Rest(None));
        let mut full = Week::default();
        (0..7).for_each(|d| full.toggle_day(d));
        assert_eq!(full.hours(), 168);
        assert_eq!(decide(Some(&full), at(1, 1), false), Verdict::Hour(None));
        full.toggle_day(1);
        assert!(!decide(Some(&full), at(1, 1), false).works());
    }

    #[test]
    fn always_and_extra() {
        assert_eq!(decide(None, at(1, 12), false), Verdict::Always);
        let w = Week::nights();
        assert_eq!(decide(Some(&w), at(1, 12), true), Verdict::Extra);
        // in a chosen hour the extra hour changes nothing
        assert_eq!(decide(Some(&w), at(1, 23), true), Verdict::Hour(change(2, 7, true)));
        // also with no hours chosen at all
        assert!(decide(Some(&Week::default()), at(1, 12), true).works());
    }

    /// Follows the clock through whole weeks: the announced change is the real one.
    #[test]
    fn the_announced_change_is_what_happens() {
        let mut odd = Week::nights();
        odd.toggle_day(5);
        odd.set(2, 13, true);
        for w in [Week::nights(), Week::weekend(), odd] {
            for start in 0..168 {
                let now = at(start / 24, start % 24);
                let v = decide(Some(&w), now, false);
                let (Verdict::Hour(Some(c)) | Verdict::Rest(Some(c))) = v else { panic!("{v:?}") };
                let steps = (1..=168).find(|i| at((start + i) / 24 % 7, (start + i) % 24) == c.at).unwrap();
                for i in 0..steps {
                    assert_eq!(decide(Some(&w), at((start + i) / 24 % 7, (start + i) % 24), false).works(), v.works());
                }
                assert_ne!(decide(Some(&w), c.at, false).works(), v.works());
                assert_eq!(c.within_a_day, steps <= 24);
            }
        }
    }

    #[test]
    fn saved_hours_survive_and_damage_is_harmless() {
        let w = Week::nights();
        assert_eq!(Week::from_saved(&w.saved()), w);
        assert_eq!(Week::from_saved(&[]), Week::default());
        let w = Week::from_saved(&[u32::MAX, 1, 0, 0, 0, 0, 0, 5, 5]);
        assert!(w.day_full(0) && w.on(1, 0) && w.hours() == 25);
        assert_eq!(w.day_text(0).as_deref(), Some("0–24"));
        assert_eq!(w.day_text(2), None);
    }
}
