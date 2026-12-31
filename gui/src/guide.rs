// Copyright (c) 2026 Nember developers
// Distributed under the MIT software license, see the accompanying
// file LICENSE or http://www.opensource.org/licenses/mit-license.php.

//! Help with pictures: one picture and one or two short sentences at a time. The pictures are
//! drawn here from the program's own words and colours, so they always match the window, in
//! every language, dark and light.

use crate::icons::{self, Icon};
use crate::look::{self, head, medium};
use crate::pages::Act;
use crate::ring::{self, Fin, Fins};
use crate::scene::{self, Scene};
use crate::theme as c;
use crate::*;
use eframe::egui::{Align2, FontId, Pos2, Rect, Sense, Shape};

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Topic {
    Address,
    Today,
    When,
    Hours,
    Solar,
    Price,
    Room,
    Card,
    Pool,
    Log,
    History,
    Readings,
    Settings,
    Trouble,
    Telegram,
    Discord,
}

/// A place to go from a step.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum Way {
    Url(&'static str, &'static str),
    CopyLog,
}

struct Step {
    text: &'static str,
    draw: fn(&mut Pen),
    ways: &'static [Way],
}

const fn step(text: &'static str, draw: fn(&mut Pen)) -> Step {
    Step { text, draw, ways: &[] }
}

const ASK: &[Way] = &[Way::CopyLog, Way::Url("help_discord", DISCORD)];

impl Topic {
    /// In the order a beginner needs them.
    pub const ALL: [Topic; 16] = [
        Topic::Address,
        Topic::Today,
        Topic::Trouble,
        Topic::When,
        Topic::Hours,
        Topic::Card,
        Topic::Pool,
        Topic::Log,
        Topic::History,
        Topic::Settings,
        Topic::Telegram,
        Topic::Discord,
        Topic::Solar,
        Topic::Price,
        Topic::Room,
        Topic::Readings,
    ];

    pub fn title(self) -> &'static str {
        match self {
            Topic::Address => "guide_address",
            Topic::Today => "guide_today",
            Topic::When => "guide_when",
            Topic::Hours => "guide_hours",
            Topic::Solar => "guide_solar",
            Topic::Price => "price_guide",
            Topic::Room => "guide_room",
            Topic::Card => "guide_card",
            Topic::Pool => "guide_pool",
            Topic::Log => "guide_log",
            Topic::History => "guide_history",
            Topic::Readings => "guide_readings",
            Topic::Settings => "guide_settings",
            Topic::Trouble => "guide_trouble",
            Topic::Telegram => "guide_tg",
            Topic::Discord => "guide_dc",
        }
    }

    fn icon(self) -> Icon {
        match self {
            Topic::Address => icons::WALLET,
            Topic::Today => icons::HOUSE,
            Topic::When => icons::CALENDAR_CLOCK,
            Topic::Hours => icons::CLOCK,
            Topic::Solar => icons::SUN,
            Topic::Price => icons::ZAP,
            Topic::Room => icons::THERMOMETER,
            Topic::Card => icons::CPU,
            Topic::Pool => icons::WAYPOINTS,
            Topic::Log => icons::TERMINAL,
            Topic::History => icons::HISTORY,
            Topic::Readings => icons::TOGGLE,
            Topic::Settings => icons::SETTINGS,
            Topic::Trouble => icons::CIRCLE_HELP,
            Topic::Telegram => icons::BELL,
            Topic::Discord => icons::MESSAGE,
        }
    }

    fn steps(self) -> &'static [Step] {
        const ADDRESS: &[Step] = &[
            Step { text: "guide_address_1", draw: wallet_new, ways: &[Way::Url("link_web_wallet", WALLET)] },
            step("guide_address_2", wallet_words),
            step("guide_address_3", wallet_copy),
            step("guide_address_4", address_paste),
        ];
        const TODAY: &[Step] = &[step("guide_today_1", start_stop), step("guide_today_2", ring_read), step("guide_today_3", ring_whole)];
        const WHEN: &[Step] = &[step("guide_when_1", when_always), step("guide_when_2", when_hours), step("guide_when_3", when_solar), step("price_guide_when", when_price)];
        const HOURS: &[Step] = &[step("guide_hours_1", hours_drag), step("guide_hours_2", hours_days), step("guide_hours_3", hours_start)];
        const SOLAR: &[Step] = &[step("guide_solar_1", solar_meter), step("guide_solar_2", solar_source), step("guide_solar_3", solar_sign)];
        const PRICE: &[Step] = &[step("price_guide_1", price_find), step("price_guide_2", price_look), step("price_guide_3", price_paste), step("price_guide_4", price_limit)];
        const ROOM: &[Step] = &[step("guide_room_1", room_which), step("guide_room_2", room_choose), step("guide_room_3", room_curve)];
        const CARD: &[Step] = &[step("guide_card_1", card_scale), step("guide_card_2", card_air), step("guide_card_3", card_load)];
        const POOL: &[Step] = &[step("guide_pool_1", pool_auto), step("guide_pool_2", pool_shared), step("guide_pool_3", pool_solo)];
        const LOG: &[Step] = &[step("guide_log_1", log_good), step("guide_log_2", log_bad), Step { text: "guide_log_3", draw: log_ask, ways: ASK }];
        const HISTORY: &[Step] = &[step("guide_history_1", days_read), step("guide_history_2", days_click)];
        const READINGS: &[Step] = &[step("guide_readings_1", home_extra), step("guide_readings_2", home_key), step("guide_readings_3", home_paste), step("guide_readings_4", home_pick)];
        const SETTINGS: &[Step] = &[step("guide_settings_1", set_colors), step("guide_settings_2", set_widget), step("guide_settings_3", set_start)];
        const TROUBLE: &[Step] = &[
            step("guide_trouble_1", files),
            Step { text: "guide_trouble_2", draw: driver, ways: &[Way::Url("link_driver", platform::DRIVER_PAGE)] },
            step("guide_trouble_3", memory),
            Step { text: "guide_trouble_4", draw: log_ask, ways: ASK },
        ];
        const TELEGRAM: &[Step] = &[
            Step { text: "guide_tg_1", draw: tg_new, ways: &[Way::Url("tg_father", crate::phone::BOTFATHER)] },
            step("guide_tg_2", tg_paste),
            step("guide_tg_3", tg_start),
            step("guide_phone", phone_done),
        ];
        const DISCORD: &[Step] = &[step("guide_dc_1", dc_new), step("guide_dc_2", dc_paste), step("guide_phone", phone_done)];
        match self {
            Topic::Address => ADDRESS,
            Topic::Today => TODAY,
            Topic::When => WHEN,
            Topic::Hours => HOURS,
            Topic::Solar => SOLAR,
            Topic::Price => PRICE,
            Topic::Room => ROOM,
            Topic::Card => CARD,
            Topic::Pool => POOL,
            Topic::Log => LOG,
            Topic::History => HISTORY,
            Topic::Readings => READINGS,
            // Linux has no such switch
            Topic::Settings => if platform::AUTOSTART_SUPPORTED { SETTINGS } else { &SETTINGS[..2] },
            Topic::Trouble => TROUBLE,
            Topic::Telegram => TELEGRAM,
            Topic::Discord => DISCORD,
        }
    }
}

/// A text of the guide. `{start}` in it is the text of the button itself, so the two never differ.
fn words(tr: &Tr, key: &str) -> String {
    let text = tr.t(key).replace("{hot_c}", &miner::HOT_C.to_string()).replace("{cool_c}", &miner::COOL_C.to_string());
    let mut out = String::new();
    let mut rest = text.as_str();
    while let Some((before, after)) = rest.split_once('{') {
        let Some((name, end)) = after.split_once('}') else { break };
        out += before;
        out += &tr.t(name);
        rest = end;
    }
    out + rest
}

/// The "Help" button beside a name. True: clicked.
pub fn ask(ui: &mut egui::Ui, tr: &Tr, act: &mut Act, topic: Topic, step: usize, quiet: bool) {
    if look::ask(ui, &tr.t("help"), &tr.t(topic.title()), quiet) {
        act.help = Some((topic, step));
    }
}

/// The name of a page, a line under it, and the "Help" button.
pub fn title(ui: &mut egui::Ui, tr: &Tr, act: &mut Act, topic: Topic, step: usize, text: &str, under: &str) {
    if look::title_ask(ui, text, under, &tr.t("help"), &tr.t(topic.title())) {
        act.help = Some((topic, step));
    }
}

/// The name of a part of a page, and the "Help" button.
pub fn caption(ui: &mut egui::Ui, tr: &Tr, act: &mut Act, topic: Topic, step: usize, text: &str) {
    if look::caption_ask(ui, text, &tr.t("help"), &tr.t(topic.title())) {
        act.help = Some((topic, step));
    }
}

