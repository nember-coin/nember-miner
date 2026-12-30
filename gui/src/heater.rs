// Copyright (c) 2026 Nember developers
// Distributed under the MIT software license, see the accompanying
// file LICENSE or http://www.opensource.org/licenses/mit-license.php.

//! When the card works by itself: solar surplus, the electricity price, a switch of the
//! user's own, and a limit for the room's warmth. Only the rules are here: they get the
//! numbers and the time from outside, so every case can be tested without a house.
//!
//! What always holds: a number that is missing or old never lets the card work.

use crate::schedule::Verdict;

/// The room must cool this much below the limit before the card works again, °C.
pub const ROOM_BACK: f64 = 0.5;
/// Kept free above what the card needs: the rest of the computer works harder too, W.
pub const SPARE_W: f64 = 50.0;
/// Buying up to this much does not count: the meter always moves a little, W.
pub const BUY_W: f64 = 50.0;
/// The surplus must last this long before a start, seconds.
pub const SUN_START: f64 = 5.0 * 60.0;
/// Buying must last this long before a rest, so one cloud does not stop the card.
pub const SUN_STOP: f64 = 10.0 * 60.0;
/// Solar and price only: once started, the card works at least this long …
pub const MIN_WORK: f64 = 15.0 * 60.0;
/// … and once resting, it rests at least this long.
pub const MIN_REST: f64 = 10.0 * 60.0;
/// A switch never grows old, so a stuck one is only noticed by the time: the card works at
/// most this long without the switch having been off, hours. The user may choose 1 to 24.
pub const SWITCH_HOURS: f64 = 12.0;
/// A longer gap between two looks means the computer slept: waiting begins anew.
const GAP: f64 = 120.0;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Cause {
    Always,
    Hours,
    Solar,
    Price,
    Switch,
}

impl Cause {
    pub fn from_saved(s: &str) -> Cause {
        match s {
            "hours" => Cause::Hours,
            "solar" => Cause::Solar,
            "price" => Cause::Price,
            "switch" => Cause::Switch,
            _ => Cause::Always,
        }
    }

    pub fn saved(self) -> &'static str {
        match self {
            Cause::Always => "always",
            Cause::Hours => "hours",
            Cause::Solar => "solar",
            Cause::Price => "price",
            Cause::Switch => "switch",
        }
    }

    /// Needs a number from Home Assistant?
    pub fn from_home(self) -> bool {
        matches!(self, Cause::Solar | Cause::Price | Cause::Switch)
    }
}

/// Why there is no number.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Gone {
    /// Nothing was read yet.
    Waiting,
    /// Home Assistant does not answer.
    Link,
    /// The sensor says "unavailable", is no longer there, or is not a number.
    Sensor,
    /// The sensor has not spoken for too long.
    Old,
    /// An answer without a time, and its number has not changed for too long.
    Still,
    /// The unit is not the one the rule was made for.
    Unit,
    /// A list of prices, but none for this hour.
    Hour,
}

