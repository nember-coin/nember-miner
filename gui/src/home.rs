// Copyright (c) 2026 Nember developers
// Distributed under the MIT software license, see the accompanying
// file LICENSE or http://www.opensource.org/licenses/mit-license.php.

//! Between the window and the user's home: the connection and the readings in Settings, the
//! choices that need them on the When page, and the numbers for `heater`.

use crate::guide::{self, Topic};
use crate::heater::{Reading, Rules, SPARE_W, Seen, What};
use crate::conf::WebConf;
use crate::homeassistant::{self as ha, Key};
use crate::history::{QUARTERS, Time};
use crate::pages::{Act, Page};
use crate::prices;
use crate::readings::{Link, Setup};
use crate::web::{self, Web};
use crate::*;

/// What is being typed in Settings.
#[derive(Default)]
pub struct Edit {
    url: String,
    key: String,
    /// The saved key for the saved address.
    saved: Option<Key>,
    /// What was wrong with the last "Connect", a key of the language files.
    wrong: Option<&'static str>,
    search: String,
    /// Addresses of their own being typed, by `Slot::ALL`, and which one was wrong.
    web: [String; 5],
    web_wrong: Option<Slot>,
    /// Is the form for Home Assistant open? Most homes do not have one.
    form: bool,
    /// Is the part of the settings for other devices open? Until the user says: when one is in use.
    extras: Option<bool>,
    /// Is the choice of the room thermometer open on the When page?
    room: bool,
    /// The reading to bring into view.
    pub at: Option<Slot>,
}

const EVCC: &str = "evcc";
const ADDRESS: &str = "address";

/// evcc knows these.
fn from_evcc(slot: Slot) -> bool {
    matches!(slot, Slot::Grid | Slot::Battery | Slot::Price)
}

impl Edit {
    pub fn load(dir: &Path, url: &str) -> Edit {
        #[allow(unused_mut)]
        let mut e = Edit { url: url.into(), saved: ha::load_key(dir, url), ..Edit::default() };
        // The test build can have the two fields filled in: NEMBER_GUI_TEST_HOME="address key".
        #[cfg(feature = "test-hooks")]
        if let Some((u, k)) = std::env::var("NEMBER_GUI_TEST_HOME").ok().as_deref().and_then(|v| v.split_once(' ')) {
            (e.url, e.key) = (u.into(), k.into());
        }
        e
    }
}

fn minutes(seconds: f64) -> String {
    ((seconds / 60.0).ceil().max(1.0) as u64).to_string()
}

/// Whole hours from 1 to 24, whatever stands in the settings file.
fn switch_hours(v: f64) -> f64 {
    if v.is_finite() { v.round().clamp(1.0, 24.0) } else { heater::SWITCH_HOURS }
}

/// "0.09 €/kWh"
fn with_unit(v: f64, unit: &str) -> String {
    format!("{} {unit}", trim_number(if v == 0.0 { 0.0 } else { v }))
}

fn degrees(v: f64) -> String {
    trim_number((v * 10.0).round() / 10.0)
}

/// "1 240 W"
fn watts(v: f64) -> String {
    let n = v.round() as i64;
    format!("{}{} W", if n < 0 { "−" } else { "" }, blocks::group(n.unsigned_abs()))
}

impl App {
    fn key_dir(&self) -> &Path {
        self.mem_dir.as_deref().unwrap_or(&self.conf_dir)
    }

    pub fn home_setup(&self) -> Setup {
        let h = &self.gconf.home;
        let door = self.home_edit.saved.clone().map(|k| (h.url.clone(), k));
        let shown = matches!(self.page, Page::When | Page::Settings);
        if !shown && !self.uses_home() {
            return Setup { door, ..Setup::default() };
        }
        let webs = Slot::ALL.map(|slot| {
            let w = h.web.get(slot.name()).filter(|w| !w.url.is_empty())?;
            let evcc = w.kind == EVCC && from_evcc(slot);
            let url = if evcc { format!("{}/api/state", w.url) } else { w.url.clone() };
            (evcc || w.kind == ADDRESS).then(|| Web { evcc, url, path: w.path.clone(), unit: w.unit.clone() })
        });
        let ids = if door.is_some() { Slot::ALL.map(|s| if h.web.contains_key(s.name()) { String::new() } else { self.sensor_id(s).clone() }) } else { Default::default() };
        // The unit at an address of its own is only a word for the window.
        let own = h.web.get(Slot::Price.name()).is_some_and(|w| w.kind != EVCC);
        Setup { door, ids, webs, price_unit: if own { String::new() } else { h.price_unit.clone() } }
    }

    fn sensor_id(&self, slot: Slot) -> &String {
        let h = &self.gconf.home;
        match slot {
            Slot::Room => &h.room,
            Slot::Grid => &h.grid,
            Slot::Battery => &h.battery,
            Slot::Price => &h.price,
            Slot::Switch => &h.switch,
        }
    }

    /// Has the user begun to choose this reading?
    pub fn wanted(&self, slot: Slot) -> bool {
        self.gconf.home.web.contains_key(slot.name()) || !self.sensor_id(slot).is_empty()
    }

    /// Is everything there to read it, and its sign known?
    fn can_read(&self, slot: Slot) -> bool {
        let h = &self.gconf.home;
        let source = match h.web.get(slot.name()) {
            Some(w) => !w.url.is_empty() && (w.kind == EVCC && from_evcc(slot) || w.kind == ADDRESS && !w.path.is_empty()),
            None => !self.sensor_id(slot).is_empty() && self.home_edit.saved.is_some(),
        };
        let sign = match slot {
            Slot::Grid => h.grid_sign != 0,
            Slot::Battery => h.battery_sign != 0,
            _ => true,
        };
        source && sign
    }

    /// What the present choice reads: all chosen?
    fn cause_chosen(&self, cause: Cause) -> bool {
        match cause {
            Cause::Always | Cause::Hours => true,
            Cause::Solar => self.can_read(Slot::Grid) && (!self.wanted(Slot::Battery) || self.can_read(Slot::Battery)),
            Cause::Price => self.can_read(Slot::Price),
            Cause::Switch => self.can_read(Slot::Switch),
        }
    }

    pub fn uses_home(&self) -> bool {
        self.cause().from_home() || self.gconf.home.room_limit
    }

    /// Has the user chosen everything the present choice needs?
    pub fn home_ready(&self) -> bool {
        let h = &self.gconf.home;
        self.home_chosen() && (h.safety_read || !self.uses_home())
    }