/// All of them, on the Help page.
pub fn list(ui: &mut egui::Ui, tr: &Tr, act: &mut Act) {
    look::caption(ui, &tr.t("guide_list"));
    ui.add_space(4.0);
    let columns = if ui.available_width() >= 900.0 { 3 } else if ui.available_width() >= 560.0 { 2 } else { 1 };
    let rows = Topic::ALL.len().div_ceil(columns);
    ui.columns(columns, |ui| {
        for (i, topic) in Topic::ALL.into_iter().enumerate() {
            if look::go(&mut ui[i / rows], topic.icon(), &tr.t(topic.title())) {
                act.help = Some((topic, 0));
            }
        }
    });
}

impl App {
    /// The open guide, above the page.
    pub fn guide_window(&mut self, ctx: &egui::Context, tr: &Tr, act: &mut Act) {
        let Some((topic, at)) = self.guide else { return };
        let steps = topic.steps();
        let at = at.min(steps.len() - 1);
        let last = at + 1 == steps.len();
        let mut to = Some(at);
        let screen = ctx.content_rect();
        let w = (screen.width() - 72.0).min(600.0);
        let b = c::back();
        let r = egui::Modal::new(egui::Id::unique("guide")).backdrop_color(Color32::from_rgba_unmultiplied(b.r(), b.g(), b.b(), 190)).frame(look::card_frame(c::panel(), c::line())).show(ctx, |ui| {
            ui.set_width(w);
            ui.spacing_mut().item_spacing.y = 0.0;
            let bar = ui.allocate_space(Vec2::new(w, 44.0)).1;
            let title = egui::Rect::from_min_max(bar.min, Pos2::new(bar.right() - 52.0, bar.bottom()));
            ui.scope_builder(egui::UiBuilder::new().max_rect(title).layout(egui::Layout::left_to_right(egui::Align::Center)), |ui| look::headline(ui, &tr.t(topic.title()), 23.0));
            let close = egui::Rect::from_min_size(Pos2::new(bar.right() - 44.0, bar.top()), Vec2::splat(44.0));
            if ui.scope_builder(egui::UiBuilder::new().max_rect(close), |ui| look::round(ui, icons::CLOSE, false, &tr.t("close_anyway"), false)).inner {
                to = None;
            }
            ui.add_space(10.0);

            // as high as the longest step needs, so the buttons stay where they are
            let galley = |ui: &egui::Ui, key: &str| ui.painter().layout(words(tr, key), FontId::proportional(17.0), c::ink(), w);
            let tall = steps.iter().map(|s| galley(ui, s.text).size().y + if s.ways.is_empty() { 0.0 } else { 50.0 }).fold(0.0, f32::max);
            let room = screen.height() - 230.0 - tall;
            let size = Vec2::new(w, (w * TALL / WIDE).min(room).max(90.0));
            let (rect, picture) = ui.allocate_exact_size(size, Sense::hover());
            ui.painter().rect(rect, 12.0, c::back(), Stroke::new(1.0, c::line()), egui::StrokeKind::Inside);
            let k = (size.x / WIDE).min(size.y / TALL);
            let area = egui::Rect::from_center_size(rect.center(), Vec2::new(WIDE, TALL) * k);
            let painter = ui.painter().with_clip_rect(rect);
            (steps[at].draw)(&mut Pen { p: &painter, o: area.min, k, tr, scene: &mut self.scene.borrow_mut(), logo: self.logo.as_ref().map(|l| l.id()) });
            let text = words(tr, steps[at].text);
            picture.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Image, true, &text));
            ui.add_space(16.0);

            let area = ui.allocate_space(Vec2::new(w, tall)).1;
            // a child of its own, so what it leaves empty stays
            let mut child = ui.new_child(egui::UiBuilder::new().id_salt("text").max_rect(area));
            {
                let ui = &mut child;
                ui.label(RichText::new(text).size(17.0));
                if !steps[at].ways.is_empty() {
                    ui.add_space(10.0);
                    ui.horizontal(|ui| {
                        for way in steps[at].ways {
                            match *way {
                                Way::Url(key, url) => {
                                    if look::small(ui, &format!("{} ›", tr.t(key)), false) {
                                        platform::open_url(url);
                                    }
                                }
                                Way::CopyLog => act.copy_log |= look::small(ui, &tr.t("copy_log"), false),
                            }
                        }
                    });
                }
            }
            ui.add_space(16.0);

            let bar = ui.allocate_space(Vec2::new(w, 44.0)).1;
            if at > 0 {
                ui.scope_builder(egui::UiBuilder::new().id_salt("back").max_rect(bar), |ui| {
                    if look::button(ui, None, &tr.t("guide_back"), false, true, false).clicked() {
                        to = Some(at - 1);
                    }
                });
            }
            ui.scope_builder(egui::UiBuilder::new().id_salt("next").max_rect(bar).layout(egui::Layout::right_to_left(egui::Align::Min)), |ui| {
                if look::button(ui, None, &tr.t(if last { "guide_done" } else { "guide_next" }), true, true, false).clicked() {
                    to = (!last).then_some(at + 1);
                }
            });
            let count = egui::RichText::new(format!("{} / {}", at + 1, steps.len())).font(medium(14.0)).color(c::dim());
            ui.put(egui::Rect::from_center_size(bar.center(), Vec2::new(70.0, 20.0)), egui::Label::new(count));
        });
        ctx.input_mut(|i| {
            if i.consume_key(egui::Modifiers::NONE, egui::Key::ArrowRight) && !last {
                to = Some(at + 1);
            }
            if i.consume_key(egui::Modifiers::NONE, egui::Key::ArrowLeft) && at > 0 {
                to = Some(at - 1);
            }
        });
        if r.should_close() {
            to = None;
        }
        self.guide = to.map(|n| (topic, n));
        if to != Some(at) {
            ctx.request_repaint();
        }
    }
}

// ------------------------------------------------------------------------ the pictures

/// The pictures are drawn on a sheet of this size.
const WIDE: f32 = 480.0;
const TALL: f32 = 240.0;

struct Pen<'a> {
    p: &'a egui::Painter,
    /// The upper left corner of the sheet, and how large a unit is.
    o: Pos2,
    k: f32,
    tr: &'a Tr,
    scene: &'a mut Scene,
    logo: Option<egui::TextureId>,
}

