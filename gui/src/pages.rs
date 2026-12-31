// Copyright (c) 2026 Nember developers
// Distributed under the MIT software license, see the accompanying
// file LICENSE or http://www.opensource.org/licenses/mit-license.php.

//! The pages of the window. A page only draws and notes what was clicked in `Act`;
//! `main.rs` does it after the frame.

use crate::chart;
use crate::conf::{self, AddressCheck};
use crate::guide::{self, Topic};
use crate::history::{self, QUARTERS, SHOWN};
use crate::icons::{self, Icon};
use crate::look::{Core, Press};
use crate::pools::{self, Kind, Pool, Status};
use crate::ring::{self, Fin, Fins};
use crate::schedule::{Verdict, Week};
use crate::*;

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Page {
    Today,
    When,
    Card,
    Pool,
    Log,
    History,
    Settings,
    Help,
}

impl Page {
    /// Help has its own button at the top.
    pub const ALL: [(Page, Icon, &'static str); 8] = [
        (Page::Today, icons::HOUSE, "nav_today"),
        (Page::When, icons::CALENDAR_CLOCK, "nav_when"),
        (Page::Card, icons::CPU, "card"),
        (Page::Pool, icons::WAYPOINTS, "pool_label"),
        (Page::Log, icons::TERMINAL, "nav_log"),
        (Page::History, icons::HISTORY, "nav_history"),
        (Page::Settings, icons::SETTINGS, "nav_settings"),
        (Page::Help, icons::CIRCLE_HELP, "help"),
    ];
}

/// What was clicked in this frame.
#[derive(Default)]
pub struct Act {
    pub start: bool,
    pub stop: bool,
    /// "Mine now for 1 hour" on, or back to rest.
    pub extra: Option<bool>,
    pub copy_log: bool,
    /// The miner's settings changed.
    pub settings: bool,
    /// The window's own settings changed.
    pub gui: bool,
    pub go: Option<Page>,
    /// The reading to show on the Settings page.
    pub at: Option<Slot>,
    /// The guide to open, and at which step.
    pub help: Option<(Topic, usize)>,
    /// Look for the miner's file again.
    pub look_again: bool,
    pub language: Option<&'static str>,
    /// The light look, or the dark one.
    pub light: Option<bool>,
}

/// Room between the parts of a page.
pub const GAP: f32 = 28.0;
/// Two columns from this width of the page.
const TWO: f32 = 700.0;

/// Room under a ring for the line that says what is under the pointer.
const READ: f32 = 34.0;

/// A page with a big ring on the left and the rest beside it, or under it in a narrow window.
struct Parts {
    ring: egui::Rect,
    area: egui::Rect,
    beside: bool,
}

impl Parts {
    /// `top`: where the page began; `height`: the height of the window's page.
    fn new(ui: &egui::Ui, top: f32, height: f32) -> Parts {
        let area = ui.available_rect_before_wrap();
        let w = area.width();
        let beside = w >= 860.0;
        let ring = if beside {
            let size = (height - (area.top() - top) - READ).clamp(320.0, w * 0.43);
            egui::Rect::from_min_size(area.min, Vec2::splat(size))
        } else {
            let size = w.min(460.0);
            egui::Rect::from_min_size(egui::Pos2::new(area.center().x - size / 2.0, area.top()), Vec2::splat(size))
        };
        Parts { ring, area, beside }
    }

    /// The same with a picture `ratio` times as high as wide, `above` it and `below` it
    /// more room. The picture itself stands in the middle of that.
    fn wide(ui: &egui::Ui, top: f32, height: f32, ratio: f32, above: f32, below: f32) -> (Parts, egui::Rect) {
        let area = ui.available_rect_before_wrap();
        let w = area.width();
        let beside = w >= 860.0;
        // one above the other, some of what is under it is seen too
        let fits = (height - (area.top() - top) - above - below) / ratio;
        let (whole, width) = if beside { let v = fits.clamp(w * 0.46, w * 0.6); (v, v) } else { (w, fits.max(480.0).min(w)) };
        let ring = egui::Rect::from_min_size(area.min, Vec2::new(whole, above + width * ratio + below));
        let picture = egui::Rect::from_min_size(egui::Pos2::new(ring.center().x - width / 2.0, ring.top() + above), Vec2::new(width, width * ratio));
        (Parts { ring, area, beside }, picture)
    }

    /// `bottom`: where what belongs to the ring ends.
    fn side(self, ui: &mut egui::Ui, bottom: f32, add: impl FnOnce(&mut egui::Ui)) {
        let mut rect = self.area;
        if self.beside {
            rect.min.x = self.ring.right() + (self.area.width() * 0.045).clamp(28.0, 80.0);
        } else {
            rect.min.y = bottom + 12.0;
        }
        let mut child = ui.new_child(egui::UiBuilder::new().id_salt("side").max_rect(rect));
        add(&mut child);
        take(ui, self.area, child.min_rect().bottom().max(bottom));
    }
}

/// What was drawn from the top of `area` to `bottom` is part of this page.
fn take(ui: &mut egui::Ui, area: egui::Rect, bottom: f32) {
    let r = egui::Rect::from_min_max(area.min, egui::Pos2::new(area.right(), bottom));
    ui.expand_to_include_rect(r);
    ui.advance_cursor_after_rect(r);
}

/// Two columns with room between them, the words in them set to the left.
fn two(ui: &mut egui::Ui, add: impl FnOnce(&mut [egui::Ui; 2])) {
    let area = ui.available_rect_before_wrap();
    let gap = (area.width() * 0.045).clamp(28.0, 72.0);
    let w = (area.width() - gap) / 2.0;
    let mut c = [0.0, w + gap].map(|x| {
        let rect = egui::Rect::from_min_size(area.min + Vec2::new(x, 0.0), Vec2::new(w, area.height()));
        ui.new_child(egui::UiBuilder::new().id_salt(("column", x > 0.0)).max_rect(rect).layout(egui::Layout::top_down(egui::Align::Min)))
    });
    add(&mut c);
    take(ui, area, c[0].min_rect().bottom().max(c[1].min_rect().bottom()));
}

/// One line of words in the middle under the ring.
fn read_line(ui: &mut egui::Ui, ring: egui::Rect, y: f32, add: impl FnOnce(&mut egui::Ui)) {
    let at = egui::Rect::from_min_size(egui::Pos2::new(ring.left(), y), Vec2::new(ring.width(), READ));
    ui.scope_builder(egui::UiBuilder::new().id_salt("read").max_rect(at).layout(egui::Layout::top_down(egui::Align::Center)), add);
}

/// What the colours of the ring mean.
fn legend(ui: &mut egui::Ui, items: &[(Color32, String)]) {
    let words: Vec<_> = items.iter().map(|(_, t)| ui.painter().layout_no_wrap(t.clone(), FontId::proportional(13.5), c::dim())).collect();
    let w = words.iter().map(|g| g.size().x + 11.0).sum::<f32>() + 20.0 * (words.len() - 1) as f32;
    let (rect, r) = ui.allocate_exact_size(Vec2::new(w, 18.0), egui::Sense::hover());
    let mut x = rect.left();
    for (g, (color, _)) in words.into_iter().zip(items) {
        ui.painter().rect_filled(egui::Rect::from_min_size(egui::Pos2::new(x, rect.center().y - 6.5), Vec2::new(4.0, 13.0)), CornerRadius::same(2), *color);
        let step = g.size().x + 31.0;
        ui.painter().galley(egui::Pos2::new(x + 11.0, rect.center().y - g.size().y / 2.0), g, c::dim());
        x += step;
    }
    r.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Label, true, items.iter().map(|i| i.1.as_str()).collect::<Vec<_>>().join(", ")));
}

/// A number, its name and what more there is to say about it.
struct Fig {
    value: String,
    label: String,
    color: Color32,
    tip: String,
}

fn fig(value: String, label: String) -> Fig {
    Fig { value, label, color: c::ink(), tip: String::new() }
}

fn figs(ui: &mut egui::Ui, columns: usize, items: &[Fig]) {
    let size = (ui.available_width() / columns as f32 * 0.15).clamp(21.0, 28.0);
    for (i, row) in items.chunks(columns).enumerate() {
        if i > 0 {
            ui.add_space(8.0);
        }
        ui.columns(columns, |ui| {
            for (ui, f) in ui.iter_mut().zip(row) {
                let r = look::figure(ui, &f.value, &f.label, size, f.color);
                if !f.tip.is_empty() {
                    r.on_hover_text(&f.tip);
                }
            }
        });
    }
}

fn hours_text(tr: &Tr, n: u64) -> String {
    tr.f("time_h", &[("h", &n.to_string())])
}

fn link(ui: &mut egui::Ui, text: String) -> bool {
    ui.link(RichText::new(text).color(c::link())).clicked()
}

/// "2 h 05 min" in the user's language.
pub fn duration(tr: &Tr, seconds: u64) -> String {
    let m = seconds / 60;
    if m >= 60 { tr.f("time_hm", &[("h", &blocks::group(m / 60)), ("m", &(m % 60).to_string())]) } else { tr.f("time_m", &[("m", &m.to_string())]) }
}

impl App {
    pub fn page(&mut self, ui: &mut egui::Ui, tr: &Tr, stats: Option<&miner::Stats>, act: &mut Act, height: f32) {
        ui.spacing_mut().item_spacing.y = 8.0;
        let first = self.page == Page::Today && self.first && !self.running();
        let top = ui.cursor().top();
        if !first || self.missing.is_some() {
            self.hints(ui, tr, stats, act);
        }
        // What a hint takes is no longer there for the page.
        let height = height - (ui.cursor().top() - top);
        match self.page {
            Page::Today if first => self.first_page(ui, tr, act, height),
            Page::Today => self.today(ui, tr, stats, act, height),
            Page::When => self.when(ui, tr, stats, act, height),
            Page::Card => self.card(ui, tr, stats, act, height),
            Page::Pool => self.pool(ui, tr, stats, act, height),
            Page::Log => self.log(ui, tr, stats, act, height),
            Page::History => self.history(ui, tr, act, height),
            Page::Settings => self.settings(ui, tr, act),
            Page::Help => help(ui, tr, act),
        }
    }

