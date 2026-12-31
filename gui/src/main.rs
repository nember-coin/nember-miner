// Copyright (c) 2026 Nember developers
// Distributed under the MIT software license, see the accompanying
// file LICENSE or http://www.opensource.org/licenses/mit-license.php.

//! Nember Miner: a small window around nember-miner. Address, pool, GPU load,
//! Start and Stop, the status, and the miner's own log for those who want it.
//! The miner itself is the unchanged command-line program; start-mining.bat
//! keeps working and shares the same settings file.

#![cfg_attr(windows, windows_subsystem = "windows")]

mod blocks;
mod chart;
mod conf;
mod guard;
mod guide;
mod heater;
mod history;
mod home;
mod homeassistant;
mod i18n;
mod icons;
mod look;
mod miner;
mod notify;
mod pages;
mod phone;
mod platform;
mod pools;
mod prices;
mod readings;
mod ring;
mod places;
mod scene;
mod schedule;
mod theme;
mod update;
mod web;
mod widget;

use conf::{AddressCheck, GuiConf, MinerConf, PUBLIC_POOL};
use eframe::egui::{self, Color32, CornerRadius, FontFamily, FontId, Margin, RichText, Stroke, TextStyle, Vec2};
use heater::{Cause, Gone, Heater, Why};
use history::Time;
use readings::{Home, Slot};
use i18n::{LANGS, Tr};
use miner::{LogBuf, Miner, StartError};
use pages::{Act, Page};
use pools::{Checker, Kind, Net, Pool, Status};
use schedule::{Change, Verdict, Week};
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};
use theme as c;
use update::Notice;

const GUI_VERSION: &str = env!("CARGO_PKG_VERSION");

const SITE: &str = "https://nember.org/";
const START_GUIDE: &str = "https://nember.org/docs/getting-started/";
const WALLET: &str = "https://nember.org/wallet";
const GUIDE: &str = "https://nember.org/docs/mining/";
const FAQ: &str = "https://nember.org/docs/faq/";
const FAQ_SAFETY: &str = "https://nember.org/docs/faq/#safety";
const EXPLORER: &str = "https://explorer.nember.org/";
const DISCORD: &str = "https://discord.gg/vwwNrSMNVs";

/// Settings from before the pages (0.2.0) have a small window; it opens large once.
const LAYOUT: u32 = 1;
const WINDOW: Vec2 = Vec2::new(1160.0, 760.0);
/// Small enough for a 1366×768 laptop at 125 % (about 614 points high); the pages scroll.
const MIN_HEIGHT: f32 = 520.0;
/// Room kept free for the Windows task bar when the window is fitted to the screen.
const TASKBAR: f32 = 48.0;

/// A card that was too hot when a rest began stays off at least this long. Its temperature
/// Automatic work waits this long for a mouse button to come up.
const HOLD: Duration = Duration::from_secs(30);
/// comes from the miner, so without the miner only time can tell.
const COOL_DOWN: Duration = Duration::from_secs(5 * 60);
/// Blocks come once a minute, and each one brings new work. A pool that stays connected
/// but sends nothing for this long is frozen; the miner itself does not notice that.
const NO_WORK: Duration = Duration::from_secs(if cfg!(feature = "test-hooks") { 40 } else { 15 * 60 });

fn main() -> eframe::Result {
    let autostart = std::env::args().any(|a| a == "--autostart");
    let exe_dir = std::env::current_exe().ok().and_then(|p| p.parent().map(Path::to_path_buf)).unwrap_or_else(|| PathBuf::from("."));
    let conf_dir = conf_dir(&exe_dir);
    // A new folder has no window settings yet: take the ones used last, if any.
    let (mut gconf, broken) = conf::load_gui_conf(&conf_dir, conf::memory_dir().as_deref());
    if gconf.language.is_empty() {
        // English on every computer; the first page and Settings offer the others.
        gconf.language = LANGS[0].code.into();
    }

    if gconf.layout < LAYOUT {
        (gconf.window_width, gconf.window_height, gconf.layout) = (WINDOW.x, WINDOW.y, LAYOUT);
    }

    let Some(single) = platform::single_instance() else {
        platform::message(&Tr::load(&gconf.language, &exe_dir).t("already_running"));
        return Ok(());
    };

    let icon = image::load_from_memory(include_bytes!("../assets/icon64.png")).ok().map(|i| {
        let i = i.to_rgba8();
        egui::IconData { width: i.width(), height: i.height(), rgba: i.into_raw() }
    });
    let mut viewport = egui::ViewportBuilder::default()
        .with_title("Nember Miner")
        .with_inner_size([gconf.window_width.clamp(420.0, 2600.0), gconf.window_height.clamp(MIN_HEIGHT, 1600.0)])
        .with_min_inner_size([420.0, MIN_HEIGHT]);
    if let Some(icon) = icon {
        viewport = viewport.with_icon(Arc::new(icon));
    }
    // Only the round widget is see-through, outside its circle.
    let options = eframe::NativeOptions { viewport: viewport.with_transparent(false), ..Default::default() };
    eframe::run_native("Nember Miner", options, Box::new(move |cc| Ok(Box::new(App::new(cc, exe_dir, conf_dir, gconf, autostart, broken, single)))))
}

/// Settings go next to the program. If that folder cannot be written
/// (for example Program Files), they go to the user's app data folder.
fn conf_dir(exe_dir: &Path) -> PathBuf {
    let probe = exe_dir.join(".nember-write-test");
    if std::fs::write(&probe, b"").is_ok() {
        let _ = std::fs::remove_file(&probe);
        return exe_dir.to_path_buf();
    }
    let d = conf::memory_dir().unwrap_or_else(|| exe_dir.join("Nember Miner"));
    let _ = std::fs::create_dir_all(&d);
    d
}

#[derive(PartialEq, Clone, Copy)]
enum PoolChoice {
    /// The launcher picks a pool that works.
    Auto,
    /// The user picked one from the list.
    Pick,
    /// host:port typed by the user.
    Own,
}

struct App {
    exe_dir: PathBuf,
    conf_dir: PathBuf,
    /// Where a copy of the last settings is kept (`%APPDATA%\Nember Miner`).
    mem_dir: Option<PathBuf>,
    /// The settings were filled in from that copy: say so until the user changes or starts.
    restored: bool,
    tr: Tr,
    gconf: GuiConf,
    address: String,
    pool_choice: PoolChoice,
    own_pool: String,
    worker: String,
    load: u8,
    saved_miner_conf: Option<MinerConf>,

