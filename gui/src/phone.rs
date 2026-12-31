// Copyright (c) 2026 Nember developers
// Distributed under the MIT software license, see the accompanying
// file LICENSE or http://www.opensource.org/licenses/mit-license.php.

//! Between the window and `notify`: what is written to the user's phone and when, and the
//! part of Settings where a Telegram bot or a Discord webhook is connected.

use crate::guide::{self, Topic};
use crate::notify::{Fail, Link, Post, Secret, Service};
use crate::pages::Act;
use crate::*;

/// The same trouble is told again only after this.
const AGAIN: Duration = Duration::from_secs(60 * 60);
/// The miner looks for another pool by itself; the user is told when that takes this long.
const NO_POOL: Duration = Duration::from_secs(if cfg!(feature = "test-hooks") { 10 } else { 5 * 60 });
/// The first numbers of a miner that has just started are far too low, and the status would
/// keep them for minutes. Until this has passed it is still getting ready.
const WARM_UP: Duration = Duration::from_secs(if cfg!(feature = "test-hooks") { 3 } else { 20 });
/// For both services together, when the program closes.
const GOODBYE: Duration = Duration::from_secs(3);

pub const BOTFATHER: &str = "https://t.me/BotFather";

pub struct Phone {
    posts: [Post; 2],
    /// The form that is open, what is typed in it, and whether that was not a key.
    form: Option<Service>,
    typed: String,
    wrong: Option<(Service, &'static str)>,
    told: std::collections::HashMap<&'static str, Instant>,
    looked: Option<Instant>,
    /// Without a pool since, and whether that was told.
    alone: Option<(Instant, bool)>,
    /// The miner shows a speed since.
    speed: Option<Instant>,
}

/// Events worth a message to someone who is away, and whether each one is told or at most one an hour.
fn trouble(what: &str) -> Option<(&'static str, bool)> {
    [("failed", true), ("switch_long", true), ("crash", false), ("hot", false), ("no_temp", false), ("frozen", false), ("no_pool", false), ("lost", false)].into_iter().find(|t| t.0 == what)
}

impl Phone {
    pub fn new(dir: &Path, ctx: &egui::Context) -> Phone {
        let post = |service| {
            let ctx = ctx.clone();
            Post::new(service, dir, GUI_VERSION, move || ctx.request_repaint())
        };
        Phone { posts: Service::ALL.map(post), form: None, typed: String::new(), wrong: None, told: Default::default(), looked: None, alone: None, speed: None }
    }

    fn post(&self, s: Service) -> &Post {
        &self.posts[s as usize]
    }

    fn any(&self) -> bool {
        self.posts.iter().any(|p| p.name().is_some())
    }

    /// Should this event be told now?
    fn tell(&mut self, what: &str, now: Instant) -> bool {
        let Some((name, always)) = trouble(what) else { return false };
        if !always && self.told.get(name).is_some_and(|t| now.duration_since(*t) < AGAIN) {
            return false;
        }
        self.told.insert(name, now);
        true
    }
}

/// Is the speed still too new to be told? `since` remembers when it appeared.
fn warming_up(since: &mut Option<Instant>, hashrate: f64, now: Instant) -> bool {
    if hashrate <= 0.0 {
        *since = None;
        return false;
    }
    now.duration_since(*since.get_or_insert(now)) < WARM_UP
}

/// "5 min" or "1 h".
fn interval(tr: &Tr, minutes: u32) -> String {
    if minutes < 60 { tr.f("time_m", &[("m", &minutes.to_string())]) } else { tr.f("time_h", &[("h", &(minutes / 60).to_string())]) }
}

/// The place where the user goes on: the chat with the new bot.
fn chat_link(bot: &str, code: &str) -> String {
    format!("https://t.me/{bot}?start={code}")
}

impl App {
    /// "Nember Miner · my-pc": several computers can write to one chat.
    fn phone_name(&self) -> String {
        match conf::check_worker(&self.worker) {
            w if w.is_empty() => "Nember Miner".into(),
            w => format!("Nember Miner · {w}"),
        }
    }

