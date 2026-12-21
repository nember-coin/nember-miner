// Copyright (c) 2026 Nember developers
// Distributed under the MIT software license, see the accompanying
// file LICENSE or http://www.opensource.org/licenses/mit-license.php.

//! Nember Miner: a small window around nember-miner. Address, pool, GPU load,
//! Start and Stop, the status, and the miner's own log for those who want it.
//! The miner itself is the unchanged command-line program; start-mining.bat
//! keeps working and shares the same settings file.

#![cfg_attr(windows, windows_subsystem = "windows")]

mod look;
mod blocks;
mod conf;
mod i18n;
mod miner;
mod platform;
mod pools;
mod update;
mod widget;

use conf::{AddressCheck, GuiConf, MinerConf, PUBLIC_POOL};
use eframe::egui::{self, Color32, CornerRadius, FontFamily, FontId, Margin, RichText, Stroke, TextStyle, Vec2};
use i18n::{LANGS, Tr};
use miner::{LogBuf, Miner, StartError};
use pools::{Checker, Kind, Net, Pool, Status};
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};
use update::Notice;

const GUI_VERSION: &str = env!("CARGO_PKG_VERSION");

// Brand colours (CLAUDE.md, "Bränd")
/// The window behind everything, as in the web wallet.
const BACK: Color32 = COAL_3;
const EMBER_HI: Color32 = Color32::from_rgb(0xFF, 0x8A, 0x4D);
const COAL: Color32 = Color32::from_rgb(0x14, 0x16, 0x1A);
const COAL_2: Color32 = Color32::from_rgb(0x1D, 0x20, 0x26);
const COAL_3: Color32 = Color32::from_rgb(0x0E, 0x0F, 0x12);
const SLATE: Color32 = Color32::from_rgb(0x2A, 0x2E, 0x35);
const SNOW: Color32 = Color32::from_rgb(0xF2, 0xEF, 0xEA);
const SNOW_DIM: Color32 = Color32::from_rgb(0xA9, 0xA4, 0x9C);
const AMBER: Color32 = Color32::from_rgb(0xF5, 0xA5, 0x24);
const GLOW: Color32 = Color32::from_rgb(0xFF, 0x6A, 0x2B);
const FROST: Color32 = Color32::from_rgb(0x8F, 0xB8, 0xD8);
const GOOD: Color32 = Color32::from_rgb(0x7F, 0xDC, 0xA4);
/// Only for a card that is too hot: the one red in the window.
const HOT: Color32 = Color32::from_rgb(0xFF, 0x4D, 0x4D);

const SITE: &str = "https://nember.org/";
const GUIDE: &str = "https://nember.org/docs/mining/";
const FAQ: &str = "https://nember.org/docs/faq/";
const FAQ_SAFETY: &str = "https://nember.org/docs/faq/#safety";
const EXPLORER: &str = "https://explorer.nember.org/";
const DISCORD: &str = "https://discord.gg/vwwNrSMNVs";

/// Small enough for a 1366×768 laptop at 125 % (about 614 points high); the window scrolls.
const MIN_HEIGHT: f32 = 520.0;
/// Room kept free for the Windows task bar when the window is fitted to the screen.
const TASKBAR: f32 = 48.0;

const MAX_RETRIES: u32 = 3;
const RETRY_DELAY: Duration = Duration::from_secs(15);
/// Blocks come once a minute, and each one brings new work. A pool that stays connected
/// but sends nothing for this long is frozen; the miner itself does not notice that.
const NO_WORK: Duration = Duration::from_secs(if cfg!(feature = "test-hooks") { 40 } else { 15 * 60 });