impl Pen<'_> {
    fn at(&self, x: f32, y: f32) -> Pos2 {
        self.o + Vec2::new(x, y) * self.k
    }

    fn rect(&self, x: f32, y: f32, w: f32, h: f32) -> Rect {
        Rect::from_min_size(self.at(x, y), Vec2::new(w, h) * self.k)
    }

    fn block(&self, x: f32, y: f32, w: f32, h: f32, round: f32, fill: Color32, line: Color32) {
        self.p.rect(self.rect(x, y, w, h), round * self.k, fill, Stroke::new(1.0, line), egui::StrokeKind::Inside);
    }

    /// One line of words, made smaller to fit in `room`.
    fn text(&self, x: f32, y: f32, align: Align2, text: &str, font: FontId, color: Color32, room: f32) -> f32 {
        let lay = |size: f32| self.p.layout_no_wrap(text.to_string(), FontId::new(size * self.k, font.family.clone()), color);
        let mut g = lay(font.size);
        if g.size().x > room * self.k {
            g = lay(font.size * room * self.k / g.size().x * 0.98);
        }
        let r = align.anchor_size(self.at(x, y), g.size());
        let w = g.size().x / self.k;
        self.p.galley(r.min, g, color);
        w
    }

    fn mid(&self, x: f32, y: f32, text: &str, size: f32, color: Color32, room: f32) {
        self.text(x, y, Align2::CENTER_CENTER, text, medium(size), color, room);
    }

    fn left(&self, x: f32, y: f32, text: &str, size: f32, color: Color32, room: f32) {
        self.text(x, y, Align2::LEFT_CENTER, text, FontId::proportional(size), color, room);
    }

    fn line(&self, points: &[(f32, f32)], width: f32, color: Color32) {
        self.p.add(Shape::line(points.iter().map(|q| self.at(q.0, q.1)).collect(), Stroke::new(width * self.k, color)));
    }

    fn dot(&self, x: f32, y: f32, r: f32, color: Color32) {
        self.p.circle_filled(self.at(x, y), r * self.k, color);
    }

    fn icon(&self, x: f32, y: f32, size: f32, icon: Icon, color: Color32) {
        icons::draw(self.p, Rect::from_center_size(self.at(x, y), Vec2::splat(size * self.k)), icon, color);
    }

    /// A button like those of the window. `x`, `y`: its middle.
    fn button(&self, x: f32, y: f32, w: f32, label: &str, main: bool) {
        let (fill, line, ink) = if main { (c::GLOW, c::GLOW, c::ON_GLOW) } else { (c::panel(), c::edge(), c::ink()) };
        self.block(x - w / 2.0, y - 18.0, w, 36.0, 18.0, fill, line);
        self.mid(x, y, label, 14.0, ink, w - 24.0);
    }

    fn field(&self, x: f32, y: f32, w: f32, text: &str) {
        self.block(x, y - 17.0, w, 34.0, 8.0, c::panel(), c::edge());
        self.text(x + 12.0, y, Align2::LEFT_CENTER, text, FontId::monospace(13.0), c::ink(), w - 24.0);
    }

    /// The state of the card, as on the first page.
    fn chip(&self, x: f32, y: f32, text: &str, color: Color32, room: f32) {
        let g = self.p.layout_no_wrap(text.into(), medium(14.0 * self.k), color).size().x / self.k;
        let w = (g + 40.0).min(room);
        self.block(x - w / 2.0, y - 15.0, w, 30.0, 8.0, c::back().lerp_to_gamma(color, 0.14), Color32::TRANSPARENT);
        self.dot(x - w / 2.0 + 15.0, y, 4.5, color);
        self.text(x - w / 2.0 + 27.0, y, Align2::LEFT_CENTER, text, medium(14.0), color, w - 36.0);
    }

    /// The arrow of the mouse, its tip at the place to click.
    fn mouse(&self, x: f32, y: f32) {
        const SHAPE: [(f32, f32); 7] = [(0.0, 0.0), (0.0, 23.0), (5.4, 18.0), (9.0, 26.0), (13.0, 24.2), (9.4, 16.6), (16.6, 16.0)];
        let points: Vec<Pos2> = SHAPE.iter().map(|q| self.at(x + q.0, y + q.1)).collect();
        // in two parts: the painter fills only shapes without a hollow
        for part in [&[0usize, 1, 2, 5, 6][..], &[2, 3, 4, 5][..]] {
            self.p.add(Shape::convex_polygon(part.iter().map(|i| points[*i]).collect(), Color32::WHITE, Stroke::NONE));
        }
        self.p.add(Shape::closed_line(points, Stroke::new(1.6 * self.k, Color32::from_rgb(0x14, 0x16, 0x1A))));
    }

    fn arrow(&self, from: (f32, f32), to: (f32, f32), color: Color32) {
        self.line(&[from, to], 2.4, color);
        self.tip(from, to, color);
    }

    fn tip(&self, from: (f32, f32), to: (f32, f32), color: Color32) {
        let d = Vec2::new(to.0 - from.0, to.1 - from.1).normalized() * 9.0;
        let side = d.rot90() * 0.7;
        self.line(&[(to.0 - d.x + side.x, to.1 - d.y + side.y), to, (to.0 - d.x - side.x, to.1 - d.y - side.y)], 2.4, color);
    }

    /// Right (true) or wrong, in a small disc.
    fn mark(&self, x: f32, y: f32, right: bool) {
        self.dot(x, y, 12.0, if right { c::good() } else { c::halt() });
        let ink = c::back();
        if right {
            self.line(&[(x - 5.0, y), (x - 1.4, y + 4.0), (x + 5.4, y - 4.0)], 2.6, ink);
        } else {
            self.line(&[(x - 4.0, y - 4.0), (x + 4.0, y + 4.0)], 2.6, ink);
            self.line(&[(x - 4.0, y + 4.0), (x + 4.0, y - 4.0)], 2.6, ink);
        }
    }

    /// The order of what to click.
    fn number(&self, x: f32, y: f32, n: usize) {
        self.p.circle(self.at(x, y), 11.0 * self.k, c::ink(), Stroke::NONE);
        self.mid(x, y, &n.to_string(), 13.0, c::back(), 20.0);
    }

    /// A browser with an address.
    fn browser(&self, x: f32, y: f32, w: f32, h: f32, url: &str) {
        self.block(x, y, w, h, 10.0, c::panel(), c::edge());
        for i in 0..3 {
            self.dot(x + 14.0 + 11.0 * i as f32, y + 15.0, 3.2, c::rest());
        }
        self.block(x + 50.0, y + 6.0, w - 62.0, 18.0, 9.0, c::back(), c::line());
        self.text(x + 60.0, y + 15.0, Align2::LEFT_CENTER, url, FontId::proportional(11.0), c::dim(), w - 84.0);
        self.line(&[(x + 1.0, y + 30.0), (x + w - 1.0, y + 30.0)], 1.0, c::line());
    }

    /// A screen on a foot.
    fn computer(&self, x: f32, y: f32, on: bool) {
        self.block(x - 36.0, y - 28.0, 72.0, 48.0, 6.0, c::panel(), c::edge());
        self.block(x - 30.0, y - 22.0, 60.0, 36.0, 3.0, if on { c::chosen() } else { c::back() }, Color32::TRANSPARENT);
        self.line(&[(x, y + 20.0), (x, y + 29.0)], 5.0, c::edge());
        self.line(&[(x - 16.0, y + 30.0), (x + 16.0, y + 30.0)], 3.0, c::edge());
        for i in 0..5 {
            self.line(&[(x - 16.0 + 8.0 * i as f32, y - 12.0), (x - 16.0 + 8.0 * i as f32, y + 4.0)], 3.4, if on { ring::warm(i as f32 / 4.0) } else { c::rest() });
        }
    }

    fn coin(&self, x: f32, y: f32, size: f32) {
        let r = Rect::from_center_size(self.at(x, y), Vec2::splat(size * self.k));
        match self.logo {
            Some(id) => drop(self.p.image(id, r, Rect::from_min_max(Pos2::ZERO, Pos2::new(1.0, 1.0)), Color32::WHITE)),
            None => self.dot(x, y, size / 2.0, c::GLOW),
        }
    }

    /// One of several, as in the lists of the window.
    fn choice(&self, x: f32, y: f32, w: f32, name: &str, right: &str, on: bool) {
        if on {
            self.block(x, y - 17.0, w, 34.0, 8.0, c::chosen(), Color32::TRANSPARENT);
            self.dot(x + 17.0, y, 7.5, c::GLOW);
            self.dot(x + 17.0, y, 3.2, c::back());
        } else {
            self.p.circle_stroke(self.at(x + 17.0, y), 7.0 * self.k, Stroke::new(1.5 * self.k, c::edge()));
        }
        let taken = if right.is_empty() { 0.0 } else { self.text(x + w - 10.0, y, Align2::RIGHT_CENTER, right, FontId::proportional(13.0), c::dim(), w * 0.4) + 10.0 };
        self.text(x + 33.0, y, Align2::LEFT_CENTER, name, medium(14.0), if on { c::ink() } else { c::dim() }, w - 45.0 - taken);
    }

    fn ring(&self, x: f32, y: f32, size: f32, fins: &Fins, now: Option<usize>) {
        ring::paint(self.p, self.rect(x, y, size, size), fins, now, false);
    }

    fn t(&self, key: &str) -> String {
        self.tr.t(key)
    }
}

fn day(what: impl Fn(usize) -> Fin) -> Fins {
    std::array::from_fn(|q| what(q / 4))
}

/// Hours of the night.
fn night(h: usize) -> Fin {
    if !(6..22).contains(&h) { Fin::Worked } else { Fin::Ahead }
}

// --- the address
fn wallet_new(d: &mut Pen) {
    d.browser(60.0, 18.0, 360.0, 204.0, "wallet.nember.org");
    d.coin(240.0, 98.0, 74.0);
    d.button(240.0, 176.0, 210.0, "Create a new wallet", true);
    d.mouse(306.0, 180.0);
}

fn wallet_words(d: &mut Pen) {
    // paper is white in both looks
    let (paper, ink) = (Color32::from_rgb(0xFC, 0xFB, 0xF9), Color32::from_rgb(0x5C, 0x58, 0x50));
    d.block(70.0, 16.0, 200.0, 208.0, 4.0, paper, c::edge());
    for i in 0..12 {
        let (x, y) = (86.0 + 92.0 * (i / 6) as f32, 42.0 + 31.0 * (i % 6) as f32);
        d.text(x + 12.0, y, Align2::RIGHT_CENTER, &(i + 1).to_string(), FontId::proportional(11.0), ink, 20.0);
        // a word written by hand, not one to be read
        let long = 34.0 + (i * 7 % 5) as f32 * 5.0;
        let wave: Vec<_> = (0..=24).map(|n| n as f32 / 24.0).map(|t| (x + 18.0 + long * t, y + 3.6 * (t * 26.0 + i as f32).sin() * (0.55 + 0.45 * (t * 9.0 + i as f32 * 2.0).cos()))).collect();
        d.line(&wave, 1.5, Color32::from_rgb(0x2A, 0x2E, 0x35));
    }
    // the pen
    d.line(&[(258.0, 196.0), (306.0, 128.0)], 9.0, c::GLOW);
    d.line(&[(251.0, 206.0), (258.0, 196.0)], 4.0, ink);
    // no photo of it
    d.block(362.0, 62.0, 62.0, 112.0, 10.0, c::panel(), c::edge());
    d.block(376.0, 96.0, 34.0, 26.0, 4.0, c::back(), c::dim());
    d.p.circle_stroke(d.at(393.0, 109.0), 7.0 * d.k, Stroke::new(2.0 * d.k, c::dim()));
    d.mark(424.0, 62.0, false);
}