    fn home_chosen(&self) -> bool {
        let h = &self.gconf.home;
        self.cause_chosen(self.cause())
            && match self.cause() {
                Cause::Solar => h.card_w > 0.0,
                Cause::Price => h.price_max.is_some(),
                _ => true,
            }
    }

    /// What keeps `home_ready` from being true, a key of the language files.
    pub fn missing(&self) -> &'static str {
        if self.home_chosen() {
            return "safety_first";
        }
        match (self.missing_slot(), self.cause()) {
            (Some(Slot::Grid), _) => "need_grid",
            (Some(Slot::Battery), _) => "need_battery",
            (Some(Slot::Price), _) => "price_need_source",
            (Some(_), _) => "need_switch",
            (None, Cause::Solar) => "need_card",
            // the limit starts at the first price that is read
            (None, _) => "price_need_limit",
        }
    }

    /// The reading of the present choice that is not set up yet.
    pub fn missing_slot(&self) -> Option<Slot> {
        match self.cause() {
            Cause::Always | Cause::Hours => None,
            Cause::Solar if !self.can_read(Slot::Grid) => Some(Slot::Grid),
            Cause::Solar => (self.wanted(Slot::Battery) && !self.can_read(Slot::Battery)).then_some(Slot::Battery),
            Cause::Price => (!self.can_read(Slot::Price)).then_some(Slot::Price),
            Cause::Switch => (!self.can_read(Slot::Switch)).then_some(Slot::Switch),
        }
    }

    pub fn rules(&self) -> Rules {
        let h = &self.gconf.home;
        Rules {
            cause: self.cause(),
            ready: self.home_ready(),
            room_max: h.room_limit.then_some(h.room_max),
            need_w: h.card_w + SPARE_W,
            battery: self.wanted(Slot::Battery),
            price_max: h.price_max.unwrap_or(f64::NEG_INFINITY),
            switch_max: switch_hours(h.switch_hours) * 3600.0,
        }
    }

    fn reading(&self, slot: Slot) -> Reading {
        let web = self.gconf.home.web.get(slot.name());
        if web.is_none() && self.home_edit.saved.is_none() {
            return Err(Gone::Link);
        }
        let r = self.home.reading(slot);
        match web {
            Some(w) if slot == Slot::Price => r.map(|v| w.price(v)),
            _ => r,
        }
    }

    /// The quarters of a day in which the price allows work; None: no prices are known for it.
    /// (On the two days a year when the clock is turned, the hours after that are off by one.)
    pub fn price_day(&self, date: i64, t: Time) -> Option<[bool; QUARTERS]> {
        let (w, max) = (self.gconf.home.web.get(Slot::Price.name())?, self.gconf.home.price_max?);
        let rows = self.home.prices()?;
        let midnight = prices::epoch().div_euclid(60) * 60 + ((date - t.date) * 1440 - t.minute as i64) * 60;
        let day: [_; QUARTERS] = std::array::from_fn(|q| prices::price_at(&rows, midnight + q as i64 * 900 + 450).map(|v| w.price(v)));
        day.iter().any(Option::is_some).then(|| day.map(|p| p.is_some_and(|p| p <= max)))
    }

    /// "Next price at 21:00: 0.15 €/kWh", so that the page can be compared with the user's own bill.
    fn next_price(&self, tr: &Tr) -> Option<String> {
        let w = self.gconf.home.web.get(Slot::Price.name())?;
        let rows = self.home.prices()?;
        let row = prices::next(&rows, prices::epoch())?;
        let time = history::minute_text((row.from + prices::zone()).div_euclid(60));
        Some(tr.f("price_next", &[("time", &time), ("next", with_unit(w.price(row.price), &self.gconf.home.price_unit).trim_end())]))
    }

    /// "68 EUR/MWh" for the widget, when the price decides; without a unit its name is in front.
    pub fn price_line(&self, tr: &Tr) -> Option<String> {
        if Cause::from_saved(&self.gconf.mine_when) != Cause::Price {
            return None;
        }
        let (now, unit) = (self.reading(Slot::Price).ok()?, &self.gconf.home.price_unit);
        let text = with_unit(now, unit);
        Some(if unit.is_empty() { format!("{}: {}", tr.t("price_now"), text.trim_end()) } else { text })
    }

    pub fn seen(&self) -> Seen {
        let h = &self.gconf.home;
        let stats = self.miner.as_ref().and_then(|m| m.stats.lock().unwrap().clone());
        let card_w = stats.map_or(0.0, |s| {
            let measured: f64 = s.devices.iter().map(|d| d.power_w).sum();
            // a card that does not tell: the user's number while it works
            if measured > 1.0 { measured } else if s.hashrate > 0.0 { h.card_w } else { 0.0 }
        });
        Seen {
            room: self.reading(Slot::Room),
            grid: self.reading(Slot::Grid).map(|v| v * h.grid_sign as f64),
            battery: self.reading(Slot::Battery).map(|v| v * h.battery_sign as f64),
            price: self.reading(Slot::Price),
            switch: self.reading(Slot::Switch),
            card_w,
        }
    }

    fn gone_text(&self, tr: &Tr, g: Gone) -> String {
        tr.t(match g {
            Gone::Waiting => "gone_waiting",
            Gone::Link => "gone_link",
            Gone::Sensor => "gone_sensor",
            Gone::Old => "gone_old",
            Gone::Still => "gone_still",
            Gone::Unit => "gone_unit",
            Gone::Hour => "gone_hour",
        })
    }

    /// Why the card works or rests, in one sentence.
    pub fn why_text(&self, tr: &Tr, why: Why) -> String {
        let h = &self.gconf.home;
        let price = |now: f64| [with_unit(now, &h.price_unit), with_unit(h.price_max.unwrap_or(0.0), &h.price_unit)];
        match why {
            Why::NotReady => tr.t(self.missing()),
            Why::RoomWarm { now, back } => tr.f("why_room", &[("now", &degrees(now)), ("back", &degrees(back))]),
            Why::Lost(what, g) => {
                let sensor = tr.t(match what {
                    What::Room => "ha_room",
                    What::Grid => "ha_grid",
                    What::Battery => "ha_battery",
                    What::Price => "price_sensor",
                    What::Switch => "when_switch",
                });
                tr.f("why_lost", &[("sensor", &sensor), ("why", &self.gone_text(tr, g))])
            }
            Why::SunLow { free, need } if free < 1.0 => tr.f("sun_none", &[("need", &watts(need))]),
            Why::SunLow { free, need } => tr.f("sun_low", &[("free", &watts(free)), ("need", &watts(need))]),
            Why::SunSoon { left } => tr.f("sun_soon", &[("minutes", &minutes(left))]),
            Why::BatteryEmpties => tr.t("sun_battery"),
            Why::SunOk { free } => tr.f("sun_ok", &[("free", &watts(free))]),
            Why::SunEnds { left } => tr.f("sun_ends", &[("minutes", &minutes(left))]),
            Why::PriceHigh { now } => {
                let [now, max] = price(now);
                tr.f("price_high", &[("now", &now), ("max", &max)])
            }
            Why::PriceOk { now } => {
                let [now, max] = price(now);
                tr.f("price_ok", &[("now", &now), ("max", &max)])
            }
            Why::MinWork { left } => tr.f("min_work", &[("minutes", &minutes(left))]),
            Why::MinRest { left } => tr.f("min_rest", &[("minutes", &minutes(left))]),
            Why::SwitchOff => tr.t("switch_off"),
            Why::SwitchOn => tr.t("switch_on"),
            Why::SwitchLong { max } => tr.f("switch_long", &[("hours", &trim_number(max / 3600.0))]),
        }
    }

    // -------------------------------------------------------------------- the When page
    pub fn when_home(&mut self, ui: &mut egui::Ui, tr: &Tr, act: &mut Act, cause: Cause) {
        look::panel(ui, |ui| {
            let (title, text) = match cause {
                Cause::Solar => ("solar_title", "solar_text"),
                Cause::Price => ("price_title", "price_text"),
                _ => ("switch_title", "switch_text"),
            };
            if cause == Cause::Price && self.home_edit.at.take() == Some(Slot::Price) {
                // the form is below the ring in a narrow window
                ui.scroll_to_cursor(Some(egui::Align::Min));
            }
            let topic = match cause {
                Cause::Solar => Topic::Solar,
                Cause::Price => Topic::Price,
                _ => Topic::Readings,
            };
            guide::caption(ui, tr, act, topic, 0, &tr.t(title));
            ui.label(RichText::new(tr.t(text)).color(c::dim()));
            ui.add_space(6.0);
            if cause == Cause::Price && self.price_here() {
                if self.can_read(Slot::Price) {
                    self.home_rows(ui, tr, act, cause);
                    ui.add_space(14.0);
                    look::caption(ui, &tr.t("price_from"));
                }
                self.price_setup(ui, tr, act);
            } else if cause == Cause::Solar {
                self.solar_setup(ui, tr, act);
            } else {
                self.home_rows(ui, tr, act, cause);
            }
        });
    }

    /// What spare solar power needs, and the choice of the meter, right where solar was chosen.
    fn solar_setup(&mut self, ui: &mut egui::Ui, tr: &Tr, act: &mut Act) {
        self.ask_sensors();
        if self.can_read(Slot::Grid) {
            self.home_rows(ui, tr, act, Cause::Solar);
            ui.add_space(14.0);
            look::caption(ui, &tr.t("source_from"));
        } else {
            for step in ["solar_step_need", "solar_step_pick", "solar_step_sign"] {
                ui.label(tr.t(step));
            }
        }
        self.link_home(ui, tr, act, Slot::Grid);
        ui.add_space(6.0);
        self.sensor(ui, tr, act, Slot::Grid, "ha_grid", "");
        if self.can_read(Slot::Grid) {
            look::divider(ui);
            self.sensor(ui, tr, act, Slot::Battery, "ha_battery", "ha_battery_under");
        }
    }

    /// The way to connect Home Assistant, for those who have not done it yet.
    fn link_home(&mut self, ui: &mut egui::Ui, tr: &Tr, act: &mut Act, slot: Slot) {
        if !self.wanted(slot) && self.home_edit.saved.is_none() && ui.link(RichText::new(format!("{} ›", tr.t("ha_first"))).size(13.5).color(c::link())).clicked() {
            act.go = Some(Page::Settings);
            (self.home_edit.extras, self.home_edit.form) = (Some(true), true);
        }
    }

    /// Asks for the names and values to choose from, once per visit to an open door.
    fn ask_sensors(&mut self) {
        let link = self.home.link();
        if (link == Link::Ok || link == Link::Waiting) && self.home.list().is_none() && !self.home.listing() && self.home_edit.saved.is_some() {
            self.home.ask_list();
        }
    }

    /// Is the price set up on the When page? One from Home Assistant or evcc is chosen in the settings.
    fn price_here(&self) -> bool {
        self.gconf.home.web.get(Slot::Price.name()).map_or(self.gconf.home.price.is_empty(), |w| w.kind == ADDRESS)
    }

    /// The address of the price, right where the price was chosen.
    fn price_setup(&mut self, ui: &mut egui::Ui, tr: &Tr, act: &mut Act) {
        if self.web_part(ui, tr, act, Slot::Price) {
            match self.reading(Slot::Price) {
                Ok(_) => {
                    if let Some(next) = self.next_price(tr) {
                        look::note(ui, &next, c::ink());
                    }
                }
                Err(Gone::Link) => {}
                Err(g) => look::note(ui, &self.gone_text(tr, g), c::amber()),
            }
        }
        if !self.wanted(Slot::Price) {
            ui.add_space(8.0);
            if ui.link(RichText::new(format!("{} ›", tr.t("price_from_home"))).size(13.5).color(c::link())).clicked() {
                (act.go, act.at) = (Some(Page::Settings), Some(Slot::Price));
            }
        }
    }

    /// What the choice reads now, and the limit the user set. Also on the first page.
    pub fn home_rows(&mut self, ui: &mut egui::Ui, tr: &Tr, act: &mut Act, cause: Cause) {
        if let Some(slot) = self.missing_slot() {
            ui.label(tr.t(self.missing()));
            ui.add_space(4.0);
            if look::small(ui, &tr.t("set_up"), true) {
                let here = matches!(slot, Slot::Grid | Slot::Battery) || slot == Slot::Price && self.price_here();
                (act.go, act.at) = (Some(if here { Page::When } else { Page::Settings }), Some(slot));
            }
            return;
        }
        let seen = self.seen();
        let show = |r: Reading, text: &dyn Fn(f64) -> String| r.map_or_else(|g| self.gone_text(tr, g), text);
        let (grid, price, switch) = (show(seen.grid, &|g| watts((g + seen.card_w).max(0.0))), show(seen.price, &|p| with_unit(p, &self.gconf.home.price_unit)), show(seen.switch, &|v| tr.t(if v > 0.0 { "switch_on" } else { "switch_off" })));
        if cause == Cause::Price {
            self.first_price(act);
        }
        let h = &mut self.gconf.home;
        match cause {
            Cause::Solar => {
                look::fact(ui, &tr.t("solar_free"), &grid, c::ink());
                look::divider(ui);
                if h.card_measured {
                    look::fact(ui, &tr.t("solar_need"), &watts(h.card_w + SPARE_W), c::ink());
                } else {
                    // the card has not worked yet, or does not tell its power
                    act.gui |= look::row(ui, &tr.t("solar_card"), &tr.t("solar_card_under"), |ui| {
                        let r = ui.add(egui::DragValue::new(&mut h.card_w).range(0.0..=5000.0).speed(1.0).max_decimals(0).suffix(" W").update_while_editing(false));
                        r.drag_stopped() || r.lost_focus()
                    });
                }
            }
            Cause::Price => {
                look::fact(ui, &tr.t("price_now"), &price, c::ink());
                look::divider(ui);
                let mut max = h.price_max.unwrap_or(0.0);
                let speed = (max.abs() / 200.0).max(0.001);
                let unit = format!(" {}", h.price_unit);
                act.gui |= look::row(ui, &tr.t("price_limit"), "", |ui| {
                    let r = ui.add(egui::DragValue::new(&mut max).range(-100_000.0..=100_000.0).speed(speed).max_decimals(3).suffix(unit).update_while_editing(false));
                    if r.changed() {
                        h.price_max = Some(max);
                    }
                    r.drag_stopped() || r.lost_focus()
                });
                let id = ui.scope_id().with("price span");
                let span = ui.data(|d| d.get_temp(id)).unwrap_or_else(|| price_span(&h.price_unit, seen.price.ok(), max));
                let (changed, done) = look::slider(ui, &mut max, span, &tr.t("price_limit"), &|p| with_unit(p, &h.price_unit));
                if changed {
                    h.price_max = Some(max);
                }
                act.gui |= done;
                // the scale stands still while the handle is held
                if ui.input(|i| i.pointer.any_down()) {
                    ui.data_mut(|d| d.insert_temp(id, span));
                } else {
                    ui.data_mut(|d| d.remove::<look::Span>(id));
                }
            }
            _ => {
                look::fact(ui, &tr.t("when_switch"), &switch, c::ink());
                look::divider(ui);
                h.switch_hours = switch_hours(h.switch_hours);
                look::row(ui, &tr.t("switch_longest"), &tr.t("switch_longest_under"), |ui| ui.label(RichText::new(tr.f("time_h", &[("h", &format!("{:.0}", h.switch_hours))])).font(look::head(18.0))));
                act.gui |= look::slider(ui, &mut h.switch_hours, look::Span { min: 1.0, max: 24.0, step: 1.0 }, &tr.t("switch_longest"), &|v| tr.f("time_h", &[("h", &format!("{v:.0}"))])).1;
            }
        }
    }

    /// Shown until it is confirmed. What needs a reading does not work before that; set hours
    /// do, as they were in use before this notice.
    pub fn safety_panel(&mut self, ui: &mut egui::Ui, tr: &Tr, act: &mut Act) {
        look::card_frame(c::panel(), c::amber()).show(ui, |ui| {
            ui.set_width(ui.available_width());
            look::caption(ui, &tr.t("safety_title"));
            ui.label(tr.t("safety_text"));
            ui.add_space(8.0);
            if look::button(ui, None, &tr.t("safety_ok"), true, true, false).clicked() {
                self.gconf.home.safety_read = true;
                act.gui = true;
            }
        });
    }

    /// The one limit that holds whatever was chosen above. The thermometer is chosen on the When page.
    pub fn room_panel(&mut self, ui: &mut egui::Ui, tr: &Tr, act: &mut Act, when: bool) {
        let can = self.can_read(Slot::Room);
        if when && self.home_edit.at == Some(Slot::Room) {
            self.home_edit.room = true;
        }
        look::panel(ui, |ui| {
            let under = if !can {
                tr.t("room_need")
            } else {
                self.reading(Slot::Room).map_or_else(|g| self.gone_text(tr, g), |t| tr.f("room_now", &[("temp", &degrees(t))]))
            };
            let text = tr.t("room_rest");
            let edit = &mut self.home_edit;
            let h = &mut self.gconf.home;
            look::row(ui, &text, &under, |ui| {
                if can || h.room_limit {
                    act.gui |= look::switch(ui, &mut h.room_limit, &text).changed();
                }
                if h.room_limit {
                    ui.label(RichText::new(format!("{} °C", degrees(h.room_max))).font(look::head(18.0)));
                }
                if !(when && edit.room) && !(can && !when) && ui.link(RichText::new(tr.t(if can { "change" } else { "set_up" })).color(c::link())).clicked() {
                    edit.room = true;
                    if !when {
                        (act.go, act.at) = (Some(Page::When), Some(Slot::Room));
                    }
                }
            });
            if h.room_limit {
                act.gui |= look::slider(ui, &mut h.room_max, look::Span { min: 5.0, max: 35.0, step: 0.5 }, &text, &|v| format!("{} °C", degrees(v))).1;
            }
            if when && self.home_edit.room {
                self.ask_sensors();
                ui.add_space(8.0);
                guide::ask(ui, tr, act, Topic::Room, 0, true);
                ui.label(tr.t("room_which"));
                self.link_home(ui, tr, act, Slot::Room);
                ui.add_space(6.0);
                self.sensor(ui, tr, act, Slot::Room, "ha_room", "");
            }
        });
    }

    // -------------------------------------------------------------------- Settings
    pub fn settings_home(&mut self, ui: &mut egui::Ui, tr: &Tr, act: &mut Act) {
        // someone who came to set up a reading sees it
        if self.home_edit.at.is_some() {
            self.home_edit.extras = Some(true);
        }
        let used = !self.gconf.home.url.is_empty() || Slot::ALL.iter().any(|s| self.wanted(*s) && !(*s == Slot::Price && self.price_here()));
        let open = self.home_edit.extras.unwrap_or(used);
        look::panel(ui, |ui| {
            look::caption(ui, &tr.t("extras"));
            look::note(ui, &tr.t("extras_under"), c::dim());
            ui.add_space(4.0);
            if look::small(ui, &tr.t(if open { "extras_hide" } else { "extras_show" }), false) {
                self.home_edit.extras = Some(!open);
            }
        });
        if !open {
            return;
        }
        ui.add_space(crate::pages::GAP);
        self.ask_sensors();
        let link = self.home.link();
        look::panel(ui, |ui| {
            guide::caption(ui, tr, act, Topic::Readings, 0, "Home Assistant");
            look::note(ui, &tr.t("ha_under"), c::dim());
            ui.add_space(4.0);
            let saved = self.home_edit.saved.is_some();
            if !saved && !self.home_edit.form && self.gconf.home.url.is_empty() {
                self.home_edit.form = look::small(ui, &tr.t("set_up"), false);
                return;
            }
            let mut connect = false;
            if saved {
                // on its own line: names like http://homeassistant.local:8123 are long
                ui.label(RichText::new(tr.t("ha_url")).color(c::dim()));
                ui.label(RichText::new(&self.gconf.home.url).color(c::ink()));
            } else {
                let label = ui.label(RichText::new(tr.t("ha_url")).color(c::dim())).id;
                ui.add(look::field(&mut self.home_edit.url).hint_text("homeassistant.local:8123").char_limit(300)).labelled_by(label);
                let label = ui.label(RichText::new(tr.t("ha_key")).color(c::dim())).id;
                let r = ui.add(look::field(&mut self.home_edit.key).password(true).char_limit(2100)).labelled_by(label);
                connect |= r.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter));
                look::note(ui, &tr.t("ha_key_how"), c::dim());
            }
            let url = if saved { &self.gconf.home.url } else { &self.home_edit.url };
            if !url.trim().to_ascii_lowercase().starts_with("https://") {
                look::note(ui, &tr.t("ha_http"), c::dim());
            }
            let (text, color) = match (self.home_edit.wrong, link) {
                (Some(k), _) => (k, c::alarm()),
                (None, Link::Off) => ("", c::dim()),
                (None, Link::Waiting) => ("ha_waiting", c::amber()),
                (None, Link::Ok) => ("ha_ok", c::good()),
                (None, Link::WrongKey) => ("ha_wrong_key", c::alarm()),
                (None, Link::Refused) => ("ha_refused", c::alarm()),
                (None, Link::NotHome) => ("ha_not_home", c::alarm()),
                (None, Link::Certificate) => ("ha_certificate", c::alarm()),
                (None, Link::NoAnswer) => ("ha_no_answer", c::alarm()),
                (None, Link::Other) => ("ha_other", c::alarm()),
            };
            if !text.is_empty() {
                look::note(ui, &tr.t(text), color);
            }
            ui.horizontal_wrapped(|ui| {
                if !saved {
                    connect |= look::small(ui, &tr.t("ha_connect"), true);
                    return;
                }
                if !matches!(link, Link::Ok | Link::Waiting) && look::small(ui, &tr.t("ha_try"), false) {
                    self.home.ask_list();
                }
                if look::small(ui, &tr.t("ha_forget"), false) {
                    match ha::forget_key(self.key_dir()) {
                        Ok(()) => {
                            self.home_edit = Edit { url: self.gconf.home.url.clone(), ..Edit::default() };
                            act.gui = true;
                        }
                        Err(_) => self.home_edit.wrong = Some("ha_forget_failed"),
                    }
                }
            });
            if connect {
                self.connect(act);
            }
            if saved {
                look::note(ui, &tr.t("ha_key_saved"), c::dim());
            }
        });
        ui.add_space(crate::pages::GAP);
        look::panel(ui, |ui| {
            look::caption(ui, &tr.t("readings"));
            look::note(ui, &tr.t("readings_under"), c::dim());
            look::note(ui, &tr.t("privacy_home"), c::dim());
            look::note(ui, &tr.t("names_note"), c::dim());
            {
                ui.add_space(6.0);
                for (slot, key, under) in [
                    (Slot::Room, "ha_room", ""),
                    (Slot::Grid, "ha_grid", "ha_grid_under"),
                    (Slot::Battery, "ha_battery", "ha_battery_under"),
                    (Slot::Price, "price_sensor", ""),
                    (Slot::Switch, "when_switch", "ha_switch_under"),
                ] {
                    look::divider(ui);
                    self.sensor(ui, tr, act, slot, key, under);
                }
            }
        });
    }

    fn connect(&mut self, act: &mut Act) {
        let Some(url) = ha::check_url(&self.home_edit.url) else {
            self.home_edit.wrong = Some("ha_url_bad");
            return;
        };
        let Some(key) = Key::check(&self.home_edit.key) else {
            self.home_edit.wrong = Some("ha_key_bad");
            return;
        };
        if ha::save_key(self.key_dir(), &url, &key).is_err() {
            self.home_edit.wrong = Some("ha_key_failed");
            return;
        }
        self.home_edit = Edit { url: url.clone(), saved: Some(key), ..Edit::default() };
        self.gconf.home.url = url;
        self.home.set(self.home_setup());
        self.home.ask_list();
        act.gui = true;
    }

    /// The limit starts at the first price that is read, in its unit.
    fn first_price(&mut self, act: &mut Act) {
        if !self.gconf.home.web.contains_key(Slot::Price.name()) {
            return;
        }
        let unit = self.home.web_unit(Slot::Price);
        let h = &mut self.gconf.home;
        if h.price_unit.is_empty() && !unit.is_empty() {
            (h.price_unit, act.gui) = (unit, true);
        }
        if let (None, Ok(v)) = (self.gconf.home.price_max, self.reading(Slot::Price)) {
            (self.gconf.home.price_max, act.gui) = (Some((v * 1000.0).round() / 1000.0), true);
        }
    }

    /// Forgets what was chosen for this reading, also what hangs on it.
    fn clear(&mut self, slot: Slot) {
        let h = &mut self.gconf.home;
        h.web.remove(slot.name());
        match slot {
            Slot::Room => h.room.clear(),
            Slot::Grid => (h.grid, h.grid_sign) = (String::new(), 0),
            Slot::Battery => (h.battery, h.battery_sign) = (String::new(), 0),
            Slot::Price => (h.price, h.price_unit, h.price_max) = (String::new(), String::new(), None),
            Slot::Switch => h.switch.clear(),
        }
        self.home_edit.web[slot as usize].clear();
        self.home_edit.web_wrong = None;
    }

    /// One reading: its name, where it comes from, and what its sign means.
    fn sensor(&mut self, ui: &mut egui::Ui, tr: &Tr, act: &mut Act, slot: Slot, key: &str, under: &str) {
        let label = tr.t(key);
        let name = ui.label(&label);
        if self.home_edit.at == Some(slot) {
            // the user came from the When page to set up this one
            name.scroll_to_me(Some(egui::Align::Center));
            self.home_edit.at = None;
        }
        if !under.is_empty() {
            look::note(ui, &tr.t(under), c::dim());
        }
        let kind = self.gconf.home.web.get(slot.name()).map(|w| w.kind.clone());
        let id = self.sensor_id(slot).clone();
        let list = if self.home_edit.saved.is_some() { self.home.list() } else { None };
        let all = list.as_deref().map_or(&[][..], |l| &l[..]);
        let address = tr.t(if slot == Slot::Price { "price_address" } else { "web_address" });
        let shown = match (kind.as_deref(), all.iter().find(|s| s.id == id)) {
            (Some(ADDRESS), _) => address.clone(),
            // evcc, or something from a newer version
            (Some(k), _) => k.to_string(),
            (None, _) if id.is_empty() => tr.t("ha_none"),
            (None, Some(s)) => s.name.clone(),
            (None, None) => id.clone(),
        };
        let mut first = vec![(kind.is_none() && id.is_empty(), "", tr.t("ha_none"))];
        if from_evcc(slot) {
            first.push((kind.as_deref() == Some(EVCC), EVCC, EVCC.into()));
        }
        first.push((kind.as_deref() == Some(ADDRESS), ADDRESS, address));
        let sensors: Vec<_> = all.iter().filter(|s| slot.takes(s)).collect();
        let picked = choose(ui, tr, &mut self.home_edit.search, ("sensor", slot), &label, &shown, &first, &sensors, if kind.is_none() { &id } else { "" });
        if let Some(p) = picked {
            self.home_edit.search.clear();
            match p {
                Pick::First(k) if first.iter().any(|(on, x, _)| *on && *x == k) => return,
                Pick::First("") => {
                    self.clear(slot);
                    if slot == Slot::Room {
                        self.gconf.home.room_limit = false;
                    }
                }
                Pick::First(k) => {
                    // the evcc already in use for another reading
                    let known = self.gconf.home.web.values().find(|w| w.kind == EVCC && !w.url.is_empty()).map(|w| w.url.clone()).filter(|_| k == EVCC);
                    self.clear(slot);
                    let url = known.unwrap_or_default();
                    let h = &mut self.gconf.home;
                    let unit = match slot {
                        Slot::Room => "°C",
                        Slot::Grid | Slot::Battery => "W",
                        _ => "",
                    };
                    h.web.insert(slot.name().into(), WebConf { kind: k.into(), url, unit: unit.into(), ..WebConf::default() });
                    if k == EVCC {
                        // evcc always counts bought power and an emptying battery above zero
                        match slot {
                            Slot::Grid => h.grid_sign = -1,
                            Slot::Battery => h.battery_sign = 1,
                            _ => {}
                        }
                    }
                }
                Pick::Sensor(s) if kind.is_none() && s.id == id => return,
                Pick::Sensor(s) => {
                    self.clear(slot);
                    let h = &mut self.gconf.home;
                    match slot {
                        Slot::Room => h.room = s.id.clone(),
                        Slot::Grid => h.grid = s.id.clone(),
                        Slot::Battery => h.battery = s.id.clone(),
                        Slot::Switch => h.switch = s.id.clone(),
                        // The limit starts at today's price, in the same unit.
                        Slot::Price => {
                            (h.price, h.price_unit) = (s.id.clone(), s.unit.clone());
                            h.price_max = s.state.parse::<f64>().ok().filter(|v| v.is_finite()).map(|v| (v * 1000.0).round() / 1000.0).or(Some(0.0));
                        }
                    }
                }
            }
            act.gui = true;
            return;
        }
        if kind.is_none() && id.is_empty() {
            return;
        }
        if kind.is_some() && !self.web_part(ui, tr, act, slot) {
            return;
        }
        let reading = self.reading(slot);
        let web = kind.is_some();
        let h = &mut self.gconf.home;
        let signs = match slot {
            Slot::Grid => Some((&mut h.grid_sign, "ha_selling", "ha_buying")),
            Slot::Battery => Some((&mut h.battery_sign, "ha_emptying", "ha_charging")),
            _ => None,
        };
        let Some((sign, plus, minus)) = signs else {
            match reading {
                // the list of Home Assistant shows today's value, an address does not
                Ok(v) if web => {
                    let text = match slot {
                        Slot::Room => tr.f("room_now", &[("temp", &degrees(v))]),
                        Slot::Price => format!("{}: {}", tr.t("price_now"), with_unit(v, &h.price_unit)),
                        _ => tr.t(if v > 0.0 { "switch_on" } else { "switch_off" }),
                    };
                    look::note(ui, &text, c::ink());
                    if let Some(next) = self.next_price(tr).filter(|_| slot == Slot::Price) {
                        look::note(ui, &next, c::ink());
                    }
                }
                Ok(_) => {}
                // the line under the address has already said it
                Err(Gone::Link) if web => {}
                Err(g) => {
                    let text = self.gone_text(tr, g);
                    look::note(ui, &text, c::amber());
                }
            }
            return;
        };
        // evcc always means the same by it
        if kind.as_deref() != Some(EVCC) {
            look::note(ui, &tr.t("ha_above"), if *sign == 0 { c::alarm() } else { c::dim() });
            let items = [(*sign == 1, None, tr.t(plus)), (*sign == -1, None, tr.t(minus))];
            if let Some(i) = look::segments(ui, &items) {
                *sign = if i == 0 { 1 } else { -1 };
                act.gui = true;
            }
        }
        let sign = *sign;
        // so that a wrong answer is seen at once
        match reading {
            Ok(v) if sign != 0 => {
                let v = v * sign as f64;
                look::note(ui, &format!("{}: {}", tr.t(if v < 0.0 { minus } else { plus }), watts(v.abs())), c::ink());
            }
            Ok(_) => {}
            Err(Gone::Link) if web => {}
            Err(g) => {
                let text = self.gone_text(tr, g);
                look::note(ui, &text, c::amber());
            }
        }
    }

    /// The address of one reading, how it answers, and which value there. True: all chosen.
    fn web_part(&mut self, ui: &mut egui::Ui, tr: &Tr, act: &mut Act, slot: Slot) -> bool {
        let n = slot as usize;
        // nothing is kept before an address is entered
        let new = || (slot == Slot::Price).then(|| WebConf { kind: ADDRESS.into(), ..WebConf::default() });
        let Some(mut w) = self.gconf.home.web.get(slot.name()).cloned().or_else(new) else { return false };
        let evcc = w.kind == EVCC && from_evcc(slot);
        if !evcc && w.kind != ADDRESS {
            look::note(ui, &tr.t("web_unknown"), c::alarm());
            return false;
        }
        let old = w.clone();
        // prices usually come from outside the home
        let name = if slot == Slot::Price && !evcc { "price_url" } else { "ha_url" };
        if w.url.is_empty() {
            if slot == Slot::Price && !evcc {
                for step in ["price_step_find", "price_step_look", "price_step_paste"] {
                    ui.label(tr.f(step, &[("connect", &tr.t("ha_connect"))]));
                }
            } else {
                look::note(ui, &tr.t(if evcc { "evcc_under" } else { "web_under" }), c::dim());
            }
            if !evcc && slot != Slot::Price {
                look::note(ui, &tr.t("web_terms"), c::dim());
            }
            let edit = &mut self.home_edit;
            let label = ui.label(RichText::new(tr.t(name)).color(c::dim())).id;
            let hint = if evcc { "evcc.local:7070" } else if slot == Slot::Price { "https://example.com/prices.json" } else { "192.168.1.10/status" };
            let r = ui.add(look::field(&mut edit.web[n]).id_salt(("web", n)).hint_text(hint).char_limit(1000)).labelled_by(label);
            if edit.web_wrong == Some(slot) {
                look::note(ui, &tr.t("web_url_bad"), c::alarm());
            }
            let enter = r.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter));
            if ui.push_id(("web go", n), |ui| look::small(ui, &tr.t("ha_connect"), true)).inner || enter {
                match if evcc { web::check_evcc(&edit.web[n]) } else { web::check_address(&edit.web[n]) } {
                    // an address with today's date in it would show the same day for ever
                    Some(url) => {
                        let url = if slot == Slot::Price && !evcc { prices::unfill(&url, now().date) } else { url };
                        (w.url, edit.web_wrong) = (url, None);
                    }
                    None => edit.web_wrong = Some(slot),
                }
            }
            if slot == Slot::Price && !evcc {
                look::note(ui, &tr.t("web_terms"), c::dim());
                look::note(ui, &tr.t("price_date"), c::dim());
            }
        } else {
            ui.label(RichText::new(tr.t(name)).color(c::dim()));
            ui.label(RichText::new(&w.url).color(c::ink()));
            let link = self.home.web_link(slot);
            let (text, color) = match link {
                Link::Off | Link::Waiting => ("ha_waiting", c::amber()),
                Link::Ok => ("ha_ok", c::good()),
                Link::WrongKey | Link::Refused => ("web_refused", c::alarm()),
                Link::NotHome => ("web_not_home", c::alarm()),
                Link::Certificate => ("ha_certificate", c::alarm()),
                Link::NoAnswer => ("web_no_answer", c::alarm()),
                Link::Other => ("web_other", c::alarm()),
            };
            look::note(ui, &tr.t(text), color);
            ui.push_id(("web", n), |ui| {
                ui.horizontal_wrapped(|ui| {
                    if !matches!(link, Link::Off | Link::Ok | Link::Waiting) && look::small(ui, &tr.t("ha_try"), false) {
                        self.home.ask_web(slot);
                    }
                    if look::small(ui, &tr.t("web_change"), false) {
                        self.home_edit.web[n] = std::mem::take(&mut w.url);
                        w.path.clear();
                    }
                });
            });
            if !evcc && !w.url.is_empty() {
                self.web_value(ui, tr, slot, &mut w);
            }
        }
        if slot == Slot::Price && !w.url.is_empty() {
            if !evcc {
                let h = &mut self.gconf.home;
                act.gui |= look::row(ui, &tr.t("web_unit"), "", |ui| ui.add(egui::TextEdit::singleline(&mut h.price_unit).hint_text("€/kWh").char_limit(16).desired_width(120.0)).lost_focus());
                if !w.path.is_empty() {
                    act.gui |= self.price_parts(ui, tr, &mut w);
                }
            }
            if evcc || !w.path.is_empty() {
                self.first_price(act);
            }
        }
        if w != old {
            // another place or another value: the meaning of its sign and the limit are asked again
            if w.path != old.path || w.url != old.url || w.per_mwh != old.per_mwh {
                let h = &mut self.gconf.home;
                match slot {
                    Slot::Grid if !evcc => h.grid_sign = 0,
                    Slot::Battery if !evcc => h.battery_sign = 0,
                    Slot::Price => h.price_max = None,
                    _ => {}
                }
            }
            self.gconf.home.web.insert(slot.name().into(), w.clone());
            act.gui = true;
        }
        !w.url.is_empty() && (evcc || !w.path.is_empty())
    }

    /// What the page counts by, and what comes on top of its price.
    fn price_parts(&mut self, ui: &mut egui::Ui, tr: &Tr, w: &mut WebConf) -> bool {
        look::row(ui, &tr.t("price_per"), &tr.t("price_per_under"), |ui| {
            if let Some(i) = look::segments(ui, &[(!w.per_mwh, None, "1 kWh".into()), (w.per_mwh, None, "1 MWh".into())]) {
                w.per_mwh = i == 1;
            }
        });
        let unit = format!(" {}", self.gconf.home.price_unit);
        let mut done = false;
        for (key, under, v, max, speed, suffix) in [("price_add", "price_add_under", &mut w.add, 1000.0, 0.001, unit.trim_end()), ("price_tax", "", &mut w.tax, 100.0, 0.1, " %")] {
            let under = if under.is_empty() { String::new() } else { tr.t(under) };
            done |= look::row(ui, &tr.t(key), &under, |ui| {
                let r = ui.add(egui::DragValue::new(v).range(0.0..=max).speed(speed).max_decimals(4).suffix(suffix).update_while_editing(false));
                r.drag_stopped() || r.lost_focus()
            });
        }
        done
    }

    /// Which of the values at the address, and its unit.
    fn web_value(&mut self, ui: &mut egui::Ui, tr: &Tr, slot: Slot, w: &mut WebConf) {
        let Some(found) = self.home.found(slot) else { return };
        let label = tr.t(if slot == Slot::Price { "price_pick" } else { "web_pick" });
        ui.label(RichText::new(&label).color(c::dim()));
        let shown = if w.path.is_empty() { label.clone() } else { w.path.clone() };
        let all: Vec<_> = found.iter().collect();
        if all.is_empty() && slot == Slot::Price {
            look::note(ui, &tr.t("price_none"), c::alarm());
            return;
        }
        // a page with one price leaves nothing to choose
        let only = if let ([one], true) = (&all[..], slot == Slot::Price && w.path.is_empty()) { Some(Pick::Sensor(one)) } else { None };
        if let Some(Pick::Sensor(s)) = choose(ui, tr, &mut self.home_edit.search, ("value", slot), &label, &shown, &[], &all, &w.path).or(only) {
            w.path = s.id.clone();
            w.per_mwh = slot == Slot::Price && [&s.id, &s.unit].iter().any(|t| t.to_lowercase().contains("mwh"));
            self.home_edit.search.clear();
        }
        let units: &[&str] = match slot {
            Slot::Room => &["°C", "°F"],
            Slot::Grid | Slot::Battery => &["W", "kW"],
            _ => return,
        };
        look::row(ui, &tr.t("web_unit"), "", |ui| {
            let items: Vec<_> = units.iter().map(|u| (w.unit == *u, None, u.to_string())).collect();
            if let Some(i) = look::segments(ui, &items) {
                w.unit = units[i].into();
            }
        });
    }
}