fn main() -> eframe::Result {
    let autostart = std::env::args().any(|a| a == "--autostart");
    let exe_dir = std::env::current_exe().ok().and_then(|p| p.parent().map(Path::to_path_buf)).unwrap_or_else(|| PathBuf::from("."));
    let conf_dir = conf_dir(&exe_dir);
    // A new folder has no window settings yet: take the ones used last, if any.
    let mut gconf = conf::read_gui_conf(&conf_dir).or_else(|| conf::memory_dir().and_then(|m| conf::read_last_gui_conf(&m))).unwrap_or_default();
    if gconf.language.is_empty() {
        gconf.language = i18n::system_language();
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
        .with_inner_size([gconf.window_width.clamp(420.0, 1600.0), gconf.window_height.clamp(MIN_HEIGHT, 1400.0)])
        .with_min_inner_size([420.0, MIN_HEIGHT]);
    if let Some(icon) = icon {
        viewport = viewport.with_icon(Arc::new(icon));
    }
    let options = eframe::NativeOptions { viewport, ..Default::default() };
    eframe::run_native("Nember Miner", options, Box::new(move |cc| Ok(Box::new(App::new(cc, exe_dir, conf_dir, gconf, autostart, single)))))
}

/// Settings go next to the program. If that folder cannot be written
/// (for example Program Files), they go to the user's app data folder.
fn conf_dir(exe_dir: &Path) -> PathBuf {
    let probe = exe_dir.join(".nember-write-test");
    if std::fs::write(&probe, b"").is_ok() {
        let _ = std::fs::remove_file(&probe);
        return exe_dir.to_path_buf();
    }
    let base = std::env::var_os("APPDATA").map(PathBuf::from).unwrap_or_else(|| exe_dir.to_path_buf());
    let d = base.join("Nember Miner");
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
    retries: u32,
    retry_at: Option<Instant>,
    failed: bool,
    start_error: Option<String>,
    missing_exe: bool,
    autostart_pending: bool,
    /// Frames left until the window is minimized after `--autostart`
    /// (a minimize sent before the window is shown is ignored by Windows).
    minimize_in: u8,
    /// The window was checked against the screen once (a saved or default size can be taller).
    fitted: bool,
    /// Width of the language menu and Help button, measured each frame for the header layout.
    header_right_w: f32,

    miner_version: Option<String>,
    notice: Arc<Mutex<Option<Notice>>>,
    show_help: bool,
    toast: Option<(String, bool, Instant)>,
    logo: Option<egui::TextureHandle>,
    coin: Option<egui::TextureHandle>,
    /// Middle of the coin or the speed, measured each frame: the glow sits behind it.
    hero_at: egui::Pos2,
    autostart_on: bool,
    /// "Blocks found" from the explorer.
    blocks: blocks::Poller,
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
}

impl App {
    fn new(cc: &eframe::CreationContext, exe_dir: PathBuf, conf_dir: PathBuf, mut gconf: GuiConf, autostart: bool, single: platform::Single) -> App {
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
        // "Start with Windows" still pointing at an older folder: point it here.
        let autostart_moved = platform::autostart_points_elsewhere() && platform::set_autostart(true);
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
        let logo = picture("logo", include_bytes!("../assets/coin64.png"));
        let coin = picture("coin", include_bytes!("../assets/coin256.png"));
        let miner_version = miner::miner_version(&exe_dir);
        let notice = Arc::new(Mutex::new(None));
        {
            let notice = notice.clone();
            let ctx = cc.egui_ctx.clone();
            let mv = miner_version.clone();
            std::thread::spawn(move || {
                loop {
                    if let Some(f) = update::fetch(GUI_VERSION) {
                        *notice.lock().unwrap() = Some(update::decide(&f, GUI_VERSION, mv.as_deref()));
                        ctx.request_repaint();
                    }
                    std::thread::sleep(Duration::from_secs(24 * 3600));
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
            missing_exe: !exe_dir.join(miner::MINER_EXE).is_file(),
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
            retries: 0,
            retry_at: None,
            failed: false,
            start_error: None,
            autostart_pending: autostart,
            minimize_in: if autostart { 3 } else { 0 },
            header_right_w: 200.0,
            fitted: false,
            miner_version,
            notice,
            show_help: false,
            toast,
            logo,
            coin,
            hero_at: egui::pos2(220.0, 130.0),
            autostart_on: platform::autostart_enabled(),
            blocks,
            _single: single,
            heat_now: false,
            heat_pauses: 0,
            checker,
            net: Net::default(),
            plan: Vec::new(),
            frozen: None,
            widget: Arc::default(),
            widget_start,
        }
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
            PoolChoice::Pick => pools::by_id(&self.gconf.pool_pick),
            PoolChoice::Own => None,
        }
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
        let last = self.log.lock().unwrap().last_job.map_or(m.started, |j| j.max(m.started));
        if last.elapsed() < NO_WORK {
            return;
        }
        let stats = m.stats.lock().unwrap().clone();
        self.frozen = self.pool_in_use(stats.as_ref()).map(|p| (p.id, Instant::now()));
        self.log.lock().unwrap().push(format!("--- no new work from the pool for {} minutes: starting again ---", NO_WORK.as_secs().div_ceil(60)));
        if let Some(m) = self.miner.take() {
            m.stop();
        }
        self.start(ctx);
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

    /// A Start by the user or by autostart (not a retry after a crash): counts blocks from
    /// here and opens the details, so the miner's own lines are in view from the first second.
    /// The user can still hide them while mining; a retry leaves that choice alone.
    fn begin_session(&mut self, ctx: &egui::Context) {
        self.blocks.start_session();
        self.heat_now = false;
        self.heat_pauses = 0;
        if !self.gconf.show_details {
            self.gconf.show_details = true;
            self.gconf.custom_pool = self.own_pool.clone();
            self.save_gui_conf();
        }
        self.start(ctx);
    }

    fn start(&mut self, ctx: &egui::Context) {
        let Some(c) = self.valid_conf() else { return };
        self.restored = false;
        self.save_miner_conf();
        self.start_error = None;
        self.failed = false;
        self.missing_exe = false;
        {
            let mut log = self.log.lock().unwrap();
            log.hint = None;
            log.last_job = None;
            log.push(format!("--- Nember Miner GUI {GUI_VERSION}: start ---"));
        }
        let port = Miner::api_port();
        self.plan = self.make_plan();
        let targets: Vec<(&str, &str)> = if self.plan.is_empty() { vec![(c.pool.as_str(), "")] } else { self.plan.iter().map(|p| (p.host, p.password)).collect() };
        let args = conf::miner_args(&c, &targets, port, self.gconf.classic_window);
        if self.pool_choice == PoolChoice::Auto {
            if let Some(p) = self.plan.first().filter(|p| p.id != self.gconf.pool_last) {
                self.gconf.pool_last = p.id.to_string();
                self.save_gui_conf();
            }
        }
        let ctx2 = ctx.clone();
        match Miner::start(&self.exe_dir, &args, port, self.gconf.classic_window, self.log.clone(), move || ctx2.request_repaint()) {
            Ok(m) => {
                self.miner = Some(m);
                self.want_running = true;
                self.retry_at = None;
            }
            Err(StartError::MissingExe) => {
                self.missing_exe = true;
                self.want_running = false;
            }
            Err(StartError::Spawn(e)) => {
                self.start_error = Some(self.tr.f("hint_start_failed", &[("error", &e)]));
                self.want_running = false;
            }
        }
    }

    fn stop(&mut self) {
        self.want_running = false;
        self.retry_at = None;
        self.retries = 0;
        self.failed = false;
        if let Some(m) = self.miner.take() {
            m.stop();
            self.log.lock().unwrap().push("--- stopped ---".into());
        }
    }

    /// Notices when the miner stopped by itself and tries again a few times.
    fn watch(&mut self, ctx: &egui::Context) {
        if let Some(m) = &mut self.miner {
            if let Some(code) = m.exited() {
                let ran = m.started.elapsed();
                self.miner = None;
                self.log.lock().unwrap().push(format!("--- the miner stopped (exit code {code}) ---"));
                if ran > Duration::from_secs(600) {
                    self.retries = 0;
                }
                let fatal = self.log.lock().unwrap().hint.is_some_and(|h| h.fatal());
                if self.want_running && !fatal && self.retries < MAX_RETRIES {
                    self.retries += 1;
                    self.retry_at = Some(Instant::now() + RETRY_DELAY);
                } else {
                    self.want_running = false;
                    self.failed = true;
                }
            }
        }
        if let Some(t) = self.retry_at {
            if Instant::now() >= t && self.want_running {
                self.retry_at = None;
                self.start(ctx);
            }
        }
        self.watch_frozen(ctx);
        // Counts pauses for heat, so a user who was away still learns about them.
        let hot = self.miner.as_ref().is_some_and(|m| m.stats.lock().unwrap().as_ref().is_some_and(|s| s.devices.iter().any(|d| d.overheated())));
        if hot && !self.heat_now {
            self.heat_pauses += 1;
            self.log.lock().unwrap().push(format!("--- the card reached {} °C: mining paused until it cools to {} °C ---", miner::HOT_C, miner::COOL_C));
        } else if !hot && self.heat_now && self.miner.is_some() {
            self.log.lock().unwrap().push("--- the card has cooled: mining again ---".into());
        }
        self.heat_now = hot;
        if self.autostart_pending {
            self.autostart_pending = false;
            if self.valid_conf().is_some() {
                self.begin_session(ctx);
            }
        }
    }

    /// The default 800-point height does not fit every screen (a 1366×768 laptop has about 728
    /// pixels above the task bar, fewer points at 125 %). Once the screen size is known, make the
    /// window shorter and move it up so the title bar and the bottom stay on screen.
    fn fit_to_screen(&mut self, ctx: &egui::Context) {
        if self.fitted {
            return;
        }
        let v = ctx.input(|i| i.viewport().clone());
        let (Some(monitor), Some(outer), Some(inner)) = (v.monitor_size, v.outer_rect, v.inner_rect) else {
            ctx.request_repaint_after(Duration::from_millis(100));
            return;
        };
        self.fitted = true;
        let room = monitor.y - TASKBAR;
        if outer.height() <= room && outer.bottom() <= room {
            return;
        }
        let frame = outer.height() - inner.height();
        let inner_h = (room - frame).max(MIN_HEIGHT);
        ctx.send_viewport_cmd(egui::ViewportCommand::InnerSize(Vec2::new(inner.width(), inner_h)));
        let top = (room - inner_h - frame).max(0.0).min(outer.top().max(0.0));
        ctx.send_viewport_cmd(egui::ViewportCommand::OuterPosition(egui::pos2(outer.left(), top)));
    }

    fn running(&self) -> bool {
        self.miner.is_some() || self.retry_at.is_some()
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
            (TextStyle::Body, FontId::proportional(14.0)),
            (TextStyle::Button, FontId::proportional(14.0)),
            (TextStyle::Heading, FontId::new(19.0, FontFamily::Name("head".into()))),
            (TextStyle::Monospace, FontId::monospace(12.0)),
        ]
        .into();
        s.spacing.item_spacing = Vec2::new(8.0, 8.0);
        s.spacing.button_padding = Vec2::new(10.0, 5.0);
        s.spacing.interact_size.y = 32.0;
        s.spacing.slider_width = 300.0;
        let v = &mut s.visuals;
        *v = egui::Visuals::dark();
        v.panel_fill = COAL;
        v.window_fill = COAL;
        v.extreme_bg_color = COAL_2;
        v.faint_bg_color = COAL_2;
        v.override_text_color = Some(SNOW);
        v.hyperlink_color = FROST;
        v.selection.bg_fill = GLOW.linear_multiply(0.55);
        v.selection.stroke = Stroke::new(1.0, GLOW);
        v.handle_shape = egui::style::HandleShape::Circle;
        v.widgets.noninteractive.bg_stroke = Stroke::new(1.0, SLATE);
        v.widgets.noninteractive.fg_stroke = Stroke::new(1.0, SNOW);
        for w in [&mut v.widgets.inactive, &mut v.widgets.hovered, &mut v.widgets.active, &mut v.widgets.open] {
            w.corner_radius = CornerRadius::same(10);
            w.fg_stroke = Stroke::new(1.0, SNOW);
        }
        v.widgets.inactive.bg_fill = COAL_2;
        v.widgets.inactive.weak_bg_fill = COAL_2;
        v.widgets.inactive.bg_stroke = Stroke::new(1.0, SLATE);
        v.widgets.hovered.bg_fill = SLATE;
        v.widgets.hovered.weak_bg_fill = SLATE;
        v.widgets.hovered.bg_stroke = Stroke::new(1.0, AMBER.linear_multiply(0.6));
        v.widgets.active.bg_fill = SLATE;
        v.widgets.active.weak_bg_fill = SLATE;
        v.widgets.active.bg_stroke = Stroke::new(1.0, AMBER);
        v.text_edit_bg_color = Some(COAL);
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
        self.watch(ctx);
        if let Some(h) = self.miner.as_ref().and_then(|m| m.stats.lock().unwrap().as_ref().map(|s| s.hashrate)).filter(|h| *h > 0.0) {
            self.gconf.last_hashrate = h;
        }
        // Contact only the pools that matter: the best few for "Choose for me", the shown
        // list for "I choose", none for the user's own pool.
        let ids = match self.pool_choice {
            PoolChoice::Auto => {
                // ranked by fee alone, so a dead first pool stays on the list and is asked again
                pools::ranked(self.kind(), &self.net, &|_| Status::Unknown, &self.gconf.pool_last, None).iter().take(4).map(|p| p.id).collect()
            }
            PoolChoice::Pick => pools::POOLS.iter().filter(|p| p.kind == self.kind() && !self.net.off(p)).map(|p| p.id).collect(),
            PoolChoice::Own => Vec::new(),
        };
        self.checker.want(ids, self.running());
        let nember_pool = self.chosen().is_some_and(|p| p.host == PUBLIC_POOL);
        let blocks_address = blocks::address_for(&conf::check_address(&self.address), nember_pool);
        self.blocks.set(blocks_address, self.running());
        if self.running() {
            ctx.request_repaint_after(Duration::from_secs(1));
        }
    }

    fn ui(&mut self, ui: &mut egui::Ui, _frame: &mut eframe::Frame) {
        let ctx = ui.ctx().clone();
        let ctx = &ctx;
        if let Some(r) = ctx.input(|i| i.viewport().inner_rect) {
            self.gconf.window_width = r.width();
            self.gconf.window_height = r.height();
        }
        // The texts are taken out for this frame so the panels below can change the
        // other settings freely; they are put back before anything is saved.
        let mut tr_owned = std::mem::take(&mut self.tr);
        let tr = &tr_owned;
        let running = self.running();
        let stats = self.miner.as_ref().and_then(|m| m.stats.lock().unwrap().clone());
        let mut hint = self.log.lock().unwrap().hint;
        // The miner reports a pause for lack of memory through its API (libethcore/Miner.cpp).
        if hint.is_none() && stats.as_ref().is_some_and(|s| s.devices.iter().any(|d| d.paused.as_deref().is_some_and(|r| r.to_ascii_lowercase().contains("memory")))) {
            hint = Some(miner::Hint::Memory);
        }

        // ---------------------------------------------------------------- header
        let mut lang_changed = None;
        look::backdrop(ui, self.hero_at, stats.as_ref().is_some_and(|s| s.hashrate > 0.0) && self.miner.is_some());
        egui::Panel::top("header").show_separator_line(false).frame(egui::Frame::new().inner_margin(Margin { left: 16, right: 16, top: 12, bottom: 4 })).show(ui, |ui| {
            ui.horizontal(|ui| {
                if let Some(t) = &self.logo {
                    ui.add(egui::Image::new(t).fit_to_exact_size(Vec2::splat(30.0)));
                }
                // The title column gets what the language menu and Help leave, and cuts its text
                // instead of running under them. Their width is measured on the previous frame.
                let left_w = (ui.available_width() - self.header_right_w - 10.0).max(60.0);
                ui.allocate_ui_with_layout(Vec2::new(left_w, 34.0), egui::Layout::top_down(egui::Align::Min), |ui| {
                    ui.set_max_width(left_w);
                    ui.spacing_mut().item_spacing.y = 0.0;
                    ui.add(egui::Label::new(RichText::new("Nember Miner").heading()).truncate());
                    let mv = self.miner_version.as_deref().map(|v| v.split('+').next().unwrap_or(v).to_string()).unwrap_or_else(|| tr.t("miner_missing"));
                    let full = self.miner_version.clone().unwrap_or_else(|| mv.clone());
                    ui.add(egui::Label::new(RichText::new(format!("GUI {GUI_VERSION} · miner {mv}")).small().color(SNOW_DIM)).truncate())
                        .on_hover_text(format!("Nember Miner GUI {GUI_VERSION}\nnember-miner {full}"));
                });
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    let help = ui.selectable_label(self.show_help, RichText::new(format!("? {}", tr.t("help"))));
                    if help.clicked() {
                        self.show_help = !self.show_help;
                    }
                    let cur = LANGS.iter().find(|l| l.code == tr.code).unwrap_or(&LANGS[0]);
                    let lang_combo = egui::ComboBox::from_id_salt("lang").selected_text(cur.name).width(96.0).show_ui(ui, |ui| {
                        for l in LANGS {
                            let label = if l.reviewed { l.name.to_string() } else { format!("{} ({})", l.name, tr.t("beta")) };
                            if ui.selectable_label(l.code == tr.code, label).clicked() && l.code != tr.code {
                                lang_changed = Some(l.code);
                            }
                        }
                    });
                    // Screen readers: say what this menu is, in English and the current language.
                    let name = if tr.code == "en" { "Language".to_string() } else { format!("Language / {}", cur.name) };
                    ui.ctx().accesskit_node_builder(lang_combo.response.id, |n| n.set_label(name));
                    let w = ui.min_rect().width();
                    if (w - self.header_right_w).abs() > 0.5 {
                        self.header_right_w = w;
                        ui.ctx().request_repaint();
                    }
                });
            });
        });
        if let Some(code) = lang_changed {
            tr_owned = Tr::load(code, &self.exe_dir);
            self.gconf.language = code.to_string();
        }
        let tr = &tr_owned;

        // ---------------------------------------------------------------- update notice
        let notice = self.notice.lock().unwrap().clone();
        if let Some(n) = &notice {
            let (text, url, fill, fg) = match n {
                Notice::UpToDate => (None, None, COAL, SNOW_DIM),
                Notice::New { version, url } => (Some(tr.f("update_new", &[("version", version)])), Some(url.clone()), Color32::from_rgb(0x2A, 0x23, 0x12), AMBER),
                Notice::Important { version, url, note } => {
                    let note = if note.is_empty() { tr.t("update_important_default") } else { note.clone() };
                    (Some(tr.f("update_important", &[("version", version), ("note", &note)])), Some(url.clone()), Color32::from_rgb(0x3A, 0x1A, 0x10), GLOW)
                }
            };
            if let (Some(text), Some(url)) = (text, url) {
                egui::Panel::top("update").show_separator_line(false).frame(look::card_frame(fill, fg.linear_multiply(0.4)).inner_margin(Margin::symmetric(14, 8)).outer_margin(Margin::symmetric(16, 6))).show(ui, |ui| {
                    // The button first, so a long text wraps beside it instead of covering it.
                    let button = egui::Button::new(RichText::new(tr.t("download")).color(COAL)).fill(fg).wrap_mode(egui::TextWrapMode::Extend);
                    egui::Sides::new().shrink_left().wrap_mode(egui::TextWrapMode::Wrap).show(
                        ui,
                        |ui| ui.add(egui::Label::new(RichText::new(text).color(fg)).wrap()),
                        |ui| {
                            if ui.add(button).clicked() {
                                platform::open_url(&url);
                            }
                        },
                    );
                });
            }
        }

        // ---------------------------------------------------------------- help
        let mut copy_log = false;
        if self.show_help {
            egui::Panel::top("help").show_separator_line(false).frame(look::card_frame(COAL_2, look::LINE).outer_margin(Margin::symmetric(16, 6))).show(ui, |ui| {
                // on a low window the help scrolls and leaves room for the rest
                let room = (ctx.content_rect().height() * 0.42).max(180.0);
                egui::ScrollArea::vertical().id_salt("help").max_height(room).auto_shrink([false, true]).show(ui, |ui| {
                    ui.label(RichText::new(tr.t("help_title")).family(FontFamily::Name("medium".into())).size(15.0));
                    for k in ["help_1", "help_2", "help_3"] {
                        ui.label(tr.t(k));
                    }
                    ui.add_space(4.0);
                    ui.label(RichText::new(tr.t("help_blocks_q")).family(FontFamily::Name("medium".into())));
                    ui.label(RichText::new(tr.t("help_blocks_a")).color(SNOW_DIM));
                    ui.add_space(2.0);
                    ui.horizontal_wrapped(|ui| {
                        if ui.link(tr.t("help_guide")).clicked() {
                            platform::open_url(GUIDE);
                        }
                        ui.label("·");
                        if ui.link(tr.t("help_faq")).clicked() {
                            platform::open_url(FAQ);
                        }
                        ui.label("·");
                        if ui.link(tr.t("help_discord")).clicked() {
                            platform::open_url(DISCORD);
                        }
                        ui.label("·");
                        if ui.link(tr.t("help_copy_log")).clicked() {
                            copy_log = true;
                        }
                    });
                    ui.label(RichText::new(tr.t("help_safety")).small().color(AMBER));
                    ui.label(RichText::new(tr.t("help_risk")).small().color(SNOW_DIM));
                });
            });
        }

        // ---------------------------------------------------------------- footer
        let explorer = match conf::check_address(&self.address) {
            AddressCheck::Mainnet(a) => format!("{EXPLORER}address/{a}"),
            _ => EXPLORER.to_string(),
        };
        // Footer: small links split by dim dots,
        // and on the right either a short notice ("Settings saved") or the licence.
        egui::Panel::bottom("footer").show_separator_line(false).frame(egui::Frame::new().inner_margin(Margin { left: 20, right: 20, top: 6, bottom: 10 })).show(ui, |ui| {
            ui.horizontal(|ui| {
                ui.spacing_mut().item_spacing.x = 7.0;
                let links = [("nember.org".to_string(), SITE), (tr.t("link_explorer").to_string(), explorer.as_str()), (tr.t("link_guide").to_string(), GUIDE)];
                for (i, (text, url)) in links.iter().enumerate() {
                    if i > 0 {
                        ui.label(RichText::new("·").small().color(SLATE.gamma_multiply(1.8)));
                    }
                    if ui.link(RichText::new(text.as_str()).small().color(FROST)).clicked() {
                        platform::open_url(url);
                    }
                }
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    match &self.toast {
                        Some((text, bad, at)) if at.elapsed() < Duration::from_secs(4) => {
                            ui.label(RichText::new(text).small().color(if *bad { GLOW } else { GOOD }));
                        }
                        _ => {
                            ui.label(RichText::new("Open source · MIT").small().color(SNOW_DIM.gamma_multiply(0.8)));
                        }
                    }
                });
            });
        });

        // ---------------------------------------------------------------- main
        let mut do_start = false;
        let mut do_stop = false;
        let mut settings_changed = false;
        let mut gui_changed = false;
        // Start / Stop stays in sight, whatever is open above it.
        egui::Panel::bottom("action").show_separator_line(false).frame(egui::Frame::new().inner_margin(Margin { left: 16, right: 16, top: 10, bottom: 8 })).show(ui, |ui| {
            look::column(ui, |ui| {
                let ready = running || self.valid_conf().is_some();
                if look::main_button(ui, &tr.t(if running { "stop" } else { "start" }), !running, ready).clicked() && ready {
                    (do_start, do_stop) = (!running, running);
                }
            });
        });
        egui::CentralPanel::default().frame(egui::Frame::new().inner_margin(Margin { left: 16, right: 16, top: 4, bottom: 0 })).show(ui, |ui| {
            let scroll = egui::ScrollArea::vertical().auto_shrink([false, false]).show(ui, |ui| look::column(ui, |ui| {
                self.hero(ui, tr, stats.as_ref());

                // hints and errors
                let mut hint_text = None;
                if self.missing_exe {
                    hint_text = Some(tr.t("hint_missing_exe"));
                } else if let Some(e) = &self.start_error {
                    hint_text = Some(e.clone());
                } else if self.heat_now && self.miner.is_some() {
                    hint_text = Some(tr.f("hint_too_hot", &[("stop", &miner::HOT_C.to_string())]));
                } else if let Some(h) = hint {
                    // cleared at every start, so a hint here belongs to this run
                    hint_text = Some(tr.t(h.key()));
                }
                if let Some(t) = hint_text {
                    look::card_frame(Color32::from_rgb(0x2A, 0x18, 0x10), GLOW.linear_multiply(0.5)).show(ui, |ui| {
                        ui.set_width(ui.available_width());
                        ui.label(RichText::new(t).color(SNOW));
                        ui.horizontal(|ui| {
                            if ui.link(tr.t("hint_open_faq")).clicked() {
                                platform::open_url(if self.missing_exe { FAQ_SAFETY } else { FAQ });
                            }
                            ui.label("·");
                            if ui.link(tr.t("help_discord")).clicked() {
                                platform::open_url(DISCORD);
                            }
                        });
                    });
                }

                if running {
                    self.live_card(ui, tr, stats.as_ref(), &explorer);
                    self.locked_card(ui, tr);
                } else {
                    // address
                    let addr_label = ui.label(RichText::new(tr.t("address_label")).color(SNOW_DIM)).id;
                    let check = conf::check_address(&self.address);
                    ui.horizontal(|ui| {
                        let w = ui.available_width() - 80.0;
                        let r = ui.add(egui::TextEdit::singleline(&mut self.address).align(egui::Align2::LEFT_CENTER).margin(Margin::symmetric(12, 9)).hint_text(tr.t("address_hint")).font(TextStyle::Monospace).desired_width(w).char_limit(64)).labelled_by(addr_label);
                        if r.changed() {
                            settings_changed = true;
                            self.restored = false;
                        }
                        if matches!(check, AddressCheck::Mainnet(_)) || (matches!(check, AddressCheck::Testnet(_)) && self.pool_choice == PoolChoice::Own) {
                            ui.label(RichText::new(tr.t("address_ok")).color(GOOD));
                        }
                    });
                    let msg = match check {
                        AddressCheck::Typo => Some(tr.t("address_typo")),
                        AddressCheck::NotAnAddress => Some(tr.t("address_bad")),
                        AddressCheck::Testnet(_) if self.pool_choice != PoolChoice::Own => Some(tr.t("address_testnet")),
                        _ => None,
                    };
                    if let Some(m) = msg {
                        ui.label(RichText::new(m).small().color(GLOW));
                    } else if self.restored {
                        ui.label(RichText::new(tr.t("settings_restored")).small().color(FROST));
                    }
                    ui.add_space(4.0);

                    let (s, g) = self.pool_ui(ui, tr);
                    settings_changed |= s;
                    gui_changed |= g;
                    ui.add_space(4.0);

                    let worker_label = ui.label(RichText::new(tr.t("worker_label")).color(SNOW_DIM)).id;
                    if ui.add(egui::TextEdit::singleline(&mut self.worker).align(egui::Align2::LEFT_CENTER).margin(Margin::symmetric(12, 9)).hint_text("livingroom").desired_width(f32::INFINITY).char_limit(32)).labelled_by(worker_label).changed() {
                        settings_changed = true;
                    }
                    if !self.worker.is_empty() && conf::check_worker(&self.worker).is_empty() {
                        ui.label(RichText::new("A–Z, 0–9, _ -").small().color(GLOW));
                    }
                    ui.add_space(4.0);

                    // GPU load
                    let load_label = ui.label(RichText::new(tr.f("load_label", &[("load", &self.load.to_string())])).color(SNOW_DIM)).id;
                    ui.spacing_mut().slider_width = ui.available_width();
                    let slider = egui::Slider::new(&mut self.load, 10..=100).step_by(5.0).show_value(false).trailing_fill(true);
                    let r = ui.add(slider).labelled_by(load_label);
                    if r.drag_stopped() || (r.changed() && !r.dragged()) {
                        settings_changed = true;
                    }
                    ui.label(RichText::new(tr.t("load_hint")).small().color(SNOW_DIM));
                    blocks_strip(ui, tr, &self.blocks.state(), false, &explorer);
                    ui.add_space(4.0);
                }
                // options
                look::card(ui, |ui| {
                    ui.spacing_mut().interact_size.y = 22.0;
                    ui.spacing_mut().item_spacing.x = 14.0;
                    ui.horizontal_wrapped(|ui| {
                        ui.add_enabled_ui(!running, |ui| {
                            if ui.checkbox(&mut self.gconf.classic_window, tr.t("classic_window")).on_hover_text(tr.t("classic_window_tip")).changed() {
                                gui_changed = true;
                            }
                        });
                        if platform::AUTOSTART_SUPPORTED {
                            let mut on = self.autostart_on;
                            if ui.checkbox(&mut on, tr.t("start_with_windows")).changed() && platform::set_autostart(on) {
                                self.autostart_on = on;
                                self.gconf.start_with_windows = on;
                                gui_changed = true;
                            }
                        }
                    });
                    ui.horizontal_wrapped(|ui| {
                        if ui.checkbox(&mut self.gconf.widget, tr.t("widget_show")).changed() {
                            gui_changed = true;
                        }
                        if self.gconf.widget {
                            gui_changed |= ui.checkbox(&mut self.gconf.widget_on_top, tr.t("widget_on_top")).changed();
                            gui_changed |= ui.checkbox(&mut self.gconf.widget_large, tr.t("widget_large")).changed();
                        }
                    });
                });
                // details
                ui.horizontal_wrapped(|ui| {
                    let label = if self.gconf.show_details { tr.t("hide_details") } else { tr.t("show_details") };
                    if ui.button(label).clicked() {
                        self.gconf.show_details = !self.gconf.show_details;
                        gui_changed = true;
                    }
                    if ui.button(tr.t("copy_log")).clicked() {
                        copy_log = true;
                    }
                });
                if self.gconf.show_details {
                    let classic = self.miner.as_ref().is_some_and(|m| m.classic);
                    egui::Frame::new().fill(COAL_3).stroke(Stroke::new(1.0, look::LINE)).corner_radius(CornerRadius::same(12)).inner_margin(Margin::same(8)).show(ui, |ui| {
                        ui.set_width(ui.available_width());
                        let log = self.log.lock().unwrap();
                        if classic {
                            ui.label(RichText::new(tr.t("log_in_classic")).small().color(SNOW_DIM));
                        } else if log.lines.is_empty() {
                            ui.label(RichText::new(tr.t("log_empty")).small().color(SNOW_DIM));
                        } else {
                            let row_h = ui.text_style_height(&TextStyle::Monospace);
                            egui::ScrollArea::both().max_height(220.0).stick_to_bottom(true).auto_shrink([false, true]).show_rows(ui, row_h, log.lines.len(), |ui, range| {
                                for line in log.lines.range(range) {
                                    let l = line.to_ascii_lowercase();
                                    let color = if l.contains("accepted") {
                                        GOOD
                                    } else if l.contains("rejected") || l.contains("error") || l.starts_with(" x ") {
                                        GLOW
                                    } else {
                                        Color32::from_rgb(0xB8, 0xB3, 0xAA)
                                    };
                                    ui.add(egui::Label::new(RichText::new(line).monospace().color(color)).wrap_mode(egui::TextWrapMode::Extend));
                                }
                            });
                        }
                    });
                }
                ui.add_space(16.0);
            }));
            look::fade_bottom(ui, scroll.inner_rect);
        });

        self.show_widget(ctx, tr, stats.as_ref());
        self.tr = tr_owned;
        if lang_changed.is_some() {
            self.save_gui_conf();
        }
        if copy_log {
            let addr = self.valid_conf().map(|c| c.address).unwrap_or_else(|| self.address.trim().to_string());
            let text = self.log.lock().unwrap().export(&addr);
            ctx.copy_text(text);
            self.toast(self.tr.t("log_copied"), false);
        }
        if settings_changed {
            self.save_miner_conf();
        }
        if gui_changed {
            self.gconf.custom_pool = self.own_pool.clone();
            self.save_gui_conf();
        }
        if do_stop {
            self.stop();
        }
        if do_start {
            self.begin_session(ctx);
        }

        // Redraw only when needed. While mining, `logic` asks once a second (the clock);
        // new log lines and status changes ask on their own; a message fades after 4 s.
        if self.toast.as_ref().is_some_and(|t| t.2.elapsed() < Duration::from_secs(5)) {
            ctx.request_repaint_after(Duration::from_millis(500));
        }
    }

    fn on_exit(&mut self, _gl: Option<&eframe::glow::Context>) {
        self.stop();
        self.remember_widget_place();
        let _ = conf::write_gui_conf(&self.conf_dir, &self.gconf);
        if let Some(m) = &self.mem_dir {
            let _ = conf::write_last_gui_conf(m, &self.gconf);
        }
    }
}