fn wallet_copy(d: &mut Pen) {
    d.browser(30.0, 18.0, 420.0, 204.0, "wallet.nember.org");
    d.button(126.0, 134.0, 120.0, "Receive", true);
    d.number(72.0, 112.0, 1);
    d.arrow((196.0, 134.0), (226.0, 134.0), c::dim());
    d.field(240.0, 96.0, 184.0, "Nb4k…………Qx7f");
    d.button(332.0, 148.0, 150.0, "Copy address", true);
    d.number(262.0, 126.0, 2);
    d.mouse(380.0, 152.0);
}

fn address_paste(d: &mut Pen) {
    d.left(60.0, 40.0, &d.t("address_label"), 14.0, c::dim(), 260.0);
    d.field(60.0, 72.0, 360.0, "Nb4k…………Qx7f");
    for (x, w, key) in [(330.0, 44.0, "Ctrl"), (392.0, 28.0, "V")] {
        d.block(x, 24.0, w, 26.0, 5.0, c::panel(), c::edge());
        d.mid(x + w / 2.0, 37.0, key, 13.0, c::ink(), w - 6.0);
    }
    d.mid(383.0, 37.0, "+", 13.0, c::dim(), 10.0);
    d.mark(74.0, 114.0, true);
    d.text(94.0, 114.0, Align2::LEFT_CENTER, &d.t("address_ok"), medium(15.0), c::good(), 300.0);
    d.button(240.0, 178.0, 250.0, &d.t("start"), true);
    d.mouse(322.0, 183.0);
}

// --- the first page
fn start_stop(d: &mut Pen) {
    d.button(124.0, 78.0, 208.0, &d.t("start"), true);
    d.arrow((240.0, 78.0), (276.0, 78.0), c::dim());
    d.chip(370.0, 78.0, &d.t("w_mining"), c::good(), 170.0);
    d.button(124.0, 162.0, 208.0, &d.t("stop"), false);
    d.arrow((240.0, 162.0), (276.0, 162.0), c::dim());
    d.chip(370.0, 162.0, &d.t("state_stopped"), c::halt(), 170.0);
    d.mouse(196.0, 84.0);
}

fn ring_read(d: &mut Pen) {
    let fins = day(|h| match h {
        2..=8 => Fin::Worked,
        0..=14 => Fin::Rested,
        18..=22 => Fin::Planned,
        _ => Fin::Ahead,
    });
    d.ring(24.0, 6.0, 228.0, &fins, Some(59));
    d.icon(138.0, 100.0, 26.0, icons::MOON, c::dim());
    d.icon(138.0, 142.0, 26.0, icons::SUN, c::amber());
    for (i, (color, key)) in [(c::GLOW, "fin_worked"), (c::plan(), "fin_planned"), (c::rest(), "fin_rested")].into_iter().enumerate() {
        let y = 76.0 + 44.0 * i as f32;
        d.line(&[(290.0, y - 11.0), (290.0, y + 11.0)], 6.0, color);
        d.text(306.0, y, Align2::LEFT_CENTER, &d.t(key), medium(17.0), c::ink(), 164.0);
    }
}

fn ring_whole(d: &mut Pen) {
    let fins = day(night);
    let w = 236.0;
    let house = d.rect(8.0, 26.0, w, w * scene::HOUSE);
    ring::Face::lying(house).show(d.p, &fins);
    d.scene.house(d.p, house, scene::Source::Grid, 1.0);
    d.arrow((250.0, 100.0), (278.0, 100.0), c::dim());
    d.ring(288.0, 4.0, 184.0, &fins, None);
    d.button(240.0, 212.0, 230.0, &d.t("clock_show"), false);
    d.mouse(316.0, 214.0);
}

// --- when
fn modes(d: &Pen, on: usize) {
    for (i, (icon, key)) in [(icons::INFINITY, "when_always"), (icons::CLOCK, "when_hours"), (icons::SUN, "when_solar"), (icons::ZAP, "when_price")].into_iter().enumerate() {
        let y = 48.0 + 48.0 * i as f32;
        if i == on {
            d.block(20.0, y - 20.0, 204.0, 40.0, 9.0, c::chosen(), Color32::TRANSPARENT);
        }
        d.icon(42.0, y, 19.0, icon, if i == on { c::ember() } else { c::dim() });
        d.text(62.0, y, Align2::LEFT_CENTER, &d.t(key), medium(15.0), if i == on { c::ink() } else { c::dim() }, 154.0);
    }
}

fn when_always(d: &mut Pen) {
    modes(d, 0);
    d.ring(252.0, 12.0, 216.0, &[Fin::Worked; ring_fins()], None);
    d.mid(360.0, 120.0, &d.tr.f("time_h", &[("h", "24")]), 24.0, c::ink(), 100.0);
}

const fn ring_fins() -> usize {
    history::QUARTERS
}

fn when_hours(d: &mut Pen) {
    modes(d, 1);
    d.ring(252.0, 12.0, 216.0, &day(night), None);
    d.mid(360.0, 120.0, &d.tr.f("time_h", &[("h", "8")]), 24.0, c::ink(), 100.0);
}

fn sun(d: &Pen, x: f32, y: f32, r: f32) {
    d.dot(x, y, r, c::GLOW);
    for i in 0..12 {
        let v = Vec2::angled(i as f32 * std::f32::consts::TAU / 12.0);
        d.line(&[(x + v.x * r * 1.35, y + v.y * r * 1.35), (x + v.x * r * 1.75, y + v.y * r * 1.75)], 3.0, ring::warm(0.3));
    }
}

fn home(d: &Pen, x: f32, y: f32) {
    d.block(x - 38.0, y - 8.0, 76.0, 52.0, 2.0, c::panel(), c::edge());
    d.p.add(Shape::convex_polygon(vec![d.at(x - 50.0, y - 6.0), d.at(x, y - 44.0), d.at(x + 50.0, y - 6.0)], c::rest(), Stroke::NONE));
    // solar panels on the roof
    for i in 0..3 {
        let q = i as f32 * 11.0;
        d.line(&[(x + 8.0 + q, y - 32.0 + q * 0.76), (x + 14.0 + q, y - 27.4 + q * 0.76)], 7.0, c::link());
    }
    d.block(x - 9.0, y + 14.0, 18.0, 30.0, 1.0, c::back(), Color32::TRANSPARENT);
}

fn when_solar(d: &mut Pen) {
    modes(d, 2);
    sun(d, 282.0, 58.0, 16.0);
    d.arrow((306.0, 78.0), (330.0, 98.0), ring::warm(0.3));
    home(d, 356.0, 130.0);
    d.arrow((400.0, 156.0), (424.0, 172.0), ring::warm(0.3));
    d.computer(434.0, 204.0, true);
}

/// Hours with a line: those that are not above it glow.
fn hour_bars(d: &Pen, x: f32, w: f32, base: f32, tall: f32, limit: f32) {
    const V: [f32; 12] = [0.36, 0.30, 0.28, 0.42, 0.74, 0.92, 0.80, 0.50, 0.40, 0.66, 1.0, 0.62];
    let one = w / V.len() as f32;
    for (i, v) in V.into_iter().enumerate() {
        let low = v <= limit;
        d.block(x + one * i as f32 + 1.5, base - tall * v, one - 3.0, tall * v, 2.0, if low { c::GLOW } else { c::rest() }, Color32::TRANSPARENT);
    }
    let y = base - tall * limit;
    d.line(&[(x - 6.0, y - 1.5), (x + w + 6.0, y - 1.5)], 2.4, c::ink());
}

fn when_price(d: &mut Pen) {
    modes(d, 3);
    hour_bars(d, 256.0, 200.0, 196.0, 150.0, 0.52);
}

// --- set hours
fn hours_drag(d: &mut Pen) {
    d.ring(126.0, 6.0, 228.0, &day(|h| if (1..=6).contains(&h) { Fin::Worked } else { Fin::Ahead }), None);
    // the way of the pointer, just outside the ribs' inner ends
    let turn = |h: f32| Vec2::angled((h / 24.0 - 0.25) * std::f32::consts::TAU) * 64.0;
    let path: Vec<_> = (0..=30).map(|i| turn(1.4 + 5.0 * i as f32 / 30.0)).map(|v| (240.0 + v.x, 120.0 + v.y)).collect();
    d.line(&path, 2.4, c::ink());
    d.tip(path[26], path[30], c::ink());
    let v = turn(6.6) * 1.45;
    d.mouse(240.0 + v.x, 120.0 + v.y);
}