enum Pick<'a> {
    First(&'static str),
    Sensor(&'a ha::Sensor),
}

/// A drop-down with a search field: a few fixed choices, then the sensors with today's values.
#[allow(clippy::too_many_arguments)]
fn choose<'a>(ui: &mut egui::Ui, tr: &Tr, search: &mut String, salt: (&str, Slot), label: &str, shown: &str, first: &[(bool, &'static str, String)], all: &[&'a ha::Sensor], id: &str) -> Option<Pick<'a>> {
    let mut chosen = None;
    let width = ui.available_width();
    let combo = egui::ComboBox::from_id_salt((salt.0, salt.1 as usize)).width(width).height(340.0).popup_style(look::list_style()).truncate().selected_text(shown).close_behavior(egui::PopupCloseBehavior::CloseOnClickOutside);
    let open = combo.show_ui(ui, |ui| {
        ui.set_min_width(width - 16.0);
        if !all.is_empty() || first.is_empty() {
            let r = ui.add(look::field(search).hint_text(tr.t("ha_search")));
            if ui.memory(|m| m.focused().is_none()) {
                r.request_focus();
            }
        }
        let words: Vec<String> = search.to_lowercase().split_whitespace().map(String::from).collect();
        let fits = |name: String| words.iter().all(|w| name.contains(w.as_str()));
        for (on, key, name) in first.iter().filter(|(_, _, name)| fits(name.to_lowercase())) {
            if ui.selectable_label(*on, name).clicked() {
                chosen = Some(Pick::First(key));
            }
        }
        let mut any = false;
        for s in all.iter().filter(|s| fits(format!("{} {}", s.name, s.id).to_lowercase())) {
            any = true;
            let value = if s.unit.is_empty() { s.state.clone() } else { format!("{} {}", s.state, s.unit) };
            if ui.selectable_label(s.id == id, format!("{} · {value}", s.name)).on_hover_text(&s.id).clicked() {
                chosen = Some(Pick::Sensor(s));
            }
        }
        if !any && (first.is_empty() || !all.is_empty()) {
            look::note(ui, &tr.t("ha_nothing"), c::dim());
        }
        if chosen.is_some() {
            ui.close();
        }
    });
    open.response.widget_info(|| egui::WidgetInfo::labeled(egui::Role::ComboBox, true, label));
    chosen
}

/// The least of 1, 2, 5, 10, 20, 50 … (and 0.5, 0.2 …) that is not below `v`.
fn round_up(v: f64) -> f64 {
    let ten = 10f64.powf(v.log10().floor());
    [1.0, 2.0, 5.0, 10.0].into_iter().map(|n| n * ten).find(|n| *n >= v * 0.999_999).unwrap_or(10.0 * ten)
}

/// How far the slider for the price goes: usual prices in this unit, further when the price
/// now or the limit is outside them.
fn price_span(unit: &str, now: Option<f64>, limit: f64) -> look::Span {
    let u = unit.trim().to_lowercase();
    let usual: f64 = if u.ends_with("/mwh") {
        200.0
    } else if ["c/", "ct", "cent", "¢", "s/", "snt", "sent", "öre", "øre", "p/", "gr"].iter().any(|s| u.starts_with(s)) {
        50.0
    } else {
        0.5
    };
    let now = now.filter(|p| p.is_finite()).unwrap_or(0.0);
    let max = usual.max(if now > 0.0 { round_up(now * 1.5) } else { 0.0 }).max(if limit > usual { round_up(limit) } else { 0.0 });
    let least = now.min(limit);
    let min = if least < 0.0 { -round_up(-least) } else { 0.0 };
    look::Span { min, max, step: max / 100.0 }
}

#[cfg(test)]
mod tests {
    #[test]
    fn the_price_slider_fits_the_unit() {
        let max = |u: &str, now, limit| super::price_span(u, now, limit).max;
        assert_eq!([max("€/kWh", Some(0.12), 0.08), max("c/kWh", None, 8.0), max("€/MWh", Some(90.0), 80.0)], [0.5, 50.0, 200.0]);
        assert_eq!([max("UAH/kWh", Some(4.32), 3.0), max("€/kWh", None, 0.7)], [10.0, 1.0]);
        assert_eq!(super::price_span("€/kWh", Some(-0.03), 0.0).min, -0.05);
    }

    use super::*;

    #[test]
    fn numbers() {
        assert_eq!((watts(1240.4), watts(-60.0), watts(-0.2)), ("1 240 W".into(), "−60 W".into(), "0 W".into()));
        assert_eq!(with_unit(-0.0, "x"), "0 x");
        assert_eq!((minutes(0.0), minutes(61.0)), ("1".into(), "2".into()));
        assert_eq!([f64::NAN, f64::INFINITY, -5.0, 0.0, 8.4, 1e9].map(switch_hours), [12.0, 12.0, 1.0, 1.0, 8.0, 24.0]);
        assert_eq!((degrees(21.84), degrees(22.0)), ("21.8".into(), "22".into()));
    }
}