    miner: Option<Miner>,
    log: Arc<Mutex<LogBuf>>,
    want_running: bool,
    falls: guard::Falls,
    /// How long this run of the miner has really mined.
    mined: Duration,
    /// It runs and does nothing, since when.
    quiet: Option<Instant>,
    /// How many times in a row the pool was changed because it sent no work.
    silences: u32,
    /// When `watch` was last here, and when the computer woke after a longer gap.
    looked: Instant,
    woke: Option<Instant>,
    /// The mouse button has been down since (see `follow_hours`).
    held: Option<Instant>,
    retry_at: Option<Instant>,
    failed: bool,
    start_error: Option<String>,
    /// A file the miner needs is not in the folder.
    missing: Option<String>,
    autostart_pending: bool,
    /// Frames left until the window is minimized after `--autostart`
    /// (a minimize sent before the window is shown is ignored by Windows).
    minimize_in: u8,
    /// The window was checked against the screen once (a saved or default size can be taller).
    fitted: bool,
    /// How many times the window was asked for its place. Wayland never tells it.
    fit_tries: u8,
    miner_version: Arc<Mutex<Option<String>>>,
    /// The settings could not be read, so when to mine is not known: the user has to say.
    conf_broken: bool,
    /// The start under way was asked for by the user, who sees at once if it fails.
    pressed: bool,
    /// Tells the update check to look now.
    look_now: std::sync::mpsc::Sender<()>,
    /// The card has mined without telling its temperature, since when.
    blind: Option<Instant>,
    /// That was noted already since the last Start.
    blind_told: bool,
    /// Written into the history when the miner has really started.
    start_event: Option<&'static str>,
    /// The version the user's eye was already called to.
    told: String,
    /// The hours before "Copy to every day" or another change of the whole week.
    week_before: Option<Vec<u32>>,
    notice: Arc<Mutex<Option<Notice>>>,
    page: Page,
    /// The button at the lower edge of a long page was pressed.
    go_down: bool,
    /// No address was saved when the program opened: ask for it first.
    first: bool,
    /// The day chosen on the History page, counted back from today.
    days_back: i64,
    history: history::Log,
    temps: history::Temps,
    /// When the card was last seen working.
    worked_at: Option<Instant>,
    /// The card's name from the last run.
    card_name: String,
    toast: Option<(String, bool, Instant)>,
    logo: Option<egui::TextureHandle>,
    autostart_on: bool,
    /// Windows starts this other copy of the program: ask which one it should be.
    autostart_ask: Option<PathBuf>,
    /// "Blocks found" from the explorer.
    blocks: blocks::Poller,
    recent: blocks::Recent,
    /// The block that was last written into the history.
    block_noted: Option<Instant>,
    /// Where the button "more below" stands, if not in the middle.
    more_x: Option<f32>,
    /// When the mouse or a key was last used in this window.
    last_input: Option<Instant>,
    scene: std::rc::Rc<std::cell::RefCell<scene::Scene>>,
    /// The guide that is open, and its step.
    guide: Option<(guide::Topic, usize)>,
    _single: platform::Single,
    /// A card is paused for heat right now (seen in `logic`, also while minimized).
    heat_now: bool,
    /// How many times that happened since the last Start.
    heat_pauses: u32,
    checker: Checker,
    /// The explorer's numbers for this frame.
    net: Net,
    /// The pools given to the running miner, first one first. Empty for the user's own pool.
    plan: Vec<&'static Pool>,
    /// A pool that stopped sending work, and since when it is avoided.
    frozen: Option<(&'static str, Instant)>,
    widget: Arc<Mutex<widget::Shared>>,
    /// Where the widget was when it was opened (see `widget::builder`).
    widget_start: Option<egui::Pos2>,

    /// Started by the user, but the set hours say rest: the miner is not running, and the
    /// clock is watched. Since when.
    resting: Option<Instant>,
    /// "Mine now for 1 hour" ends then.
    extra_until: Option<Instant>,
    /// The card was too hot when the rest began: do not start before this.
    cool_until: Option<Instant>,
    /// The hand on the ring where hours are chosen.
    hand: ring::Hand,
    /// The day on the first page: yesterday, today or tomorrow.
    view: i64,
    /// The day of the week chosen on the When page.
    week_day: usize,
    /// Accepted, rejected and seconds of this run of the miner, and of the runs before it
    /// since Start (a rest or a crash ends a run).
    run: (u64, u64, u64),
    earlier: (u64, u64, u64),
    awake: bool,
    heater: Heater,
    /// What the heater said last, and what it said when the rest began.
    verdict: Verdict,
    rest_verdict: Verdict,
    born: Instant,
    home: Home,
    home_edit: home::Edit,
    /// Alerts to the user's own Telegram or Discord.
    phone: phone::Phone,
    /// The question before closing is on screen.
    ask_close: bool,
    close_ok: bool,
}

impl App {
    fn new(cc: &eframe::CreationContext, exe_dir: PathBuf, conf_dir: PathBuf, mut gconf: GuiConf, autostart: bool, broken: bool, single: platform::Single) -> App {
        c::set_light(gconf.light);
        setup_style(&cc.egui_ctx);
        let tr = Tr::load(&gconf.language, &exe_dir);
        let mem_dir = conf::memory_dir();
        let mut mc = conf::read_miner_conf(&conf_dir).or_else(|| conf::read_miner_conf(&exe_dir));
        let mut restored = false;
        match &mc {
            // Remember this folder's settings as the last used ones.
            Some(c) => {
                if let Some(m) = &mem_dir {
                    if conf::read_last_miner_conf(m).as_ref() != Some(c) && conf::valid_address(&c.address) {
                        let _ = conf::write_last_miner_conf(m, c);
                    }
                }
            }
            // A new folder: fill in the last used settings and save them here,
            // so start-mining.bat in this folder uses them too.
            None => {
                if let Some(last) = mem_dir.as_deref().and_then(conf::read_last_miner_conf) {
                    if conf::write_miner_conf(&conf_dir, &last).is_ok() {
                        mc = Some(last);
                        restored = true;
                    }
                }
            }
        }
        // "Start with Windows" still starts a copy in another folder. When that copy is gone,
        // point it here; else the user is asked which one it should be.
        let elsewhere = platform::autostart_elsewhere();
        let autostart_moved = elsewhere.as_ref().is_some_and(|p| !p.is_file()) && platform::set_autostart(true);
        let autostart_ask = elsewhere.filter(|p| !autostart_moved && p.to_string_lossy() != gconf.autostart_left);
        let mc_or_default = mc.clone().unwrap_or_default();
        // nember-miner.conf wins: start-mining.bat may have written another pool there.
        let known = pools::by_host(&mc_or_default.pool);
        let (pool_choice, own_pool) = match known {
            // Nothing saved yet: a new user.
            _ if mc.is_none() => (PoolChoice::Auto, gconf.custom_pool.clone()),
            None => (PoolChoice::Own, mc_or_default.pool.clone()),
            Some(_) if gconf.pool_mode == "own" => (PoolChoice::Own, mc_or_default.pool.clone()),
            Some(_) if gconf.pool_mode == "auto" => (PoolChoice::Auto, gconf.custom_pool.clone()),
            // Also everyone from before 0.2.0: the pool stays the one they had.
            Some(p) => {
                gconf.pool_pick = p.id.to_string();
                gconf.pool_solo = p.kind == Kind::Solo;
                (PoolChoice::Pick, gconf.custom_pool.clone())
            }
        };
        let picture = |name: &str, png: &[u8]| {
            let i = image::load_from_memory(png).ok()?.to_rgba8();
            let size = [i.width() as usize, i.height() as usize];
            // mipmaps: the coin is drawn much smaller than its picture
            let how = egui::TextureOptions { mipmap_mode: Some(egui::TextureFilter::Linear), ..egui::TextureOptions::LINEAR };
            Some(cc.egui_ctx.load_texture(name, egui::ColorImage::from_rgba_unmultiplied(size, i.as_raw()), how))
        };
        let logo = picture("logo", include_bytes!("../assets/coin256.png"));
        let history = history::Log::load(mem_dir.as_deref().or(Some(&conf_dir)));
        let first = !matches!(conf::check_address(&mc_or_default.address), AddressCheck::Mainnet(_) | AddressCheck::Testnet(_));
        let miner_version = Arc::new(Mutex::new(None));
        let notice = Arc::new(Mutex::new(None));
        let (look_now, look_later) = std::sync::mpsc::channel::<()>();
        {
            let notice = notice.clone();
            let ctx = cc.egui_ctx.clone();
            let (mv, dir) = (miner_version.clone(), exe_dir.clone());
            let woken = look_later;
            std::thread::spawn(move || {
                let mut failed = 0;
                loop {
                    // asked again each time: the file may have been locked, or replaced
                    let v = miner::miner_version(&dir);
                    *mv.lock().unwrap() = v.clone();
                    ctx.request_repaint();
                    let file = update::fetch(GUI_VERSION);
                    if let Some(f) = &file {
                        *notice.lock().unwrap() = Some(update::decide(f, GUI_VERSION, v.as_deref()));
                        ctx.request_repaint();
                    }
                    let wait = if file.is_some() && v.is_some() {
                        failed = 0;
                        6 * 60
                    } else {
                        // often only the network that is not up yet when the computer has just started
                        failed += 1;
                        [1, 5, 30][(failed - 1).min(2)]
                    };
                    if let Err(std::sync::mpsc::RecvTimeoutError::Disconnected) = woken.recv_timeout(guard::spread(Duration::from_secs(wait * 60))) {
                        return;
                    }
                }
            });
        }
        let blocks = {
            let ctx = cc.egui_ctx.clone();
            blocks::Poller::new(GUI_VERSION, move || ctx.request_repaint())
        };
        let checker = {
            let ctx = cc.egui_ctx.clone();
            Checker::new(GUI_VERSION, move || ctx.request_repaint())
        };
        let home = {
            let ctx = cc.egui_ctx.clone();
            Home::new(GUI_VERSION, move || ctx.request_repaint())
        };
        let home_edit = home::Edit::load(mem_dir.as_deref().unwrap_or(&conf_dir), &gconf.home.url);
        let phone = phone::Phone::new(mem_dir.as_deref().unwrap_or(&conf_dir), &cc.egui_ctx);
        let ppp = cc.egui_ctx.pixels_per_point();
        let widget_start = match (gconf.widget_x, gconf.widget_y) {
            // The monitor it was on may be gone.
            (Some(x), Some(y)) if platform::on_screen(((x + 40.0) * ppp) as i32, ((y + 20.0) * ppp) as i32) => Some(egui::pos2(x, y)),
            _ => None,
        };
        // The test build can be built with a fixed zoom, to check the layout at 150 % and 200 %.
        #[cfg(feature = "test-hooks")]
        if let Some(z) = option_env!("NEMBER_GUI_TEST_ZOOM").and_then(|z| z.parse::<f32>().ok()) {
            cc.egui_ctx.set_zoom_factor(z);
        }
        let toast = autostart_moved.then(|| (tr.t("autostart_moved"), false, Instant::now()));
        App {
            mem_dir,
            restored,
            missing: miner::missing_file(&exe_dir),
            exe_dir,
            conf_dir,
            tr,
            address: mc_or_default.address.clone(),
            pool_choice,
            own_pool,
            worker: mc_or_default.worker.clone(),
            load: mc_or_default.load,
            saved_miner_conf: mc,
            gconf,
            miner: None,
            log: Arc::new(Mutex::new(LogBuf::default())),
            want_running: false,
            falls: guard::Falls::default(),
            mined: Duration::ZERO,
            quiet: None,
            silences: 0,
            looked: Instant::now(),
            woke: None,
            held: None,
            retry_at: None,
            failed: false,
            start_error: None,
            // with lost settings the card could work when it must not
            autostart_pending: autostart && !broken,
            minimize_in: if autostart && !broken { 3 } else { 0 },
            fitted: false,
            fit_tries: 0,
            miner_version,
            conf_broken: broken,
            pressed: false,
            look_now,
            blind: None,
            blind_told: false,
            start_event: None,
            told: String::new(),
            week_before: None,
            notice,
            page: Page::Today,
            go_down: false,
            first,
            days_back: 0,
            history,
            temps: history::Temps::new(),
            worked_at: None,
            card_name: String::new(),
            toast,
            logo,
            autostart_on: platform::autostart_enabled(),
            autostart_ask,
            blocks,
            recent: blocks::Recent::default(),
            block_noted: None,
            more_x: None,
            last_input: Some(Instant::now()),
            scene: Default::default(),
            guide: None,
            _single: single,
            heat_now: false,
            heat_pauses: 0,
            checker,
            net: Net::default(),
            plan: Vec::new(),
            frozen: None,
            widget: Arc::default(),
            widget_start,
            resting: None,
            extra_until: None,
            cool_until: None,
            hand: ring::Hand::default(),
            view: 0,
            week_day: now().clock().day,
            run: (0, 0, 0),
            earlier: (0, 0, 0),
            awake: false,
            heater: Heater::default(),
            verdict: Verdict::Always,
            rest_verdict: Verdict::Always,
            born: Instant::now(),
            home,
            home_edit,
            phone,
            ask_close: false,
            close_ok: false,
        }
    }

    fn cause(&self) -> Cause {
        Cause::from_saved(&self.gconf.mine_when)
    }

    /// Mining only at set hours?
    fn at_hours(&self) -> bool {
        self.cause() == Cause::Hours
    }