    /// Something is wrong, and what to do about it. On every page.
    fn hints(&mut self, ui: &mut egui::Ui, tr: &Tr, stats: Option<&miner::Stats>, act: &mut Act) {
        let mut hint = self.log.lock().unwrap().hint;
        // The miner reports a pause for lack of memory through its API (libethcore/Miner.cpp).
        if hint.is_none() && stats.is_some_and(|s| s.devices.iter().any(|d| d.paused.as_deref().is_some_and(|r| r.to_ascii_lowercase().contains("memory")))) {
            hint = Some(miner::Hint::Memory);
        }
        let text = if let Some(file) = &self.missing {
            tr.f(if file == miner::MINER_EXE { "hint_missing_exe" } else { "hint_missing_file" }, &[("file", file)])
        } else if let Some(e) = &self.start_error {
            e.clone()
        } else if self.heat_now && self.miner.is_some() {
            tr.f("hint_too_hot", &[("stop", &miner::HOT_C.to_string())])
        } else if let Some(h) = hint {
            // cleared at every start, so a hint here belongs to this run
            tr.t(h.key())
        } else if self.conf_broken {
            tr.t("hint_conf_broken")
        } else if self.is_blind() {
            tr.t("hint_no_temp")
        } else if self.heat_pauses > 0 && self.miner.is_some() {
            tr.f("heat_note", &[("count", &self.heat_pauses.to_string())])
        } else {
            return;
        };
        let driver = text == tr.t(miner::Hint::Driver.key());
        // the step of the guide that shows what to do
        let step = if self.missing.is_some() {
            0
        } else if driver {
            1
        } else if text == tr.t(miner::Hint::Memory.key()) {
            2
        } else {
            3
        };
        let hot = (self.heat_now || self.heat_pauses > 0) && self.missing.is_none() && self.start_error.is_none();
        look::card_frame(c::warn(), c::alarm()).show(ui, |ui| {
            ui.set_width(ui.available_width());
            ui.label(text);
            ui.horizontal_wrapped(|ui| {
                let (topic, step) = if hot { (Topic::Card, 1) } else { (Topic::Trouble, step) };
                guide::ask(ui, tr, act, topic, step, false);
                if self.missing.is_some() {
                    act.look_again |= link(ui, tr.t("look_again"));
                    ui.label("·");
                }
                if driver {
                    if link(ui, tr.t("link_driver")) {
                        platform::open_url(platform::DRIVER_PAGE);
                    }
                    ui.label("·");
                }
                if link(ui, tr.t("hint_open_faq")) {
                    platform::open_url(if self.missing.is_some() { FAQ_SAFETY } else { FAQ });
                }
                ui.label("·");
                if link(ui, tr.t("help_discord")) {
                    platform::open_url(DISCORD);
                }
            });
        });
        ui.add_space(GAP);
    }

    /// The card works, but its heat cannot be seen. The first minute may only be the start.
    pub fn is_blind(&self) -> bool {
        self.blind.is_some_and(|t| t.elapsed() > Duration::from_secs(60))
    }

    // -------------------------------------------------------------------- first start
    fn first_page(&mut self, ui: &mut egui::Ui, tr: &Tr, act: &mut Act, height: f32) {
        let area = ui.available_rect_before_wrap();
        let wide = area.width() >= THREE;
        let scene = self.scene.clone();
        // in a narrow window the picture is small: the address is what is asked for
        let w = if wide { (area.width() * 0.56).min(height / scene::HOUSE) } else { area.width().min(420.0) };
        let size = Vec2::new(w, w * scene::HOUSE);
        let x = if wide { area.left() } else { area.center().x - w / 2.0 };
        let picture = egui::Rect::from_min_size(egui::Pos2::new(x, area.top() + if wide { ((height - size.y) / 2.0).max(0.0) } else { 0.0 }), size);
        ring::Face::lying(picture).show(ui.painter(), &[Fin::Ahead; QUARTERS]);
        scene.borrow_mut().house(ui.painter(), picture, scene::Source::Grid, 1.0);
        let mut words = |ui: &mut egui::Ui| {
            ui.spacing_mut().item_spacing.y = 10.0;
            look::headline(ui, &tr.t("first_title"), if wide { 44.0 } else { 34.0 });
            let note = self.address_note(tr).unwrap_or_else(|| (tr.t("first_text"), c::dim()));
            ui.label(RichText::new(note.0).color(note.1));
            self.address_input(ui, tr, act, "N…");
            let ready = self.valid_conf().is_some();
            if look::button(ui, Some(icons::PLAY), &tr.t("start"), true, ready, false).clicked() && ready {
                act.start = true;
            }
            ui.add_space(12.0);
            look::divider(ui);
            ui.add_space(6.0);
            for k in ["help_1", "first_2", "help_3"] {
                ui.label(RichText::new(tr.t(k)).color(c::dim()));
            }
            ui.add_space(12.0);
            guide::caption(ui, tr, act, Topic::Address, 0, &tr.t("no_address"));
            ui.label(RichText::new(tr.t("no_address_how")).color(c::dim()));
            for (key, url) in [("link_web_wallet", WALLET), ("link_start_guide", START_GUIDE)] {
                if link(ui, format!("{} ›", tr.t(key))) {
                    platform::open_url(url);
                }
            }
            ui.add_space(12.0);
            look::divider(ui);
            // a narrow column keeps the word on one line
            let wide = (ui.available_width() - 90.0).min(150.0);
            look::row(ui, &tr.t("language"), "", |ui| language(ui, tr, act, wide));
        };
        let bottom = if wide {
            let left = picture.right() + (area.width() * 0.045).clamp(28.0, 80.0);
            let at = egui::Rect::from_min_size(egui::Pos2::new(left, area.top()), Vec2::new((area.right() - left).min(480.0), height));
            area.top() + look::middle(ui, "welcome", at, egui::Align::Min, words)
        } else {
            let at = egui::Rect::from_min_max(egui::Pos2::new(area.left(), picture.bottom() + 8.0), area.max);
            let mut child = ui.new_child(egui::UiBuilder::new().id_salt("welcome").max_rect(at));
            words(&mut child);
            child.min_rect().bottom()
        };
        take(ui, area, bottom.max(picture.bottom()));
    }

    fn address_input(&mut self, ui: &mut egui::Ui, tr: &Tr, act: &mut Act, hint: &str) {
        let label = ui.label(RichText::new(tr.t("address_label")).color(c::dim())).id;
        let r = ui.add(look::field(&mut self.address).hint_text(hint).font(FontId::monospace(14.0)).char_limit(64)).labelled_by(label);
        if r.changed() {
            act.settings = true;
            self.restored = false;
        }
    }

    /// What is right or wrong with the address. None: the empty field itself says what to do.
    fn address_note(&self, tr: &Tr) -> Option<(String, Color32)> {
        let own = self.pool_choice == PoolChoice::Own;
        let (key, color) = match conf::check_address(&self.address) {
            AddressCheck::Empty => return None,
            _ if self.restored => ("settings_restored", c::link()),
            AddressCheck::Mainnet(_) => ("address_ok", c::good()),
            AddressCheck::Testnet(_) if own => ("address_ok", c::good()),
            AddressCheck::Testnet(_) => ("address_testnet", c::alarm()),
            AddressCheck::Typo => ("address_typo", c::alarm()),
            AddressCheck::NotAnAddress => ("address_bad", c::alarm()),
        };
        Some((tr.t(key), color))
    }

    // -------------------------------------------------------------------- today
    /// The state in a word, the headline and the reason.
    fn mood(&self, tr: &Tr, stats: Option<&miner::Stats>) -> (Color32, String, String, String) {
        let (color, line) = status_line(self, tr, stats);
        let state = self.state_key(stats);
        let (head, why) = match state {
            "w_resting" => return (color, tr.t(if self.at_hours() { "follows_hours" } else { "automatic" }), tr.t("w_resting"), match (self.cooling(), self.verdict()) {
                (false, Verdict::Rest(Some(c))) => tr.f("next_start", &[("when", &self.change_text(tr, c))]),
                _ => line,
            }),
            "w_mining" => (
                "today_heating",
                match self.verdict() {
                    Verdict::Hour(Some(c)) => tr.f("why_hours", &[("when", &self.change_text(tr, c))]),
                    Verdict::Auto(_, why) => self.why_text(tr, why),
                    Verdict::Extra => tr.f("why_extra", &[("minutes", &self.extra_left().to_string())]),
                    _ => tr.t("why_always"),
                },
            ),
            // the line under the ring tells what is missing
            "state_stopped" if !self.can_start() => ("today_stopped", String::new()),
            "state_stopped" => ("today_stopped", tr.t(if self.at_hours() { "why_stopped_hours" } else if self.automatic() { "why_stopped_auto" } else { "why_stopped" })),
            "w_too_hot" => ("today_cooling", line),
            "state_starting" | "w_connecting" | "w_preparing" => ("today_starting", line),
            _ => ("today_broken", line),
        };
        (color, tr.t(state), tr.t(head), why)
    }

    /// Is everything there that Start needs?
    pub fn can_start(&self) -> bool {
        self.lacks().is_none()
    }

    /// Why Start does nothing: a key of the language files, and the page where it is changed.
    fn lacks(&self) -> Option<(&'static str, Page)> {
        if !matches!(conf::check_address(&self.address), AddressCheck::Mainnet(_) | AddressCheck::Testnet(_)) {
            Some(("address_missing", Page::Pool))
        } else if self.valid_conf().is_none() {
            Some(("pool_bad", Page::Pool))
        } else if self.at_hours() && self.week().is_empty() {
            Some(("hours_none", Page::When))
        } else if !self.home_ready() {
            Some((self.missing(), if self.missing_slot().is_some() { Page::Settings } else { Page::When }))
        } else {
            None
        }
    }

    /// Start or Stop, and "Mine now for 1 hour" while the card rests by itself.
    fn main_buttons(&self, tr: &Tr) -> Vec<(Press, Do)> {
        let press = |icon, key: &str, main, ready, what| (Press { icon, label: tr.t(key), main, ready }, what);
        if !self.running() {
            return vec![press(Some(icons::PLAY), "start", true, self.can_start(), Do::Start)];
        }
        let mut all = Vec::new();
        match self.verdict() {
            Verdict::Extra => all.push(press(None, "extra_end", false, true, Do::Extra(false))),
            // the room's limit is above the extra hour too
            Verdict::Auto(false, Why::RoomWarm { .. } | Why::Lost(heater::What::Room, _)) => {}
            Verdict::Rest(_) | Verdict::Auto(false, _) => all.push(press(None, "extra_start", true, true, Do::Extra(true))),
            _ => {}
        }
        all.push(press(Some(icons::SQUARE), "stop", false, true, Do::Stop));
        all
    }

    /// What the card did on a day, and nothing about the hours still ahead.
    fn day_fins(&self, date: i64) -> Fins {
        let (t, day) = (now(), self.history.day(date));
        std::array::from_fn(|i| {
            if day.is_some_and(|d| d.worked(i) >= 30) {
                Fin::Worked
            } else if date < t.date || i <= t.quarter() {
                Fin::Rested
            } else {
                Fin::Ahead
            }
        })
    }

    /// Is the card meant to work in this hour, as far as that is known before?
    fn planned(&self, week: &Week, day: usize, hour: usize) -> bool {
        match self.cause() {
            Cause::Always => self.want_running,
            Cause::Hours => week.on(day, hour),
            _ => false,
        }
    }