impl App {
    /// The pool choice. Returns (miner settings changed, window settings changed).
    fn pool_ui(&mut self, ui: &mut egui::Ui, tr: &Tr) -> (bool, bool) {
        let (mut settings, mut gui) = (false, false);
        ui.label(RichText::new(tr.t("pool_label")).color(SNOW_DIM));
        let choices = [(PoolChoice::Auto, "pool_auto", "auto"), (PoolChoice::Pick, "pool_pick", "pick"), (PoolChoice::Own, "pool_own", "own")];
        let items = choices.map(|(choice, key, _)| (self.pool_choice == choice, tr.t(key)));
        if let Some((choice, _, name)) = look::segments(ui, &items).map(|i| choices[i]).filter(|c| c.0 != self.pool_choice) {
            // The list opens on the pool that was about to be used.
            if choice == PoolChoice::Pick {
                if let Some(p) = self.chosen().or_else(|| self.ranked(self.kind()).first().copied()) {
                    self.gconf.pool_pick = p.id.to_string();
                }
            }
            self.pool_choice = choice;
            self.gconf.pool_mode = name.to_string();
            (settings, gui) = (true, true);
        }
        if self.pool_choice == PoolChoice::Own {
            if ui.add(egui::TextEdit::singleline(&mut self.own_pool).align(egui::Align2::LEFT_CENTER).margin(Margin::symmetric(12, 9)).hint_text(tr.t("pool_own_hint")).desired_width(f32::INFINITY)).changed() {
                (settings, gui) = (true, true);
            }
            if conf::check_pool(&self.own_pool).is_none() {
                ui.label(RichText::new(tr.t("pool_bad")).small().color(GLOW));
            }
            return (settings, gui);
        }

        look::card(ui, |ui| {
            let items = [(!self.gconf.pool_solo, tr.t("pool_shared")), (self.gconf.pool_solo, tr.t("pool_solo"))];
            if let Some(solo) = look::segments(ui, &items).map(|i| i == 1).filter(|solo| *solo != self.gconf.pool_solo) {
                self.gconf.pool_solo = solo;
                if let Some(p) = self.ranked(self.kind()).first() {
                    self.gconf.pool_pick = p.id.to_string();
                }
                (settings, gui) = (true, true);
            }
            ui.label(RichText::new(tr.t(if self.gconf.pool_solo { "pool_solo_hint" } else { "pool_shared_hint" })).small().color(SNOW_DIM));

            if self.pool_choice == PoolChoice::Pick {
                let mut list: Vec<&'static Pool> = pools::POOLS.iter().filter(|p| p.kind == self.kind() && !self.net.off(p)).collect();
                list.sort_by(|a, b| self.net.fee(a).total_cmp(&self.net.fee(b)));
                egui::ScrollArea::vertical().id_salt("pools").max_height(203.0).auto_shrink([false, true]).show(ui, |ui| {
                    ui.spacing_mut().item_spacing.y = 3.0;
                    for p in list {
                        if self.pool_row(ui, tr, p, self.gconf.pool_pick == p.id).clicked() && self.gconf.pool_pick != p.id {
                            self.gconf.pool_pick = p.id.to_string();
                            (settings, gui) = (true, true);
                        }
                    }
                });
            }
            if let Some(p) = self.chosen() {
                if self.pool_choice == PoolChoice::Auto {
                    self.pool_row(ui, tr, p, false);
                }
                self.pool_facts(ui, tr, p);
            }
            if self.pool_choice == PoolChoice::Pick {
                gui |= ui.checkbox(&mut self.gconf.pool_backup, tr.t("pool_backup")).changed();
            }
        });
        (settings, gui)
    }