    /// Does the program start and stop the card by itself?
    fn automatic(&self) -> bool {
        self.cause() != Cause::Always || self.gconf.home.room_limit
    }

    fn week(&self) -> Week {
        Week::from_saved(&self.gconf.mine_hours)
    }

    fn verdict(&self) -> Verdict {
        self.verdict
    }

    /// Asks the heater anew, with what the clock and the sensors say now.
    fn look(&mut self) {
        let extra = self.extra_until.is_some_and(|t| Instant::now() < t);
        let base = schedule::decide(self.at_hours().then(|| self.week()).as_ref(), now().clock(), extra);
        let t = self.born.elapsed().as_secs_f64() * time_scale();
        self.verdict = self.heater.look(t, &self.rules(), &self.seen(), base, extra);
    }

    fn cooling(&self) -> bool {
        self.cool_until.is_some_and(|t| Instant::now() < t)
    }

    /// Minutes left of "Mine now for 1 hour".
    fn extra_left(&self) -> u64 {
        self.extra_until.map_or(0, |t| (t.saturating_duration_since(Instant::now()).as_secs_f64() * time_scale() / 60.0).ceil() as u64)
    }

    /// The classic window opens and closes a console each time, so it does not go with set hours.
    fn classic(&self) -> bool {
        platform::CLASSIC_SUPPORTED && self.gconf.classic_window && !self.automatic()
    }

    /// Shares and time since Start, over every rest and restart.
    fn since_start(&self) -> (u64, u64, u64) {
        (self.earlier.0 + self.run.0, self.earlier.1 + self.run.1, self.earlier.2 + self.run.2)
    }

    fn end_run(&mut self) {
        self.earlier = self.since_start();
        self.run = (0, 0, 0);
    }

    /// "22:00", or "Sat 0:00" when it is more than a day away.
    fn change_text(&self, tr: &Tr, c: Change) -> String {
        let hour = format!("{}:00", c.at.hour);
        if c.within_a_day { hour } else { format!("{} {hour}", tr.t(&format!("day_{}", c.at.day + 1))) }
    }

    /// The test build shows the page whose number is in this file, for the pictures.
    #[cfg(feature = "test-hooks")]
    fn test_page(&mut self) {
        let n = std::env::var("NEMBER_GUI_TEST_PAGE").ok().and_then(|f| std::fs::read_to_string(f).ok()).and_then(|t| t.trim().parse::<usize>().ok());
        if let Some(p) = n.and_then(|n| Page::ALL.get(n)) {
            self.page = p.0;
        }
    }

    /// Starts and stops the miner as the heater says. Does nothing unless the user (or
    /// autostart) pressed Start; after Stop or a lasting error nothing starts by itself.
    fn follow_hours(&mut self, ctx: &egui::Context) {
        self.look();
        if !self.want_running {
            (self.resting, self.held) = (None, None);
            return;
        }
        // Hours are being marked, or a slider is on its way past other values: wait until the button is up.
        // Not for ever: Windows can lose the release of a button, and the hours still count.
        if self.hand.drag.is_some() || ctx.input(|i| i.pointer.any_down()) {
            if self.held.get_or_insert_with(Instant::now).elapsed() < HOLD {
                return;
            }
        } else {
            self.held = None;
        }
        let verdict = self.verdict();
        let work = verdict.works() && !self.cooling();
        if work && self.resting.is_some() {
            if self.valid_conf().is_some() {
                self.resting = None;
                let event = match (verdict, self.rest_verdict) {
                    (Verdict::Extra, _) => "extra",
                    (_, Verdict::Auto(_, Why::RoomWarm { .. })) => "room_on",
                    _ => match self.cause() {
                        Cause::Always => "start",
                        Cause::Hours => "hours_on",
                        Cause::Solar => "sun_on",
                        Cause::Price => "price_on",
                        Cause::Switch => "switch_on",
                    },
                };
                self.start_event = Some(event);
                self.start(ctx);
            }
        } else if !work && self.resting.is_none() {
            self.rest(match (verdict, self.cause()) {
                (Verdict::Auto(_, Why::RoomWarm { .. }), _) => "room_off",
                (Verdict::Auto(_, Why::Lost(..)), _) => "lost",
                (Verdict::Auto(_, Why::SwitchLong { .. }), _) => "switch_long",
                (_, Cause::Solar) => "sun_off",
                (_, Cause::Price) => "price_off",
                (_, Cause::Switch) => "switch_off",
                _ => "hours_off",
            });
        }
    }

    fn rest(&mut self, event: &str) {
        self.note(event);
        if self.heat_now {
            self.cool_until = Some(Instant::now() + COOL_DOWN);
        }
        if let Some(m) = self.miner.take() {
            m.stop();
        }
        self.end_run();
        self.retry_at = None;
        self.start_event = None;
        self.resting = Some(Instant::now());
        self.rest_verdict = self.verdict;
        self.log.lock().unwrap().push("--- resting ---".into());
    }

    fn kind(&self) -> Kind {
        if self.gconf.pool_solo { Kind::Solo } else { Kind::Shared }
    }

    fn avoided(&self) -> Option<&'static str> {
        self.frozen.filter(|(_, t)| t.elapsed() < pools::AVOID).map(|(id, _)| id)
    }