    /// Writes an event into the history, and to the phone when it matters there.
    pub fn note(&mut self, what: &str) {
        self.history.event(now(), what);
        let wanted = if what == "block" { self.gconf.phone_blocks } else { self.gconf.phone_trouble && self.phone.tell(what, Instant::now()) };
        if !wanted || !self.phone.any() {
            return;
        }
        // the hour stands in the text: without the internet it can arrive much later
        let text = format!("{}\n{} {}", self.phone_name(), history::minute_text(now().minute as i64), self.tr.t(&format!("ev_{what}")));
        for p in &self.phone.posts {
            p.alert(text.clone());
        }
    }

    /// Called from `logic`, also while the window is minimized.
    pub fn phone_tick(&mut self) {
        if self.phone.looked.is_some_and(|t| t.elapsed() < Duration::from_millis(900)) {
            return;
        }
        self.phone.looked = Some(Instant::now());
        let stats = self.miner.as_ref().and_then(|m| m.stats.lock().unwrap().clone());
        self.watch_pool(stats.as_ref());
        let warming = warming_up(&mut self.phone.speed, stats.as_ref().map_or(0.0, |s| s.hashrate), Instant::now());
        if !self.gconf.phone_status {
            let last = format!("{}\n{}", self.phone_name(), self.tr.t("phone_status_off"));
            self.phone.posts.iter().for_each(|p| p.no_status(&last));
            return;
        }
        if !self.phone.any() {
            return;
        }
        let key = match self.state_key(stats.as_ref()) {
            "w_mining" if warming => "w_preparing",
            key => key,
        };
        let sign = match key {
            "w_mining" => "🟢",
            "state_stopped" | "state_failed" => "🔴",
            _ => "🟡",
        };
        let state = format!("{}\n{sign} {}", self.phone_name(), self.tr.t(key));
        let mut parts = Vec::new();
        if let Some(s) = &stats {
            let watts: f64 = s.devices.iter().map(|d| d.power_w).sum();
            let temp = s.devices.iter().map(|d| d.temp_c).max().unwrap_or(0);
            if s.hashrate > 0.0 && !warming {
                parts.push(format_hashrate(s.hashrate));
            }
            if temp > 0 {
                parts.push(format!("{temp} °C"));
            }
            if watts > 0.0 {
                parts.push(format!("{watts:.0} W"));
            }
        }
        let numbers = if parts.is_empty() { String::new() } else { format!("\n{}", parts.join(" · ")) };
        let text = format!("{state}{numbers}\n\n{}", self.tr.f("phone_every", &[("time", &interval(&self.tr, self.gconf.phone_minutes))]));
        for p in &self.phone.posts {
            p.status(&state, text.clone(), self.gconf.phone_minutes);
        }
    }

    /// The miner runs, but no pool answers it.
    fn watch_pool(&mut self, stats: Option<&miner::Stats>) {
        if self.miner.is_none() || stats.is_none_or(|s| s.connected) {
            self.phone.alone = None;
            return;
        }
        let (since, told) = *self.phone.alone.get_or_insert((Instant::now(), false));
        if !told && since.elapsed() >= NO_POOL {
            self.phone.alone = Some((since, true));
            self.note("no_pool");
        }
    }

    pub fn phone_close(&mut self) {
        let last = format!("{}\n🔴 {}", self.phone_name(), self.tr.t("ev_closed"));
        self.phone.posts.iter().for_each(|p| p.close(&last));
        let until = Instant::now() + GOODBYE;
        self.phone.posts.iter().for_each(|p| p.wait_closed(until));
    }