fn hours_days(d: &mut Pen) {
    for i in 0..7 {
        let x = 45.0 + 65.0 * i as f32;
        if i == 0 {
            d.block(x - 30.0, 34.0, 60.0, 92.0, 9.0, c::chosen(), Color32::TRANSPARENT);
        }
        ring::mini(d.p, d.rect(x - 23.0, 42.0, 46.0, 46.0), &if i == 0 { day(night) } else { [Fin::Ahead; ring_fins()] }, None, true);
        d.mid(x, 108.0, &d.t(&format!("day_{}", i + 1)), 15.0, if i == 0 { c::ink() } else { c::dim() }, 50.0);
    }
    d.mouse(56.0, 100.0);
    d.number(116.0, 172.0, 2);
    d.number(22.0, 28.0, 1);
    d.button(258.0, 172.0, 256.0, &d.t("hours_copy"), false);
}

fn hours_start(d: &mut Pen) {
    d.button(136.0, 120.0, 214.0, &d.t("start"), true);
    d.mouse(204.0, 126.0);
    d.arrow((254.0, 120.0), (284.0, 120.0), c::dim());
    // the computer stays on
    d.block(302.0, 48.0, 156.0, 108.0, 9.0, c::panel(), c::edge());
    d.block(310.0, 56.0, 140.0, 92.0, 4.0, c::back(), Color32::TRANSPARENT);
    ring::mini(d.p, d.rect(343.0, 64.0, 74.0, 74.0), &day(night), None, true);
    d.line(&[(380.0, 156.0), (380.0, 176.0)], 9.0, c::edge());
    d.line(&[(346.0, 178.0), (414.0, 178.0)], 5.0, c::edge());
    d.mark(458.0, 48.0, true);
}

// --- readings of the home
fn meter(d: &Pen, x: f32, y: f32, value: &str) {
    d.block(x - 38.0, y - 44.0, 76.0, 88.0, 9.0, c::panel(), c::edge());
    d.block(x - 30.0, y - 34.0, 60.0, 28.0, 4.0, c::back(), c::line());
    d.mid(x, y - 20.0, value, 14.0, c::ink(), 54.0);
    d.icon(x, y + 19.0, 24.0, icons::ZAP, c::amber());
}

fn solar_meter(d: &mut Pen) {
    sun(d, 48.0, 56.0, 15.0);
    d.arrow((70.0, 76.0), (88.0, 92.0), ring::warm(0.3));
    home(d, 116.0, 122.0);
    d.arrow((172.0, 126.0), (200.0, 126.0), c::dim());
    meter(d, 246.0, 126.0, "350 W");
    d.arrow((292.0, 126.0), (326.0, 126.0), c::dim());
    d.computer(382.0, 124.0, true);
    d.mark(284.0, 82.0, true);
}

fn solar_source(d: &mut Pen) {
    d.text(90.0, 36.0, Align2::LEFT_CENTER, &d.t("source_from"), medium(16.0), c::ink(), 300.0);
    d.choice(80.0, 78.0, 320.0, "Home Assistant", "", true);
    d.choice(80.0, 124.0, 320.0, "evcc", "", false);
    d.choice(80.0, 170.0, 320.0, &d.t("web_address"), "", false);
    d.mouse(228.0, 84.0);
}

fn solar_sign(d: &mut Pen) {
    meter(d, 96.0, 124.0, "350 W");
    d.icon(96.0, 48.0, 28.0, icons::MOON, c::dim());
    d.text(176.0, 66.0, Align2::LEFT_CENTER, &d.t("ha_above"), medium(15.0), c::ink(), 290.0);
    d.choice(176.0, 110.0, 250.0, &d.t("ha_buying"), "", true);
    d.choice(176.0, 156.0, 250.0, &d.t("ha_selling"), "", false);
    d.mouse(300.0, 116.0);
}

fn price_find(d: &mut Pen) {
    d.browser(50.0, 22.0, 380.0, 196.0, "");
    d.block(90.0, 74.0, 300.0, 36.0, 18.0, c::back(), c::edge());
    d.p.circle_stroke(d.at(112.0, 90.0), 6.5 * d.k, Stroke::new(2.2 * d.k, c::ember()));
    d.line(&[(117.0, 95.0), (122.0, 100.0)], 2.6, c::ember());
    d.left(134.0, 92.0, &d.t("price_guide_query"), 14.0, c::ink(), 240.0);
    for (i, w) in [220.0, 250.0, 190.0].into_iter().enumerate() {
        let y = 138.0 + 26.0 * i as f32;
        d.icon(102.0, y, 15.0, icons::ZAP, c::amber());
        d.line(&[(118.0, y), (118.0 + w, y)], 6.0, c::rest());
    }
}

fn price_look(d: &mut Pen) {
    d.browser(16.0, 30.0, 214.0, 180.0, "https://…");
    for (i, row) in ["[", " {\"time\": \"00:00\",", "  \"price\": 85.2},", " {\"time\": \"01:00\",", "  \"price\": 79.4},", " …"].into_iter().enumerate() {
        d.text(30.0, 78.0 + 21.0 * i as f32, Align2::LEFT_CENTER, row, FontId::monospace(12.0), c::ink(), 190.0);
    }
    d.browser(250.0, 30.0, 214.0, 180.0, "https://…");
    for i in 0..4 {
        d.block(264.0 + 48.0 * i as f32, 72.0, 40.0, 12.0, 4.0, c::rest(), Color32::TRANSPARENT);
    }
    d.block(264.0, 96.0, 186.0, 100.0, 5.0, c::back(), c::line());
    d.line(&[(274.0, 180.0), (300.0, 150.0), (326.0, 162.0), (356.0, 120.0), (388.0, 146.0), (438.0, 112.0)], 3.0, c::link());
    d.mark(230.0, 32.0, true);
    d.mark(462.0, 32.0, false);
}

fn price_paste(d: &mut Pen) {
    d.field(40.0, 60.0, 270.0, "https://…");
    d.button(382.0, 60.0, 124.0, &d.t("ha_connect"), true);
    d.mouse(408.0, 65.0);
    d.text(48.0, 116.0, Align2::LEFT_CENTER, &d.t("price_pick"), medium(15.0), c::ink(), 300.0);
    d.choice(40.0, 150.0, 400.0, "price", "85.2", true);
    d.choice(40.0, 190.0, 400.0, "time", "00:00", false);
}

fn price_limit(d: &mut Pen) {
    hour_bars(d, 60.0, 360.0, 212.0, 150.0, 0.52);
    d.text(60.0, 28.0, Align2::LEFT_CENTER, &d.t("price_limit"), medium(15.0), c::ink(), 300.0);
    d.arrow((78.0, 44.0), (78.0, 124.0), c::ink());
}

// --- the room
fn thermometer(d: &Pen, x: f32, y: f32, color: Color32) {
    d.block(x - 9.0, y - 46.0, 18.0, 74.0, 9.0, c::panel(), c::edge());
    d.line(&[(x, y - 16.0), (x, y + 32.0)], 5.0, color);
    d.p.circle(d.at(x, y + 34.0), 14.0 * d.k, color, Stroke::new(1.0, c::edge()));
}

fn room_which(d: &mut Pen) {
    // two rooms
    d.block(24.0, 40.0, 236.0, 126.0, 6.0, Color32::TRANSPARENT, c::edge());
    d.block(306.0, 40.0, 128.0, 126.0, 6.0, Color32::TRANSPARENT, c::edge());
    thermometer(d, 60.0, 116.0, c::GLOW);
    for r in [16.0, 26.0] {
        let arc: Vec<_> = (0..=12).map(|i| Vec2::angled((i as f32 / 12.0 - 0.5) * 1.5) * r).map(|v| (72.0 + v.x, 100.0 + v.y)).collect();
        d.line(&arc, 2.4, c::GLOW);
    }
    d.arrow((114.0, 100.0), (146.0, 100.0), c::dim());
    d.computer(202.0, 104.0, true);
    d.mark(142.0, 194.0, true);
    thermometer(d, 370.0, 116.0, c::dim());
    d.mark(370.0, 194.0, false);
}

fn room_choose(d: &mut Pen) {
    d.choice(50.0, 54.0, 380.0, &d.t("ha_room"), "21.5 °C", true);
    d.mouse(250.0, 60.0);
    d.text(56.0, 130.0, Align2::LEFT_CENTER, &d.t("room_rest"), medium(15.0), c::ink(), 280.0);
    d.text(424.0, 130.0, Align2::RIGHT_CENTER, "24 °C", head(18.0), c::ink(), 90.0);
    fin_scale(d, 56.0, 172.0, 368.0, 0.62);
}