    fn ranked(&self, kind: Kind) -> Vec<&'static Pool> {
        pools::ranked(kind, &self.net, &|id| self.checker.status(id), &self.gconf.pool_last, self.avoided())
    }

    /// The pool a Start would use; None for the user's own pool.
    fn chosen(&self) -> Option<&'static Pool> {
        match self.pool_choice {
            PoolChoice::Auto => self.ranked(self.kind()).first().copied(),
            PoolChoice::Pick => {
                let p = pools::by_id(&self.gconf.pool_pick)?;
                if self.net.off(p) { self.ranked(p.kind).first().copied() } else { Some(p) }
            }
            PoolChoice::Own => None,
        }
    }

    /// The user's pool has been closed: that one, and the one used instead.
    fn closed_pool(&self) -> Option<(&'static Pool, &'static Pool)> {
        let p = pools::by_id(&self.gconf.pool_pick).filter(|p| self.pool_choice == PoolChoice::Pick && self.net.off(p))?;
        Some((p, self.chosen()?))
    }

    fn pool_text(&self) -> String {
        match self.pool_choice {
            PoolChoice::Own => self.own_pool.clone(),
            _ => self.chosen().map(|p| p.host.to_string()).unwrap_or_default(),
        }
    }

    /// The first pool and its backups for the next start.
    fn make_plan(&self) -> Vec<&'static Pool> {
        let Some(first) = self.chosen() else { return Vec::new() };
        let mut plan = pools::plan(first, &self.ranked(first.kind), self.pool_choice == PoolChoice::Auto || self.gconf.pool_backup);
        // The user's pool froze: let a backup go first for now.
        if plan.len() > 1 && self.avoided() == Some(first.id) {
            plan.rotate_left(1);
        }
        plan
    }

    /// The pool the miner says it is using now.
    fn pool_in_use(&self, stats: Option<&miner::Stats>) -> Option<&'static Pool> {
        stats.and_then(|s| pools::by_uri(&s.uri)).filter(|p| self.plan.contains(p)).or(self.plan.first().copied())
    }

    /// The pool stays connected but sends no work: start again with another one.
    fn watch_frozen(&mut self, ctx: &egui::Context) {
        let Some(m) = &self.miner else { return };
        // In the classic window the log, and so the jobs, are not seen here.
        if m.classic || !m.stats.lock().unwrap().as_ref().is_some_and(|s| s.connected) {
            return;
        }
        let job = self.log.lock().unwrap().last_job.map_or(m.started, |j| j.max(m.started));
        // this pool has sent work for a good while
        if job.duration_since(m.started) > NO_WORK {
            self.silences = 0;
        }
        // While the computer slept no pool could send anything.
        let last = job.max(self.woke.unwrap_or(job));
        let patience = guard::patience(NO_WORK, self.silences);
        if last.elapsed() < patience {
            return;
        }
        let stats = m.stats.lock().unwrap().clone();
        self.frozen = self.pool_in_use(stats.as_ref()).map(|p| (p.id, Instant::now()));
        self.log.lock().unwrap().push(format!("--- no new work from the pool for {} minutes: starting again ---", patience.as_secs().div_ceil(60)));
        self.silences += 1;
        self.note("frozen");
        if let Some(m) = self.miner.take() {
            m.stop();
        }
        self.end_run();
        self.start(ctx);
    }

    /// The miner runs, but gives no status or calculates nothing, and does not say why.
    fn watch_quiet(&mut self) {
        let Some(m) = &self.miner else {
            self.quiet = None;
            return;
        };
        if m.classic || !guard::quiet(m.stats.lock().unwrap().as_ref()) {
            self.quiet = None;
            return;
        }
        let since = *self.quiet.get_or_insert_with(Instant::now);
        if since.max(self.woke.unwrap_or(since)).elapsed() < guard::QUIET {
            return;
        }
        self.quiet = None;
        self.log.lock().unwrap().push(format!("--- the miner has not worked for {} minutes: starting again ---", guard::QUIET.as_secs().div_ceil(60)));
        if let Some(m) = self.miner.take() {
            m.stop();
        }
        self.fell("frozen");
    }

    /// The miner has stopped and nobody asked it to: start it again after a while, or give up.
    fn fell(&mut self, event: &str) {
        self.end_run();
        let worked = std::mem::take(&mut self.mined);
        let fatal = self.log.lock().unwrap().hint.is_some_and(|h| h.fatal());
        let wait = if self.want_running && !fatal { self.falls.fell(Instant::now(), worked) } else { None };
        match wait {
            Some(w) => {
                self.retry_at = Some(Instant::now() + w);
                self.note(event);
            }
            None => self.give_up(),
        }
    }

    fn give_up(&mut self) {
        self.want_running = false;
        self.retry_at = None;
        self.start_event = None;
        self.failed = true;
        self.note("failed");
    }

    /// The settings as they would be saved, or None while something is not valid.
    fn valid_conf(&self) -> Option<MinerConf> {
        let address = match conf::check_address(&self.address) {
            AddressCheck::Mainnet(a) => a,
            AddressCheck::Testnet(a) if self.pool_choice == PoolChoice::Own => a,
            _ => return None,
        };
        let pool = conf::check_pool(&self.pool_text())?;
        Some(MinerConf { address, pool, worker: conf::check_worker(&self.worker), load: self.load })
    }

    fn save_miner_conf(&mut self) {
        let Some(c) = self.valid_conf() else { return };
        if self.saved_miner_conf.as_ref() == Some(&c) {
            return;
        }
        match conf::write_miner_conf(&self.conf_dir, &c) {
            Ok(()) => {
                if let Some(m) = &self.mem_dir {
                    let _ = conf::write_last_miner_conf(m, &c);
                }
                self.saved_miner_conf = Some(c);
                self.toast(self.tr.t("settings_saved"), false);
            }
            Err(e) => self.toast(self.tr.f("settings_not_saved", &[("error", &e.to_string())]), true),
        }
    }

    fn save_gui_conf(&mut self) {
        // Else the next start would find good settings that the user never chose.
        if self.conf_broken {
            return;
        }
        if let Some(m) = &self.mem_dir {
            let _ = conf::write_last_gui_conf(m, &self.gconf);
        }
        if let Err(e) = conf::write_gui_conf(&self.conf_dir, &self.gconf) {
            self.toast(self.tr.f("settings_not_saved", &[("error", &e.to_string())]), true);
        }
    }

    fn toast(&mut self, text: String, bad: bool) {
        self.toast = Some((text, bad, Instant::now()));
    }

    /// A Start by the user or by autostart (not a retry after a crash): counts from here.
    fn begin_session(&mut self, ctx: &egui::Context, event: &'static str) {
        self.falls.clear();
        self.silences = 0;
        (self.blind, self.blind_told) = (None, false);
        self.blocks.start_session();
        self.first = false;
        self.heat_now = false;
        self.heat_pauses = 0;
        self.run = (0, 0, 0);
        self.earlier = (0, 0, 0);
        self.extra_until = None;
        self.cool_until = None;
        self.heater.fresh();
        self.look();
        // A missing miner is said now, not in the middle of the night.
        if self.verdict().works() || miner::missing_file(&self.exe_dir).is_some() {
            self.start_event = Some(event);
            self.pressed = event == "start";
            self.start(ctx);
            self.pressed = false;
        } else {
            self.save_miner_conf();
            self.restored = false;
            self.start_error = None;
            self.failed = false;
            self.missing = None;
            self.log.lock().unwrap().hint = None;
            self.plan = self.make_plan();
            self.want_running = true;
            self.rest(if self.at_hours() { "waits" } else { "waits_auto" });
        }
    }

    fn start(&mut self, ctx: &egui::Context) {
        let Some(c) = self.valid_conf() else {
            // Changed to something that cannot work while the miner was to be started again.
            // Without a word nobody would know that nothing is mined.
            if self.want_running {
                self.give_up();
            }
            return;
        };
        self.restored = false;
        self.mined = Duration::ZERO;
        self.save_miner_conf();
        self.start_error = None;
        self.failed = false;
        self.missing = None;
        {
            let mut log = self.log.lock().unwrap();
            log.hint = None;
            log.last_job = None;
            log.push(format!("--- Nember Miner GUI {GUI_VERSION}: start ---"));
        }
        let port = Miner::api_port();
        self.plan = self.make_plan();
        let targets: Vec<(&str, &str)> = if self.plan.is_empty() { vec![(c.pool.as_str(), "")] } else { self.plan.iter().map(|p| (p.host, p.password)).collect() };
        let args = conf::miner_args(&c, &targets, port, self.classic());
        if self.pool_choice == PoolChoice::Auto {
            if let Some(p) = self.plan.first().filter(|p| p.id != self.gconf.pool_last) {
                self.gconf.pool_last = p.id.to_string();
                self.save_gui_conf();
            }
        }
        let ctx2 = ctx.clone();
        match Miner::start(&self.exe_dir, &args, port, self.classic(), self.log.clone(), move || ctx2.request_repaint()) {
            Ok(m) => {
                self.miner = Some(m);
                self.want_running = true;
                self.retry_at = None;
                if let Some(event) = self.start_event.take() {
                    self.note(event);
                }
            }
            Err(StartError::Missing(file)) => {
                self.missing = Some(file);
                self.not_started();
            }
            Err(StartError::Spawn(e)) => {
                self.start_error = Some(self.tr.f("hint_start_failed", &[("error", &e)]));
                self.not_started();
            }
        }
    }

    /// The file could not be started. An antivirus may hold it for a moment, and at night nobody
    /// is there to press Start again: try a few times. The user who just pressed Start is told at once.
    fn not_started(&mut self) {
        let pressed = self.pressed;
        if !pressed {
            match self.falls.fell(Instant::now(), Duration::ZERO) {
                Some(w) => (self.retry_at, self.want_running) = (Some(Instant::now() + w), true),
                None => self.give_up(),
            }
            return;
        }
        self.start_event = None;
        self.retry_at = None;
        self.want_running = false;
    }

    /// Calls the user's eye when the window is not in front: the taskbar button lights up.
    fn call(&mut self, ctx: &egui::Context) {
        let new = match &*self.notice.lock().unwrap() {
            Some(Notice::New { version, .. } | Notice::Important { version, .. }) => version.clone(),
            _ => String::new(),
        };
        let bad = self.failed || self.conf_broken;
        let now = format!("{new} {bad}");
        if now != self.told {
            self.told = now;
            if bad || !new.is_empty() {
                let how = if bad { egui::UserAttentionType::Critical } else { egui::UserAttentionType::Informational };
                ctx.send_viewport_cmd(egui::ViewportCommand::RequestUserAttention(how));
            }
        }
    }

    fn stop(&mut self) {
        self.want_running = false;
        self.retry_at = None;
        self.falls.clear();
        self.failed = false;
        self.start_event = None;
        self.extra_until = None;
        self.cool_until = None;
        let rested = self.resting.take().is_some();
        if let Some(m) = self.miner.take() {
            m.stop();
        } else if !rested {
            return;
        }
        {
            self.log.lock().unwrap().push("--- stopped ---".into());
        }
    }

    /// Notices when the miner stopped by itself and tries again a few times.
    fn watch(&mut self, ctx: &egui::Context) {
        let t = Instant::now();
        if guard::slept(std::mem::replace(&mut self.looked, t), t) {
            self.woke = Some(t);
        }
        if let Some(s) = self.miner.as_ref().and_then(|m| m.stats.lock().unwrap().clone()) {
            self.history.shares(now(), s.accepted.saturating_sub(self.run.0), s.rejected.saturating_sub(self.run.1));
            self.run = (s.accepted, s.rejected, s.runtime_s);
        }
        if let Some(m) = &mut self.miner {
            if let Some(code) = m.exited() {
                self.miner = None;
                self.log.lock().unwrap().push(format!("--- the miner stopped (exit code {code}) ---"));
                self.fell("crash");
            }
        }
        self.follow_hours(ctx);
        if let Some(t) = self.retry_at {
            if Instant::now() >= t && self.want_running {
                self.retry_at = None;
                self.start(ctx);
            }
        }
        self.watch_quiet();
        self.watch_frozen(ctx);
        // Counts pauses for heat, so a user who was away still learns about them.
        let hot = self.miner.as_ref().is_some_and(|m| m.stats.lock().unwrap().as_ref().is_some_and(|s| s.devices.iter().any(|d| d.overheated())));
        if hot && !self.heat_now {
            self.heat_pauses += 1;
            self.note("hot");
            self.log.lock().unwrap().push(format!("--- the card reached {} °C: mining paused until it cools to {} °C ---", miner::HOT_C, miner::COOL_C));
        } else if !hot && self.heat_now && self.miner.is_some() {
            self.note("cool");
            self.log.lock().unwrap().push("--- the card has cooled: mining again ---".into());
        }
        self.heat_now = hot;
        if self.autostart_pending {
            self.autostart_pending = false;
            if self.valid_conf().is_some() {
                self.begin_session(ctx, "autostart");
            }
        }
    }

    /// Writes down the time the card works and its temperature. Called at least once a second
    /// while mining, also when the window is minimized.
    fn note_work(&mut self) {
        let t = Instant::now();
        let stats = self.miner.as_ref().and_then(|m| m.stats.lock().unwrap().clone());
        let works = stats.as_ref().filter(|s| s.connected && s.hashrate > 0.0 && !s.devices.iter().all(|d| d.paused.is_some()));
        if let Some(s) = works {
            // a longer break means the computer slept
            if let Some(d) = self.worked_at.map(|w| t.duration_since(w)).filter(|d| *d < Duration::from_secs(10)) {
                self.mined += d;
                self.history.work(now(), d.as_secs_f64() * time_scale(), s.devices.iter().map(|d| d.power_w).sum());
            }
        }
        // no temperature: the miner's own pause for heat (Farm.cpp) cannot work either
        let blind = works.is_some_and(|s| s.devices.iter().any(|d| d.temp_c == 0 && d.hashrate > 0.0));
        self.blind = blind.then(|| self.blind.unwrap_or(t));
        if self.is_blind() && !std::mem::replace(&mut self.blind_told, true) {
            self.note("no_temp");
        }
        let watts: f64 = works.map_or(0.0, |s| s.devices.iter().map(|d| d.power_w).sum());
        if watts > 1.0 {
            (self.gconf.home.card_w, self.gconf.home.card_measured) = (watts.round(), true);
        }
        self.worked_at = works.map(|_| t);
        let temp = stats.as_ref().and_then(|s| s.devices.iter().map(|d| d.temp_c).max()).filter(|t| *t > 0);
        self.temps.add(t, hour_length(), temp);
        match stats.as_ref().map(|s| &s.devices[..]) {
            Some([d]) => self.card_name = short_gpu(&d.name),
            Some([_, _, ..]) => self.card_name.clear(),
            _ => {}
        }
        self.history.save_sometimes();
    }

    /// The Pool page shows whether each pool answers. Not while mining, and not for a user
    /// with an own pool: then the others are left alone.
    fn asks_all_pools(&self) -> bool {
        self.pool_choice == PoolChoice::Pick || (self.pool_choice == PoolChoice::Auto && self.page == Page::Pool && !self.running())
    }

    /// The user's address in the explorer.
    fn explorer(&self) -> String {
        match conf::check_address(&self.address) {
            AddressCheck::Mainnet(a) => format!("{EXPLORER}address/{a}"),
            _ => EXPLORER.to_string(),
        }
    }

    /// The default size does not fit every screen (a 1366×768 laptop has about 728
    /// pixels above the task bar, fewer points at 125 %). Once the screen size is known, make the
    /// window shorter and move it up so the title bar and the bottom stay on screen.
    fn fit_to_screen(&mut self, ctx: &egui::Context) {
        if self.fitted {
            return;
        }
        let v = ctx.input(|i| i.viewport().clone());
        let (Some(monitor), Some(outer), Some(inner)) = (v.monitor_size, v.outer_rect, v.inner_rect) else {
            // a minimized window tells its place once it is opened
            self.fit_tries += u8::from(v.minimized != Some(true));
            if self.fit_tries < 20 {
                ctx.request_repaint_after(Duration::from_millis(100));
            } else {
                self.fitted = true;
            }
            return;
        };
        self.fitted = true;
        // The place is counted from the first screen's corner; on another screen only the size is.
        let room = Vec2::new(monitor.x, monitor.y - TASKBAR);
        let first = outer.left() >= -20.0 && outer.left() < monitor.x && outer.top() >= -20.0 && outer.top() < monitor.y;
        let too_big = outer.width() > room.x || outer.height() > room.y;
        if !too_big && (!first || (outer.right() <= room.x && outer.bottom() <= room.y)) {
            return;
        }
        let frame = outer.size() - inner.size();
        let size = (room - frame).min(inner.size()).max(Vec2::new(420.0, MIN_HEIGHT));
        ctx.send_viewport_cmd(egui::ViewportCommand::InnerSize(size));
        if first {
            let at = (room - size - frame).max(Vec2::ZERO).min(outer.min.to_vec2().max(Vec2::ZERO));
            ctx.send_viewport_cmd(egui::ViewportCommand::OuterPosition(at.to_pos2()));
        }
    }

    fn running(&self) -> bool {
        self.miner.is_some() || self.retry_at.is_some() || self.resting.is_some()
    }
}