    /// One pool: a dot, its name, the fee, and in words whether it answers.
    fn pool_row(&self, ui: &mut egui::Ui, tr: &Tr, p: &Pool, selected: bool) -> egui::Response {
        let (dot, word) = match self.checker.status(p.id) {
            Status::Up => (GOOD, tr.t("pool_up")),
            Status::Down => (GLOW, tr.t("pool_down")),
            Status::Unknown => (Color32::from_gray(110), tr.t("pool_checking")),
        };
        let fee = tr.f("pool_fee", &[("fee", &trim_number(self.net.fee(p)))]);
        let (rect, r) = ui.allocate_exact_size(Vec2::new(ui.available_width(), 34.0), egui::Sense::click());
        let fill = if selected { GLOW.linear_multiply(0.22) } else if r.hovered() { SLATE } else { COAL_2 };
        let painter = ui.painter_at(rect);
        painter.rect(rect, CornerRadius::same(9), fill, Stroke::new(1.0, if selected || r.has_focus() { GLOW } else { fill }), egui::StrokeKind::Inside);
        painter.circle_filled(rect.left_center() + Vec2::new(13.0, 0.0), 4.5, dot);
        let right = painter.text(rect.right_center() - Vec2::new(10.0, 0.0), egui::Align2::RIGHT_CENTER, format!("{fee}  ·  {word}"), FontId::proportional(13.0), if dot == GLOW { GLOW } else { SNOW_DIM });
        let name = painter.with_clip_rect(egui::Rect::from_min_max(rect.min, egui::pos2(right.left() - 8.0, rect.bottom())));
        name.text(rect.left_center() + Vec2::new(26.0, 0.0), egui::Align2::LEFT_CENTER, p.name, FontId::new(14.0, FontFamily::Name("medium".into())), SNOW);
        r.widget_info(|| egui::WidgetInfo::selected(egui::Role::RadioButton, true, selected, format!("{}, {fee}, {word}", p.name)));
        r
    }