/// The slider of the window: ribs that glow up to the value.
fn fin_scale(d: &Pen, x: f32, y: f32, w: f32, on: f32) {
    const N: usize = 40;
    for i in 0..N {
        let u = i as f32 / (N - 1) as f32;
        let lit = u <= on;
        let last = lit && (i + 1) as f32 / (N - 1) as f32 > on;
        let h = if last { 17.0 } else { 11.0 };
        d.line(&[(x + w * u, y - h), (x + w * u, y + h)], if last { 5.0 } else { 3.4 }, if lit { ring::warm(1.0 - u) } else { c::rest() });
    }
}

fn room_curve(d: &mut Pen) {
    let temp = |x: f32| {
        // up while the card works, slowly down while it rests
        let t = (x - 50.0) / 380.0 * 3.0;
        let (n, u) = (t.floor(), t.fract());
        let (low, high) = (if n < 1.0 { 178.0 } else { 116.0 }, 76.0);
        (if u < 0.6 { low + (high - low) * (u / 0.6) } else { high + (116.0 - high) * ((u - 0.6) / 0.4) }, u < 0.6)
    };
    let mut x = 50.0;
    while x < 428.0 {
        let ((a, works), (b, _)) = (temp(x), temp(x + 2.0));
        if (a - b).abs() < 8.0 {
            d.line(&[(x, a), (x + 2.4, b)], 4.0, if works { c::GLOW } else { c::edge() });
        }
        d.line(&[(x, 204.0), (x + 2.4, 204.0)], 8.0, if works { c::GLOW } else { c::rest() });
        x += 2.0;
    }
    d.line(&[(40.0, 74.0), (440.0, 74.0)], 2.0, c::ink());
    d.text(44.0, 56.0, Align2::LEFT_CENTER, "24 °C", medium(15.0), c::ink(), 90.0);
}

// --- the card
fn card_scale(d: &mut Pen) {
    let x = |t: f32| 50.0 + (t - 30.0) / 70.0 * 380.0;
    let (cool, hot) = (miner::COOL_C as f32, miner::HOT_C as f32);
    d.block(x(30.0), 112.0, x(hot) - x(30.0), 20.0, 4.0, c::good(), Color32::TRANSPARENT);
    d.block(x(hot), 112.0, x(100.0) - x(hot), 20.0, 4.0, c::hot(), Color32::TRANSPARENT);
    // where a working card usually is
    d.line(&[(x(62.0), 98.0), (x(62.0), 146.0)], 5.0, c::ink());
    d.mid(x(62.0), 82.0, "62 °C", 22.0, c::ink(), 100.0);
    d.icon(x(62.0), 48.0, 28.0, icons::CPU, c::ember());
    d.line(&[(x(hot), 104.0), (x(hot), 160.0)], 2.0, c::ink());
    d.mid(x(hot), 176.0, &format!("{hot:.0} °C"), 15.0, c::ink(), 80.0);
    icons::draw_filled(d.p, Rect::from_center_size(d.at(x(hot), 200.0), Vec2::splat(15.0 * d.k)), icons::SQUARE, c::halt());
    d.line(&[(x(cool), 132.0), (x(cool), 160.0)], 2.0, c::ink());
    d.mid(x(cool), 176.0, &format!("{cool:.0} °C"), 15.0, c::ink(), 80.0);
    icons::draw_filled(d.p, Rect::from_center_size(d.at(x(cool), 200.0), Vec2::splat(15.0 * d.k)), icons::PLAY, c::good());
}

fn card_picture(d: &mut Pen, x: f32, w: f32) {
    let r = d.rect(x, 120.0 - w * scene::CARD / 2.0, w, w * scene::CARD);
    d.scene.card(d.p, r);
}

fn card_air(d: &mut Pen) {
    card_picture(d, 90.0, 300.0);
    // air in from below and out to the sides
    for x in [170.0, 240.0, 310.0] {
        d.arrow((x, 232.0), (x, 206.0), c::link());
    }
    d.arrow((82.0, 116.0), (40.0, 104.0), c::GLOW);
    d.arrow((82.0, 146.0), (36.0, 146.0), c::GLOW);
    d.arrow((398.0, 116.0), (440.0, 104.0), c::GLOW);
    d.arrow((398.0, 146.0), (444.0, 146.0), c::GLOW);
}

fn card_load(d: &mut Pen) {
    d.text(50.0, 76.0, Align2::LEFT_CENTER, &d.tr.f("load_label", &[("load", "70")]), medium(18.0), c::ink(), 380.0);
    fin_scale(d, 54.0, 126.0, 372.0, 0.67);
    d.mouse(310.0, 132.0);
    d.arrow((286.0, 180.0), (200.0, 180.0), c::link());
}

// --- the pool
fn pool_auto(d: &mut Pen) {
    d.choice(70.0, 62.0, 340.0, &d.t("pool_auto"), "", true);
    d.choice(70.0, 112.0, 340.0, "Pool A", &d.t("pool_up"), false);
    d.choice(70.0, 156.0, 340.0, "Pool B", &d.t("pool_up"), false);
    d.mouse(260.0, 68.0);
    d.mark(410.0, 46.0, true);
}

fn pool_shared(d: &mut Pen) {
    for y in [48.0, 122.0, 196.0] {
        d.computer(64.0, y, true);
        d.arrow((112.0, y), (186.0, 122.0 + (y - 122.0) * 0.3), c::dim());
    }
    d.p.circle(d.at(240.0, 122.0), 40.0 * d.k, c::panel(), Stroke::new(1.5, c::edge()));
    d.icon(240.0, 122.0, 40.0, icons::WAYPOINTS, c::ember());
    d.arrow((292.0, 122.0), (322.0, 122.0), c::dim());
    for i in 0..9 {
        d.coin(350.0 + 42.0 * (i % 3) as f32, 80.0 + 42.0 * (i / 3) as f32, 30.0);
    }
}

fn pool_solo(d: &mut Pen) {
    d.computer(76.0, 122.0, true);
    d.arrow((126.0, 122.0), (166.0, 122.0), c::dim());
    d.icon(214.0, 122.0, 62.0, icons::CLOCK, c::dim());
    d.arrow((262.0, 122.0), (302.0, 122.0), c::dim());
    d.coin(382.0, 122.0, 126.0);
}

// --- the log
fn log_rows(d: &Pen, bad: bool) {
    d.block(30.0, 30.0, 420.0, 180.0, 10.0, c::panel(), c::edge());
    for i in 0..6 {
        let y = 54.0 + 26.0 * i as f32;
        let time = format!("14:0{i}:12");
        d.text(46.0, y, Align2::LEFT_CENTER, &time, FontId::monospace(12.5), c::dim(), 80.0);
        let (text, color) = if bad && i == 3 { ("**Rejected", c::alarm()) } else if i % 3 == 0 { ("**Accepted  38 ms", c::good()) } else { ("0:12 A3  12.40 Mh", c::dim()) };
        if i == if bad { 3 } else { 0 } {
            d.block(118.0, y - 13.0, 170.0, 26.0, 6.0, Color32::TRANSPARENT, color);
        }
        d.text(128.0, y, Align2::LEFT_CENTER, text, FontId::monospace(12.5), color, 250.0);
    }
}

fn log_good(d: &mut Pen) {
    log_rows(d, false);
    d.mark(312.0, 54.0, true);
}

fn log_bad(d: &mut Pen) {
    log_rows(d, true);
}

fn log_ask(d: &mut Pen) {
    d.button(120.0, 120.0, 180.0, &d.t("copy_log"), true);
    d.mouse(172.0, 126.0);
    d.arrow((222.0, 120.0), (256.0, 120.0), c::dim());
    // a talk
    d.block(272.0, 46.0, 184.0, 148.0, 12.0, c::panel(), c::edge());
    d.text(288.0, 68.0, Align2::LEFT_CENTER, "#mining-help", medium(14.0), c::ink(), 150.0);
    d.block(288.0, 86.0, 124.0, 44.0, 8.0, c::chosen(), Color32::TRANSPARENT);
    d.block(328.0, 140.0, 114.0, 40.0, 8.0, c::back(), c::line());
    for (x, y, w) in [(300.0, 100.0, 96.0), (300.0, 115.0, 70.0), (340.0, 153.0, 88.0), (340.0, 167.0, 54.0)] {
        d.line(&[(x, y), (x + w, y)], 5.0, c::edge());
    }
}