    pub fn settings_phone(&mut self, ui: &mut egui::Ui, tr: &Tr, act: &mut Act) {
        look::panel(ui, |ui| {
            look::caption(ui, &tr.t("phone"));
            look::note(ui, &tr.t("phone_under"), c::dim());
            for s in Service::ALL {
                look::divider(ui);
                self.service(ui, tr, act, s);
            }
            if !self.phone.any() {
                return;
            }
            for (key, under, on) in [
                ("phone_trouble", "phone_trouble_under", &mut self.gconf.phone_trouble),
                ("phone_blocks", "", &mut self.gconf.phone_blocks),
                ("phone_status", "phone_status_under", &mut self.gconf.phone_status),
            ] {
                look::divider(ui);
                let text = tr.t(key);
                let under = if under.is_empty() { String::new() } else { tr.t(under) };
                act.gui |= look::row(ui, &text, &under, |ui| look::switch(ui, on, &text).changed());
            }
            if self.gconf.phone_status {
                look::divider(ui);
                ui.label(tr.t("phone_minutes"));
                look::note(ui, &tr.t("phone_minutes_under"), c::dim());
                let items = notify::MINUTES.map(|m| (m == self.gconf.phone_minutes, None, interval(tr, m)));
                if let Some(i) = look::segments(ui, &items) {
                    self.gconf.phone_minutes = notify::MINUTES[i];
                    act.gui = true;
                }
            }
            look::divider(ui);
            look::note(ui, &tr.t("phone_silent"), c::dim());
        });
    }