    /// What to expect from the chosen pool, in a few short lines.
    fn pool_facts(&self, ui: &mut egui::Ui, tr: &Tr, p: &Pool) {
        let small = |ui: &mut egui::Ui, t: String, c: Color32| {
            ui.label(RichText::new(t).small().color(c));
        };
        if let Some(b) = self.net.blocks_per_day(self.gconf.last_hashrate) {
            let speed = format_hashrate(self.gconf.last_hashrate);
            if p.kind == Kind::Solo {
                let m = (1440.0 / b).round() as u64;
                let every = if m >= 60 { tr.f("time_hm", &[("h", &blocks::group(m / 60)), ("m", &(m % 60).to_string())]) } else { tr.f("time_m", &[("m", &m.max(1).to_string())]) };
                small(ui, tr.f("pool_est_solo", &[("speed", &speed), ("time", &every)]), SNOW);
            } else if let Some(n) = self.net.nemb_per_day(p, self.gconf.last_hashrate) {
                let n = if n >= 10.0 { blocks::group(n.round() as u64) } else { format!("{n:.1}") };
                small(ui, tr.f("pool_est_shared", &[("speed", &speed), ("n", &n)]), SNOW);
            }
        }
        let pays = if p.min_payout > 0.0 { tr.f("pool_pays_from", &[("n", &trim_number(p.min_payout))]) } else { tr.t("pool_pays_direct") };
        small(ui, pays, SNOW_DIM);
        if !p.note.is_empty() {
            small(ui, tr.t(p.note), if p.note == "pool_note_ours" { SNOW_DIM } else { AMBER });
        }
        if let Some(s) = self.net.share(p).filter(|s| *s > pools::SHARE_LIMIT) {
            small(ui, tr.f("pool_big", &[("percent", &format!("{s:.0}"))]), AMBER);
        }
        if ui.link(RichText::new(format!("{} ›", tr.t("pool_page"))).small().color(FROST)).clicked() {
            platform::open_url(p.page);
        }
    }