fn setup_style(ctx: &egui::Context) {
    let mut fonts = egui::FontDefinitions::default();
    fonts.font_data.insert("inter".into(), Arc::new(egui::FontData::from_static(include_bytes!("../assets/Inter-Regular.ttf"))));
    fonts.font_data.insert("inter-medium".into(), Arc::new(egui::FontData::from_static(include_bytes!("../assets/Inter-Medium.ttf"))));
    fonts.font_data.insert("head".into(), Arc::new(egui::FontData::from_static(include_bytes!("../assets/SpaceGrotesk-Medium.ttf"))));
    fonts.families.get_mut(&FontFamily::Proportional).unwrap().insert(0, "inter".into());
    let mut medium = vec!["inter-medium".to_string()];
    medium.extend(fonts.families[&FontFamily::Proportional].iter().cloned());
    fonts.families.insert(FontFamily::Name("medium".into()), medium);
    let mut head = vec!["head".to_string()];
    head.extend(fonts.families[&FontFamily::Proportional].iter().cloned());
    fonts.families.insert(FontFamily::Name("head".into()), head);
    ctx.set_fonts(fonts);

    ctx.all_styles_mut(|s| {
        s.text_styles = [
            (TextStyle::Small, FontId::proportional(12.0)),
            (TextStyle::Body, FontId::proportional(15.0)),
            (TextStyle::Button, FontId::proportional(14.5)),
            (TextStyle::Heading, FontId::new(19.0, FontFamily::Name("head".into()))),
            (TextStyle::Monospace, FontId::monospace(12.0)),
        ]
        .into();
        s.spacing.item_spacing = Vec2::new(8.0, 8.0);
        s.spacing.button_padding = Vec2::new(14.0, 7.0);
        s.spacing.interact_size.y = 36.0;
        s.animation_time = if platform::animations() { 0.15 } else { 0.0 };
    });
    colors(ctx);
}

/// The dark or the light look, also for what egui draws itself.
fn colors(ctx: &egui::Context) {
    let rgb = |c: egui::Color32| [c.r(), c.g(), c.b()];
    platform::title_bar(c::light(), rgb(c::back()), rgb(c::ink()));
    ctx.set_theme(if c::light() { egui::Theme::Light } else { egui::Theme::Dark });
    ctx.all_styles_mut(|s| {
        let v = &mut s.visuals;
        *v = if c::light() { egui::Visuals::light() } else { egui::Visuals::dark() };
        v.panel_fill = c::back();
        v.window_fill = c::panel();
        v.window_stroke = Stroke::new(1.0, c::line());
        v.extreme_bg_color = c::panel();
        v.faint_bg_color = c::panel();
        v.override_text_color = Some(c::ink());
        v.hyperlink_color = c::link();
        v.selection.bg_fill = c::GLOW.linear_multiply(if c::light() { 0.3 } else { 0.5 });
        v.selection.stroke = Stroke::new(1.0, c::GLOW);
        v.handle_shape = egui::style::HandleShape::Circle;
        v.widgets.noninteractive.bg_stroke = Stroke::new(1.0, c::line());
        v.widgets.noninteractive.fg_stroke = Stroke::new(1.0, c::ink());
        for w in [&mut v.widgets.inactive, &mut v.widgets.hovered, &mut v.widgets.active, &mut v.widgets.open] {
            w.corner_radius = CornerRadius::same(12);
            w.fg_stroke = Stroke::new(1.0, c::ink());
            w.bg_stroke = Stroke::new(1.0, c::edge());
            (w.bg_fill, w.weak_bg_fill) = (c::rest(), c::hover());
        }
        v.widgets.inactive.weak_bg_fill = c::panel();
        v.widgets.hovered.bg_stroke = Stroke::new(1.0, c::ink());
        v.widgets.active.bg_stroke = Stroke::new(1.5, c::ink());
        v.text_edit_bg_color = Some(c::panel());
        v.window_corner_radius = CornerRadius::same(12);
        v.menu_corner_radius = CornerRadius::same(12);
    });
}

fn format_hashrate(h: f64) -> String {
    if h >= 1e9 {
        format!("{:.2} GH/s", h / 1e9)
    } else if h >= 1e6 {
        format!("{:.2} MH/s", h / 1e6)
    } else if h >= 1e3 {
        format!("{:.1} kH/s", h / 1e3)
    } else {
        format!("{h:.0} H/s")
    }
}

/// "NVIDIA GeForce RTX 3050 8.00 GB" → "RTX 3050".
fn short_gpu(name: &str) -> String {
    let mut words: Vec<&str> = name.split_whitespace().filter(|w| !matches!(*w, "NVIDIA" | "GeForce" | "AMD" | "Radeon(TM)" | "Radeon")).collect();
    if words.len() >= 2 && words[words.len() - 1] == "GB" {
        words.truncate(words.len() - 2);
    }
    let s = words.join(" ");
    if s.is_empty() { name.to_string() } else { s }
}

impl eframe::App for App {
    /// Every page paints its own ground; outside the round widget nothing is to be seen.
    fn clear_color(&self, _: &egui::Visuals) -> [f32; 4] {
        [0.0; 4]
    }

    /// Tests send mouse messages while the real pointer is elsewhere, and Windows answers each
    /// of them with "the pointer has left".
    #[cfg(feature = "test-hooks")]
    fn raw_input_hook(&mut self, _: &egui::Context, raw: &mut egui::RawInput) {
        raw.events.retain(|e| !matches!(e, egui::Event::PointerGone));
    }