    /// The chosen hours are a plan only after Start.
    fn planned_key(&self) -> &'static str {
        if self.want_running { "fin_planned" } else { "fin_chosen" }
    }

    /// `day`: 0 = Monday; `date`: the day itself, when it is today or tomorrow.
    fn plan_fins(&self, day: usize, date: Option<i64>) -> Fins {
        let week = self.week();
        if self.cause() == Cause::Price {
            let may = date.and_then(|d| self.price_day(d, now())).unwrap_or([false; QUARTERS]);
            return may.map(|on| if on { Fin::Planned } else { Fin::Ahead });
        }
        std::array::from_fn(|i| if self.planned(&week, day, i / 4) { Fin::Planned } else { Fin::Ahead })
    }

    pub fn today_fins(&self) -> Fins {
        let t = now();
        let mut fins = self.day_fins(t.date);
        let plan = self.plan_fins(t.clock().day, Some(t.date));
        let extra = self.extra_until.map_or(0, |_| self.extra_left() as usize);
        for i in t.quarter() + 1..QUARTERS {
            fins[i] = if i * 15 < t.minute as usize + extra { Fin::Planned } else { plan[i] };
        }
        fins
    }

    /// "14:00–15:00 · planned"
    fn rib_text(&self, tr: &Tr, fins: &Fins, date: Option<i64>, q: usize) -> String {
        let ahead = matches!(fins[q], Fin::Planned | Fin::Ahead);
        // set hours are whole, a price may change every quarter
        let (a, b) = if ahead && self.cause() != Cause::Price { (q / 4 * 4, q / 4 * 4 + 4) } else { (q, q + 1) };
        let to = if b == QUARTERS { "24:00".into() } else { history::minute_text(b as i64 * 15) };
        let what = match fins[q] {
            Fin::Worked => {
                let s = date.and_then(|d| self.history.day(d)).map_or(0, |d| d.worked(q)) as u64;
                format!("{} {}", tr.t("fin_worked"), duration(tr, s.clamp(60, 900)))
            }
            Fin::Planned => tr.t(self.planned_key()),
            Fin::Rested => tr.t("fin_rested"),
            Fin::Ahead => tr.t("fin_ahead"),
        };
        format!("{}–{to} · {what}", history::minute_text(a as i64 * 15))
    }

    /// A ring that can be read, and where the set hours can be chosen when `day` is a day of the
    /// week and the hour is not before `from`. Returns the line about what is under the pointer.
    #[allow(clippy::too_many_arguments)]
    fn big_ring(&mut self, ui: &mut egui::Ui, tr: &Tr, act: &mut Act, face: ring::Face, fins: &Fins, date: Option<i64>, solid: bool, day: Option<usize>, from: usize) -> Option<String> {
        let t = now();
        let mark = (date == Some(t.date) || solid && day == Some(t.clock().day)).then(|| t.quarter());
        let mut week = self.week();
        let mut hand = std::mem::take(&mut self.hand);
        let (_, touch) = {
            let w = week;
            let label = |h: Option<usize>| h.map_or_else(|| tr.t("ring_name"), |h| format!("{}. {}", self.rib_text(tr, fins, date, h * 4 + 3), tr.t("ring_name")));
            ring::clock(ui, face, &mut hand, fins, mark, solid, &|h| day.is_some_and(|d| w.on(d, h)), &|h| day.is_some() && h >= from, &label)
        };
        self.hand = hand;
        if let Some(d) = day {
            for h in (0..24).filter(|h| touch.hours >> h & 1 == 1) {
                week.set(d, h, touch.mark);
            }
            if touch.hours != 0 {
                self.gconf.mine_hours = week.saved();
                self.week_before = None;
                ui.ctx().request_repaint();
            }
            act.gui |= touch.done;
        }
        touch.over.map(|q| self.rib_text(tr, fins, date, q))
    }

    /// Where the power comes from now, as far as the program knows.
    fn source(&self) -> scene::Source {
        let seen = self.seen();
        // the card goes on for a while under a cloud; then the grid pays
        let mostly = self.gconf.home.grid_sign != 0 && seen.grid.is_ok_and(|g| g > -seen.card_w / 2.0);
        if self.cause() == Cause::Solar && mostly { scene::Source::Sun } else { scene::Source::Grid }
    }

    fn today(&mut self, ui: &mut egui::Ui, tr: &Tr, stats: Option<&miner::Stats>, act: &mut Act, height: f32) {
        let area = ui.available_rect_before_wrap();
        let beside = area.width() >= THREE;
        let gap = (area.width() * 0.035).clamp(20.0, 64.0);
        let side = if beside { (area.width() * 0.29).clamp(270.0, 420.0) } else { 0.0 };
        let left = egui::Rect::from_min_max(area.min, egui::Pos2::new(area.right() - if beside { side + gap } else { 0.0 }, area.bottom()));

        let t = now();
        let names = ["day_yesterday", "nav_today", "day_tomorrow"].map(|k| tr.t(k));
        let view = self.view;
        let week_day = (t.clock().day as i64 + 7 + view) as usize % 7;
        let fins = match view {
            -1 => self.day_fins(t.date - 1),
            0 => self.today_fins(),
            _ => self.plan_fins(week_day, Some(t.date + 1)),
        };
        let (color, state, head, why) = match view {
            -1 => {
                let s = self.history.day(t.date - 1).map_or(0, |d| d.seconds());
                (None, names[0].clone(), duration(tr, s), tr.t(if s >= 60 { "day_worked" } else { "day_idle" }))
            }
            0 => {
                let (color, state, head, why) = self.mood(tr, stats);
                (Some(color), state, head, why)
            }
            _ if self.cause().from_home() && !(self.cause() == Cause::Price && self.price_day(t.date + 1, t).is_some()) => (None, names[2].clone(), tr.t(self.cause_key()), tr.t("tomorrow_unknown")),
            _ => {
                let n = fins.iter().filter(|f| **f == Fin::Planned).count() as u64;
                (None, names[2].clone(), if n % 4 == 0 { hours_text(tr, n / 4) } else { duration(tr, n * 900) }, tr.t(if self.want_running { "tomorrow_planned" } else { "why_stopped_hours" }))
            }
        };
        let (presses, what): (Vec<_>, Vec<_>) = if view == 0 { self.main_buttons(tr).into_iter().unzip() } else { Default::default() };
        let mut clicked = None;
        let press = |ui: &mut egui::Ui, clicked: &mut Option<usize>| {
            for (i, b) in presses.iter().enumerate() {
                let r = ui.push_id(("press", i), |ui| look::button(ui, b.icon, &b.label, b.main, b.ready, false)).inner;
                if r.clicked() && b.ready {
                    *clicked = Some(i);
                }
            }
        };

        // the words, and beside them the buttons
        let presses_w: f32 = presses.iter().map(|b| look::press_width(ui, b) + 8.0).sum();
        let one_row = !presses.is_empty() && left.width() - presses_w >= 300.0;
        let words = egui::Rect::from_min_max(left.min, egui::Pos2::new(left.right() - if one_row { presses_w + 12.0 } else { 0.0 }, left.bottom()));
        let mut child = ui.new_child(egui::UiBuilder::new().id_salt("words").max_rect(words));
        child.spacing_mut().item_spacing.y = 5.0;
        match color {
            Some(color) => look::chip(&mut child, color, &state),
            None => look::caption(&mut child, &state),
        }
        if look::headline_ask(&mut child, &head, (left.width() * 0.05).clamp(28.0, 44.0), &tr.t("help"), &tr.t(Topic::Today.title())) {
            act.help = Some((Topic::Today, 0));
        }
        if !why.is_empty() {
            child.label(RichText::new(&why).color(c::dim()));
        }
        let mut y = child.min_rect().bottom() + 8.0;
        let row = if one_row { egui::Rect::from_min_max(egui::Pos2::new(words.right(), left.top() + 30.0), egui::Pos2::new(left.right(), left.top() + 76.0)) } else { egui::Rect::from_min_size(egui::Pos2::new(left.left(), y), Vec2::new(left.width(), 46.0)) };
        if !presses.is_empty() {
            let layout = if one_row { egui::Layout::right_to_left(egui::Align::Center) } else { egui::Layout::left_to_right(egui::Align::Center) };
            let r = ui.scope_builder(egui::UiBuilder::new().id_salt("presses").max_rect(row).layout(layout.with_main_wrap(!one_row)), |ui| {
                ui.spacing_mut().item_spacing = Vec2::splat(8.0);
                press(ui, &mut clicked);
            });
            y = y.max(r.response.rect.bottom() + 8.0);
        }
        let at = egui::Rect::from_min_size(egui::Pos2::new(left.left(), y), Vec2::new(left.width(), 40.0));
        let tab = ui.scope_builder(egui::UiBuilder::new().max_rect(at).layout(egui::Layout::top_down(egui::Align::Min)), |ui| look::tabs(ui, &names, (view + 1) as usize));
        let tabs_w = tab.response.rect.width();
        if let Some(i) = tab.inner {
            self.view = i as i64 - 1;
            ui.ctx().request_repaint();
        }
        y += 40.0;

        // the night is behind the house: here the whole ring comes up
        let up = self.gconf.clock_up;
        let (icon, name) = if up { (icons::HOUSE, tr.t("house_show")) } else { (icons::RING, tr.t("clock_show")) };
        let name_w = look::swap_width(ui, &name);
        let at = if tabs_w + 12.0 + name_w <= left.width() {
            egui::Rect::from_min_size(egui::Pos2::new(left.right() - name_w, y - 38.0), Vec2::new(name_w, 36.0))
        } else {
            y += 44.0;
            egui::Rect::from_min_size(egui::Pos2::new(left.left(), y - 36.0), Vec2::new(left.width(), 36.0))
        };
        if ui.scope_builder(egui::UiBuilder::new().id_salt("swap").max_rect(at), |ui| look::swap(ui, icon, &name)).inner {
            self.gconf.clock_up = !up;
            act.gui = true;
            ui.ctx().request_repaint();
        }

        // the house and the ring around it, both seen without scrolling
        let room = height - (y - area.top()) - READ - 6.0;
        let w = (room / scene::HOUSE).max(left.width().min(420.0)).min(left.width());
        let picture = egui::Rect::from_min_size(egui::Pos2::new(left.center().x - w / 2.0, y), Vec2::new(w, w * scene::HOUSE));
        let edit = (self.cause() == Cause::Hours && view >= 0).then_some(week_day);
        let from = if view == 0 { t.quarter() / 4 + 1 } else { 0 };
        let scene = self.scene.clone();
        let rise = scene.borrow_mut().risen(self.gconf.clock_up, ui.ctx());
        // in a narrow window the house is low, and the ring needs more height than that
        let size = picture.height().max(left.width().min(420.0));
        let flat = egui::Rect::from_min_size(egui::Pos2::new(left.center().x - size / 2.0, y), Vec2::splat(size));
        // the wires of the picture already say how much power the card takes
        let told = w >= 560.0 && !self.gconf.clock_up && self.source() == scene::Source::Grid;
        let foot = egui::lerp(picture.bottom()..=flat.bottom(), rise);
        let face = ring::Face { flat, garden: Some((picture, rise)) };
        let over = self.big_ring(ui, tr, act, face, &fins, (view < 1).then_some(t.date + view), false, edit, from);
        let source = self.source();
        let mut scene = scene.borrow_mut();
        if rise < 0.55 {
            scene.house(ui.painter(), picture, source, 1.0 - rise * 1.8);
        } else {
            let head = if view == 0 { duration(tr, self.history.day(t.date).map_or(0, |d| d.seconds())) } else { head.clone() };
            let why = if view == 0 { tr.t(if self.history.day(t.date).is_some_and(|d| d.seconds() >= 60) { "day_worked" } else { "day_idle" }) } else { String::new() };
            let core = Core { state: names[(view + 1) as usize].clone(), head, why, ..Core::default() };
            let mut child = ui.new_child(egui::UiBuilder::new().id_salt("core").max_rect(flat));
            child.set_opacity((rise - 0.55) / 0.45);
            core.show(&mut child, |_| flat, |_, _| ());
        }
        if w >= 560.0 && view == 0 && rise == 0.0 {
            let stats = stats.filter(|_| self.miner.is_some());
            let seen = self.seen();
            let watts = |v: f64| format!("{:.0} W", v.max(0.0));
            let mut card = scene::Mark::new(hottest(stats).map_or("–".into(), |d| format!("{} °C", d.temp_c)), tr.t("card"));
            if hottest(stats).is_some_and(|d| d.hot()) {
                card.color = c::hot();
            }
            let power = if source == scene::Source::Grid { seen.card_w } else { 0.0 };
            let grid = scene::Mark::new(watts(power), tr.t("scene_grid"));
            // what the sun leaves over is known only with a meter
            let sun = seen.grid.ok().filter(|_| self.cause() == Cause::Solar && self.gconf.home.grid_sign != 0).map(|g| scene::Mark::new(watts(g + seen.card_w), tr.t("scene_sun")));
            let warm = seen.room.ok().map(|v| scene::Mark::new(format!("{v:.1} °C"), tr.t("scene_room")));
            scene.house_marks(ui.painter(), picture, left, Some(grid), sun, warm, Some(card));
        }
        drop(scene);
        match clicked.map(|i| what[i]) {
            Some(Do::Start) => act.start = true,
            Some(Do::Stop) => act.stop = true,
            Some(Do::Extra(on)) => act.extra = Some(on),
            None => {}
        }
        let lacks = self.lacks().filter(|_| !self.running() || self.uses_home() && !self.home_ready() && self.missing() == "safety_first");
        // the list beside the house says it already, with a button
        let lacks = lacks.filter(|(_, page)| !(beside && *page == Page::Settings && self.cause().from_home()));
        let mut bottom = foot + READ;
        read_line(ui, egui::Rect::from_min_max(left.min, egui::Pos2::new(left.right(), foot)), foot + 4.0, |ui| {
            if let Some((key, page)) = lacks {
                if ui.link(RichText::new(format!("{} {} ›", tr.t(key), tr.t("change"))).color(c::alarm())).clicked() {
                    (act.go, act.at) = (Some(page), self.missing_slot().filter(|_| page == Page::Settings));
                }
            } else if let Some(text) = &over {
                look::note(ui, text, c::ink());
            } else {
                let mut items = Vec::new();
                if view < 1 {
                    items.push((c::GLOW, tr.t("fin_worked")));
                }
                let priced = self.cause() == Cause::Price && self.price_day(now().date + view, now()).is_some();
                if view > -1 && (priced || !self.cause().from_home()) {
                    items.push((c::plan(), tr.t(self.planned_key())));
                }
                items.push((c::rest(), tr.t("fin_rested")));
                legend(ui, &items);
            }
            bottom = bottom.max(ui.min_rect().bottom());
        });
        if beside {
            let at = egui::Rect::from_min_max(egui::Pos2::new(area.right() - side, area.top()), area.max);
            let mut child = ui.new_child(egui::UiBuilder::new().id_salt("side").max_rect(at));
            self.today_card(&mut child, tr, stats, told);
            child.add_space(16.0);
            look::divider(&mut child);
            child.add_space(8.0);
            self.today_choice(&mut child, tr, act);
            // it is this column that goes on below
            self.more_x = Some(area.right() - 90.0);
            bottom = bottom.max(child.min_rect().bottom());
        } else {
            let two = area.width() >= 620.0;
            if two {
                // clear of the words under the ring
                self.more_x = Some(area.right() - 90.0);
            }
            let w = if two { (area.width() - 40.0) / 2.0 } else { area.width() };
            let at = egui::Rect::from_min_size(egui::Pos2::new(area.left(), bottom + 14.0), Vec2::new(w, f32::INFINITY));
            let mut child = ui.new_child(egui::UiBuilder::new().id_salt("under left").max_rect(at));
            self.today_choice(&mut child, tr, act);
            bottom = child.min_rect().bottom();
            let at = if two { at.translate(Vec2::new(area.width() - w, 0.0)) } else { at.translate(Vec2::new(0.0, bottom + GAP - at.top())) };
            let mut child = ui.new_child(egui::UiBuilder::new().id_salt("under right").max_rect(at));
            self.today_card(&mut child, tr, stats, told);
            bottom = bottom.max(child.min_rect().bottom());
        }
        take(ui, area, bottom);
    }

    /// Beside the house: when the card works.
    fn today_choice(&mut self, ui: &mut egui::Ui, tr: &Tr, act: &mut Act) {
        guide::caption(ui, tr, act, Topic::When, 0, &tr.t("when_label"));
        ui.add_space(2.0);
        self.modes(ui, tr, act, true);
        ui.add_space(8.0);
        look::divider(ui);
        ui.add_space(4.0);
        match self.cause() {
            Cause::Always => {
                ui.label(RichText::new(tr.t("always_text")).color(c::dim()));
                ui.add_space(4.0);
                ui.label(RichText::new(tr.t(if platform::KEEPS_AWAKE { "always_awake" } else { "sleep_by_you" })).color(c::dim()));
            }
            Cause::Hours => {
                ui.label(RichText::new(tr.t("ring_hint")).color(c::dim()));
            }
            c => self.home_rows(ui, tr, act, c),
        }
        if self.gconf.home.room_limit {
            look::divider(ui);
            self.room_panel(ui, tr, act, false);
        }
    }

    /// Beside the house: the card in numbers.
    fn today_card(&self, ui: &mut egui::Ui, tr: &Tr, stats: Option<&miner::Stats>, told: bool) {
        let stats = stats.filter(|_| self.miner.is_some());
        let hottest = hottest(stats);
        let size = (ui.available_width() * 0.14).clamp(38.0, 56.0);
        look::figure(ui, &hottest.map_or("–".into(), |d| format!("{} °C", d.temp_c)), &tr.t("temp_title"), size, if hottest.is_some_and(|d| d.hot()) { c::hot() } else { c::ink() })
            .on_hover_text(tr.f("temp_tip", &[("stop", &miner::HOT_C.to_string()), ("resume", &miner::COOL_C.to_string())]));
        ui.add_space(6.0);
        self.temp_chart(ui, tr, (ui.ctx().content_rect().height() * 0.1).clamp(70.0, 120.0));
        ui.add_space(10.0);
        look::divider(ui);
        ui.add_space(6.0);
        let mut items = card_figs(tr, stats);
        items.truncate(if told { 1 } else { 2 }); // the fan is on the page of the card
        items.push(self.shares_fig(tr));
        items.push(fig(duration(tr, self.history.day(now().date).map_or(0, |d| d.seconds())), tr.t("worked_today")));
        items.extend(self.block_fig(ui, tr));
        items.extend(self.coins_fig(tr));
        let pool = if self.running() { self.pool_in_use(stats) } else { self.chosen() };
        items.push(fig(pool.map_or(self.own_pool.clone(), |p| p.name.to_string()), tr.t("pool_label")));
        figs(ui, 2, &items);
    }

    fn shares_fig(&self, tr: &Tr) -> Fig {
        let mut f = fig(blocks::group(self.history.day(now().date).map_or(0, |d| d.accepted) as u64), tr.t("shares_today"));
        f.tip = tr.t("shares_about");
        f
    }

    /// The coins on the user's address, when the explorer has told.
    fn coins_fig(&self, tr: &Tr) -> Option<Fig> {
        let st = self.blocks.state();
        let mut tip = tr.t("coins_tip");
        if st.stale {
            tip = format!("{}\n\n{tip}", stale_text(tr, &st));
        }
        Some(Fig { value: st.coins?, label: tr.t("coins_here"), color: if st.stale { c::dim() } else { c::ink() }, tip })
    }

    /// Blocks found, when the explorer has told.
    fn block_fig(&self, ui: &egui::Ui, tr: &Tr) -> Option<Fig> {
        let st = self.blocks.state();
        let n = st.total?;
        let fresh = self.fresh_block(ui, tr, &st);
        let color = if fresh.is_some() { c::amber() } else if st.stale { c::dim() } else { c::ink() };
        Some(Fig { value: blocks::group(n), label: fresh.unwrap_or_else(|| tr.t("blocks_found")), color, tip: blocks_tip(tr, &st) })
    }

    fn temp_chart(&self, ui: &mut egui::Ui, tr: &Tr, height: f32) {
        let values: Vec<_> = self.temps.values().collect();
        if values.iter().all(|v| v.is_none()) {
            ui.label(RichText::new(tr.t("temp_none")).color(c::dim()));
            return;
        }
        let t = now();
        let last = values.last().copied().flatten().map_or("–".into(), |t| format!("{t} °C"));
        let (r, over) = chart::temperature(ui, height, &values, history::TEMP_VALUES, miner::HOT_C, &format!("{}: {last}", tr.t("temp_title")));
        if let Some((ago, temp)) = over {
            r.on_hover_text_at_pointer(format!("{} · {temp} °C", history::minute_text(t.minute as i64 - ago as i64 / 2)));
        }
        let labels = [180, 90, 0].map(|m| history::minute_text(t.minute as i64 - m));
        chart::axis(ui, &labels, chart::TEMP_RIGHT);
    }

    /// "Block found!" for a while after a new one.
    fn fresh_block(&self, ui: &egui::Ui, tr: &Tr, st: &blocks::State) -> Option<String> {
        let height = st.highlight(Instant::now())?;
        if let Some((t, _, _)) = st.new_block {
            ui.ctx().request_repaint_after(blocks::HIGHLIGHT.saturating_sub(t.elapsed()));
        }
        Some(tr.f("block_new", &[("height", &height.map(blocks::group).unwrap_or_else(|| "?".into()))]))
    }

    /// Always, at set hours, or as the home says. The change counts at once, also while mining.
    /// `list`: one under another.
    fn modes(&mut self, ui: &mut egui::Ui, tr: &Tr, act: &mut Act, list: bool) {
        let now = self.cause();
        let mut all = vec![
            (Cause::Always, icons::INFINITY, "when_always"),
            (Cause::Hours, icons::CLOCK, "when_hours"),
            (Cause::Solar, icons::SUN, "when_solar"),
            (Cause::Price, icons::ZAP, "when_price"),
        ];
        // for those who made their own rule in Home Assistant or elsewhere
        if now == Cause::Switch || self.wanted(Slot::Switch) {
            all.push((Cause::Switch, icons::TOGGLE, "when_switch"));
        }
        let picked = if list {
            ui.scope(|ui| {
                ui.spacing_mut().item_spacing.y = 2.0;
                all.iter().fold(None, |old, (c, icon, key)| if look::pick(ui, icon, &tr.t(key), *c == now) { Some(*c) } else { old })
            })
            .inner
        } else {
            let items: Vec<_> = all.iter().map(|(c, icon, key)| (*c == now, Some(*icon), tr.t(key))).collect();
            look::segments(ui, &items).map(|i| all[i].0)
        };
        let Some(cause) = picked.filter(|c| *c != now) else { return };
        self.gconf.mine_when = cause.saved().into();
        if cause == Cause::Hours && self.week().is_empty() {
            self.gconf.mine_hours = Week::nights().saved();
        }
        self.extra_until = None;
        act.gui = true;
    }

    fn cause_key(&self) -> &'static str {
        match self.cause() {
            Cause::Always => "when_always",
            Cause::Hours => "when_hours",
            Cause::Solar => "when_solar",
            Cause::Price => "when_price",
            Cause::Switch => "when_switch",
        }
    }

    // -------------------------------------------------------------------- when
    fn when(&mut self, ui: &mut egui::Ui, tr: &Tr, stats: Option<&miner::Stats>, act: &mut Act, height: f32) {
        let top = ui.cursor().top();
        guide::title(ui, tr, act, Topic::When, 0, &tr.t("when_label"), &self.mood(tr, stats).3);
        ui.add_space(14.0);
        let parts = Parts::new(ui, top, height);
        let ring = parts.ring;
        let (today, day) = (now().date, self.week_day);
        let (core, fins, date, edit) = match self.cause() {
            Cause::Hours => {
                let n = (0..24).filter(|h| self.week().on(day, *h)).count() as u64;
                (Core { state: tr.t(&format!("weekday_{}", day + 1)), head: hours_text(tr, n), why: tr.t("ring_mark"), ..Core::default() }, self.plan_fins(day, None), None, Some(day))
            }
            Cause::Always => (Core { state: tr.t("when_always"), head: hours_text(tr, 24), ..Core::default() }, [Fin::Planned; QUARTERS], None, None),
            Cause::Price if self.price_day(today, now()).is_some() => {
                let fins = self.today_fins();
                let n = fins.iter().filter(|f| **f == Fin::Planned).count() as u64;
                (Core { state: tr.t("nav_today"), head: duration(tr, n * 900), why: tr.t(if self.want_running { "tomorrow_planned" } else { "why_stopped_hours" }), ..Core::default() }, fins, Some(today), None)
            }
            // nobody knows these hours before
            _ => {
                let s = self.history.day(today).map_or(0, |d| d.seconds());
                (Core { state: tr.t("nav_today"), head: duration(tr, s), why: tr.t(if s >= 60 { "day_worked" } else if self.missing_slot().is_some() { self.missing() } else { "tomorrow_unknown" }), ..Core::default() }, self.today_fins(), Some(today), None)
            }
        };
        let mut over = None;
        let scene = self.scene.clone();
        let rise = scene.borrow_mut().risen(true, ui.ctx());
        // the ring comes up from the garden of the first page, and the house goes
        let picture = egui::Rect::from_center_size(ring.center(), Vec2::new(ring.width(), ring.width() * scene::HOUSE));
        let (y, _) = core.show(ui, |_| ring, |ui, rect| {
            over = self.big_ring(ui, tr, act, ring::Face { flat: rect, garden: Some((picture, rise)) }, &fins, date, date.is_none(), edit, 0);
            if rise < 0.55 {
                scene.borrow_mut().house(ui.painter(), picture, scene::Source::Grid, 1.0 - rise * 1.8);
            }
            // the words come when the house is gone
            ui.set_opacity(((rise - 0.55) / 0.45).clamp(0.0, 1.0));
        });
        ui.set_opacity(1.0);
        if let Some(text) = &over {
            read_line(ui, ring, y + 2.0, |ui| look::note(ui, text, c::ink()));
        }
        parts.side(ui, y + READ, |ui| {
            if self.automatic() && !self.gconf.home.safety_read {
                self.safety_panel(ui, tr, act);
                ui.add_space(GAP);
            }
            self.modes(ui, tr, act, false);
            ui.add_space(GAP);
            match self.cause() {
                Cause::Always => {
                    look::caption(ui, &tr.t("always_title"));
                    ui.label(RichText::new(tr.t("always_text")).color(c::dim()));
                    ui.add_space(4.0);
                    ui.label(RichText::new(tr.t(if platform::KEEPS_AWAKE { "always_awake" } else { "sleep_by_you" })).color(c::dim()));
                }
                Cause::Hours => self.when_hours(ui, tr, act),
                c => self.when_home(ui, tr, act, c),
            }
            ui.add_space(GAP);
            look::divider(ui);
            self.room_panel(ui, tr, act, true);
            if !self.automatic() {
                return;
            }
            look::divider(ui);
            ui.add_space(12.0);
            look::caption(ui, &tr.t("hours_need"));
            ui.label(RichText::new(tr.t("hours_note")).color(c::dim()));
            ui.label(RichText::new(tr.t(if platform::KEEPS_AWAKE { "hours_awake" } else { "sleep_by_you" })).color(c::dim()));
            if self.gconf.home.safety_read {
                ui.label(RichText::new(tr.t("safety_text")).color(c::dim()));
            }
        });
    }

    /// The seven days as small rings, and what fills them at once.
    fn when_hours(&mut self, ui: &mut egui::Ui, tr: &Tr, act: &mut Act) {
        guide::caption(ui, tr, act, Topic::Hours, 0, &tr.t("guide_hours"));
        ui.add_space(4.0);
        let old = self.week();
        let mut week = old;
        const SPACE: f32 = 6.0;
        ui.horizontal(|ui| {
            ui.spacing_mut().item_spacing.x = SPACE;
            let w = ((ui.available_width() - 6.0 * SPACE) / 7.0).min(116.0).floor();
            for d in 0..7 {
                let n = (0..24).filter(|h| week.on(d, *h)).count() as u64;
                let (name, hours) = (tr.t(&format!("day_{}", d + 1)), hours_text(tr, n));
                let label = format!("{name}, {hours}");
                if look::day(ui, w, &self.plan_fins(d, None), None, true, &name, &hours, d == self.week_day, &label) {
                    self.week_day = d;
                }
            }
        });
        ui.add_space(8.0);
        let mut every = week;
        for d in 0..7 {
            for h in 0..24 {
                every.set(d, h, week.on(self.week_day, h));
            }
        }
        let mut whole = week;
        (0..24).for_each(|h| whole.set(self.week_day, h, true));
        let mut presets = vec![("hours_day", whole), ("hours_copy", every), ("hours_night", Week::nights()), ("hours_weekend", Week::weekend()), ("hours_clear", Week::default())];
        // copying an empty day would only clear the week
        presets.retain(|(key, p)| *key != "hours_copy" || !p.is_empty());
        let items: Vec<_> = presets.iter().map(|(key, p)| (*p == week && !week.is_empty() && !matches!(*key, "hours_copy" | "hours_day"), None, tr.t(key))).collect();
        if let Some(i) = look::segments(ui, &items) {
            week = presets[i].1;
            if week != old {
                self.week_before = Some(old.saved());
            }
        }
        if self.week_before.is_some() && link(ui, tr.t("hours_undo")) {
            week = Week::from_saved(&self.week_before.take().unwrap_or_default());
        }
        if week.is_empty() {
            look::note(ui, &tr.t("hours_none"), c::alarm());
        } else {
            look::note(ui, &tr.f("hours_sum", &[("n", &week.hours().to_string())]), c::dim());
        }
        if week != old {
            self.gconf.mine_hours = week.saved();
            act.gui = true;
        }
    }

    // -------------------------------------------------------------------- card
    fn card(&mut self, ui: &mut egui::Ui, tr: &Tr, stats: Option<&miner::Stats>, act: &mut Act, height: f32) {
        let stats = stats.filter(|_| self.miner.is_some());
        let devices = stats.map_or(&[][..], |s| &s.devices[..]);
        let name = match devices {
            [] if self.card_name.is_empty() => tr.t("card"),
            [] => self.card_name.clone(),
            [d] => short_gpu(&d.name),
            many => format!("{} × GPU", many.len()),
        };
        let top = ui.cursor().top();
        guide::title(ui, tr, act, Topic::Card, 0, &name, &status_line(self, tr, stats).1);
        ui.add_space(14.0);
        const ABOVE: f32 = 12.0;
        const MARKED: f32 = 420.0;
        let (parts, picture) = Parts::wide(ui, top, height, scene::CARD, ABOVE, READ);
        let hot = hottest(stats);
        let dash = || "–".to_string();
        let mut scene = self.scene.borrow_mut();
        scene.card(ui.painter(), picture);
        if picture.width() >= MARKED {
            let watts: f64 = stats.map_or(0.0, |s| s.devices.iter().map(|d| d.power_w).sum());
            let mut temp = scene::Mark::new(hot.map_or_else(dash, |d| format!("{} °C", d.temp_c)), tr.t("card"));
            if hot.is_some_and(|d| d.hot()) {
                temp.color = c::hot();
            }
            let fan = scene::Mark::new(hot.map_or_else(dash, |d| format!("{}%", d.fan_pct)), tr.t("fan"));
            let power = scene::Mark::new(if watts > 0.0 { format!("{watts:.0} W") } else { dash() }, tr.t("power"));
            scene.card_marks(ui.painter(), picture, parts.ring, fan, temp, power);
        }
        drop(scene);
        if !self.is_blind() {
            let text = tr.f("gauge_limit", &[("stop", &miner::HOT_C.to_string())]);
            read_line(ui, parts.ring, picture.bottom() + 4.0, |ui| look::note(ui, &text, c::dim()));
        }
        let bottom = parts.ring.bottom();
        parts.side(ui, bottom, |ui| {
            let mut items = card_figs(tr, stats);
            if picture.width() >= MARKED {
                // the rest stands on the picture
                items.truncate(1);
            } else {
                items.insert(0, temp_fig(tr, stats));
            }
            items.push(self.shares_fig(tr));
            figs(ui, if picture.width() >= MARKED { 2 } else if ui.available_width() >= 560.0 { 5 } else { 3 }, &items);
            ui.add_space(8.0);
            look::note(ui, &tr.t("shares_about"), c::dim());
            if devices.len() > 1 {
                ui.add_space(12.0);
                for d in devices {
                    let mut v = format_hashrate(d.hashrate);
                    if d.temp_c > 0 {
                        v += &format!(" · {} °C", d.temp_c);
                    }
                    if d.power_w > 0.0 {
                        v += &format!(" · {:.0} W", d.power_w);
                    }
                    look::divider(ui);
                    look::fact(ui, &short_gpu(&d.name), &v, if d.hot() { c::hot() } else { c::ink() });
                }
            }
            ui.add_space(GAP);
            look::caption(ui, &tr.t("last_hours"));
            ui.add_space(4.0);
            self.temp_chart(ui, tr, 150.0);
            ui.add_space(GAP);
            self.load_panel(ui, tr, act);
            ui.add_space(GAP);
            look::divider(ui);
            self.pool_now(ui, tr, stats, act);
        });
    }

    fn pool_now(&self, ui: &mut egui::Ui, tr: &Tr, stats: Option<&miner::Stats>, act: &mut Act) {
        look::panel(ui, |ui| {
            let day = self.history.day(now().date);
            let pool = if self.running() { self.pool_in_use(stats) } else { self.chosen() };
            let backup = self.running() && pool.is_some_and(|p| self.chosen_first().is_some_and(|f| f.id != p.id));
            look::fact(ui, &tr.t("pool_label"), pool.map_or(self.own_pool.as_str(), |p| p.name), if backup { c::amber() } else { c::ink() });
            if let Some(p) = pool.filter(|_| backup) {
                look::note(ui, &tr.f("pool_now_backup", &[("name", p.name)]), c::amber());
            }
            ui.horizontal_wrapped(|ui| {
                if link(ui, tr.t("change")) {
                    act.go = Some(Page::Pool);
                }
                if let Some(p) = pool.filter(|p| p.kind == Kind::Shared) {
                    ui.label("·");
                    if link(ui, format!("{} ›", tr.t("pool_balance"))) {
                        platform::open_url(p.page);
                    }
                }
            });
            look::divider(ui);
            look::fact(ui, &tr.t("rejected_today"), &day.map_or(0, |d| d.rejected).to_string(), c::ink());
        });
    }

    fn load_panel(&mut self, ui: &mut egui::Ui, tr: &Tr, act: &mut Act) {
        let running = self.running();
        look::panel(ui, |ui| {
            let label = tr.f("load_label", &[("load", &self.load.to_string())]);
            guide::caption(ui, tr, act, Topic::Card, 2, &label);
            ui.add_enabled_ui(!running, |ui| {
                let mut load = self.load as f64;
                let (changed, done) = look::slider(ui, &mut load, look::Span { min: 10.0, max: 100.0, step: 5.0 }, &label, &|v| format!("{v:.0}%"));
                if changed {
                    self.load = load as _;
                }
                act.settings |= done;
            });
            look::note(ui, &tr.t(if running { "locked_while_mining" } else { "load_hint" }), c::dim());
        });
    }

    // -------------------------------------------------------------------- log
    /// What the miner writes, as in its own black window, over the whole page.
    fn log(&mut self, ui: &mut egui::Ui, tr: &Tr, stats: Option<&miner::Stats>, act: &mut Act, height: f32) {
        let top = ui.cursor().top();
        guide::title(ui, tr, act, Topic::Log, 0, &tr.t("log_title"), &status_line(self, tr, stats).1);
        ui.add_space(14.0);
        let rejected = self.history.day(now().date).map_or(0, |d| d.rejected);
        let mut items = vec![self.shares_fig(tr), fig(blocks::group(rejected as u64), tr.t("rejected_today"))];
        items.extend(self.block_fig(ui, tr));
        items.extend(self.coins_fig(tr));
        figs(ui, if ui.available_width() >= 700.0 { 4 } else { 2 }, &items);
        ui.add_space(6.0);
        look::note(ui, &tr.t("shares_about"), c::dim());
        ui.add_space(6.0);
        act.copy_log |= look::small(ui, &tr.t("copy_log"), false);
        // the rest of the window, so the page itself need not be scrolled
        const FRAME: f32 = 12.0;
        let tall = (height - (ui.cursor().top() - top) - 2.0 * FRAME - 18.0).max(180.0);
        let classic = self.miner.as_ref().is_some_and(|m| m.classic);
        egui::Frame::new().fill(c::panel()).stroke(Stroke::new(1.0, c::line())).corner_radius(CornerRadius::same(10)).inner_margin(Margin::same(FRAME as i8)).show(ui, |ui| {
            ui.set_width(ui.available_width());
            ui.set_height(tall);
            let log = self.log.lock().unwrap();
            if classic || log.lines.is_empty() {
                look::note(ui, &tr.t(if classic { "log_in_classic" } else { "log_empty" }), c::dim());
                return;
            }
            let row_h = ui.text_style_height(&TextStyle::Monospace);
            egui::ScrollArea::both().id_salt("log").max_height(tall).stick_to_bottom(true).auto_shrink([false, false]).show_rows(ui, row_h, log.lines.len(), |ui, range| {
                for line in log.lines.range(range) {
                    let l = line.to_ascii_lowercase();
                    let color = if l.contains("accepted") {
                        c::good()
                    } else if l.contains("rejected") || l.contains("error") || l.starts_with(" x ") {
                        c::alarm()
                    } else {
                        c::dim()
                    };
                    ui.add(egui::Label::new(RichText::new(line).monospace().color(color)).wrap_mode(egui::TextWrapMode::Extend));
                }
            });
        });
    }

    // -------------------------------------------------------------------- pool
    fn pool(&mut self, ui: &mut egui::Ui, tr: &Tr, stats: Option<&miner::Stats>, act: &mut Act, height: f32) {
        let top = ui.cursor().top();
        let name = self.chosen().map_or(self.own_pool.clone(), |p| p.name.to_string());
        guide::title(ui, tr, act, Topic::Pool, 0, &tr.t("pool_title"), &tr.f("pool_now", &[("name", &name)]));
        ui.add_space(14.0);
        const PANEL: f32 = 196.0;
        let (parts, picture) = Parts::wide(ui, top, height, scene::POOL, scene::POOL_TOP, PANEL);
        let panel = egui::Rect::from_min_max(egui::Pos2::new(parts.ring.left(), picture.bottom() + 2.0), parts.ring.max);
        self.latest(ui, tr, stats, picture, panel);
        parts.side(ui, panel.bottom(), |ui| {
            let running = self.running();
            if running {
                look::card_frame(c::panel(), c::line()).inner_margin(Margin::symmetric(18, 12)).show(ui, |ui| {
                    let press = |ui: &mut egui::Ui| look::button(ui, Some(icons::SQUARE), &tr.t("stop"), false, true, false).clicked();
                    let text = tr.t("locked_while_mining");
                    let clicked = if ui.available_width() >= 520.0 {
                        look::row_tall(ui, 44.0, &text, "", press)
                    } else {
                        ui.set_width(ui.available_width());
                        ui.label(&text);
                        ui.add_space(4.0);
                        press(ui)
                    };
                    act.stop |= clicked;
                });
                ui.add_space(GAP);
            }
            ui.add_enabled_ui(!running, |ui| {
                if ui.available_width() >= TWO {
                    two(ui, |c| {
                        self.pool_where(&mut c[0], tr, act);
                        self.pool_list(&mut c[1], tr, act);
                    });
                } else {
                    self.pool_where(ui, tr, act);
                    ui.add_space(GAP);
                    self.pool_list(ui, tr, act);
                }
            });
        });
    }

    /// The computer, the pool and the latest blocks of the chain.
    fn latest(&self, ui: &mut egui::Ui, tr: &Tr, stats: Option<&miner::Stats>, picture: egui::Rect, panel: egui::Rect) {
        let mine = match conf::check_address(&self.address) {
            AddressCheck::Mainnet(a) => a,
            _ => String::new(),
        };
        let found = self.recent.look(ui.ctx(), &mine, GUI_VERSION);
        // no answer: a line of words needs no box for bars
        let panel = if matches!(found, Some(Err(()))) { panel.with_max_y(panel.top() + 74.0) } else { panel };
        let speed = stats.filter(|_| self.miner.is_some()).map_or(0.0, |s| s.hashrate);
        let shares = self.shares_fig(tr);
        let marks = [scene::Mark::new(if speed > 0.0 { format_hashrate(speed) } else { "–".into() }, tr.t("scene_yours")), scene::Mark::new(shares.value, shares.label)];
        let p = ui.painter().clone();
        let mut scene = self.scene.borrow_mut();
        scene.pool(&p, picture, panel.top(), (picture.width() >= 420.0).then_some(marks));
        p.rect(panel, 14.0, c::panel(), Stroke::new(1.0, c::line()), egui::StrokeKind::Inside);
        let inside = panel.shrink2(Vec2::new(18.0, 12.0));
        let title = p.text(inside.left_top(), egui::Align2::LEFT_TOP, tr.t("latest_title"), look::medium(15.0), c::ink());
        let r = ui.interact(panel, ui.scope_id().with("latest"), egui::Sense::hover());
        let line = |text: &str, color| {
            let g = p.layout(text.into(), FontId::proportional(13.0), color, inside.width());
            p.galley(egui::Pos2::new(inside.left(), inside.bottom() - g.size().y), g, color);
        };
        let shown = match &found {
            Some(Ok(all)) => {
                let most = if panel.width() < 560.0 { 18 } else { 29 };
                &all[all.len().saturating_sub(most)..]
            }
            Some(Err(())) => {
                line(&tr.t("latest_none"), c::dim());
                &[]
            }
            None => {
                line(&tr.t("latest_wait"), c::dim());
                &[]
            }
        };
        let Some(last) = shown.last() else { return };
        if shown.iter().any(|f| f.yours) {
            let g = p.layout_no_wrap(tr.t("latest_yours"), FontId::proportional(13.0), c::dim());
            if title.right() + g.size().x + 16.0 <= inside.right() {
                p.galley(egui::Pos2::new(inside.right() - g.size().x, inside.top() + 2.0), g, c::dim());
            }
        }
        let bars = egui::Rect::from_min_max(egui::Pos2::new(inside.left(), title.bottom() + 6.0), egui::Pos2::new(inside.right(), inside.bottom() - 26.0));
        let over = scene.blocks(&p, bars, shown, self.logo.as_ref().map(|l| l.id()), r.hover_pos());
        let f = over.map_or(last, |i| &shown[i]);
        let text = tr.f(if f.yours { "latest_mine" } else { "latest_one" }, &[("height", &blocks::group(f.height)), ("s", &f.seconds.to_string())]);
        line(&text, if over.is_some() { c::ink() } else { c::dim() });
        r.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Label, true, format!("{}. {text}", tr.t("latest_title"))));
    }

    fn pool_where(&mut self, ui: &mut egui::Ui, tr: &Tr, act: &mut Act) {
        look::panel(ui, |ui| {
            ui.spacing_mut().item_spacing.x = 8.0;
            guide::caption(ui, tr, act, Topic::Address, 0, &tr.t("where_title"));
            ui.add_space(4.0);
            self.address_input(ui, tr, act, &tr.t("address_hint"));
            if let Some((text, color)) = self.address_note(tr) {
                look::note(ui, &text, color);
            }
            ui.add_space(8.0);
            let label = ui.label(RichText::new(tr.t("worker_label")).color(c::dim())).id;
            act.settings |= ui.add(look::field(&mut self.worker).hint_text("livingroom").char_limit(32)).labelled_by(label).changed();
            if !self.worker.is_empty() && conf::check_worker(&self.worker).is_empty() {
                look::note(ui, "A–Z, 0–9, _ -", c::alarm());
            }
            // "Choose for me" always has others ready, the user's own pool never
            if self.pool_choice == PoolChoice::Pick {
                ui.add_space(8.0);
                look::divider(ui);
                let text = tr.t("pool_backup");
                act.gui |= look::row(ui, &text, "", |ui| look::switch(ui, &mut self.gconf.pool_backup, &text).changed());
            }
            if let Some(t) = self.chosen().and_then(|p| self.estimate(tr, p)) {
                ui.add_space(8.0);
                look::divider(ui);
                look::note(ui, &t, c::dim());
            }
        });
    }

    /// What this card can expect there on average.
    fn estimate(&self, tr: &Tr, p: &Pool) -> Option<String> {
        let b = self.net.blocks_per_day(self.gconf.last_hashrate)?;
        let speed = format_hashrate(self.gconf.last_hashrate);
        if p.kind == Kind::Solo {
            let every = duration(tr, ((86_400.0 / b).round() as u64).max(60));
            return Some(tr.f("pool_est_solo", &[("speed", &speed), ("time", &every)]));
        }
        let n = self.net.nemb_per_day(p, self.gconf.last_hashrate)?;
        let n = if n >= 10.0 { blocks::group(n.round() as u64) } else { format!("{n:.1}") };
        Some(tr.f("pool_est_shared", &[("speed", &speed), ("n", &n)]))
    }

    fn choose_pool(&mut self, choice: PoolChoice, act: &mut Act) {
        self.pool_choice = choice;
        self.gconf.pool_mode = match choice {
            PoolChoice::Auto => "auto",
            PoolChoice::Pick => "pick",
            PoolChoice::Own => "own",
        }
        .into();
        (act.settings, act.gui) = (true, true);
    }

    fn pool_list(&mut self, ui: &mut egui::Ui, tr: &Tr, act: &mut Act) {
        look::panel(ui, |ui| {
            ui.spacing_mut().item_spacing = Vec2::new(8.0, 4.0);
            let items = [(!self.gconf.pool_solo, None, tr.t("pool_shared")), (self.gconf.pool_solo, None, tr.t("pool_solo"))];
            if let Some(solo) = look::segments(ui, &items).map(|i| i == 1).filter(|solo| *solo != self.gconf.pool_solo) {
                self.gconf.pool_solo = solo;
                if let Some(p) = self.ranked(self.kind()).first() {
                    self.gconf.pool_pick = p.id.to_string();
                }
                (act.settings, act.gui) = (true, true);
            }
            ui.add_space(4.0);
            look::note(ui, &tr.t(if self.gconf.pool_solo { "pool_solo_hint" } else { "pool_shared_hint" }), c::dim());
            ui.add_space(6.0);

            if let Some((closed, other)) = self.closed_pool() {
                look::note(ui, &tr.f("pool_closed", &[("pool", closed.name), ("other", other.name)]), c::amber());
                ui.add_space(6.0);
            }
            let auto = self.pool_choice == PoolChoice::Auto;
            let best = self.ranked(self.kind()).first().copied();
            if look::choice(ui, auto, &tr.t("pool_auto"), best.map_or("", |p| p.name), c::dim()).clicked() && !auto {
                self.choose_pool(PoolChoice::Auto, act);
            }
            if auto {
                if let Some(p) = best {
                    self.pool_facts(ui, tr, p);
                }
            }
            let mut list: Vec<&'static Pool> = pools::POOLS.iter().filter(|p| p.kind == self.kind() && !self.net.off(p)).collect();
            list.sort_by(|a, b| self.net.fee(a).total_cmp(&self.net.fee(b)));
            for p in list {
                look::divider(ui);
                let on = self.pool_choice == PoolChoice::Pick && self.gconf.pool_pick == p.id;
                let fee = tr.f("pool_fee", &[("fee", &trim_number(self.net.fee(p)))]);
                let (right, color) = match self.checker.status(p.id) {
                    Status::Up => (format!("{fee}  ·  {}", tr.t("pool_up")), c::dim()),
                    Status::Down => (format!("{fee}  ·  {}", tr.t("pool_down")), c::alarm()),
                    Status::Unknown if self.asks_all_pools() => (format!("{fee}  ·  {}", tr.t("pool_checking")), c::dim()),
                    Status::Unknown => (fee, c::dim()),
                };
                if look::choice(ui, on, p.name, &right, color).clicked() && !on {
                    self.gconf.pool_pick = p.id.to_string();
                    self.choose_pool(PoolChoice::Pick, act);
                }
                if on {
                    self.pool_facts(ui, tr, p);
                }
            }
            look::divider(ui);
            let own = self.pool_choice == PoolChoice::Own;
            if look::choice(ui, own, &tr.t("pool_own"), "", c::dim()).clicked() && !own {
                self.choose_pool(PoolChoice::Own, act);
            }
            if own {
                let r = ui.add(look::field(&mut self.own_pool).hint_text(tr.t("pool_own_hint")));
                let name = tr.t("pool_own");
                ui.ctx().accesskit_node_builder(r.id, |n| n.set_label(name));
                if r.changed() {
                    (act.settings, act.gui) = (true, true);
                }
                if conf::check_pool(&self.own_pool).is_none() {
                    look::note(ui, &tr.t("pool_bad"), c::alarm());
                }
            }
        });
    }

    /// What to expect from the chosen pool, in a few short lines under its name.
    fn pool_facts(&self, ui: &mut egui::Ui, tr: &Tr, p: &Pool) {
        egui::Frame::new().inner_margin(Margin { left: 33, right: 8, top: 0, bottom: 8 }).show(ui, |ui| {
            let pays = if p.min_payout > 0.0 { tr.f("pool_pays_from", &[("n", &trim_number(p.min_payout))]) } else { tr.t("pool_pays_direct") };
            look::note(ui, &pays, c::dim());
            if !p.note.is_empty() {
                look::note(ui, &tr.t(p.note), if p.note == "pool_note_ours" { c::dim() } else { c::amber() });
            }
            if let Some(s) = self.net.share(p).filter(|s| *s > pools::SHARE_LIMIT) {
                look::note(ui, &tr.f("pool_big", &[("percent", &format!("{s:.0}"))]), c::amber());
            }
            if ui.link(RichText::new(format!("{} ›", tr.t("pool_page"))).size(13.5).color(c::link())).clicked() {
                platform::open_url(p.page);
            }
        });
    }

    // -------------------------------------------------------------------- history
    fn history(&mut self, ui: &mut egui::Ui, tr: &Tr, act: &mut Act, height: f32) {
        let top = ui.cursor().top();
        let today = now().date;
        let (seconds, wh) = self.history.sums(today);
        guide::title(ui, tr, act, Topic::History, 0, &tr.t("days_title"), &tr.t("days_under"));
        ui.add_space(14.0);
        let empty = history::Day::default();
        let name = |d: i64| {
            let (m, day) = history::month_day(d);
            format!("{} {day}.{m:02}", tr.t(&format!("day_{}", history::Time { date: d, minute: 0 }.clock().day + 1)))
        };
        // three numbers with their pictures
        let mut items = vec![("clock", fig(duration(tr, seconds), tr.t("worked_14")))];
        if wh >= 50.0 {
            let mut f = fig(tr.f("kwh", &[("n", &format!("{:.1}", wh / 1000.0))]), tr.t("card_energy"));
            f.tip = tr.t("card_energy_tip");
            items.push(("stove", f));
        }
        items.extend(self.block_fig(ui, tr).map(|f| ("coin", f)));
        let area = ui.available_rect_before_wrap();
        let columns = if area.width() >= 620.0 { items.len() } else { 1 };
        let w = (area.width() - 12.0 * (columns - 1) as f32) / columns as f32;
        let tall = if columns > 1 { 92.0 } else { 68.0 };
        for (i, (picture, f)) in items.iter().enumerate() {
            let at = egui::Rect::from_min_size(area.min + Vec2::new((i % columns) as f32 * (w + 12.0), (i / columns) as f32 * (tall + 8.0)), Vec2::new(w, tall));
            ui.painter().rect(at, 14.0, c::panel(), Stroke::new(1.0, c::line()), egui::StrokeKind::Inside);
            let image = egui::Rect::from_min_size(at.min + Vec2::new(6.0, 0.0), Vec2::splat(tall));
            self.scene.borrow_mut().small(ui.painter(), picture, image);
            let words = egui::Rect::from_min_max(egui::Pos2::new(image.right() + 6.0, at.top()), at.max - Vec2::new(8.0, 0.0));
            look::middle(ui, picture, words, egui::Align::Min, |ui| {
                let r = look::figure(ui, &f.value, &f.label, 24.0, f.color);
                if !f.tip.is_empty() {
                    r.on_hover_text(&f.tip);
                }
            });
        }
        take(ui, area, area.top() + items.len().div_ceil(columns) as f32 * (tall + 8.0) - 8.0);
        ui.add_space(14.0);

        let space = ui.available_width();
        let bars: Vec<scene::Bar> = (0..SHOWN).rev().map(|back| {
            let d = today - back;
            let day = self.history.day(d).unwrap_or(&empty);
            let long = if back == 0 { tr.t("nav_today") } else { name(d) };
            scene::Bar {
                // in a narrow window only the date
                name: if space / (SHOWN as f32) < 62.0 { name(d).split([' ', '.']).nth(1).unwrap_or_default().to_string() } else { name(d) },
                hours: day.seconds() as f32 / 3600.0,
                block: day.events.iter().any(|e| e.what == "block"),
                label: format!("{long}, {}", duration(tr, day.seconds())),
            }
        }).collect();
        let tall = (height - (ui.cursor().top() - top) - 24.0).clamp(230.0, 440.0);
        let (chart, _) = ui.allocate_exact_size(Vec2::new(space, tall), egui::Sense::hover());
        let on = (SHOWN - 1 - self.days_back) as usize;
        if let Some(i) = self.scene.borrow_mut().days(ui, chart, &bars, on, self.logo.as_ref().map(|l| l.id())) {
            self.days_back = SHOWN - 1 - i as i64;
            ui.ctx().request_repaint();
        }
        ui.add_space(GAP);

        // the chosen day as a ring, and what happened on it
        let date = today - self.days_back;
        let area = ui.available_rect_before_wrap();
        let beside = area.width() >= 620.0;
        let size = if beside { (area.width() * 0.4).min(380.0) } else { area.width().min(400.0) };
        let x = if beside { area.left() } else { area.center().x - size / 2.0 };
        let ring = egui::Rect::from_min_size(egui::Pos2::new(x, area.top()), Vec2::splat(size));
        let fins = self.day_fins(date);
        let worked = self.history.day(date).map_or(0, |d| d.seconds());
        let core = Core { state: if date == today { tr.t("nav_today") } else { name(date) }, head: duration(tr, worked), why: tr.t(if worked >= 60 { "day_worked" } else { "day_idle" }), ..Core::default() };
        let mut over = None;
        let (y, _) = core.show(ui, |_| ring, |ui, rect| over = self.big_ring(ui, tr, &mut Act::default(), ring::Face::flat(rect), &fins, Some(date), false, None, 0));
        if let Some(text) = &over {
            read_line(ui, ring, y + 2.0, |ui| look::note(ui, text, c::ink()));
        }
        Parts { ring, area, beside }.side(ui, y + READ, |ui| {
            let day = self.history.day(date).unwrap_or(&empty);
            look::caption(ui, &if date == today { tr.t("nav_today") } else { name(date) });
            if day.events.is_empty() {
                ui.label(RichText::new(tr.t(if day.seconds() == 0 { "day_idle" } else { "day_no_events" })).color(c::dim()));
            }
            for (i, e) in day.events.iter().rev().enumerate() {
                if i > 0 {
                    look::divider(ui);
                }
                ui.horizontal(|ui| {
                    ui.set_min_height(26.0);
                    let (r, _) = ui.allocate_exact_size(Vec2::new(48.0, 20.0), egui::Sense::hover());
                    let time = history::minute_text(e.minute as i64);
                    ui.painter().text(r.left_center(), egui::Align2::LEFT_CENTER, &time, FontId::proportional(15.0), c::dim());
                    let what = tr.t(&format!("ev_{}", e.what));
                    let text = ui.add(egui::Label::new(&what).wrap());
                    // the time is only painted: screen readers get it with the words
                    ui.ctx().accesskit_node_builder(text.id, |n| n.set_value(format!("{time} {what}")));
                });
            }
            ui.add_space(4.0);
            look::note(ui, &tr.t("history_empty"), c::dim());
            ui.add_space(GAP);
            if let Some(f) = self.coins_fig(tr) {
                figs(ui, 1, &[f]);
            }
            let st = self.blocks.state();
            if st.total.is_some() {
                let mut under = match st.last_height {
                    Some(h) => format!("{} {}", tr.t("blocks_here"), tr.f("blocks_last", &[("height", &blocks::group(h))])),
                    None => tr.t("blocks_here"),
                };
                if let Some(s) = st.session().filter(|s| *s > 0 && self.running()) {
                    under = format!("{under} {}", tr.f("blocks_session", &[("n", &blocks::group(s))]));
                }
                ui.add_space(4.0);
                look::note(ui, &under, c::dim());
                if link(ui, format!("{} ›", tr.t("link_explorer"))) {
                    platform::open_url(&self.explorer());
                }
            }
        });
    }

    // -------------------------------------------------------------------- settings
    fn settings(&mut self, ui: &mut egui::Ui, tr: &Tr, act: &mut Act) {
        guide::title(ui, tr, act, Topic::Settings, 0, &tr.t("nav_settings"), &tr.t("settings_under"));
        ui.add_space(GAP);
        if ui.available_width() >= TWO {
            two(ui, |c| {
                self.settings_look(&mut c[0], tr, act);
                c[0].add_space(GAP);
                self.settings_computer(&mut c[0], tr, act);
                c[0].add_space(GAP);
                self.settings_about(&mut c[0], tr, act);
                self.settings_phone(&mut c[1], tr, act);
                c[1].add_space(GAP);
                self.settings_home(&mut c[1], tr, act);
            });
        } else {
            self.settings_look(ui, tr, act);
            ui.add_space(GAP);
            self.settings_computer(ui, tr, act);
            ui.add_space(GAP);
            self.settings_phone(ui, tr, act);
            ui.add_space(GAP);
            self.settings_home(ui, tr, act);
            ui.add_space(GAP);
            self.settings_about(ui, tr, act);
        }
    }

    fn settings_computer(&mut self, ui: &mut egui::Ui, tr: &Tr, act: &mut Act) {
        look::panel(ui, |ui| {
            if platform::AUTOSTART_SUPPORTED || platform::CLASSIC_SUPPORTED {
                look::caption(ui, &tr.t("set_computer"));
            }
            if platform::AUTOSTART_SUPPORTED {
                let (mut on, text) = (self.autostart_on, tr.t("start_with_windows"));
                if look::row(ui, &text, "", |ui| look::switch(ui, &mut on, &text).changed()) && platform::set_autostart(on) {
                    (self.autostart_on, self.autostart_ask) = (on, None);
                    self.gconf.start_with_windows = on;
                    act.gui = true;
                }
                look::divider(ui);
            }
            if !platform::CLASSIC_SUPPORTED {
                return;
            }
            let (hours, auto, running) = (self.at_hours(), self.automatic(), self.running());
            let (mut shown, text) = (self.classic(), tr.t("classic_window"));
            let under = tr.t(if hours { "classic_not_with_hours" } else if auto { "classic_not_with_auto" } else if running { "locked_while_mining" } else { "classic_window_tip" });
            if look::row(ui, &text, &under, |ui| ui.add_enabled_ui(!auto && !running, |ui| look::switch(ui, &mut shown, &text).changed()).inner) {
                self.gconf.classic_window = shown;
                act.gui = true;
            }
        });
    }

    fn settings_look(&mut self, ui: &mut egui::Ui, tr: &Tr, act: &mut Act) {
        look::panel(ui, |ui| {
            ui.spacing_mut().item_spacing.x = 8.0;
            look::caption(ui, &tr.t("set_look"));
            look::row(ui, &tr.t("colors"), "", |ui| {
                let light = c::light();
                // the row fills from the right
                let items = [(light, None, tr.t("colors_light")), (!light, None, tr.t("colors_dark"))];
                let w: f32 = items.iter().map(|i| ui.painter().layout_no_wrap(i.2.clone(), look::medium(14.5), c::ink()).size().x + 33.0).sum();
                let at = ui.allocate_space(Vec2::new(w, 40.0)).1;
                let picked = ui.scope_builder(egui::UiBuilder::new().max_rect(at).layout(egui::Layout::top_down(egui::Align::Min)), |ui| look::segments(ui, &items)).inner;
                if let Some(i) = picked.filter(|i| (*i == 0) != light) {
                    act.light = Some(i == 0);
                }
            });
            look::divider(ui);
            look::row(ui, &tr.t("language"), "", |ui| language(ui, tr, act, 150.0));
            look::divider(ui);
            let mut switch = |ui: &mut egui::Ui, key: &str, under: &str, on: &mut bool| {
                let text = tr.t(key);
                act.gui |= look::row(ui, &text, under, |ui| look::switch(ui, on, &text).changed());
            };
            switch(ui, "motion", &tr.t("motion_under"), &mut self.gconf.motion);
            look::divider(ui);
            switch(ui, "widget_show", &tr.t("widget_under"), &mut self.gconf.widget);
            if self.gconf.widget {
                look::divider(ui);
                switch(ui, "widget_round", &tr.t("widget_open"), &mut self.gconf.widget_round);
                look::divider(ui);
                switch(ui, "widget_on_top", "", &mut self.gconf.widget_on_top);
                look::divider(ui);
                switch(ui, "widget_large", "", &mut self.gconf.widget_large);
            }
        });
    }

    fn settings_about(&mut self, ui: &mut egui::Ui, tr: &Tr, act: &mut Act) {
        look::panel(ui, |ui| {
            ui.spacing_mut().item_spacing.x = 8.0;
            let state = match &*self.notice.lock().unwrap() {
                // a miner that does not tell its version may well be an old one
                Some(Notice::UpToDate) => if self.miner_version.lock().unwrap().is_some() { tr.t("update_ok") } else { String::new() },
                Some(Notice::New { version, .. }) => tr.f("update_new", &[("version", version)]),
                Some(Notice::Important { version, .. }) => tr.f("update_new", &[("version", version)]),
                None => String::new(),
            };
            look::fact(ui, "Nember Miner GUI", GUI_VERSION, c::ink());
            let miner = self.miner_version.lock().unwrap().clone().unwrap_or_else(|| if self.missing.as_deref() == Some(miner::MINER_EXE) { tr.t("miner_missing") } else { "–".into() });
            look::fact(ui, "nember-miner", miner.split('+').next().unwrap_or(&miner), c::ink());
            if !state.is_empty() {
                look::note(ui, &state, c::dim());
            }
            look::divider(ui);
            ui.horizontal_wrapped(|ui| {
                if link(ui, tr.t("help")) {
                    act.go = Some(Page::Help);
                }
                for (text, url) in [("nember.org".to_string(), SITE.to_string()), (tr.t("link_explorer"), self.explorer()), (tr.t("link_guide"), GUIDE.to_string())] {
                    ui.label(RichText::new("·").color(c::dim()));
                    if link(ui, text) {
                        platform::open_url(&url);
                    }
                }
            });
            whose(ui);
        });
    }
}