// --- the history
fn days(d: &Pen, base: f32, one: f32, on: Option<usize>) {
    for (i, n) in [6, 9, 4, 0, 11, 8, 13].into_iter().enumerate() {
        let x = 84.0 + 52.0 * i as f32;
        if on == Some(i) {
            d.block(x - 24.0, base - 13.0 * one - 10.0, 48.0, 13.0 * one + 34.0, 8.0, c::chosen(), Color32::TRANSPARENT);
        }
        for h in 0..n {
            let y = base - one * (h as f32 + 0.5);
            d.line(&[(x - 16.0, y), (x + 16.0, y)], one * 0.55, ring::warm(1.0 - h as f32 / 13.0));
        }
        d.line(&[(x - 18.0, base + 2.0), (x + 18.0, base + 2.0)], 1.5, c::edge());
        d.mid(x, base + 14.0, &d.t(&format!("day_{}", i + 1)), 13.0, c::dim(), 40.0);
        if i == 4 && on.is_none() {
            d.coin(x, base - one * n as f32 - 18.0, 28.0);
        }
    }
}

fn days_read(d: &mut Pen) {
    days(d, 206.0, 13.0, None);
}

fn days_click(d: &mut Pen) {
    days(d, 90.0, 6.0, Some(4));
    d.mouse(300.0, 58.0);
    d.arrow((292.0, 116.0), (292.0, 136.0), c::dim());
    ring::mini(d.p, d.rect(74.0, 124.0, 106.0, 106.0), &day(|h| if (4..15).contains(&h) { Fin::Worked } else { Fin::Rested }), None, false);
    for (i, (time, key)) in [("15:00", "ev_stop"), ("04:00", "ev_start")].into_iter().enumerate() {
        let y = 158.0 + 36.0 * i as f32;
        d.left(212.0, y, time, 14.0, c::dim(), 46.0);
        d.left(262.0, y, &d.t(key), 14.0, c::ink(), 200.0);
    }
}

// --- Home Assistant
fn home_extra(d: &mut Pen) {
    d.computer(116.0, 116.0, true);
    d.mark(152.0, 84.0, true);
    d.mid(220.0, 116.0, "+", 30.0, c::dim(), 40.0);
    d.block(270.0, 74.0, 170.0, 84.0, 12.0, Color32::TRANSPARENT, c::edge());
    d.mid(355.0, 116.0, "Home Assistant", 16.0, c::dim(), 150.0);
}

fn home_key(d: &mut Pen) {
    for (i, x) in [90.0, 240.0, 390.0].into_iter().enumerate() {
        d.p.circle(d.at(x, 116.0), 44.0 * d.k, c::panel(), Stroke::new(1.5, c::edge()));
        d.number(x - 34.0, 82.0, i + 1);
    }
    d.arrow((144.0, 116.0), (184.0, 116.0), c::dim());
    d.arrow((294.0, 116.0), (334.0, 116.0), c::dim());
    // the user, the shield, the key
    d.dot(90.0, 102.0, 11.0, c::ink());
    let bow: Vec<_> = (0..=16).map(|i| Vec2::angled(std::f32::consts::PI * (1.0 + i as f32 / 16.0)) * 21.0).map(|v| (90.0 + v.x, 140.0 + v.y)).collect();
    d.line(&bow, 5.0, c::ink());
    d.line(&[(240.0, 92.0), (260.0, 100.0), (259.0, 120.0), (240.0, 140.0), (221.0, 120.0), (220.0, 100.0), (240.0, 92.0)], 4.0, c::ink());
    d.p.circle_stroke(d.at(376.0, 116.0), 10.0 * d.k, Stroke::new(5.0 * d.k, c::GLOW));
    d.line(&[(386.0, 116.0), (414.0, 116.0), (414.0, 126.0)], 5.0, c::GLOW);
    d.line(&[(403.0, 116.0), (403.0, 124.0)], 5.0, c::GLOW);
}

fn home_paste(d: &mut Pen) {
    d.left(70.0, 30.0, &d.t("ha_url"), 14.0, c::dim(), 330.0);
    d.field(70.0, 58.0, 340.0, "homeassistant.local:8123");
    d.left(70.0, 100.0, &d.t("ha_key"), 14.0, c::dim(), 330.0);
    d.field(70.0, 128.0, 340.0, "••••••••••••••••••••••");
    d.button(140.0, 190.0, 140.0, &d.t("ha_connect"), true);
    d.mouse(176.0, 195.0);
}

fn home_pick(d: &mut Pen) {
    for (i, (key, value)) in [("ha_room", "21.5 °C"), ("ha_grid", "350 W"), ("ha_battery", "0 W")].into_iter().enumerate() {
        let y = 62.0 + 56.0 * i as f32;
        d.text(50.0, y, Align2::LEFT_CENTER, &d.t(key), medium(15.0), c::ink(), 200.0);
        d.block(270.0, y - 17.0, 160.0, 34.0, 8.0, c::panel(), c::edge());
        d.left(284.0, y, value, 14.0, c::ink(), 100.0);
        d.icon(412.0, y, 16.0, icons::CHEVRON_DOWN, c::ember());
        if i < 2 {
            d.line(&[(50.0, y + 28.0), (430.0, y + 28.0)], 1.0, c::line());
        }
    }
    d.mouse(410.0, 66.0);
}

// --- settings
fn set_colors(d: &mut Pen) {
    // both looks at once, whichever is on
    for (x, back, ink, line, key) in [(34.0, 0xF2EFEAu32, 0x14161Au32, 0xD8D2C8u32, "colors_light"), (254.0, 0x101215, 0xF2EFEA, 0x343942, "colors_dark")] {
        let rgb = |v: u32| Color32::from_rgb((v >> 16) as u8, (v >> 8) as u8, v as u8);
        d.block(x, 26.0, 192.0, 146.0, 10.0, rgb(back), c::edge());
        for i in 0..24 {
            let v = Vec2::angled(i as f32 / 24.0 * std::f32::consts::TAU);
            let color = if (3..15).contains(&i) { c::GLOW } else { rgb(line) };
            d.line(&[(x + 60.0 + v.x * 26.0, 98.0 + v.y * 26.0), (x + 60.0 + v.x * 40.0, 98.0 + v.y * 40.0)], 4.0, color);
        }
        for (i, w) in [62.0, 48.0, 56.0].into_iter().enumerate() {
            d.line(&[(x + 118.0, 76.0 + 22.0 * i as f32), (x + 118.0 + w, 76.0 + 22.0 * i as f32)], 6.0, rgb(ink).gamma_multiply(if i == 0 { 1.0 } else { 0.45 }));
        }
        d.mid(x + 96.0, 200.0, &d.t(key), 16.0, c::ink(), 180.0);
    }
}

fn set_widget(d: &mut Pen) {
    d.block(60.0, 14.0, 360.0, 200.0, 10.0, c::panel(), c::edge());
    d.block(70.0, 24.0, 340.0, 166.0, 4.0, c::side(), Color32::TRANSPARENT);
    for i in 0..4 {
        d.block(84.0, 36.0 + 36.0 * i as f32, 22.0, 22.0, 4.0, c::rest(), Color32::TRANSPARENT);
    }
    let r = d.rect(276.0, 42.0, 118.0, 118.0);
    d.p.circle(r.center(), r.width() / 2.0, c::back(), Stroke::new(1.0, c::line()));
    ring::mini(d.p, r.shrink(2.0 * d.k), &day(night), None, true);
    d.mid(335.0, 95.0, "62 °C", 14.0, c::ink(), 48.0);
    d.mid(335.0, 111.0, "12.4 MH/s", 9.0, c::dim(), 48.0);
    d.mouse(384.0, 140.0);
}

fn set_start(d: &mut Pen) {
    d.block(36.0, 78.0, 408.0, 76.0, 12.0, c::panel(), c::edge());
    d.left(56.0, 116.0, &d.t("start_with_windows"), 15.0, c::ink(), 300.0);
    d.block(376.0, 103.0, 48.0, 26.0, 13.0, c::GLOW, Color32::TRANSPARENT);
    d.dot(411.0, 116.0, 9.0, c::ON_GLOW);
    d.mouse(412.0, 122.0);
}

// --- messages to the phone
/// What someone said: the other side on the left, the user on the right.
fn bubble(d: &Pen, x: f32, y: f32, w: f32, text: &str, mine: bool) {
    let (fill, line) = if mine { (c::chosen(), c::GLOW) } else { (c::panel(), c::edge()) };
    d.block(if mine { x - w } else { x }, y - 17.0, w, 34.0, 12.0, fill, line);
    d.left(if mine { x - w + 14.0 } else { x + 14.0 }, y, text, 14.0, c::ink(), w - 28.0);
}