    /// Runs also while the window is minimized (then nothing is drawn):
    /// keeps an eye on the miner and asks to run again once a second while it works.
    fn logic(&mut self, ctx: &egui::Context, _frame: &mut eframe::Frame) {
        if self.minimize_in > 0 {
            self.minimize_in -= 1;
            if self.minimize_in == 0 {
                ctx.send_viewport_cmd(egui::ViewportCommand::Minimized(true));
            } else {
                ctx.request_repaint_after(Duration::from_millis(100));
            }
        }
        self.fit_to_screen(ctx);
        self.net = self.checker.net();
        self.home.set(self.home_setup());
        self.watch(ctx);
        #[cfg(feature = "test-hooks")]
        self.test_page();
        self.note_work();
        if let Some((t, _, _)) = self.blocks.state().new_block.filter(|b| self.block_noted != Some(b.0)) {
            self.block_noted = Some(t);
            self.note("block");
        }
        self.phone_tick();
        self.call(ctx);
        self.log.lock().unwrap().watched = self.page == Page::Log;
        // Closing also ends the set hours, which is easy to forget while the card rests.
        if ctx.input(|i| i.viewport().close_requested()) && self.automatic() && self.want_running && !self.close_ok {
            ctx.send_viewport_cmd(egui::ViewportCommand::CancelClose);
            ctx.send_viewport_cmd(egui::ViewportCommand::Minimized(false));
            ctx.send_viewport_cmd(egui::ViewportCommand::Focus);
            self.ask_close = true;
        }
        // "Always" too: a computer that falls asleep would end the mining without a word
        let awake = self.miner.is_some() || self.retry_at.is_some();
        if awake != self.awake {
            self.awake = awake;
            platform::keep_awake(awake);
        }
        if let Some(h) = self.miner.as_ref().and_then(|m| m.stats.lock().unwrap().as_ref().map(|s| s.hashrate)).filter(|h| *h > 0.0) {
            self.gconf.last_hashrate = h;
        }
        // Contact only the pools that matter: the best few for "Choose for me", the shown
        // list for "I choose", none for the user's own pool.
        let ids = match self.pool_choice {
            PoolChoice::Auto if !self.asks_all_pools() => {
                // ranked by fee alone, so a dead first pool stays on the list and is asked again
                pools::ranked(self.kind(), &self.net, &|_| Status::Unknown, &self.gconf.pool_last, None).iter().take(4).map(|p| p.id).collect()
            }
            PoolChoice::Auto | PoolChoice::Pick => pools::POOLS.iter().filter(|p| p.kind == self.kind() && !self.net.off(p)).map(|p| p.id).collect(),
            PoolChoice::Own => Vec::new(),
        };
        self.checker.want(ids, self.running());
        let nember_pool = self.chosen().is_some_and(|p| p.host == PUBLIC_POOL);
        let blocks_address = blocks::address_for(&conf::check_address(&self.address));
        // A block found in the last minute before a rest is still noticed.
        self.blocks.set(blocks_address, nember_pool, self.running() && self.resting.is_none_or(|t| t.elapsed() < Duration::from_secs(300)));
        if self.retry_at.is_some() || time_scale() > 1.0 {
            // the seconds are counted down
            ctx.request_repaint_after(Duration::from_secs(1));
        } else if self.miner.is_some() {
            // news from the miner ask on their own
            ctx.request_repaint_after(Duration::from_secs(5));
        } else if self.resting.is_some() {
            // Only the clock is watched. The computer's sleep does not matter: the hour is read anew.
            ctx.request_repaint_after(Duration::from_secs(if cfg!(feature = "test-hooks") { 1 } else { 5 }));
        } else {
            // the time shown on the pages
            ctx.request_repaint_after(Duration::from_secs(60));
        }
    }

    fn ui(&mut self, ui: &mut egui::Ui, _frame: &mut eframe::Frame) {
        let ctx = ui.ctx().clone();
        let ctx = &ctx;
        ctx.input(|i| {
            let v = i.viewport();
            if let Some(r) = v.inner_rect.filter(|_| v.maximized != Some(true) && v.fullscreen != Some(true)) {
                (self.gconf.window_width, self.gconf.window_height) = (r.width(), r.height());
            }
        });
        // The texts are taken out for this frame so the pages can change the
        // other settings freely; they are put back before anything is saved.
        let tr = std::mem::take(&mut self.tr);
        let stats = self.miner.as_ref().and_then(|m| m.stats.lock().unwrap().clone());
        let stats = stats.as_ref();
        let mut act = Act::default();
        ui.painter().rect_filled(ui.max_rect(), CornerRadius::ZERO, c::back());

        let pictures = self.scene.clone();
        // Every frame takes the card away from its work for a moment, several per cent in all:
        // the pictures move only while somebody is at this window.
        let (here, input) = ctx.input(|i| (i.focused || i.pointer.has_pointer(), !i.events.is_empty()));
        if input {
            self.last_input = Some(Instant::now());
        }
        let watched = here && self.last_input.is_some_and(|t| t.elapsed() < WATCHED);
        pictures.borrow_mut().begin(ctx, self.state_key(stats) == "w_mining", self.gconf.motion && watched);
        let wide = self.menu(ui, &tr, stats, &mut act);
        self.update_bar(ui, &tr);
        self.autostart_bar(ui, &tr, &mut act);
        // Another page starts from its top.
        let id = self.page as usize;
        egui::CentralPanel::default().frame(egui::Frame::new().fill(c::back())).show(ui, |ui| {
            let view = ui.available_height();
            // a bar that is always seen, wide enough to take hold of
            let bar = &mut ui.spacing_mut().scroll;
            (bar.floating_width, bar.bar_width) = (6.0, 10.0);
            (bar.dormant_handle_opacity, bar.active_handle_opacity) = (0.7, 0.9);
            let down = std::mem::take(&mut self.go_down);
            let out = egui::ScrollArea::vertical().id_salt(("page", id)).auto_shrink([false, false]).show(ui, |ui| {
                if down {
                    ui.scroll_with_delta(Vec2::new(0.0, -0.8 * view));
                }
                // The room at the sides grows with the window; on a very wide screen the page
                // stays in the middle.
                let whole = ui.available_rect_before_wrap();
                let most = if self.page == Page::Today { 1840.0 } else { 1600.0 };
                let side = if wide { (whole.width() * 0.036).clamp(24.0, 72.0) } else { 16.0 };
                let side = side.max((whole.width() - most) / 2.0).round();
                let (top, bottom) = if self.page == Page::Today { (4.0, 14.0) } else { (14.0, 32.0) };
                let mut rect = whole;
                (rect.min.x, rect.max.x, rect.min.y) = (whole.left() + side, whole.right() - side, whole.top() + top);
                ui.scope_builder(egui::UiBuilder::new().max_rect(rect), |ui| {
                    ui.set_width(rect.width());
                    self.more_x = None;
                    self.page(ui, &tr, stats, &mut act, view - top - bottom);
                    ui.add_space(bottom);
                });
            });
            // Nobody misses what is below: the page fades out there, and until it is scrolled a button says so.
            let (at, left) = (out.state.clamped_offset().y, out.content_size.y - out.state.clamped_offset().y - out.inner_rect.height());
            if left > 24.0 {
                let r = out.inner_rect;
                let says = at < 24.0 && self.toast.as_ref().is_none_or(|t| t.2.elapsed() >= Duration::from_secs(4));
                let (tall, gone) = if says { (92.0, 40.0) } else { (44.0, 0.0) };
                look::fade_out(ui.painter(), egui::Rect::from_min_max(egui::Pos2::new(r.left(), r.bottom() - tall), egui::Pos2::new(r.right() - 12.0, r.bottom())), gone);
                if says {
                    let area = egui::Area::new(egui::Id::unique("more")).order(egui::Order::Middle).pivot(egui::Align2::CENTER_BOTTOM).fixed_pos(egui::Pos2::new(self.more_x.unwrap_or(r.center().x), r.bottom() - 10.0));
                    self.go_down = area.show(ctx, |ui| look::more(ui, &tr.t("more_below"))).inner;
                }
            }
        });
        self.guide_window(ctx, &tr, &mut act);
        pictures.borrow_mut().end(ctx);
        self.show_toast(ctx, wide);

        if self.ask_close {
            self.close_question(ctx, &tr);
        }
        self.show_widget(ctx, &tr, stats);
        self.tr = tr;
        self.act(ctx, act);

        // Redraw only when needed. While mining, `logic` asks every 5 seconds (the clock);
        // status changes, and new log lines on the Card page, ask on their own; a message goes away after 4 s.
        if self.toast.as_ref().is_some_and(|t| t.2.elapsed() < Duration::from_secs(5)) {
            ctx.request_repaint_after(Duration::from_millis(500));
        }
    }

    fn on_exit(&mut self, _gl: Option<&eframe::glow::Context>) {
        if self.want_running {
            self.note("closed");
        }
        self.history.save();
        self.stop();
        self.remember_widget_place();
        self.save_gui_conf();
        self.phone_close();
    }
}