    fn service(&mut self, ui: &mut egui::Ui, tr: &Tr, act: &mut Act, s: Service) {
        let (link, name) = (self.phone.post(s).link(), self.phone.post(s).name());
        let telegram = s == Service::Telegram;
        let topic = if telegram { Topic::Telegram } else { Topic::Discord };
        let busy = matches!(link, Link::Waiting | Link::Pair { .. });
        let form = self.phone.form == Some(s) && name.is_none() && !busy;
        look::row_tall(ui, 36.0, s.name(), name.as_deref().unwrap_or(""), |ui| {
            guide::ask(ui, tr, act, topic, 0, true);
            if name.is_none() && !busy && !form && look::small(ui, &tr.t("set_up"), false) {
                (self.phone.form, self.phone.wrong) = (Some(s), None);
                self.phone.typed.clear();
            }
        });
        if form {
            let label = ui.label(RichText::new(tr.t(if telegram { "tg_key" } else { "dc_url" })).color(c::dim())).id;
            let r = ui.add(look::field(&mut self.phone.typed).password(true).char_limit(2000)).labelled_by(label);
            let enter = r.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter));
            look::note(ui, &tr.t(if telegram { "tg_how" } else { "dc_how" }), c::dim());
            let mut go = enter;
            ui.horizontal_wrapped(|ui| {
                go |= look::small(ui, &tr.t("ha_connect"), true);
                if telegram && look::small(ui, &format!("{} ›", tr.t("tg_father")), false) {
                    platform::open_url(BOTFATHER);
                }
            });
            if go {
                match Secret::find(s, &self.phone.typed) {
                    Some(secret) => {
                        self.phone.wrong = None;
                        let hello = format!("{}\n{}", self.phone_name(), tr.t("phone_hello"));
                        self.phone.post(s).connect(secret, hello);
                    }
                    None => self.phone.wrong = Some((s, if telegram { "tg_key_bad" } else { "dc_url_bad" })),
                }
            }
        }
        if name.is_some() && self.phone.form == Some(s) {
            // it worked: the key is not kept in the window
            self.phone.form = None;
            self.phone.typed.clear();
        }
        if let Link::Pair { bot, code } = &link {
            ui.label(tr.f("tg_start", &[("bot", bot)]));
            ui.label(RichText::new(code).monospace().size(22.0));
        }
        let (text, color) = match (self.phone.wrong.filter(|w| w.0 == s), &link) {
            (Some((_, k)), _) => (k, c::alarm()),
            (None, Link::Off | Link::Pair { .. }) => ("", c::dim()),
            (None, Link::Waiting) => ("ha_waiting", c::amber()),
            (None, Link::Ok) if self.phone.post(s).sending() => ("phone_sending", c::amber()),
            (None, Link::Ok) => ("phone_ok", c::good()),
            (None, Link::Bad(f)) => {
                let k = match f {
                    Fail::NoAnswer | Fail::Wait(_) => "phone_no_answer",
                    Fail::Wrong if telegram => "tg_wrong",
                    Fail::Wrong => "dc_wrong",
                    Fail::Blocked => "tg_blocked",
                    Fail::Busy => "tg_busy",
                    Fail::Late => "tg_late",
                    Fail::NotSaved => "ha_key_failed",
                    Fail::NoMessage | Fail::TooOld | Fail::Other => "phone_other",
                };
                (k, c::alarm())
            }
        };
        if !text.is_empty() {
            look::note(ui, &tr.f(text, &[("name", s.name())]), color);
        }
        if name.is_none() && !busy {
            return;
        }
        ui.horizontal_wrapped(|ui| {
            if let Link::Pair { bot, code } = &link {
                if look::small(ui, &format!("{} ›", tr.t("tg_open")), true) {
                    platform::open_url(&chat_link(bot, code));
                }
            }
            if name.is_some() && look::small(ui, &tr.t("phone_test"), false) {
                self.phone.post(s).test(format!("{}\n{}", self.phone_name(), tr.t("phone_test_text")));
            }
            if look::small(ui, &tr.t(if busy { "phone_cancel" } else { "phone_forget" }), false) {
                let last = format!("{}\n{}", self.phone_name(), tr.t("phone_status_off"));
                self.phone.wrong = (!self.phone.post(s).forget(last)).then_some((s, "ha_forget_failed"));
            }
        });
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_same_trouble_is_told_once_an_hour() {
        let dir = std::env::temp_dir().join("nember-phone-none");
        let mut p = Phone::new(&dir, &egui::Context::default());
        let t = Instant::now();
        assert!(!p.any());
        assert!(p.tell("hot", t) && !p.tell("hot", t + AGAIN / 2) && p.tell("crash", t) && p.tell("hot", t + AGAIN));
        assert!(p.tell("failed", t) && p.tell("failed", t));
        // what the user or the clock does is not trouble
        for what in ["start", "stop", "hours_off", "cool", "closed", "block"] {
            assert!(!p.tell(what, t), "{what}");
        }
    }

    #[test]
    fn a_speed_is_told_when_the_card_is_warm() {
        let (mut since, t) = (None, Instant::now());
        assert!(!warming_up(&mut since, 0.0, t) && since.is_none());
        assert!(warming_up(&mut since, 38e3, t) && warming_up(&mut since, 9e6, t + WARM_UP / 2));
        assert!(!warming_up(&mut since, 15e6, t + WARM_UP));
        // the miner started again
        assert!(!warming_up(&mut since, 0.0, t + WARM_UP) && warming_up(&mut since, 38e3, t + WARM_UP * 2));
    }

    #[test]
    fn every_trouble_has_its_words_and_the_links_open() {
        let tr = Tr::load("en", Path::new("/nonexistent"));
        for what in ["failed", "switch_long", "crash", "hot", "no_temp", "frozen", "no_pool", "lost", "block", "closed"] {
            let key = format!("ev_{what}");
            assert_ne!(tr.t(&key), key);
        }
        assert!(platform::allowed_url(BOTFATHER) && platform::allowed_url(&chat_link("my_test_bot", "ABCD2345")));
        for bad in ["https://t.me/someone", "https://t.me/my_bot?start=a&b=c", "https://t.me/a/b?start=ABCD2345", "https://t.me/?start=ABCD2345"] {
            assert!(!platform::allowed_url(bad), "{bad}");
        }
    }
}