    /// The top of the window: what the program does now, and the speed once the card works.
    /// Until then the coin.
    fn hero(&mut self, ui: &mut egui::Ui, tr: &Tr, stats: Option<&miner::Stats>) {
        let (dot, text) = status_line(self, tr, stats);
        let live = stats.filter(|_| self.miner.is_some());
        let status = |ui: &mut egui::Ui| {
            let text = RichText::new(text).size(15.0).color(if dot == GLOW || dot == HOT { dot } else { SNOW });
            let w = egui::WidgetText::from(text.clone()).into_galley(ui, Some(egui::TextWrapMode::Extend), f32::INFINITY, TextStyle::Body).size().x;
            if w + 20.0 > ui.available_width() {
                // no room for the dot: the words take its colour
                ui.add(egui::Label::new(text.color(dot)).wrap());
                return;
            }
            ui.horizontal(|ui| {
                ui.add_space((ui.available_width() - w - 18.0) / 2.0);
                let (r, _) = ui.allocate_exact_size(Vec2::splat(10.0), egui::Sense::hover());
                ui.painter().circle_filled(r.center(), 4.5, dot);
                ui.label(text);
            });
        };
        let tall = ui.ctx().content_rect().height();
        let at = match live.filter(|s| s.hashrate > 0.0) {
            None => ui.vertical_centered(|ui| {
                // smaller on a low window, so the settings stay in sight
                let size = ((tall - 520.0) * 0.4).clamp(64.0, 104.0);
                ui.add_space(4.0);
                let (r, _) = ui.allocate_exact_size(Vec2::splat(size), egui::Sense::hover());
                if let Some(t) = &self.coin {
                    egui::Image::new(t).paint_at(ui, r);
                }
                ui.add_space(4.0);
                status(ui);
                r.center()
            }),
            Some(s) => ui.vertical_centered(|ui| {
                ui.add_space(14.0);
                status(ui);
                let speed = format_hashrate(s.hashrate);
                let (number, unit) = speed.split_once(' ').unwrap_or((&speed, ""));
                let head = FontFamily::Name("head".into());
                let mut job = egui::text::LayoutJob::default();
                job.append(number, 0.0, egui::TextFormat::simple(FontId::new(58.0, head.clone()), SNOW));
                job.append(unit, 10.0, egui::TextFormat::simple(FontId::new(22.0, head), SNOW_DIM));
                let r = ui.label(job).rect;
                let t = s.runtime_s / 60;
                let time = if t >= 60 { tr.f("time_hm", &[("h", &(t / 60).to_string()), ("m", &(t % 60).to_string())]) } else { tr.f("time_m", &[("m", &t.to_string())]) };
                ui.label(RichText::new(tr.f("running_for", &[("time", &time)])).color(SNOW_DIM));
                ui.add_space(6.0);
                r.center()
            }),
        };
        // Whole points, and the middle of the window rather than of the number: a changing
        // speed must not move the glow and cost a second frame.
        let at = egui::pos2(ui.max_rect().center().x, at.inner.y).round();
        if at != self.hero_at {
            self.hero_at = at;
            ui.ctx().request_repaint();
        }
        ui.add_space(6.0);
    }