impl App {
    /// The bar at the top. The pages are in it when their names fit, or else at the bottom of the
    /// window. True: they are in it.
    fn menu(&mut self, ui: &mut egui::Ui, tr: &Tr, stats: Option<&miner::Stats>, act: &mut Act) -> bool {
        let pages = || Page::ALL.into_iter().filter(|p| p.0 != Page::Help);
        let names: Vec<String> = pages().map(|p| tr.t(p.2)).collect();
        let room = ui.available_width() - 40.0;
        let temp = stats.and_then(|s| s.devices.iter().map(|d| d.temp_c).max()).filter(|t| *t > 0).map_or("–".into(), |t| format!("{t} °C"));
        let state = tr.t(self.state_key(stats));
        let away = self.page != Page::Today && !(self.first && !self.running());
        let pill_w = if away { look::pill_width(ui, &state, &temp) } else { 0.0 };
        let icons_w: f32 = if away { 140.0 } else { 92.0 };
        const LOGO: f32 = 34.0;
        const NAME: f32 = 160.0;
        // first the names of the pages, then the state in words, then the program's name
        let pads = [(14.0, true), (16.0, false), (11.0, false), (8.0, false)].map(|p| (p, look::nav_width(ui, &names, p.0, p.1)));
        // as if the state were shown on every page, so the menu never moves from page to page
        let small: f32 = 140.0 + 116.0;
        let pad = pads.into_iter().find(|(_, w)| w + 2.0 * small.max(LOGO + 12.0) <= room).or(pads.into_iter().rev().find(|(_, w)| w + small + LOGO + 24.0 <= room));
        let wide = room >= 720.0 && pad.is_some();
        let (pad, nav_w) = pad.filter(|_| wide).unwrap_or(((0.0, false), 0.0));
        let half = if wide { (room - nav_w) / 2.0 } else { room };
        let words = icons_w + pill_w + 12.0 + if wide { 0.0 } else { LOGO } <= half;
        let named = if wide { half >= NAME } else { room >= NAME + icons_w + if away { if words { pill_w } else { 116.0 } } else { 0.0 } };

        egui::Panel::top("top").show_separator_line(false).exact_size(64.0).frame(egui::Frame::new().fill(c::back()).inner_margin(Margin::symmetric(20, 10))).show(ui, |ui| {
            let rect = ui.max_rect();
            if let Some(logo) = &self.logo {
                let at = egui::Rect::from_center_size(rect.left_center() + Vec2::new(LOGO / 2.0, 0.0), Vec2::splat(LOGO));
                ui.painter().image(logo.id(), at, egui::Rect::from_min_max(egui::Pos2::ZERO, egui::Pos2::new(1.0, 1.0)), Color32::WHITE);
            }
            // in the middle, or as near to it as what stands on the right lets
            let x = (rect.center().x - nav_w / 2.0).min(rect.right() - small - nav_w - 6.0).max(rect.left() + LOGO + 8.0);
            if named && (!wide || x >= rect.left() + NAME) {
                ui.painter().text(rect.left_center() + Vec2::new(LOGO + 11.0, 0.0), egui::Align2::LEFT_CENTER, "Nember Miner", look::head(18.0), c::ink());
            }
            if wide {
                let at = egui::Rect::from_min_size(egui::Pos2::new(x, rect.top()), Vec2::new(nav_w + 8.0, 44.0));
                ui.scope_builder(egui::UiBuilder::new().max_rect(at).layout(egui::Layout::left_to_right(egui::Align::Center)), |ui| {
                    let items: Vec<_> = pages().zip(&names).map(|((_, icon, _), name)| (icon, name.as_str())).collect();
                    if let Some(i) = look::nav_top(ui, &items, pad.0, pad.1, pages().position(|p| p.0 == self.page)) {
                        act.go = pages().nth(i).map(|p| p.0);
                    }
                });
            }
            let right = egui::Rect::from_min_max(egui::Pos2::new(rect.center().x, rect.top()), rect.max);
            ui.scope_builder(egui::UiBuilder::new().max_rect(right).layout(egui::Layout::right_to_left(egui::Align::Center)), |ui| {
                ui.spacing_mut().item_spacing.x = 4.0;
                let light = c::light();
                if look::round(ui, if light { icons::MOON } else { icons::SUN }, false, &tr.t(if light { "colors_dark" } else { "colors_light" }), false) {
                    act.light = Some(!light);
                }
                if look::round(ui, icons::CIRCLE_HELP, false, &tr.t("help"), self.page == Page::Help) {
                    act.go = Some(Page::Help);
                }
                if away {
                    let running = self.running();
                    if look::round(ui, if running { icons::SQUARE } else { icons::PLAY }, true, &tr.t(if running { "stop" } else { "start" }), false) {
                        // what is still missing is said on the first page
                        if running { act.stop = true } else if self.can_start() { act.start = true } else { act.go = Some(Page::Today) }
                    }
                    if look::pill(ui, &self.today_fins(), now().quarter(), status_line(self, tr, stats).0, &state, &temp, words) {
                        act.go = Some(Page::Today);
                    }
                }
            });
        });
        if !wide {
            egui::Panel::bottom("menu").show_separator_line(true).frame(egui::Frame::new().fill(c::side()).inner_margin(Margin::symmetric(6, 4))).show(ui, |ui| {
                ui.spacing_mut().item_spacing.x = 0.0;
                let w = ui.available_width() / names.len() as f32;
                ui.horizontal(|ui| {
                    for ((page, icon, _), name) in pages().zip(&names) {
                        if look::nav_bottom(ui, w, icon, name, self.page == page) {
                            act.go = Some(page);
                        }
                    }
                });
            });
        }
        wide
    }

    fn update_bar(&self, ui: &mut egui::Ui, tr: &Tr) {
        let notice = self.notice.lock().unwrap().clone();
        let (text, url, fill, fg) = match &notice {
            Some(Notice::New { version, url }) => (tr.f("update_new", &[("version", version)]), url, c::warn(), c::amber()),
            Some(Notice::Important { version, url }) => (tr.f("update_important", &[("version", version), ("note", &tr.t("update_important_default"))]), url, c::warn(), c::alarm()),
            _ => return,
        };
        egui::Panel::top("update").show_separator_line(false).frame(egui::Frame::new().fill(fill).inner_margin(Margin::symmetric(20, 8))).show(ui, |ui| {
            // The button first, so a long text wraps beside it instead of covering it.
            egui::Sides::new().shrink_left().wrap_mode(egui::TextWrapMode::Wrap).show(
                ui,
                |ui| ui.add(egui::Label::new(RichText::new(text).color(fg)).wrap()),
                |ui| {
                    if look::small(ui, &tr.t("download"), true) {
                        platform::open_url(url);
                    }
                },
            );
        });
    }

    /// Two copies of the program: Windows starts the other one.
    fn autostart_bar(&mut self, ui: &mut egui::Ui, tr: &Tr, act: &mut Act) {
        let Some(other) = &self.autostart_ask else { return };
        let folder = other.parent().unwrap_or(other).display().to_string();
        let (mut here, mut leave) = (false, false);
        egui::Panel::top("autostart").show_separator_line(false).frame(egui::Frame::new().fill(c::warn()).inner_margin(Margin::symmetric(20, 8))).show(ui, |ui| {
            ui.add(egui::Label::new(tr.f("autostart_ask", &[("folder", &folder)])).wrap());
            ui.horizontal_wrapped(|ui| {
                here = look::small(ui, &tr.t("autostart_use"), true);
                leave = look::small(ui, &tr.t("autostart_leave"), false);
            });
        });
        if here && platform::set_autostart(true) {
            (self.autostart_on, self.autostart_ask) = (true, None);
            self.toast(tr.t("autostart_moved"), false);
        } else if leave {
            self.gconf.autostart_left = other.to_string_lossy().into_owned();
            self.autostart_ask = None;
            act.gui = true;
        }
    }

    fn show_toast(&self, ctx: &egui::Context, wide: bool) {
        let Some((text, bad, _)) = self.toast.as_ref().filter(|t| t.2.elapsed() < Duration::from_secs(4)) else { return };
        egui::Area::new(egui::Id::unique("toast")).order(egui::Order::Foreground).interactable(false).anchor(egui::Align2::CENTER_BOTTOM, [0.0, if wide { -22.0 } else { -76.0 }]).show(ctx, |ui| {
            look::card_frame(c::hover(), if *bad { c::alarm() } else { c::line() }).inner_margin(Margin::symmetric(16, 10)).show(ui, |ui| ui.label(RichText::new(text).color(if *bad { c::alarm() } else { c::ink() })));
        });
    }

    /// Does what was clicked on the pages.
    fn act(&mut self, ctx: &egui::Context, act: Act) {
        if let Some(page) = act.go {
            self.page = page;
            self.home_edit.at = act.at;
            (self.days_back, self.view, self.week_day) = (0, 0, now().clock().day);
            ctx.request_repaint();
        }
        if let Some(light) = act.light {
            self.gconf.light = light;
            c::set_light(light);
            colors(ctx);
            ctx.request_repaint();
        }
        if let Some(code) = act.language {
            self.tr = Tr::load(code, &self.exe_dir);
            self.gconf.language = code.to_string();
            ctx.request_repaint();
        }
        if act.help.is_some() {
            self.guide = act.help;
            ctx.request_repaint();
        }
        if act.copy_log {
            let addr = self.valid_conf().map(|c| c.address).unwrap_or_else(|| self.address.trim().to_string());
            let text = self.log.lock().unwrap().export(&addr);
            ctx.copy_text(text);
            self.toast(self.tr.t("log_copied"), false);
        }
        if act.look_again {
            self.missing = miner::missing_file(&self.exe_dir);
            let _ = self.look_now.send(());
        }
        if act.settings {
            self.save_miner_conf();
        }
        // Only a choice about when to mine, or Start, makes up for the lost settings.
        let chosen = self.conf_broken && (act.start || act.gui && !self.gconf.mine_when.is_empty());
        if chosen {
            self.conf_broken = false;
            conf::keep_broken(&self.conf_dir);
        }
        if chosen || act.gui || act.light.is_some() || act.language.is_some() {
            self.gconf.custom_pool = self.own_pool.clone();
            self.save_gui_conf();
            // the hours may say something else now
            self.follow_hours(ctx);
        }
        if act.stop {
            self.note("stop");
            self.stop();
        }
        if act.start {
            self.begin_session(ctx, "start");
        }
        if let Some(on) = act.extra {
            self.extra_until = on.then(|| Instant::now() + hour_length());
            self.follow_hours(ctx);
        }
        if act.stop || act.start || act.extra.is_some() || act.gui {
            ctx.request_repaint();
        }
    }

    fn close_question(&mut self, ctx: &egui::Context, tr: &Tr) {
        let r = egui::Modal::new(egui::Id::unique("close")).backdrop_color(Color32::from_rgba_unmultiplied(c::back().r(), c::back().g(), c::back().b(), 170)).frame(look::card_frame(c::panel(), c::line())).show(ctx, |ui| {
            ui.set_width(300.0);
            ui.label(RichText::new(tr.t("close_title")).family(FontFamily::Name("medium".into())).size(16.0));
            ui.label(tr.t(if self.at_hours() { "close_text" } else { "close_text_auto" }));
            ui.add_space(6.0);
            ui.horizontal_wrapped(|ui| {
                if look::small(ui, &tr.t("close_minimize"), true) {
                    self.ask_close = false;
                    ctx.send_viewport_cmd(egui::ViewportCommand::Minimized(true));
                }
                if look::small(ui, &tr.t("close_anyway"), false) {
                    self.close_ok = true;
                    ctx.send_viewport_cmd(egui::ViewportCommand::Close);
                }
            });
        });
        if r.should_close() {
            self.ask_close = false;
        }
    }

    fn shares_text(&self, stats: Option<&miner::Stats>) -> String {
        let (accepted, rejected, seconds) = self.since_start();
        if stats.is_none() && seconds == 0 { "–".into() } else { format!("{accepted} / {rejected}") }
    }