fn tg_new(d: &mut Pen) {
    d.dot(52.0, 40.0, 15.0, c::plan());
    d.icon(52.0, 40.0, 17.0, icons::MESSAGE, c::ink());
    d.mid(134.0, 40.0, "@BotFather", 16.0, c::ink(), 130.0);
    d.line(&[(30.0, 66.0), (450.0, 66.0)], 1.0, c::line());
    bubble(d, 450.0, 96.0, 104.0, "/newbot", true);
    bubble(d, 450.0, 140.0, 164.0, "my_miner_bot", true);
    bubble(d, 30.0, 192.0, 238.0, "123456789:AAE4k…………x7Qf", false);
    d.arrow((312.0, 192.0), (278.0, 192.0), c::GLOW);
    d.text(322.0, 192.0, Align2::LEFT_CENTER, &d.t("tg_key"), medium(14.0), c::ember(), 148.0);
}

fn tg_paste(d: &mut Pen) {
    d.left(60.0, 56.0, &d.t("tg_key"), 14.0, c::dim(), 340.0);
    d.field(60.0, 88.0, 360.0, "••••••••••••••••••••••••");
    d.button(140.0, 160.0, 160.0, &d.t("ha_connect"), true);
    d.mouse(184.0, 165.0);
}

fn tg_start(d: &mut Pen) {
    d.block(30.0, 30.0, 196.0, 180.0, 12.0, c::panel(), c::edge());
    d.mid(128.0, 54.0, "@my_miner_bot", 14.0, c::ink(), 170.0);
    d.line(&[(31.0, 74.0), (225.0, 74.0)], 1.0, c::line());
    d.block(48.0, 160.0, 160.0, 34.0, 8.0, c::plan(), Color32::TRANSPARENT);
    d.mid(128.0, 177.0, "START", 15.0, c::ink(), 140.0);
    d.mouse(164.0, 182.0);
    // the same by hand
    d.line(&[(240.0, 60.0), (240.0, 180.0)], 1.0, c::line());
    bubble(d, 450.0, 120.0, 112.0, "K7PM2XWQ", true);
}

fn dc_new(d: &mut Pen) {
    d.block(30.0, 24.0, 172.0, 192.0, 10.0, c::panel(), c::edge());
    d.left(48.0, 52.0, "# miner", 16.0, c::ink(), 100.0);
    d.icon(178.0, 52.0, 19.0, icons::SETTINGS, c::ember());
    for i in 0..3 {
        d.line(&[(50.0, 92.0 + 32.0 * i as f32), (142.0 - 14.0 * i as f32, 92.0 + 32.0 * i as f32)], 6.0, c::rest());
    }
    d.arrow((212.0, 120.0), (240.0, 120.0), c::dim());
    d.block(252.0, 24.0, 198.0, 192.0, 10.0, c::panel(), c::edge());
    for (i, text) in ["dc_menu_1", "dc_menu_2", "dc_menu_3"].into_iter().enumerate() {
        let y = 60.0 + 56.0 * i as f32;
        d.number(280.0, y, i + 1);
        d.text(302.0, y, Align2::LEFT_CENTER, &d.t(text), medium(16.0), c::ink(), 136.0);
    }
    d.mouse(182.0, 56.0);
}

fn dc_paste(d: &mut Pen) {
    d.button(120.0, 46.0, 188.0, &d.t("dc_copy"), false);
    d.arrow((226.0, 46.0), (258.0, 78.0), c::dim());
    d.left(60.0, 104.0, &d.t("dc_url"), 14.0, c::dim(), 340.0);
    d.field(60.0, 134.0, 360.0, "••••••••••••••••••••••••");
    d.button(140.0, 194.0, 160.0, &d.t("ha_connect"), true);
    d.mouse(184.0, 199.0);
}

fn phone_done(d: &mut Pen) {
    d.block(116.0, 8.0, 248.0, 224.0, 22.0, c::panel(), c::edge());
    d.block(210.0, 17.0, 60.0, 6.0, 3.0, c::rest(), Color32::TRANSPARENT);
    d.block(130.0, 36.0, 220.0, 84.0, 12.0, c::back(), c::line());
    d.text(146.0, 54.0, Align2::LEFT_CENTER, "Nember Miner", medium(14.0), c::ink(), 190.0);
    d.dot(151.0, 77.0, 5.0, c::good());
    d.left(163.0, 77.0, &d.t("w_mining"), 14.0, c::ink(), 176.0);
    d.left(146.0, 100.0, "24.1 MH/s · 62 °C · 118 W", 13.0, c::dim(), 190.0);
    d.block(130.0, 132.0, 220.0, 78.0, 12.0, c::back(), c::GLOW);
    d.icon(152.0, 171.0, 22.0, icons::BELL, c::ember());
    let g = d.p.layout(d.t("ev_hot"), FontId::proportional(14.0 * d.k), c::ink(), 164.0 * d.k);
    let at = d.at(176.0, 171.0) - Vec2::new(0.0, g.size().y / 2.0);
    d.p.galley(at, g, c::ink());
}

// --- when it does not start
fn files(d: &mut Pen) {
    // a zip, opened into one folder
    d.block(36.0, 74.0, 84.0, 96.0, 6.0, c::panel(), c::edge());
    for i in 0..7 {
        d.line(&[(if i % 2 == 0 { 72.0 } else { 80.0 }, 82.0 + 7.0 * i as f32), (if i % 2 == 0 { 78.0 } else { 86.0 }, 82.0 + 7.0 * i as f32)], 4.0, c::amber());
    }
    d.mid(78.0, 150.0, ".zip", 15.0, c::ink(), 70.0);
    d.arrow((134.0, 122.0), (172.0, 122.0), c::dim());
    d.block(190.0, 42.0, 90.0, 30.0, 7.0, c::plan(), Color32::TRANSPARENT);
    d.block(190.0, 54.0, 256.0, 150.0, 8.0, c::panel(), c::plan());
    for (i, (name, main)) in [("Nember Miner GUI.exe", true), ("nember-miner.exe", false), ("*.dll", false)].into_iter().enumerate() {
        let y = 86.0 + 40.0 * i as f32;
        d.block(206.0, y - 12.0, 20.0, 24.0, 3.0, if main { c::GLOW } else { c::rest() }, Color32::TRANSPARENT);
        d.left(238.0, y, name, 15.0, c::ink(), 190.0);
    }
    d.mark(446.0, 56.0, true);
}

fn driver(d: &mut Pen) {
    card_picture(d, 20.0, 230.0);
    d.arrow((330.0, 48.0), (330.0, 84.0), c::GLOW);
    d.block(276.0, 92.0, 172.0, 74.0, 12.0, c::panel(), c::edge());
    d.mid(362.0, 118.0, "NVIDIA", 15.0, c::dim(), 150.0);
    d.text(362.0, 144.0, Align2::CENTER_CENTER, "570+", head(24.0), c::ink(), 150.0);
    d.arrow((394.0, 48.0), (394.0, 84.0), c::GLOW);
    d.mark(448.0, 92.0, true);
}

fn memory(d: &mut Pen) {
    // another program in the way
    d.block(30.0, 50.0, 186.0, 136.0, 10.0, c::panel(), c::edge());
    d.line(&[(31.0, 76.0), (215.0, 76.0)], 1.0, c::line());
    d.block(82.0, 104.0, 82.0, 46.0, 22.0, c::rest(), Color32::TRANSPARENT);
    d.line(&[(96.0, 127.0), (114.0, 127.0)], 4.0, c::ink());
    d.line(&[(105.0, 118.0), (105.0, 136.0)], 4.0, c::ink());
    d.dot(140.0, 121.0, 4.0, c::ink());
    d.dot(149.0, 132.0, 4.0, c::ink());
    d.mark(216.0, 50.0, false);
    d.arrow((238.0, 118.0), (270.0, 118.0), c::dim());
    // the memory of the card, free
    d.icon(366.0, 92.0, 78.0, icons::CPU, c::ember());
    d.text(366.0, 166.0, Align2::CENTER_CENTER, "4 GB", head(26.0), c::ink(), 150.0);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_guide_can_be_read_in_every_language() {
        for l in i18n::LANGS {
            let tr = Tr::load(l.code, Path::new("/nonexistent"));
            for topic in Topic::ALL {
                assert_ne!(tr.t(topic.title()), topic.title());
                for s in topic.steps() {
                    let text = words(&tr, s.text);
                    assert_ne!(text, s.text);
                    assert!(!text.contains(['{', '}', '_']), "{} {}: {text}", l.code, s.text);
                    // a beginner reads one or two sentences, not a page
                    assert!(text.chars().count() <= 290, "{} {}: {} letters", l.code, s.text, text.chars().count());
                }
            }
        }
    }

    #[test]
    fn a_guide_leads_to_its_end_and_back() {
        for topic in Topic::ALL {
            assert!((2..=4).contains(&topic.steps().len()));
        }
        let all: std::collections::HashSet<_> = Topic::ALL.iter().map(|t| t.title()).collect();
        assert_eq!(all.len(), Topic::ALL.len());
    }
}