pub type Reading = Result<f64, Gone>;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum What {
    Room,
    Grid,
    Battery,
    Price,
    Switch,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Rules {
    pub cause: Cause,
    /// The user has not chosen everything this cause needs.
    pub ready: bool,
    /// °C; None: no limit.
    pub room_max: Option<f64>,
    /// Surplus needed for a start, W.
    pub need_w: f64,
    pub battery: bool,
    /// In the sensor's own unit. May be below zero.
    pub price_max: f64,
    /// The longest work while the switch stays on, seconds.
    pub switch_max: f64,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Seen {
    /// °C
    pub room: Reading,
    /// W, above zero: sold to the grid; below: bought.
    pub grid: Reading,
    /// W, above zero: the home battery is being emptied.
    pub battery: Reading,
    pub price: Reading,
    pub switch: Reading,
    /// What the card uses right now, W; 0 while it rests.
    pub card_w: f64,
}

/// Why the card works or rests, with the numbers for the sentence.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Why {
    NotReady,
    RoomWarm { now: f64, back: f64 },
    Lost(What, Gone),
    /// Not enough surplus: this much is free, this much is needed.
    SunLow { free: f64, need: f64 },
    /// Enough surplus; starts in so many seconds if it lasts.
    SunSoon { left: f64 },
    BatteryEmpties,
    SunOk { free: f64 },
    /// Buying from the grid; rests in so many seconds if it lasts.
    SunEnds { left: f64 },
    PriceHigh { now: f64 },
    PriceOk { now: f64 },
    /// The rule says rest, but the card started only just now.
    MinWork { left: f64 },
    /// The rule says work, but the card stopped only just now.
    MinRest { left: f64 },
    SwitchOff,
    SwitchOn,
    /// On all the time for the longest work allowed: it may be stuck.
    SwitchLong { max: f64 },
}

/// A condition that has to last.
#[derive(Clone, Copy, Debug, Default)]
struct Lasts(Option<f64>);

impl Lasts {
    /// For how long it has been true now.
    fn see(&mut self, now: f64, on: bool) -> f64 {
        if !on {
            self.0 = None;
            return 0.0;
        }
        now - *self.0.get_or_insert(now)
    }
}

#[derive(Debug, Default)]
pub struct Heater {
    cause: Option<Cause>,
    /// The card was let to work at the last look, and since when that has been so.
    /// None: no waiting is owed (just started by the user).
    on: bool,
    since: Option<f64>,
    room_warm: bool,
    sun: Lasts,
    buying: Lasts,
    /// Work since the switch was last seen off, seconds.
    ran: f64,
    last: Option<f64>,
    extra: bool,
}

impl Heater {
    /// Start was pressed: no waiting is owed from before, and somebody is there.
    pub fn fresh(&mut self) {
        (self.on, self.since, self.ran) = (false, None, 0.0);
    }

    /// `t`: seconds that only grow. `base`: what the clock says (`schedule::decide`),
    /// used for Always and for the set hours. `extra`: "Mine now for 1 hour" is running.
    /// Whether the user pressed Start is asked before this: Stop always wins.
    pub fn look(&mut self, t: f64, r: &Rules, s: &Seen, base: Verdict, extra: bool) -> Verdict {
        // The computer slept, or another cause was chosen: what lasted before says nothing now.
        if self.last.is_some_and(|l| t - l > GAP) {
            (self.sun, self.buying) = Default::default();
        }
        if self.cause != Some(r.cause) || (self.extra && !extra) {
            (self.on, self.since) = (false, None);
        }
        if self.cause != Some(r.cause) {
            (self.sun, self.buying) = Default::default();
            self.ran = 0.0;
        } else if self.on {
            // time asleep is not work; a lost reading does not set this back
            self.ran += self.last.map(|l| t - l).filter(|d| *d <= GAP).unwrap_or(0.0);
        }
        if s.switch.is_ok_and(|v| v <= 0.0) {
            self.ran = 0.0;
        }
        (self.last, self.cause, self.extra) = (Some(t), Some(r.cause), extra);

        let v = self.judge(t, r, s, base, extra);
        if v.works() != self.on {
            (self.on, self.since) = (v.works(), Some(t));
        }
        v
    }

    fn judge(&mut self, t: f64, r: &Rules, s: &Seen, base: Verdict, extra: bool) -> Verdict {
        let rest = |why| Verdict::Auto(false, why);
        // Watched also while something else decides, so nothing is forgotten meanwhile.
        let sun = if r.cause == Cause::Solar { Some(self.sun(t, r, s)) } else { None };

        // 1. the room, before everything else
        if let Some(max) = r.room_max {
            match s.room {
                Err(g) => return rest(Why::Lost(What::Room, g)),
                Ok(now) => {
                    self.room_warm = now >= if self.room_warm { max - ROOM_BACK + 1e-6 } else { max };
                    if self.room_warm {
                        return rest(Why::RoomWarm { now, back: max - ROOM_BACK });
                    }
                }
            }
        } else {
            self.room_warm = false;
        }
        // 2. the user's extra hour
        if extra && r.cause != Cause::Always {
            return if base.works() && r.cause == Cause::Hours { base } else { Verdict::Extra };
        }
        // 3. the chosen cause
        if !r.ready {
            return rest(Why::NotReady);
        }
        let (wants, why) = match r.cause {
            Cause::Always | Cause::Hours => return base,
            Cause::Switch => {
                return match s.switch {
                    Err(g) => rest(Why::Lost(What::Switch, g)),
                    Ok(v) if v > 0.0 && self.ran >= r.switch_max => rest(Why::SwitchLong { max: r.switch_max }),
                    Ok(v) if v > 0.0 => Verdict::Auto(true, Why::SwitchOn),
                    Ok(_) => rest(Why::SwitchOff),
                };
            }
            Cause::Price => match s.price {
                Err(g) => return rest(Why::Lost(What::Price, g)),
                Ok(now) if now <= r.price_max => (true, Why::PriceOk { now }),
                Ok(now) => (false, Why::PriceHigh { now }),
            },
            Cause::Solar => match sun.unwrap_or(Err((What::Grid, Gone::Waiting))) {
                Err((what, g)) => return rest(Why::Lost(what, g)),
                Ok(x) => x,
            },
        };
        // 4. not on and off all the time
        let lasted = self.since.map_or(f64::INFINITY, |s| t - s);
        match (self.on, wants) {
            (true, false) if lasted < MIN_WORK => Verdict::Auto(true, Why::MinWork { left: MIN_WORK - lasted }),
            (false, true) if lasted < MIN_REST => rest(Why::MinRest { left: MIN_REST - lasted }),
            _ => Verdict::Auto(wants, why),
        }
    }

    fn sun(&mut self, t: f64, r: &Rules, s: &Seen) -> Result<(bool, Why), (What, Gone)> {
        let battery = if r.battery { s.battery.map_err(|g| (What::Battery, g)) } else { Ok(0.0) };
        let (grid, battery) = match (s.grid, battery) {
            (Ok(g), Ok(b)) => (g, b),
            (g, b) => {
                (self.sun, self.buying) = Default::default();
                return Err(g.map_err(|g| (What::Grid, g)).err().or(b.err()).unwrap_or((What::Grid, Gone::Sensor)));
            }
        };
        let empties = battery > BUY_W;
        // The card's own use would be sold if it rested.
        let free = grid + s.card_w;
        let enough = self.sun.see(t, free >= r.need_w && !empties);
        // Exactly 0.0 for minutes is not a meter that also shows buying: a card started on
        // such a sensor would never stop.
        let short = self.buying.see(t, grid < -BUY_W || grid == 0.0 || empties);
        Ok(if self.on {
            if short >= SUN_STOP {
                (false, if empties { Why::BatteryEmpties } else { Why::SunLow { free, need: r.need_w } })
            } else if short > 0.0 {
                (true, Why::SunEnds { left: SUN_STOP - short })
            } else {
                (true, Why::SunOk { free })
            }
        } else if enough >= SUN_START {
            (true, Why::SunOk { free })
        } else if self.sun.0.is_some() {
            (false, Why::SunSoon { left: SUN_START - enough })
        } else if empties {
            (false, Why::BatteryEmpties)
        } else {
            (false, Why::SunLow { free, need: r.need_w })
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::schedule::{Clock, Week, decide};

    const RULES: Rules = Rules { cause: Cause::Solar, ready: true, room_max: None, need_w: 170.0, battery: false, price_max: 0.10, switch_max: 12.0 * 3600.0 };
    const SEEN: Seen = Seen { room: Ok(20.0), grid: Ok(0.0), battery: Ok(0.0), price: Ok(0.05), switch: Ok(1.0), card_w: 0.0 };

    /// A house with a card in it: what the card uses comes out of the surplus.
    struct House {
        h: Heater,
        r: Rules,
        s: Seen,
        t: f64,
        /// The surplus with the card at rest.
        sun: f64,
        starts: u32,
        on: bool,
        /// Every change: when, and to what.
        changes: Vec<(f64, bool)>,
    }

    impl House {
        fn new(r: Rules) -> House {
            House { h: Heater::default(), r, s: SEEN, t: 0.0, sun: 0.0, starts: 0, on: false, changes: Vec::new() }
        }

        fn look(&mut self) -> Verdict {
            self.s.card_w = if self.on { 120.0 } else { 0.0 };
            if self.s.grid.is_ok() && self.r.cause == Cause::Solar {
                self.s.grid = Ok(self.sun - self.s.card_w);
            }
            let v = self.h.look(self.t, &self.r, &self.s, Verdict::Always, false);
            self.starts += (v.works() && !self.on) as u32;
            if v.works() != self.on {
                self.changes.push((self.t, v.works()));
            }
            self.on = v.works();
            v
        }

        /// Looks every 10 s; the last verdict.
        fn run(&mut self, minutes: f64) -> Verdict {
            let end = self.t + minutes * 60.0;
            let mut v = self.look();
            while self.t < end {
                self.t += 10.0;
                v = self.look();
            }
            v
        }
    }

    #[test]
    fn sun_starts_late_and_stops_late() {
        let mut h = House::new(RULES);
        h.sun = 169.0;
        assert_eq!(h.run(60.0), Verdict::Auto(false, Why::SunLow { free: 169.0, need: 170.0 }));
        h.sun = 300.0;
        assert_eq!(h.run(4.0), Verdict::Auto(false, Why::SunSoon { left: 60.0 }));
        // started, and its own use does not count as missing sun
        assert_eq!(h.run(60.0), Verdict::Auto(true, Why::SunOk { free: 300.0 }));
        assert_eq!(h.s.grid, Ok(180.0));
        // sun for only a part of the card: buying 70 W
        h.sun = 50.0;
        assert_eq!(h.run(4.0), Verdict::Auto(true, Why::SunEnds { left: 360.0 }));
        assert!(matches!(h.run(6.5), Verdict::Auto(false, Why::SunLow { .. })));
        assert_eq!(h.starts, 1);
    }

    #[test]
    fn a_cloudy_day_does_not_flicker() {
        let mut h = House::new(RULES);
        // three minutes of sun, two of cloud, for eight hours
        for _ in 0..96 {
            h.sun = 400.0;
            h.run(3.0);
            h.sun = 0.0;
            h.run(2.0);
        }
        assert_eq!(h.starts, 0);
        // seven minutes of sun, fifteen of cloud
        for _ in 0..20 {
            h.sun = 400.0;
            h.run(7.0);
            h.sun = 0.0;
            h.run(15.0);
        }
        assert!((10..=20).contains(&h.starts), "{}", h.starts);
        // short clouds do not stop a working card
        h.sun = 400.0;
        h.run(30.0);
        let before = h.starts;
        for _ in 0..20 {
            h.sun = 0.0;
            assert!(h.run(9.0).works());
            h.sun = 400.0;
            assert!(h.run(2.0).works());
        }
        assert_eq!(h.starts, before);
    }

    #[test]
    fn never_shorter_than_the_least_work_and_rest() {
        // Any weather: a run is at least MIN_WORK and a rest at least MIN_REST long.
        let mut seed = 1u64;
        let mut h = House::new(RULES);
        for _ in 0..20_000 {
            seed = seed.wrapping_mul(6364136223846793005).wrapping_add(1442695040888963407);
            h.sun = (seed >> 40) as f64 % 600.0 - 150.0;
            h.run(((seed >> 20) % 13) as f64 / 2.0);
        }
        for w in h.changes.windows(2) {
            let ((from, on), (to, _)) = (w[0], w[1]);
            assert!(to - from >= if on { MIN_WORK } else { MIN_REST }, "{on} {}", to - from);
        }
        assert!(h.starts > 100);
    }

    #[test]
    fn a_missing_number_never_lets_the_card_work() {
        for g in [Gone::Waiting, Gone::Link, Gone::Sensor, Gone::Old, Gone::Still, Gone::Unit, Gone::Hour] {
            let mut h = House::new(RULES);
            h.sun = 500.0;
            assert!(h.run(6.0).works());
            // at once, although the least work is not done
            h.s.grid = Err(g);
            assert_eq!(h.run(0.0), Verdict::Auto(false, Why::Lost(What::Grid, g)));
            // back: the surplus has to last again
            h.s.grid = Ok(0.0);
            assert!(matches!(h.run(4.0), Verdict::Auto(false, Why::SunSoon { .. })));

            for (cause, what) in [(Cause::Price, What::Price), (Cause::Switch, What::Switch)] {
                let mut h = House::new(Rules { cause, ..RULES });
                assert!(h.look().works());
                (h.s.price, h.s.switch) = (Err(g), Err(g));
                assert_eq!(h.look(), Verdict::Auto(false, Why::Lost(what, g)));
            }
            // a lost room sensor stops every cause, the extra hour too
            for cause in [Cause::Always, Cause::Hours, Cause::Solar, Cause::Price, Cause::Switch] {
                let r = Rules { cause, room_max: Some(22.0), ..RULES };
                let s = Seen { room: Err(g), ..SEEN };
                for extra in [false, true] {
                    assert_eq!(Heater::default().look(0.0, &r, &s, Verdict::Always, extra), Verdict::Auto(false, Why::Lost(What::Room, g)));
                }
            }
        }
    }

    #[test]
    fn a_sensor_stuck_at_zero_does_not_keep_the_card_on() {
        // It shows only what is sold: with the card on, 0 for ever.
        let mut h = House::new(RULES);
        h.sun = 500.0;
        assert!(h.run(20.0).works());
        h.sun = 120.0; // the meter shows exactly 0
        assert!(!h.run(11.0).works());
    }

    #[test]
    fn the_home_battery_is_not_emptied() {
        let mut h = House::new(Rules { battery: true, ..RULES });
        h.sun = 500.0;
        assert!(h.run(20.0).works());
        // evening: the battery covers the house, so the grid shows nothing wrong
        h.sun = 125.0;
        h.s.battery = Ok(400.0);
        assert!(matches!(h.run(5.0), Verdict::Auto(true, Why::SunEnds { .. })));
        assert_eq!(h.run(6.0), Verdict::Auto(false, Why::BatteryEmpties));
        h.sun = 500.0;
        assert_eq!(h.run(60.0), Verdict::Auto(false, Why::BatteryEmpties));
        // and its sensor is needed
        h.s.battery = Err(Gone::Old);
        assert_eq!(h.look(), Verdict::Auto(false, Why::Lost(What::Battery, Gone::Old)));
    }

    #[test]
    fn price_at_the_limit_and_below_zero() {
        let mut h = House::new(Rules { cause: Cause::Price, ..RULES });
        h.s.price = Ok(0.10);
        assert_eq!(h.look(), Verdict::Auto(true, Why::PriceOk { now: 0.10 }));
        h.s.price = Ok(0.11);
        assert_eq!(h.run(5.0), Verdict::Auto(true, Why::MinWork { left: 600.0 }));
        assert_eq!(h.run(10.0), Verdict::Auto(false, Why::PriceHigh { now: 0.11 }));
        h.s.price = Ok(-0.02);
        assert_eq!(h.run(4.0), Verdict::Auto(false, Why::MinRest { left: 360.0 }));
        assert_eq!(h.run(6.0), Verdict::Auto(true, Why::PriceOk { now: -0.02 }));
        // a limit below zero
        let mut h = House::new(Rules { cause: Cause::Price, price_max: -0.01, ..RULES });
        h.s.price = Ok(0.0);
        assert!(!h.look().works());
        h.s.price = Ok(-0.01);
        assert!(h.look().works() || h.run(10.0).works());
    }

    #[test]
    fn the_room_is_a_thermostat() {
        let mut h = House::new(Rules { cause: Cause::Always, room_max: Some(22.0), ..RULES });
        let mut at = |c: f64| {
            h.s.room = Ok(c);
            h.t += 10.0;
            h.look()
        };
        assert_eq!(at(21.9), Verdict::Always);
        assert_eq!(at(22.0), Verdict::Auto(false, Why::RoomWarm { now: 22.0, back: 21.5 }));
        assert!(!at(21.6).works());
        assert_eq!(at(21.5), Verdict::Always);
        assert_eq!(at(21.9), Verdict::Always);
    }

    #[test]
    fn the_extra_hour() {
        // over the sun, not over the room
        let r = Rules { room_max: Some(22.0), ..RULES };
        let mut h = Heater::default();
        assert_eq!(h.look(0.0, &r, &SEEN, Verdict::Always, true), Verdict::Extra);
        let warm = Seen { room: Ok(23.0), ..SEEN };
        assert!(!h.look(10.0, &r, &warm, Verdict::Always, true).works());
        // "Rest again" rests at once, whatever the least work is
        let r = RULES;
        let mut h = Heater::default();
        assert!(h.look(0.0, &r, &SEEN, Verdict::Always, true).works());
        assert!(!h.look(60.0, &r, &SEEN, Verdict::Always, false).works());
        // but when the sun has been enough meanwhile, the card just goes on
        let sunny = Seen { grid: Ok(400.0), ..SEEN };
        let mut h = Heater::default();
        for i in 0..60 {
            h.look(i as f64 * 10.0, &r, &sunny, Verdict::Always, true);
        }
        assert!(h.look(600.0, &r, &sunny, Verdict::Always, false).works());
        // hours: as before
        let r = Rules { cause: Cause::Hours, ..RULES };
        let night = decide(Some(&Week::nights()), Clock { day: 0, hour: 23 }, true);
        assert_eq!(Heater::default().look(0.0, &r, &SEEN, night, true), night);
    }

    #[test]
    fn the_hours_and_the_switch_wait_for_nothing() {
        let w = Week::nights();
        let r = Rules { cause: Cause::Hours, ..RULES };
        let mut h = Heater::default();
        for (hour, works) in [(6, true), (7, false), (22, true), (21, false), (22, true)] {
            let base = decide(Some(&w), Clock { day: 2, hour }, false);
            assert_eq!(h.look(hour as f64, &r, &SEEN, base, false), base);
            assert_eq!(base.works(), works);
        }
        let r = Rules { cause: Cause::Switch, ..RULES };
        let mut h = Heater::default();
        for (t, v) in [(0.0, 1.0), (1.0, 0.0), (2.0, 1.0), (3.0, 0.0)] {
            assert_eq!(h.look(t, &r, &Seen { switch: Ok(v), ..SEEN }, Verdict::Always, false).works(), v > 0.0);
        }
    }

    #[test]
    fn a_stuck_switch_does_not_keep_the_card_on() {
        let long = Verdict::Auto(false, Why::SwitchLong { max: 12.0 * 3600.0 });
        let mut h = House::new(Rules { cause: Cause::Switch, ..RULES });
        assert!(h.run(11.9 * 60.0).works());
        assert_eq!(h.run(6.5), long);
        // for ever, also when it is lost and comes back still on
        assert_eq!(h.run(48.0 * 60.0), long);
        h.s.switch = Err(Gone::Link);
        assert!(!h.run(60.0).works());
        h.s.switch = Ok(1.0);
        assert_eq!(h.run(1.0), long);
        // the user's extra hour is still the user's
        assert_eq!(h.h.look(h.t + 1.0, &h.r, &h.s, Verdict::Always, true), Verdict::Extra);
        assert_eq!(h.h.look(h.t + 2.0, &h.r, &h.s, Verdict::Always, false), long);
        // once off, it counts from the beginning
        h.s.switch = Ok(0.0);
        h.run(1.0);
        h.s.switch = Ok(1.0);
        assert!(h.run(11.9 * 60.0).works());
        assert_eq!(h.run(6.5), long);
        // Start was pressed again
        h.h.fresh();
        assert!(h.run(11.9 * 60.0).works());
        // only work counts: a pause for a lost reading does not, but sets nothing back
        let mut h = House::new(Rules { cause: Cause::Switch, ..RULES });
        h.run(6.0 * 60.0);
        h.s.switch = Err(Gone::Link);
        h.run(10.0 * 60.0);
        h.s.switch = Ok(1.0);
        assert!(h.run(5.9 * 60.0).works());
        assert_eq!(h.run(6.5), long);
        // the other choices have no such limit
        let mut h = House::new(Rules { cause: Cause::Always, ..RULES });
        assert!(h.run(30.0 * 60.0).works());
    }

    #[test]
    fn after_sleep_and_after_another_choice_waiting_begins_anew() {
        let sunny = Seen { grid: Ok(400.0), ..SEEN };
        let mut h = Heater::default();
        h.look(0.0, &RULES, &sunny, Verdict::Always, false);
        // asleep for eight hours: the sun was not seen meanwhile
        assert_eq!(h.look(28_800.0, &RULES, &sunny, Verdict::Always, false), Verdict::Auto(false, Why::SunSoon { left: SUN_START }));

        let mut h = House::new(Rules { cause: Cause::Always, ..RULES });
        assert!(h.run(1.0).works());
        h.r.cause = Cause::Solar;
        h.sun = 0.0;
        // not fifteen more minutes: the user just chose otherwise
        assert!(!h.look().works());
        assert_eq!(Heater::default().look(0.0, &Rules { ready: false, ..RULES }, &sunny, Verdict::Always, false), Verdict::Auto(false, Why::NotReady));
    }
}