    /// While mining: the card, the shares, the pool and the blocks.
    fn live_card(&self, ui: &mut egui::Ui, tr: &Tr, stats: Option<&miner::Stats>, explorer: &str) {
        let stats = stats.filter(|_| self.miner.is_some());
        let dash = || "–".to_string();
        let devices = stats.map_or(&[][..], |s| &s.devices[..]);
        // Several cards: the hottest temperature, the power together.
        let hottest = devices.iter().max_by_key(|d| d.temp_c).filter(|d| d.temp_c > 0);
        let watts: f64 = devices.iter().map(|d| d.power_w).sum();
        look::card(ui, |ui| {
            let name = match devices {
                [] => tr.t("card"),
                [d] => short_gpu(&d.name),
                many => format!("{} × GPU", many.len()),
            };
            let temp = hottest.map_or(dash(), |d| format!("{} °C", d.temp_c));
            let shares = stats.map_or(dash(), |s| format!("{} / {}", s.accepted, s.rejected));
            let heat_tip = tr.f("temp_tip", &[("stop", &miner::HOT_C.to_string()), ("resume", &miner::COOL_C.to_string())]);
            let r = ui.columns(2, |c| {
                for (i, label, value, color, tip) in [(0, name, temp, if hottest.is_some_and(|d| d.hot()) { HOT } else { SNOW }, heat_tip), (1, tr.t("shares"), shares, SNOW, tr.t("shares_tip"))] {
                    c[i].vertical_centered(|ui| {
                        ui.spacing_mut().item_spacing.y = 2.0;
                        ui.add(egui::Label::new(RichText::new(label).color(SNOW_DIM)).truncate()).on_hover_text(&tip);
                        ui.add(egui::Label::new(RichText::new(value).size(24.0).family(FontFamily::Name("head".into())).color(color)).truncate()).on_hover_text(&tip);
                    });
                }
                c[0].min_rect().union(c[1].min_rect())
            });
            ui.painter().vline(r.center().x, r.y_range().shrink(6.0), Stroke::new(1.0, look::LINE));
            look::divider(ui);
            ui.spacing_mut().interact_size.y = 20.0;

            if devices.len() > 1 {
                for d in devices {
                    let mut v = format_hashrate(d.hashrate);
                    if d.temp_c > 0 {
                        v += &format!(" · {} °C", d.temp_c);
                    }
                    if d.power_w > 0.0 {
                        v += &format!(" · {:.0} W", d.power_w);
                    }
                    look::fact(ui, &short_gpu(&d.name), &v, if d.hot() { HOT } else { SNOW });
                }
                look::divider(ui);
            }
            let fan = hottest.map_or(dash(), |d| format!("{}%", d.fan_pct));
            let power = if watts > 0.0 { format!("{watts:.0} W") } else { dash() };
            look::fact(ui, &tr.t("w_fan_power"), &format!("{fan} · {power}"), SNOW);
            match self.pool_in_use(stats) {
                None => look::fact(ui, &tr.t("pool_label"), &self.own_pool, SNOW),
                Some(p) => {
                    let backup = self.chosen_first().is_some_and(|f| f.id != p.id);
                    look::fact(ui, &tr.t("pool_label"), p.name, if backup { AMBER } else { SNOW });
                    if backup {
                        ui.label(RichText::new(tr.f("pool_now_backup", &[("name", p.name)])).small().color(AMBER));
                    }
                    if p.kind == Kind::Shared && ui.link(RichText::new(format!("{} ›", tr.t("pool_balance"))).color(FROST)).clicked() {
                        platform::open_url(p.page);
                    }
                }
            }
            if self.heat_pauses > 0 && !self.heat_now && self.miner.is_some() {
                ui.label(RichText::new(tr.f("heat_note", &[("count", &self.heat_pauses.to_string())])).small().color(AMBER));
            }
            blocks_strip(ui, tr, &self.blocks.state(), true, explorer);
        });
        ui.add_space(4.0);
    }