/// What a button on the ring does.
#[derive(Clone, Copy)]
enum Do {
    Start,
    Stop,
    Extra(bool),
}

/// Three parts side by side from this width of the page.
const THREE: f32 = 900.0;

fn hottest(stats: Option<&miner::Stats>) -> Option<&miner::Device> {
    stats.and_then(|s| s.devices.iter().max_by_key(|d| d.temp_c)).filter(|d| d.temp_c > 0)
}

fn temp_fig(tr: &Tr, stats: Option<&miner::Stats>) -> Fig {
    let hot = hottest(stats);
    let mut f = fig(hot.map_or("–".into(), |d| format!("{} °C", d.temp_c)), tr.t("temp_title"));
    if hot.is_some_and(|d| d.hot()) {
        f.color = c::hot();
    }
    f.tip = tr.f("temp_tip", &[("stop", &miner::HOT_C.to_string()), ("resume", &miner::COOL_C.to_string())]);
    f
}

/// Speed, power and fan of all cards together.
fn card_figs(tr: &Tr, stats: Option<&miner::Stats>) -> Vec<Fig> {
    let dash = || "–".to_string();
    let speed = stats.map_or(0.0, |s| s.hashrate);
    let watts: f64 = stats.map_or(0.0, |s| s.devices.iter().map(|d| d.power_w).sum());
    vec![
        fig(if speed > 0.0 { format_hashrate(speed) } else { dash() }, tr.t("speed")),
        fig(if watts > 0.0 { format!("{watts:.0} W") } else { dash() }, tr.t("power")),
        fig(hottest(stats).map_or(dash(), |d| format!("{}%", d.fan_pct)), tr.t("fan")),
    ]
}