    /// The pool this run was meant for: the user's pick, or the first one of the plan.
    fn chosen_first(&self) -> Option<&'static Pool> {
        match self.pool_choice {
            PoolChoice::Pick => pools::by_id(&self.gconf.pool_pick),
            _ => self.plan.first().copied(),
        }
    }

    fn show_widget(&mut self, ctx: &egui::Context, tr: &Tr, stats: Option<&miner::Stats>) {
        let (open, close) = {
            let mut s = self.widget.lock().unwrap();
            (std::mem::take(&mut s.open_main), std::mem::take(&mut s.close))
        };
        if open {
            ctx.send_viewport_cmd(egui::ViewportCommand::Minimized(false));
            ctx.send_viewport_cmd(egui::ViewportCommand::Focus);
        }
        if close {
            self.gconf.widget = false;
        }
        // The other shape is another window: it opens where this one was.
        let other = self.widget.lock().unwrap().data.round != self.gconf.widget_round;
        if other && self.remember_widget_place() {
            self.widget_start = self.widget.lock().unwrap().pos.take();
        }
        if !self.gconf.widget {
            // Closed just now: next time it opens where it was.
            if self.remember_widget_place() {
                self.widget_start = self.widget.lock().unwrap().pos.take();
                self.save_gui_conf();
            }
            return;
        }
        let data = self.widget_data(tr, stats);
        let rows = data.rows.len();
        let changed = {
            let mut s = self.widget.lock().unwrap();
            let changed = s.data != data;
            s.data = data;
            changed
        };
        let shared = self.widget.clone();
        let (id, large, round) = (widget::id(self.gconf.widget_round), self.gconf.widget_large, self.gconf.widget_round);
        ctx.show_viewport_deferred(id, widget::builder(self.widget_start, self.gconf.widget_on_top, large, round, rows), move |ui, _| widget::draw(ui, &shared));
        if changed {
            ctx.request_repaint_of(id);
        }
    }

    /// Copies the widget's place into the settings. False when it was not open.
    fn remember_widget_place(&mut self) -> bool {
        let Some(p) = self.widget.lock().unwrap().pos else { return false };
        (self.gconf.widget_x, self.gconf.widget_y) = (Some(p.x), Some(p.y));
        true
    }

    /// The state in a word or two, a key of the language files.
    fn state_key(&self, stats: Option<&miner::Stats>) -> &'static str {
        if self.retry_at.is_some() {
            return "w_retry";
        } else if self.resting.is_some() {
            return "w_resting";
        }
        let Some(m) = &self.miner else { return if self.failed { "state_failed" } else { "state_stopped" } };
        match stats {
            None if m.classic => "w_mining",
            None => "state_starting",
            Some(s) if !s.connected => "w_connecting",
            Some(s) if s.devices.iter().any(|d| d.overheated()) => "w_too_hot",
            Some(s) if s.devices.iter().any(|d| d.paused.is_some()) => "w_paused",
            Some(s) if s.hashrate <= 0.0 => "w_preparing",
            _ => "w_mining",
        }
    }

    fn widget_data(&self, tr: &Tr, stats: Option<&miner::Stats>) -> widget::Data {
        let stats = stats.filter(|_| self.miner.is_some());
        let dash = "–".to_string();
        let (state_color, _) = status_line(self, tr, stats);
        let state = self.state_key(stats);
        // Several cards: the hottest temperature, the power together.
        let hottest = stats.and_then(|s| s.devices.iter().max_by_key(|d| d.temp_c)).filter(|d| d.temp_c > 0);
        let watts: f64 = stats.map_or(0.0, |s| s.devices.iter().map(|d| d.power_w).sum());
        let mut rows = vec![
            (
                tr.t("w_fan_power"),
                format!("{} · {}", hottest.map_or(dash.clone(), |d| format!("{}%", d.fan_pct)), if watts > 0.0 { format!("{watts:.0} W") } else { dash.clone() }),
            ),
            (tr.t("shares"), if self.running() { self.shares_text(stats) } else { dash.clone() }),
            (
                tr.t("pool_label"),
                match (self.running(), self.pool_in_use(stats)) {
                    (false, _) => dash.clone(),
                    (true, Some(p)) => p.name.to_string(),
                    (true, None) => self.own_pool.clone(),
                },
            ),
        ];
        if let Some(n) = self.blocks.state().total {
            rows.push((tr.t("blocks_found"), blocks::group(n)));
        }
        let mut update = None;
        if let Some(n @ (Notice::New { version, .. } | Notice::Important { version, .. })) = &*self.notice.lock().unwrap() {
            // room for one name only; the main window tells both
            rows.push((tr.t("w_update"), version.split(',').next().unwrap_or_default().to_string()));
            update = Some(if matches!(n, Notice::Important { .. }) { c::alarm() } else { c::amber() });
        }
        // what the round one has room for
        let mut brief: Vec<String> = Vec::new();
        brief.extend((watts > 0.0).then(|| format!("{watts:.0} W")));
        brief.extend(self.price_line(tr));
        widget::Data {
            round: self.gconf.widget_round,
            fins: self.today_fins().to_vec(),
            now: now().quarter(),
            brief: brief.join(" · "),
            state: tr.t(state),
            state_color,
            working: stats.is_some_and(|s| s.hashrate > 0.0),
            speed: stats.filter(|s| s.hashrate > 0.0).map_or(dash.clone(), |s| format_hashrate(s.hashrate)),
            temp: hottest.map_or(dash.clone(), |d| format!("{} °C", d.temp_c)),
            temp_color: if hottest.is_some_and(|d| d.hot()) { c::hot() } else { c::ink() },
            rows,
            update,
            close_tip: tr.t("widget_close"),
            open_tip: tr.t("widget_open"),
            large: self.gconf.widget_large,
        }
    }
}

/// The test build can be given its own clock, NEMBER_GUI_TEST_CLOCK="day hour seconds":
/// it starts at that day (0 = Monday) and hour, and an hour takes that many seconds.
#[cfg(feature = "test-hooks")]
fn test_clock() -> Option<(i64, u64, Instant)> {
    static T: std::sync::OnceLock<Option<(i64, u64, Instant)>> = std::sync::OnceLock::new();
    *T.get_or_init(|| {
        let v = std::env::var("NEMBER_GUI_TEST_CLOCK").ok()?;
        let n: Vec<u64> = v.split(' ').filter_map(|x| x.parse().ok()).collect();
        let [day, hour, secs] = n[..] else { return None };
        // the week of Monday 21.12.2026
        Some(((history::date(2026, 12, 21) + day as i64) * 1440 + hour as i64 * 60, secs.max(1), Instant::now()))
    })
}

/// How long the pictures go on moving after the last touch of the mouse or a key.
const WATCHED: Duration = Duration::from_secs(60);

fn now() -> Time {
    #[cfg(feature = "test-hooks")]
    if let Some((start, secs, at)) = test_clock() {
        let m = start + (at.elapsed().as_secs_f64() / secs as f64 * 60.0) as i64;
        return Time { date: m.div_euclid(1440), minute: m.rem_euclid(1440) as u16 };
    }
    platform::local_time()
}

/// How long "Mine now for 1 hour" lasts.
fn hour_length() -> Duration {
    #[cfg(feature = "test-hooks")]
    if let Some((_, secs, _)) = test_clock() {
        return Duration::from_secs(secs);
    }
    Duration::from_secs(3600)
}

/// 1, or how many times faster the test clock runs.
fn time_scale() -> f64 {
    3600.0 / hour_length().as_secs_f64()
}

/// 0.85 → "0.85", 1.0 → "1".
fn trim_number(n: f64) -> String {
    let s = format!("{n:.3}");
    s.trim_end_matches('0').trim_end_matches('.').to_string()
}

fn status_line(app: &App, tr: &Tr, stats: Option<&miner::Stats>) -> (Color32, String) {
    if let Some(t) = app.retry_at {
        let secs = t.saturating_duration_since(Instant::now()).as_secs();
        let time = if secs < 60 { tr.f("time_s", &[("s", &secs.to_string())]) } else { pages::duration(tr, secs + 59) };
        return (c::amber(), tr.f("state_retry", &[("time", &time), ("try", &app.falls.count().to_string()), ("max", &guard::Falls::MOST.to_string())]));
    }
    if app.resting.is_some() {
        return (
            c::halt(),
            match app.verdict() {
                Verdict::Rest(Some(c)) => tr.f("state_resting", &[("when", &app.change_text(tr, c))]),
                Verdict::Rest(None) => tr.t("hours_none"),
                Verdict::Auto(false, why) => app.why_text(tr, why),
                _ => tr.t("state_cooling"),
            },
        );
    }
    let Some(m) = &app.miner else {
        return if app.failed { (c::alarm(), tr.t("state_failed")) } else { (c::halt(), tr.t("state_stopped")) };
    };
    if m.classic && stats.is_none() {
        return (c::good(), tr.t("state_classic"));
    }
    match stats {
        None => (c::amber(), tr.t("state_starting")),
        Some(s) if !s.connected => (c::amber(), tr.t("state_connecting")),
        Some(s) => {
            if let Some(d) = s.devices.iter().find(|d| d.overheated()) {
                (c::hot(), tr.f("state_too_hot", &[("temp", &d.temp_c.to_string()), ("resume", &miner::COOL_C.to_string())]))
            } else if let Some(reason) = s.devices.iter().find_map(|d| d.paused.clone()) {
                (c::amber(), tr.f("state_paused", &[("reason", &reason)]))
            } else if s.hashrate <= 0.0 {
                (c::amber(), tr.t("state_dag"))
            } else if m.classic {
                (c::good(), tr.t("state_classic"))
            } else {
                (c::good(), tr.t("state_mining"))
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn hashrate_and_gpu_names() {
        assert_eq!(format_hashrate(7_113_488.0), "7.11 MH/s");
        assert_eq!(format_hashrate(950.0), "950 H/s");
        assert_eq!((trim_number(0.85), trim_number(1.0), trim_number(0.001), trim_number(10.0)), ("0.85".into(), "1".into(), "0.001".into(), "10".into()));
        assert_eq!(format_hashrate(1_250_000_000.0), "1.25 GH/s");
        assert_eq!(short_gpu("NVIDIA GeForce RTX 3050 8.00 GB"), "RTX 3050");
        assert_eq!(short_gpu("NVIDIA GeForce GTX 1060 6GB 6.00 GB"), "GTX 1060 6GB");
        assert_eq!(short_gpu("AMD Radeon RX 580 Series 8.00 GB"), "RX 580 Series");
    }
}