    /// While mining: the settings of this run, to read only.
    fn locked_card(&self, ui: &mut egui::Ui, tr: &Tr) {
        look::card(ui, |ui| {
            ui.label(RichText::new(tr.t("address_label")).color(SNOW_DIM));
            ui.add(egui::Label::new(RichText::new(self.address.trim()).monospace().color(SNOW)).truncate());
            let mut line = tr.f("load_label", &[("load", &self.load.to_string())]);
            if !self.worker.is_empty() {
                line = format!("{}  ·  {line}", self.worker);
            }
            ui.add(egui::Label::new(line).wrap());
            ui.label(RichText::new(tr.t("locked_while_mining")).small().color(SNOW_DIM));
        });
        ui.add_space(4.0);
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
        if !self.gconf.widget {
            // Closed just now: next time it opens where it was.
            if self.remember_widget_place() {
                self.widget_start = self.widget.lock().unwrap().pos.take();
                let _ = conf::write_gui_conf(&self.conf_dir, &self.gconf);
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
        ctx.show_viewport_deferred(widget::id(), widget::builder(self.widget_start, self.gconf.widget_on_top, self.gconf.widget_large, rows), move |ui, _| widget::draw(ui, &shared));
        if changed {
            ctx.request_repaint_of(widget::id());
        }
    }

    /// Copies the widget's place into the settings. False when it was not open.
    fn remember_widget_place(&mut self) -> bool {
        let Some(p) = self.widget.lock().unwrap().pos else { return false };
        (self.gconf.widget_x, self.gconf.widget_y) = (Some(p.x), Some(p.y));
        true
    }

    fn widget_data(&self, tr: &Tr, stats: Option<&miner::Stats>) -> widget::Data {
        let stats = stats.filter(|_| self.miner.is_some());
        let dash = "–".to_string();
        let (state_color, _) = status_line(self, tr, stats);
        let state = if self.retry_at.is_some() {
            "w_retry"
        } else if self.miner.is_none() {
            if self.failed { "state_failed" } else { "state_stopped" }
        } else {
            match stats {
                None => "state_starting",
                Some(s) if !s.connected => "w_connecting",
                Some(s) if s.devices.iter().any(|d| d.overheated()) => "w_too_hot",
                Some(s) if s.devices.iter().any(|d| d.paused.is_some()) => "w_paused",
                Some(s) if s.hashrate <= 0.0 => "w_preparing",
                _ => "w_mining",
            }
        };
        // Several cards: the hottest temperature, the power together.
        let hottest = stats.and_then(|s| s.devices.iter().max_by_key(|d| d.temp_c)).filter(|d| d.temp_c > 0);
        let watts: f64 = stats.map_or(0.0, |s| s.devices.iter().map(|d| d.power_w).sum());
        let mut rows = vec![
            (
                tr.t("w_fan_power"),
                format!("{} · {}", hottest.map_or(dash.clone(), |d| format!("{}%", d.fan_pct)), if watts > 0.0 { format!("{watts:.0} W") } else { dash.clone() }),
            ),
            (tr.t("shares"), stats.map_or(dash.clone(), |s| format!("{} / {}", s.accepted, s.rejected))),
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
        widget::Data {
            state: tr.t(state),
            state_color,
            working: stats.is_some_and(|s| s.hashrate > 0.0),
            speed: stats.filter(|s| s.hashrate > 0.0).map_or(dash.clone(), |s| format_hashrate(s.hashrate)),
            temp: hottest.map_or(dash.clone(), |d| format!("{} °C", d.temp_c)),
            temp_color: if hottest.is_some_and(|d| d.hot()) { HOT } else { SNOW },
            rows,
            close_tip: tr.t("widget_close"),
            open_tip: tr.t("widget_open"),
            large: self.gconf.widget_large,
        }
    }
}

/// 0.85 → "0.85", 1.0 → "1".
fn trim_number(n: f64) -> String {
    let s = format!("{n:.3}");
    s.trim_end_matches('0').trim_end_matches('.').to_string()
}

/// "Blocks found" under the three status boxes: one quiet row, full width, so it fits a
/// 420 px window. The words on the right go to a second row only when they do not fit.
/// Hidden until the explorer has answered once for this address.
fn blocks_strip(ui: &mut egui::Ui, tr: &Tr, st: &blocks::State, running: bool, explorer: &str) {
    let Some(total) = st.total else { return };
    let now = Instant::now();
    let fresh = st.highlight(now);
    if let (Some(_), Some((t, _, _))) = (fresh, st.new_block) {
        ui.ctx().request_repaint_after(blocks::HIGHLIGHT.saturating_sub(now.duration_since(t)));
    }
    let note = fresh.map(|h| RichText::new(tr.f("block_new", &[("height", &h.map(blocks::group).unwrap_or_else(|| "?".into()))])).small().color(AMBER));
    let session = match (running, st.session()) {
        (true, Some(n)) => Some(RichText::new(tr.f("blocks_session", &[("n", &blocks::group(n))])).small().color(SNOW_DIM)),
        _ => None,
    };
    let link = RichText::new(format!("{} ›", tr.t("link_explorer"))).small().color(FROST);
    let label = RichText::new(tr.t("blocks_found")).small().color(SNOW_DIM);
    let number = RichText::new(blocks::group(total)).size(16.0).family(FontFamily::Name("medium".into())).color(if st.stale { SNOW_DIM } else { SNOW });
    // The border is always drawn (same colour as the box when quiet), so a new block moves nothing.
    let border = if fresh.is_some() { AMBER } else { COAL_2 };
    let r = egui::Frame::new().fill(COAL_2).stroke(Stroke::new(1.0, border)).corner_radius(CornerRadius::same(9)).inner_margin(Margin::symmetric(10, 7)).show(ui, |ui| {
        ui.set_width(ui.available_width());
        let width = |t: &RichText| egui::WidgetText::from(t.clone()).into_galley(ui, Some(egui::TextWrapMode::Extend), f32::INFINITY, TextStyle::Body).size().x;
        let gap = ui.spacing().item_spacing.x;
        let left_w = width(&label) + width(&number) + gap + session.as_ref().map_or(0.0, |s| width(s) + gap);
        let right_w = width(&link) + note.as_ref().map_or(0.0, |n| width(n) + width(&RichText::new("·").small()) + 2.0 * gap);
        let one_row = left_w + right_w + 3.0 * gap <= ui.available_width();
        let mut open = false;
        // the notes and the link, in reading order (left to right)
        let mut right = |ui: &mut egui::Ui| {
            if let Some(n) = &note {
                ui.label(n.clone());
                ui.label(RichText::new("·").small().color(SNOW_DIM));
            }
            if ui.link(link.clone()).clicked() {
                open = true;
            }
        };
        ui.horizontal(|ui| {
            ui.label(label.clone());
            ui.label(number.clone());
            if let Some(s) = &session {
                ui.label(s.clone());
            }
            if one_row {
                let w = ui.available_width();
                ui.add_space((w - right_w - gap).max(0.0));
                right(ui);
            }
        });
        if !one_row {
            ui.horizontal_wrapped(|ui| right(ui));
        }
        if open {
            platform::open_url(explorer);
        }
    });
    let mut tip = tr.t("blocks_tip");
    if let Some(h) = st.last_height {
        tip = format!("{}

{tip}", tr.f("blocks_last", &[("height", &blocks::group(h))]));
    }
    if total == 0 {
        tip = format!("{}

{tip}", tr.t("blocks_zero_tip"));
    }
    if st.stale {
        let mins = st.updated.map(|u| (now.duration_since(u).as_secs() / 60).to_string()).unwrap_or_default();
        tip = format!("{}

{tip}", tr.f("blocks_stale", &[("minutes", &mins)]));
    }
    r.response.on_hover_text(tip);
}

fn status_line(app: &App, tr: &Tr, stats: Option<&miner::Stats>) -> (Color32, String) {
    if let Some(t) = app.retry_at {
        let secs = t.saturating_duration_since(Instant::now()).as_secs().to_string();
        return (AMBER, tr.f("state_retry", &[("seconds", &secs), ("try", &app.retries.to_string()), ("max", &MAX_RETRIES.to_string())]));
    }
    let Some(m) = &app.miner else {
        return if app.failed { (GLOW, tr.t("state_failed")) } else { (Color32::from_gray(90), tr.t("state_stopped")) };
    };
    if m.classic && stats.is_none() {
        return (GOOD, tr.t("state_classic"));
    }
    match stats {
        None => (AMBER, tr.t("state_starting")),
        Some(s) if !s.connected => (AMBER, tr.t("state_connecting")),
        Some(s) => {
            if let Some(d) = s.devices.iter().find(|d| d.overheated()) {
                (HOT, tr.f("state_too_hot", &[("temp", &d.temp_c.to_string()), ("resume", &miner::COOL_C.to_string())]))
            } else if let Some(reason) = s.devices.iter().find_map(|d| d.paused.clone()) {
                (AMBER, tr.f("state_paused", &[("reason", &reason)]))
            } else if s.hashrate <= 0.0 {
                (AMBER, tr.t("state_dag"))
            } else if m.classic {
                (GOOD, tr.t("state_classic"))
            } else {
                (GOOD, tr.t("state_mining"))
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