fn language(ui: &mut egui::Ui, tr: &Tr, act: &mut Act, width: f32) {
    let cur = LANGS.iter().find(|l| l.code == tr.code).unwrap_or(&LANGS[0]);
    let combo = egui::ComboBox::from_id_salt("lang").selected_text(cur.name).width(width).height(340.0).show_ui(ui, |ui| {
        for l in LANGS {
            let label = if l.reviewed { l.name.to_string() } else { format!("{} ({})", l.name, tr.t("beta")) };
            if ui.selectable_label(l.code == tr.code, label).clicked() && l.code != tr.code {
                act.language = Some(l.code);
            }
        }
    });
    // Screen readers: say what this menu is, in English and the current language.
    let name = if tr.code == "en" { "Language".to_string() } else { format!("Language / {}", cur.name) };
    ui.ctx().accesskit_node_builder(combo.response.id, |n| n.set_label(name));
}

fn stale_text(tr: &Tr, st: &blocks::State) -> String {
    let mins = st.updated.map(|u| (u.elapsed().as_secs() / 60).to_string()).unwrap_or_default();
    tr.f("blocks_stale", &[("minutes", &mins)])
}

fn blocks_tip(tr: &Tr, st: &blocks::State) -> String {
    let mut tip = tr.t("blocks_tip");
    if st.total == Some(0) {
        tip = format!("{}\n\n{tip}", tr.t("blocks_zero_tip"));
    }
    if st.stale {
        tip = format!("{}\n\n{tip}", stale_text(tr, st));
    }
    tip
}

fn help(ui: &mut egui::Ui, tr: &Tr, act: &mut Act) {
    look::title(ui, &tr.t("help"), &tr.t("help_under"));
    ui.add_space(GAP);
    guide::list(ui, tr, act);
    ui.add_space(GAP);
    if ui.available_width() >= TWO {
        two(ui, |c| {
            help_start(&mut c[0], tr, act);
            help_more(&mut c[1], tr);
        });
    } else {
        help_start(ui, tr, act);
        ui.add_space(GAP);
        help_more(ui, tr);
    }
}

fn help_start(ui: &mut egui::Ui, tr: &Tr, act: &mut Act) {
    look::caption(ui, &tr.t("steps_title"));
    for k in ["help_1", "help_2", "help_3"] {
        ui.label(tr.t(k));
    }
    ui.label(RichText::new(tr.t("help_pay")).color(c::dim()));
    ui.add_space(GAP);
    for (key, url) in [("link_web_wallet", WALLET), ("link_start_guide", START_GUIDE), ("help_guide", GUIDE), ("help_faq", FAQ), ("help_discord", DISCORD)] {
        if link(ui, format!("{} ›", tr.t(key))) {
            platform::open_url(url);
        }
    }
    ui.add_space(8.0);
    look::divider(ui);
    act.copy_log |= look::row(ui, &tr.t("help_copy_log"), &tr.t("help_log_under"), |ui| look::small(ui, &tr.t("copy_log"), false));
    ui.add_space(GAP);
    ui.label(RichText::new(tr.t("help_safety")).color(c::amber()));
    ui.label(RichText::new(tr.t("help_risk")).color(c::dim()));
}

fn help_more(ui: &mut egui::Ui, tr: &Tr) {
    look::caption(ui, &tr.t("help_blocks_q"));
    ui.label(RichText::new(tr.t("help_blocks_a")).color(c::dim()));
    ui.add_space(GAP);
    look::caption(ui, &tr.t("privacy_title"));
    for k in ["privacy_pool", "privacy_site", "privacy_home", "privacy_phone"] {
        ui.label(RichText::new(tr.t(k)).color(c::dim()));
    }
    ui.add_space(GAP);
    whose(ui);
}

/// Whose program it is. The same words in every language.
fn whose(ui: &mut egui::Ui) {
    look::note(ui, "Nember Network · © 2026 Nember developers", c::dim());
    look::note(ui, "Open source · MIT", c::dim());
}
