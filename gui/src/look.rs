// Copyright (c) 2026 Nember developers
// Distributed under the MIT software license, see the accompanying
// file LICENSE or http://www.opensource.org/licenses/mit-license.php.

//! The pieces every page is made of: panels, rows, buttons, switches and the menu.
//! Everything is still: nothing here asks for a repaint, so the card is left to the miner.

use crate::icons::{self, Icon};
use crate::theme as c;
use eframe::egui::{self, Color32, CornerRadius, FontFamily, FontId, Margin, Mesh, Pos2, Rect, RichText, Sense, Shape, Stroke, Vec2};
use std::f32::consts::TAU;

pub fn medium(size: f32) -> FontId {
    FontId::new(size, FontFamily::Name("medium".into()))
}

pub fn head(size: f32) -> FontId {
    FontId::new(size, FontFamily::Name("head".into()))
}

pub fn ember(alpha: f32) -> Color32 {
    Color32::from_rgba_unmultiplied(c::GLOW.r(), c::GLOW.g(), c::GLOW.b(), (alpha.clamp(0.0, 1.0) * 255.0).round() as u8)
}

/// A soft round light, bright in the middle.
pub fn glow(painter: &egui::Painter, center: Pos2, radius: Vec2, strength: f32) {
    const RINGS: u32 = 14;
    const PARTS: u32 = 48;
    let mut m = Mesh::default();
    m.colored_vertex(center, ember(strength));
    for ring in 1..=RINGS {
        let r = ring as f32 / RINGS as f32;
        // smooth at both ends, so neither the middle nor the edge shows
        let c = ember(strength * (0.5 + 0.5 * (r * std::f32::consts::PI).cos()));
        for part in 0..PARTS {
            let a = part as f32 / PARTS as f32 * TAU;
            m.colored_vertex(center + Vec2::new(a.cos() * radius.x, a.sin() * radius.y) * r, c);
        }
    }
    for part in 0..PARTS {
        let next = (part + 1) % PARTS;
        m.add_triangle(0, 1 + part, 1 + next);
        for ring in 0..RINGS - 1 {
            let (a, b) = (1 + ring * PARTS, 1 + (ring + 1) * PARTS);
            m.add_triangle(a + part, b + part, a + next);
            m.add_triangle(a + next, b + part, b + next);
        }
    }
    painter.add(Shape::mesh(m));
}

/// The same light in the small desktop widget.
pub fn widget_backdrop(ui: &egui::Ui, rect: Rect, k: f32, working: bool) {
    let p = ui.painter();
    p.rect_filled(rect, CornerRadius::ZERO, c::back());
    let strength = if working { 0.36 } else { 0.14 };
    glow(p, rect.left_top() + Vec2::new(82.0, 50.0) * k, Vec2::new(190.0, 90.0) * k, strength);
    p.rect_stroke(rect, CornerRadius::ZERO, Stroke::new(1.0, c::line()), egui::StrokeKind::Inside);
}

/// The round widget: a disc, and nothing outside it.
pub fn round_backdrop(ui: &egui::Ui, rect: Rect, k: f32, working: bool) {
    let (p, r) = (ui.painter(), rect.width() / 2.0 - 1.0);
    p.circle_filled(rect.center(), r, c::back());
    glow(p, rect.center() + Vec2::new(0.0, 8.0) * k, Vec2::splat(88.0) * k, if working { 0.36 } else { 0.10 });
    p.circle_stroke(rect.center(), r - 0.5, Stroke::new(1.0, c::line()));
}

pub fn card_frame(fill: Color32, stroke: Color32) -> egui::Frame {
    egui::Frame::new().fill(fill).stroke(Stroke::new(1.0, stroke)).corner_radius(CornerRadius::same(14)).inner_margin(Margin::symmetric(18, 16))
}

/// One part of a page. Its name and the room around it hold it together, not a box.
pub fn panel<R>(ui: &mut egui::Ui, add: impl FnOnce(&mut egui::Ui) -> R) -> R {
    // side by side, egui would stretch the lines from edge to edge
    ui.with_layout(egui::Layout::top_down(egui::Align::Min), |ui| {
        ui.set_width(ui.available_width());
        add(ui)
    })
    .inner
}

/// Draws `add` in the middle of `rect`'s height; its own height is known from the last frame.
/// Returns that height. It can be more than `rect` has.
pub fn middle(ui: &mut egui::Ui, name: &str, rect: Rect, align: egui::Align, add: impl FnOnce(&mut egui::Ui)) -> f32 {
    let id = ui.scope_id().with(("middle", name));
    let old = ui.data(|d| d.get_temp::<f32>(id)).unwrap_or(0.0);
    let top = rect.top() + ((rect.height() - old) / 2.0).max(0.0).round();
    let room = Rect::from_min_size(Pos2::new(rect.left(), top), Vec2::new(rect.width(), rect.height().max(old)));
    let mut child = ui.new_child(egui::UiBuilder::new().id_salt(name).max_rect(room).layout(egui::Layout::top_down(align)));
    add(&mut child);
    let height = child.min_rect().height();
    if (height - old).abs() > 0.5 {
        ui.data_mut(|d| d.insert_temp(id, height));
        ui.ctx().request_discard("the height is known now");
        ui.ctx().request_repaint();
    }
    height
}

/// The page's name and a line under it.
pub fn title(ui: &mut egui::Ui, text: &str, under: &str) {
    ui.vertical(|ui| {
        ui.spacing_mut().item_spacing.y = 4.0;
        headline(ui, text, 32.0);
        ui.label(RichText::new(under).color(c::dim()));
    });
}

/// The page's name with the button "Help" after it. True: clicked.
pub fn title_ask(ui: &mut egui::Ui, text: &str, under: &str, help: &str, about: &str) -> bool {
    ui.vertical(|ui| {
        ui.spacing_mut().item_spacing.y = 4.0;
        let g = large(ui, text, 32.0, ui.available_width() - ask_width(ui, help) - 14.0);
        let asked = beside(ui, g, 14.0, help, about, false);
        ui.label(RichText::new(under).color(c::dim()));
        asked
    })
    .inner
}

/// The name of a part of the page with the button "Help" after it. True: clicked.
pub fn caption_ask(ui: &mut egui::Ui, text: &str, help: &str, about: &str) -> bool {
    let g = ui.painter().layout(text.into(), medium(17.0), c::ink(), ui.available_width() - ask_width(ui, help) - 10.0);
    beside(ui, g, 6.0, help, about, true)
}

fn beside(ui: &mut egui::Ui, words: std::sync::Arc<egui::Galley>, gap: f32, help: &str, about: &str, quiet: bool) -> bool {
    ui.horizontal(|ui| {
        ui.spacing_mut().item_spacing.x = gap;
        ui.label(words);
        ask(ui, help, about, quiet)
    })
    .inner
}

const ASK: f32 = 30.0;

fn ask_width(ui: &egui::Ui, help: &str) -> f32 {
    ui.painter().layout_no_wrap(help.into(), medium(13.5), c::ink()).size().x + 38.0
}

/// The words that say what is going on, with the button "Help" after them. True: clicked.
pub fn headline_ask(ui: &mut egui::Ui, text: &str, size: f32, help: &str, about: &str) -> bool {
    let g = large(ui, text, size, ui.available_width() - ask_width(ui, help) - 14.0);
    beside(ui, g, 14.0, help, about, false)
}

/// The button that opens a guide with pictures. `about`: what it is about. `quiet`: beside a part of
/// a page it has no outline, so that the page's own button and the choices stand out.
pub fn ask(ui: &mut egui::Ui, help: &str, about: &str, quiet: bool) -> bool {
    let (rect, r) = ui.allocate_exact_size(Vec2::new(ask_width(ui, help), ASK), Sense::click());
    let (over, down) = felt(ui, &r, true);
    let p = ui.painter();
    let (rest, fill) = if quiet { (Color32::TRANSPARENT, Color32::TRANSPARENT) } else { (c::edge(), c::panel()) };
    let line = if r.has_focus() { c::ink() } else { rest.lerp_to_gamma(c::GLOW, over) };
    p.rect(rect.shrink(down), ASK / 2.0, fill.lerp_to_gamma(c::chosen(), over), Stroke::new(1.0, line), egui::StrokeKind::Inside);
    icons::draw(p, Rect::from_center_size(Pos2::new(rect.left() + 17.0, rect.center().y), Vec2::splat(16.0)), icons::CIRCLE_HELP, c::ember());
    p.text(Pos2::new(rect.left() + 28.0, rect.center().y), egui::Align2::LEFT_CENTER, help, medium(13.5), if quiet { c::dim().lerp_to_gamma(c::ink(), over) } else { c::ink() });
    r.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Button, true, format!("{help}: {about}")));
    r.on_hover_cursor(egui::CursorIcon::PointingHand).on_hover_text(about).clicked()
}

/// A line of a list that opens something. True: clicked.
pub fn go(ui: &mut egui::Ui, icon: Icon, label: &str) -> bool {
    let text = shrunk(ui, label, medium(15.0), ui.available_width() - 48.0, c::ink());
    let (rect, r) = ui.allocate_exact_size(Vec2::new(ui.available_width(), 40.0), Sense::click());
    let (over, _) = felt(ui, &r, true);
    let p = ui.painter();
    p.rect(rect, 9.0, Color32::TRANSPARENT.lerp_to_gamma(c::hover(), over), Stroke::new(1.5, if r.has_focus() { c::ink() } else { Color32::TRANSPARENT }), egui::StrokeKind::Inside);
    icons::draw(p, Rect::from_center_size(Pos2::new(rect.left() + 20.0, rect.center().y), Vec2::splat(18.0)), icon, c::ember());
    p.galley(Pos2::new(rect.left() + 40.0, rect.center().y - text.size().y / 2.0), text, c::ink());
    r.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Button, true, label));
    r.on_hover_cursor(egui::CursorIcon::PointingHand).clicked()
}

/// Large words, made smaller when a language needs more room than there is.
pub fn headline(ui: &mut egui::Ui, text: &str, size: f32) {
    let g = large(ui, text, size, ui.available_width());
    ui.label(g);
}

fn large(ui: &egui::Ui, text: &str, size: f32, room: f32) -> std::sync::Arc<egui::Galley> {
    let galley = |size: f32, wrap: f32| {
        let mut f = egui::TextFormat::simple(head(size), c::ink());
        f.extra_letter_spacing = -0.022 * size;
        let mut job = egui::text::LayoutJob::single_section(text.into(), f);
        job.wrap.max_width = wrap;
        ui.painter().layout_job(job)
    };
    let w = galley(size, f32::INFINITY).size().x;
    let size = if w > room { (size * room / w * 0.99).max(size * 0.5) } else { size };
    galley(size, room)
}

/// A button in the middle of the ring or under it.
pub struct Press {
    pub icon: Option<Icon>,
    pub label: String,
    pub main: bool,
    pub ready: bool,
}

/// How wide `button` will be.
pub fn press_width(ui: &egui::Ui, b: &Press) -> f32 {
    ui.painter().layout_no_wrap(b.label.clone(), medium(15.0), c::ink()).size().x + if b.icon.is_some() { 63.0 } else { 40.0 }
}

/// What stands in the middle of the ring.
#[derive(Default)]
pub struct Core {
    pub dot: Option<Color32>,
    pub state: String,
    pub head: String,
    pub why: String,
    pub buttons: Vec<Press>,
}

/// The words of a `Core`, laid out for one size of ring: the ones that fit are inside.
struct Fit {
    state: std::sync::Arc<egui::Galley>,
    head: std::sync::Arc<egui::Galley>,
    why: Option<std::sync::Arc<egui::Galley>>,
    /// Rows of buttons: how wide each one is.
    rows: Vec<Vec<f32>>,
}

const PRESS_H: f32 = 44.0;
const CORE_GAP: f32 = 9.0;

impl Core {
    fn why(&self, ui: &egui::Ui, room: f32, size: f32) -> std::sync::Arc<egui::Galley> {
        let mut job = egui::text::LayoutJob::simple(self.why.clone(), FontId::proportional(size), c::ink(), room);
        job.halign = egui::Align::Center;
        ui.painter().layout_job(job)
    }

    fn widths(&self, ui: &egui::Ui, room: f32) -> Vec<f32> {
        self.buttons.iter().map(|b| (ui.painter().layout_no_wrap(b.label.clone(), medium(15.0), c::ink()).size().x + if b.icon.is_some() { 63.0 } else { 40.0 }).min(room)).collect()
    }

    /// `r`: the room inside the ring, from its middle. None: it does not fit.
    fn fit(&self, ui: &egui::Ui, r: f32, buttons: bool, why: bool) -> Option<Fit> {
        let state = shrunk(ui, &self.state, medium(15.0), r * 1.3, c::ink());
        let head = large(ui, &self.head, (r * 0.29).clamp(28.0, 64.0), r * 1.72);
        let widths = if buttons { self.widths(ui, r * 1.7) } else { Vec::new() };
        let row = vec![widths.clone()];
        let stack: Vec<Vec<f32>> = widths.iter().map(|w| vec![*w]).collect();
        let shapes = if widths.is_empty() { vec![Vec::new()] } else if widths.len() == 1 { vec![row] } else { vec![row, stack] };
        for rows in shapes {
            // the fewest rows of words that fit, then the narrowest
            let mut best: Option<Fit> = None;
            for (room, size) in [(1.35, 15.0), (1.6, 15.0), (1.6, 13.5), (1.75, 13.5)] {
                let why = (why && !self.why.is_empty()).then(|| self.why(ui, r * room, size));
                let fit = Fit { state: state.clone(), head: head.clone(), why, rows: rows.clone() };
                let h = fit.height();
                let ok = fit.sizes().iter().all(|(y, s)| {
                    let far = (y - h / 2.0).abs().max((y + s.y - h / 2.0).abs());
                    Vec2::new(s.x / 2.0, far).length() <= r - 4.0
                });
                let lines = |f: &Fit| f.why.as_ref().map_or(0, |g| g.rows.len());
                if ok && best.as_ref().is_none_or(|b| lines(&fit) < lines(b)) {
                    best = Some(fit);
                }
            }
            if best.is_some() {
                return best;
            }
        }
        None
    }

    /// Draws the words and as much below the ring as did not fit inside. `place` gives the ring
    /// for the room that is left when so much of the height is needed below; `ring` draws it.
    /// Returns where the next thing under it goes, and the button that was clicked.
    pub fn show(&self, ui: &mut egui::Ui, place: impl Fn(f32) -> Rect, ring: impl FnOnce(&mut egui::Ui, Rect)) -> (f32, Option<usize>) {
        let width = place(0.0).width();
        let below = self.widths(ui, width);
        let one_row = below.iter().sum::<f32>() + 8.0 * (below.len().max(1) - 1) as f32 <= width;
        let press_rows = if below.is_empty() { 0 } else if one_row { 1 } else { below.len() };
        let press_h = press_rows as f32 * (PRESS_H + 8.0);
        let under = self.why(ui, width.min(520.0), 15.0);
        let r = |rect: Rect| rect.width() * crate::ring::INSIDE / 2.0;
        let mut out = None;
        for (buttons, why, extra) in [(true, true, 0.0), (false, true, press_h), (false, false, press_h + under.size().y + 10.0)] {
            let rect = place(extra);
            let fit = self.fit(ui, r(rect), buttons, why);
            if fit.is_some() || !why {
                out = Some((rect, buttons, why, fit));
                break;
            }
        }
        let (rect, buttons, why, fit) = out.unwrap();
        ring(ui, rect);
        let mut clicked = None;
        let fit = fit.unwrap_or_else(|| Fit { state: shrunk(ui, &self.state, medium(13.5), r(rect) * 1.3, c::ink()), head: large(ui, &self.head, 24.0, r(rect) * 1.5), why: None, rows: Vec::new() });
        let mut y = rect.center().y - fit.height() / 2.0;
        let mid = rect.center().x;
        if !self.state.is_empty() {
            let (w, h) = (fit.state.size().x + if self.dot.is_some() { 19.0 } else { 0.0 }, fit.state.size().y);
            let at = Rect::from_min_size(Pos2::new(mid - w / 2.0, y), Vec2::new(w, h));
            if let Some(color) = self.dot {
                ui.painter().circle_filled(at.left_center() + Vec2::new(5.0, 0.0), 4.5, color);
            }
            ui.put(Rect::from_min_max(Pos2::new(at.right() - fit.state.size().x, at.top()), at.max), egui::Label::new(fit.state.clone()));
            y += h + CORE_GAP;
        }
        ui.put(Rect::from_center_size(Pos2::new(mid, y + fit.head.size().y / 2.0), fit.head.size()), egui::Label::new(fit.head.clone()));
        y += fit.head.size().y + CORE_GAP;
        let say = |ui: &mut egui::Ui, g: std::sync::Arc<egui::Galley>, y: f32| {
            let at = Rect::from_center_size(Pos2::new(mid, y + g.size().y / 2.0), g.size() + Vec2::new(2.0, 0.0));
            let r = ui.allocate_rect(at, Sense::hover());
            ui.painter().galley(Pos2::new(mid, y), g, c::ink());
            r.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Label, true, &self.why));
        };
        if let Some(g) = &fit.why {
            say(ui, g.clone(), y);
            y += g.size().y + CORE_GAP + 3.0;
        }
        let mut press = |ui: &mut egui::Ui, rows: &[Vec<f32>], mut y: f32| {
            let mut i = 0;
            for row in rows {
                let mut x = mid - (row.iter().sum::<f32>() + 8.0 * (row.len() - 1) as f32) / 2.0;
                for w in row {
                    let at = Rect::from_min_size(Pos2::new(x, y), Vec2::new(*w, PRESS_H));
                    let b = &self.buttons[i];
                    let r = ui.scope_builder(egui::UiBuilder::new().id_salt(("press", i)).max_rect(at), |ui| button(ui, b.icon, &b.label, b.main, b.ready, true)).inner;
                    if r.clicked() && b.ready {
                        clicked = Some(i);
                    }
                    x += w + 8.0;
                    i += 1;
                }
                y += PRESS_H + 8.0;
            }
            y
        };
        if buttons {
            press(ui, &fit.rows, y);
        }
        let mut y = rect.bottom() + 6.0;
        if !why {
            let h = under.size().y;
            say(ui, under, y);
            y += h + 10.0;
        }
        if !buttons && !below.is_empty() {
            let rows = if one_row { vec![below] } else { below.into_iter().map(|w| vec![w]).collect() };
            y = press(ui, &rows, y);
        }
        (y, clicked)
    }
}

impl Fit {
    /// From the top: where each part begins, and how big it is.
    fn sizes(&self) -> Vec<(f32, Vec2)> {
        let mut out = Vec::new();
        let mut y = 0.0;
        if self.state.size().x > 0.0 {
            out.push((y, self.state.size() + Vec2::new(19.0, 0.0)));
            y += self.state.size().y + CORE_GAP;
        }
        out.push((y, self.head.size()));
        y += self.head.size().y + CORE_GAP;
        if let Some(g) = &self.why {
            out.push((y, g.size()));
            y += g.size().y + CORE_GAP + 3.0;
        }
        for row in &self.rows {
            out.push((y, Vec2::new(row.iter().sum::<f32>() + 8.0 * (row.len() - 1) as f32, PRESS_H)));
            y += PRESS_H + 8.0;
        }
        out
    }

    fn height(&self) -> f32 {
        self.sizes().last().map_or(0.0, |(y, s)| y + s.y)
    }
}

/// A little of a colour, behind words in the same colour.
fn tint(color: Color32) -> Color32 {
    c::back().lerp_to_gamma(color, 0.14)
}

/// The state in a word: green at work, red at rest.
pub fn chip(ui: &mut egui::Ui, color: Color32, text: &str) {
    let g = shrunk(ui, text, medium(14.0), ui.available_width() - 40.0, color);
    let (rect, r) = ui.allocate_exact_size(Vec2::new(g.size().x + 37.0, 28.0), Sense::hover());
    ui.painter().rect_filled(rect, CornerRadius::same(8), tint(color));
    ui.painter().circle_filled(rect.left_center() + Vec2::new(15.0, 0.0), 4.5, color);
    ui.painter().galley(Pos2::new(rect.left() + 27.0, rect.center().y - g.size().y / 2.0), g, color);
    r.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Label, true, text));
}

/// A small ring, a word and the temperature: the way back to the first page. `words`: is
/// there room for them.
#[allow(clippy::too_many_arguments)]
pub fn pill(ui: &mut egui::Ui, fins: &crate::ring::Fins, now: usize, color: Color32, state: &str, temp: &str, words: bool) -> bool {
    let g = shrunk(ui, &if words { format!("{state}   {temp}") } else { temp.to_string() }, medium(14.5), 260.0, color);
    let (rect, r) = ui.allocate_exact_size(Vec2::new(g.size().x + 60.0, 44.0), Sense::click());
    ui.painter().rect_filled(rect.shrink2(Vec2::new(0.0, 3.0)), CornerRadius::same(10), tint(color));
    nav_paint(ui, rect, &r, false);
    crate::ring::mini(ui.painter(), Rect::from_center_size(rect.left_center() + Vec2::new(23.0, 0.0), Vec2::splat(32.0)), fins, Some(now), false);
    ui.painter().galley(Pos2::new(rect.left() + 46.0, rect.center().y - g.size().y / 2.0), g, color);
    r.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Button, true, format!("{state}, {temp}")));
    r.on_hover_cursor(egui::CursorIcon::PointingHand).clicked()
}

/// How wide `pill` will be.
pub fn pill_width(ui: &egui::Ui, state: &str, temp: &str) -> f32 {
    ui.painter().layout_no_wrap(format!("{state}   {temp}"), medium(14.5), c::ink()).size().x.min(260.0) + 60.0
}

pub fn caption(ui: &mut egui::Ui, text: &str) {
    ui.label(RichText::new(text).font(medium(17.0)));
}

pub fn note(ui: &mut egui::Ui, text: &str, color: Color32) {
    ui.label(RichText::new(text).size(13.5).color(color));
}

/// Words on the left, with a quieter line under them, and a control or a value on the right.
pub fn row<R>(ui: &mut egui::Ui, label: &str, under: &str, right: impl FnOnce(&mut egui::Ui) -> R) -> R {
    row_tall(ui, 30.0, label, under, right)
}

pub fn row_tall<R>(ui: &mut egui::Ui, height: f32, label: &str, under: &str, right: impl FnOnce(&mut egui::Ui) -> R) -> R {
    egui::Sides::new()
        .height(height)
        .shrink_left()
        .wrap_mode(egui::TextWrapMode::Wrap)
        .show(
            ui,
            |ui| {
                ui.vertical(|ui| {
                    ui.spacing_mut().item_spacing.y = 2.0;
                    ui.add_space((height - 20.0) / 2.0);
                    ui.label(label);
                    if !under.is_empty() {
                        note(ui, under, c::dim());
                    }
                })
            },
            right,
        )
        .1
}

pub fn divider(ui: &mut egui::Ui) {
    let (r, _) = ui.allocate_exact_size(Vec2::new(ui.available_width(), 1.0), Sense::hover());
    ui.painter().hline(r.x_range(), r.center().y, Stroke::new(1.0, c::line()));
}

/// A label on the left and its value on the right, or under it when there is no room beside.
pub fn fact(ui: &mut egui::Ui, label: &str, value: &str, color: Color32) {
    let w = |text: &str, font| ui.painter().layout_no_wrap(text.to_owned(), font, color).size().x;
    if w(label, FontId::proportional(15.0)) + w(value, medium(15.0)) + 16.0 > ui.available_width() {
        ui.add_space(3.0);
        ui.label(RichText::new(label).color(c::dim()));
        ui.add(egui::Label::new(RichText::new(value).font(medium(15.0)).color(color)).wrap());
        ui.add_space(3.0);
        return;
    }
    egui::Sides::new().height(26.0).shrink_right().truncate().show(
        ui,
        |ui| ui.label(RichText::new(label).color(c::dim())),
        |ui| ui.label(RichText::new(value).font(medium(15.0)).color(color)),
    );
}

/// A number with its name under it, never wider than the room it has.
pub fn figure(ui: &mut egui::Ui, value: &str, label: &str, size: f32, color: Color32) -> egui::Response {
    let room = ui.available_width();
    let v = shrunk(ui, value, head(size), room, color);
    let l = shrunk(ui, label, FontId::proportional(13.5), room, c::dim());
    let tall = ui.painter().layout_no_wrap("0".into(), head(size), color).size().y;
    let (r, resp) = ui.allocate_exact_size(Vec2::new(room, tall + l.size().y + 1.0), Sense::hover());
    ui.painter().galley(r.min + Vec2::new(0.0, tall - v.size().y), v, color);
    ui.painter().galley(r.min + Vec2::new(0.0, tall + 1.0), l, c::dim());
    resp.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Label, true, format!("{label}: {value}")));
    resp
}

/// One line, smaller when it would not fit, and cut when it would be too small to read.
fn shrunk(ui: &egui::Ui, text: &str, font: FontId, room: f32, color: Color32) -> std::sync::Arc<egui::Galley> {
    let w = ui.painter().layout_no_wrap(text.into(), font.clone(), color).size().x;
    let size = if w > room { (font.size * room / w * 0.98).max(11.0) } else { font.size };
    let mut job = egui::text::LayoutJob::simple_singleline(text.into(), FontId::new(size, font.family), color);
    job.wrap = egui::text::TextWrapping::truncate_at_width(room + 0.5);
    ui.painter().layout_job(job)
}

/// 0 to 1 and back in a moment: what is under the pointer, pressed or chosen. Nothing is drawn
/// again once it has arrived, and it jumps at once when the system wants no animations.
fn ease(ui: &egui::Ui, id: egui::Id, part: &str, on: bool) -> f32 {
    let time = ui.style().animation_time;
    if time <= 0.0 {
        return f32::from(on);
    }
    ui.ctx().animate_bool_with_time_and_easing(id.with(part), on, time, egui::emath::easing::cubic_out)
}

/// `rect` on its way from where it was; `origin` moves with the page and is not animated.
fn slide(ui: &egui::Ui, id: egui::Id, origin: Pos2, rect: Rect) -> Rect {
    let time = ui.style().animation_time;
    if time <= 0.0 {
        return rect;
    }
    let go = |part: &str, v: f32| ui.ctx().animate_value_with_time(id.with(part), v, time);
    let (left, right) = (go("left", rect.left() - origin.x), go("right", rect.right() - origin.x));
    Rect::from_min_max(Pos2::new(origin.x + left, rect.top()), Pos2::new(origin.x + right, rect.bottom()))
}

/// Pointed at and pressed, each from 0 to 1.
fn felt(ui: &egui::Ui, r: &egui::Response, ready: bool) -> (f32, f32) {
    (ease(ui, r.id, "over", ready && r.hovered()), ease(ui, r.id, "down", ready && r.is_pointer_button_down_on()))
}

/// `main`: the one glowing button. `ready`: a click will do something. `full`: as wide as the page.
pub fn button(ui: &mut egui::Ui, icon: Option<Icon>, label: &str, main: bool, ready: bool, full: bool) -> egui::Response {
    press(ui, icon, label, main, ready, full, 44.0)
}

/// Says that the page goes on below, and goes there. Stands on the page, so it has a shadow.
pub fn more(ui: &mut egui::Ui, label: &str) -> bool {
    let text = ui.painter().layout_no_wrap(label.into(), medium(14.0), c::ink());
    let (rect, r) = ui.allocate_exact_size(Vec2::new(text.size().x + 56.0, 38.0), Sense::click());
    let (over, down) = felt(ui, &r, true);
    let (p, body, round) = (ui.painter(), rect.shrink(1.5 * down), CornerRadius::same(19));
    p.add(egui::Shadow { offset: [0, 3], blur: 14, spread: 0, color: Color32::from_black_alpha(if c::light() { 40 } else { 130 }) }.as_shape(body, round));
    p.rect(body, round, c::hover().lerp_to_gamma(c::chosen(), over), Stroke::new(if r.has_focus() { 1.5 } else { 1.0 }, if r.has_focus() { c::ink() } else { c::edge().lerp_to_gamma(c::GLOW, over) }), egui::StrokeKind::Inside);
    p.galley(Pos2::new(rect.left() + 18.0, rect.center().y - text.size().y / 2.0), text, c::ink());
    icons::draw(p, Rect::from_center_size(Pos2::new(rect.right() - 24.0, rect.center().y), Vec2::splat(17.0)), icons::CHEVRON_DOWN, c::ember());
    r.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Button, true, label));
    r.on_hover_cursor(egui::CursorIcon::PointingHand).clicked()
}

/// The page fades out at its lower edge where there is more of it. The last `gone` points are
/// empty, so that a button there does not stand on words.
pub fn fade_out(p: &egui::Painter, rect: Rect, gone: f32) {
    let mut m = Mesh::default();
    for (y, color) in [(rect.top(), Color32::TRANSPARENT), (rect.bottom() - gone, c::back())] {
        m.colored_vertex(Pos2::new(rect.left(), y), color);
        m.colored_vertex(Pos2::new(rect.right(), y), color);
    }
    m.add_triangle(0, 1, 2);
    m.add_triangle(1, 2, 3);
    p.add(Shape::mesh(m));
    p.rect_filled(Rect::from_min_max(Pos2::new(rect.left(), rect.bottom() - gone), rect.max), 0.0, c::back());
}

/// A lower button, for things beside a line of text.
pub fn small(ui: &mut egui::Ui, label: &str, main: bool) -> bool {
    press(ui, None, label, main, true, false, 36.0).clicked()
}

/// A lower button that shows the page another way. Its icon is drawn as lines.
pub fn swap(ui: &mut egui::Ui, icon: Icon, label: &str) -> bool {
    press(ui, Some(icon), label, false, true, false, 36.0).clicked()
}

pub fn swap_width(ui: &egui::Ui, label: &str) -> f32 {
    ui.painter().layout_no_wrap(label.into(), medium(14.0), c::ink()).size().x + 55.0
}

fn press(ui: &mut egui::Ui, icon: Option<Icon>, label: &str, main: bool, ready: bool, full: bool, tall: f32) -> egui::Response {
    let ready = ready && ui.is_enabled();
    let color = match (main, ready) {
        (true, true) => c::ON_GLOW,
        (false, true) => c::ink(),
        _ => c::dim(),
    };
    let icon_w = if icon.is_some() { 23.0 } else { 0.0 };
    let side = if tall < 40.0 { 16.0 } else { 20.0 };
    let text = shrunk(ui, label, medium(if tall < 40.0 { 14.0 } else { 15.0 }), (ui.available_width() - icon_w - 32.0).max(40.0), color);
    let words = text.size().x + icon_w;
    let w = if full { ui.available_width() } else { (words + 2.0 * side).min(ui.available_width()) };
    let (rect, r) = ui.allocate_exact_size(Vec2::new(w, tall), Sense::click());
    let (over, down) = felt(ui, &r, ready);
    let p = ui.painter();
    let (fill, line) = match (main, ready) {
        (true, true) => (c::GLOW.lerp_to_gamma(c::GLOW_UP, over).lerp_to_gamma(c::GLOW_DOWN, down), Color32::TRANSPARENT),
        (true, false) => (c::chosen(), Color32::TRANSPARENT),
        (false, true) => (c::panel().lerp_to_gamma(c::chosen(), over), c::edge().lerp_to_gamma(c::GLOW, over)),
        (false, false) => (c::panel(), c::line()),
    };
    // it gives way a little under the finger
    let body = rect.shrink2(Vec2::new(2.0, 1.5) * down);
    let round = CornerRadius::same((tall / 2.0) as u8);
    if main && over > 0.0 {
        let warm = egui::Shadow { offset: [0, 0], blur: (18.0 * over * (1.0 - 0.6 * down)) as u8, spread: 0, color: c::GLOW.gamma_multiply(0.5 * over) };
        p.add(warm.as_shape(body, round));
    }
    p.rect(body, round, fill, Stroke::new(1.0, line), egui::StrokeKind::Inside);
    if r.has_focus() {
        p.rect_stroke(body.shrink(3.0), CornerRadius::same((tall / 2.0 - 3.0) as u8), Stroke::new(1.5, color), egui::StrokeKind::Inside);
    }
    let mut x = rect.center().x - words / 2.0;
    if let Some(i) = icon {
        let middle = Pos2::new(x + 7.0, rect.center().y);
        if tall < 40.0 {
            icons::draw(p, Rect::from_center_size(middle, Vec2::splat(17.0)), i, c::ember());
        } else {
            icons::draw_filled(p, Rect::from_center_size(middle, Vec2::splat(13.0)), i, color);
        }
        x += icon_w;
    }
    p.galley(Pos2::new(x, rect.center().y - text.size().y / 2.0), text, color);
    r.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Button, ready, label));
    r.on_hover_cursor(if ready { egui::CursorIcon::PointingHand } else { egui::CursorIcon::Default })
}

/// A round button with only a picture; `name` is its tooltip and what screen readers say.
pub fn round(ui: &mut egui::Ui, icon: Icon, filled: bool, name: &str, on: bool) -> bool {
    let (rect, r) = ui.allocate_exact_size(Vec2::splat(44.0), Sense::click());
    let (over, down) = felt(ui, &r, true);
    let live = if on { 1.0 } else { over };
    let p = ui.painter();
    let fill = Color32::TRANSPARENT.lerp_to_gamma(if on { c::chosen() } else { c::hover() }, live);
    p.circle(rect.center(), 21.0 - 1.5 * down, fill, Stroke::new(1.5, if r.has_focus() { c::ink() } else { Color32::TRANSPARENT }));
    let color = c::dim().lerp_to_gamma(if on { c::ember() } else { c::ink() }, live);
    if filled {
        icons::draw_filled(p, Rect::from_center_size(rect.center(), Vec2::splat(14.0)), icon, color);
    } else {
        icons::draw(p, Rect::from_center_size(rect.center(), Vec2::splat(20.0)), icon, color);
    }
    r.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Button, true, name));
    r.on_hover_cursor(egui::CursorIcon::PointingHand).on_hover_text(name).clicked()
}

/// What a slider goes over, and how far apart its values are.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Span {
    pub min: f64,
    pub max: f64,
    pub step: f64,
}

impl Span {
    /// The nearest value the slider can stand on.
    fn snap(&self, v: f64) -> f64 {
        let v = self.min + ((v - self.min) / self.step).round() * self.step;
        // 0.1 + 0.2 is not to be shown as 0.30000000000000004
        ((v * 1e6).round() / 1e6).clamp(self.min, self.max)
    }

    /// The next value to one side, also from between two.
    fn next(&self, v: f64, up: bool) -> f64 {
        self.snap(if up { v + self.step } else { v - self.step })
    }
}

/// A row of heatsink fins that glow up to the chosen value, with a button at each end for one
/// step. Returns whether the value changed, and whether the user let go of it (time to save).
/// `say` is the value in words, for screen readers.
pub fn slider(ui: &mut egui::Ui, value: &mut f64, span: Span, name: &str, say: &dyn Fn(f64) -> String) -> (bool, bool) {
    const TALL: f32 = 40.0;
    const END: f32 = 32.0;
    let before = *value;
    let (outer, whole) = ui.allocate_exact_size(Vec2::new(ui.available_width(), TALL), Sense::hover());
    let mut done = false;
    for up in [false, true] {
        let at = Pos2::new(if up { outer.right() - END / 2.0 } else { outer.left() + END / 2.0 }, outer.center().y);
        let r = ui.interact(Rect::from_center_size(at, Vec2::new(END, TALL)), whole.id.with(up), Sense::click());
        let can = ui.is_enabled() && if up { *value < span.max } else { *value > span.min };
        let (over, down) = felt(ui, &r, can);
        let p = ui.painter();
        p.circle(at, END / 2.0 - 1.0 - down, c::panel().lerp_to_gamma(c::chosen(), over), Stroke::new(1.0, if r.has_focus() { c::ink() } else { c::line().lerp_to_gamma(c::GLOW, over) }));
        let color = if can { c::ink() } else { c::edge() };
        p.hline(at.x - 5.0..=at.x + 5.0, at.y, Stroke::new(1.7, color));
        if up {
            p.vline(at.x, at.y - 5.0..=at.y + 5.0, Stroke::new(1.7, color));
        }
        r.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Button, can, format!("{name} {}", if up { "+" } else { "−" })));
        if r.on_hover_cursor(if can { egui::CursorIcon::PointingHand } else { egui::CursorIcon::Default }).clicked() && can {
            *value = span.next(*value, up);
            done = true;
        }
    }

    let track = outer.shrink2(Vec2::new(END + 12.0, 0.0));
    let r = ui.interact(track.expand2(Vec2::new(6.0, 0.0)), whole.id.with("track"), Sense::click_and_drag());
    if let Some(at) = r.interact_pointer_pos().filter(|_| r.is_pointer_button_down_on() || r.clicked() || r.dragged()) {
        *value = span.snap(egui::remap_clamp(at.x as f64, track.left() as f64..=track.right() as f64, span.min..=span.max));
        r.request_focus();
    }
    done |= r.clicked() || r.drag_stopped() || r.lost_focus();
    if r.has_focus() {
        ui.memory_mut(|m| m.set_focus_lock_filter(r.id, egui::EventFilter { horizontal_arrows: true, ..Default::default() }));
        let (up, down, first, last) = ui.input(|i| {
            let n = |k| i.num_presses(k);
            (n(egui::Key::ArrowRight), n(egui::Key::ArrowLeft), n(egui::Key::Home) > 0, n(egui::Key::End) > 0)
        });
        (0..up).for_each(|_| *value = span.next(*value, true));
        (0..down).for_each(|_| *value = span.next(*value, false));
        if first || last {
            *value = if last { span.max } else { span.min };
        }
        // a held key repeats: saved once, when it comes up
        done |= ui.input(|i| [egui::Key::ArrowRight, egui::Key::ArrowLeft, egui::Key::Home, egui::Key::End].iter().any(|k| i.key_released(*k)));
    }
    use egui::accesskit::Action;
    for (action, up) in [(Action::Increment, true), (Action::Decrement, false)] {
        for _ in 0..ui.input(|i| i.num_accesskit_action_requests(r.id, action)) {
            *value = span.next(*value, up);
            done = true;
        }
    }

    let share = ((*value - span.min) / (span.max - span.min)).clamp(0.0, 1.0) as f32;
    let hold = ui.is_enabled() && (r.is_pointer_button_down_on() || r.dragged());
    let over = ease(ui, r.id, "over", ui.is_enabled() && (r.hovered() || hold));
    let held = ease(ui, r.id, "down", hold);
    let p = ui.painter();
    let x = egui::lerp(track.x_range(), share);
    let n = (track.width() / 8.0).floor().max(8.0);
    for i in 0..=n as usize {
        let part = i as f32 / n;
        let at = egui::lerp(track.x_range(), part);
        if (at - x).abs() < 6.5 {
            continue;
        }
        let lit = at < x;
        // the fins beside the handle rise towards it while it is held
        let near = held * (1.0 - (at - x).abs() / 44.0).max(0.0);
        let half = if lit { 9.0 + 1.5 * over } else { 5.5 } + 4.0 * near;
        let color = if lit { crate::ring::warm(part) } else { c::rest() };
        p.rect_filled(Rect::from_center_size(Pos2::new(at, track.center().y), Vec2::new(4.0, 2.0 * half)), CornerRadius::same(2), color);
    }
    let bar = Rect::from_center_size(Pos2::new(x, track.center().y), Vec2::new(6.0 - 2.0 * held, 30.0 + 4.0 * over));
    if over > 0.0 {
        let warm = egui::Shadow { offset: [0, 0], blur: (14.0 * over) as u8, spread: (2.0 * over) as u8, color: c::GLOW.gamma_multiply(0.55 * over) };
        p.add(warm.as_shape(bar, CornerRadius::same(3)));
    }
    p.rect_filled(bar, CornerRadius::same(3), c::ink());
    if r.has_focus() && !hold {
        p.rect_stroke(bar.expand(4.0), CornerRadius::same(6), Stroke::new(1.5, c::ink()), egui::StrokeKind::Inside);
    }
    let (now, live) = (*value, ui.is_enabled());
    r.widget_info(|| egui::WidgetInfo::slider(live, now, name));
    ui.ctx().accesskit_node_builder(r.id, |node| {
        node.set_min_numeric_value(span.min);
        node.set_max_numeric_value(span.max);
        node.set_numeric_value_step(span.step);
        node.set_value(say(now));
        if live {
            node.add_action(Action::Increment);
            node.add_action(Action::Decrement);
        }
    });
    r.on_hover_cursor(egui::CursorIcon::ResizeHorizontal);
    (*value != before, done)
}

/// On or off. `label` is for screen readers; the words stand beside it.
pub fn switch(ui: &mut egui::Ui, on: &mut bool, label: &str) -> egui::Response {
    let (rect, mut r) = ui.allocate_exact_size(Vec2::new(44.0, 26.0), Sense::click());
    if r.clicked() {
        *on = !*on;
        r.mark_changed();
    }
    let (over, down) = felt(ui, &r, true);
    let there = ease(ui, r.id, "on", *on);
    let p = ui.painter();
    let line = if r.has_focus() { c::ink() } else { c::edge().lerp_to_gamma(c::GLOW, there.max(over)) };
    p.rect(rect, CornerRadius::same(13), c::hover().lerp_to_gamma(c::GLOW, there), Stroke::new(1.5, line), egui::StrokeKind::Inside);
    // the knob grows a little when pressed
    p.circle_filled(Pos2::new(egui::lerp(rect.left() + 13.0..=rect.right() - 13.0, there), rect.center().y), 8.5 + over * 0.5 + down, c::dim().lerp_to_gamma(c::ON_GLOW, there));
    r.widget_info(|| egui::WidgetInfo::selected(egui::Role::CheckBox, ui.is_enabled(), *on, label));
    r.on_hover_cursor(egui::CursorIcon::PointingHand)
}

/// A few choices side by side, one of them on; the rest go to the next row. Returns the one
/// that was clicked.
pub fn segments(ui: &mut egui::Ui, items: &[(bool, Option<Icon>, String)]) -> Option<usize> {
    const H: f32 = 40.0;
    const GAP: f32 = 6.0;
    let room = ui.available_width();
    let icon_w = |i: &Option<Icon>| if i.is_some() { 26.0 } else { 0.0 };
    let words: Vec<_> = items.iter().map(|(_, icon, t)| shrunk(ui, t, medium(14.5), room - 30.0 - icon_w(icon), c::ink())).collect();
    let (mut at, mut widest) = (Vec2::ZERO, 0.0f32);
    let places: Vec<Rect> = words
        .iter()
        .zip(items)
        .map(|(g, i)| {
            let w = g.size().x + icon_w(&i.1) + 30.0;
            if at.x > 0.0 && at.x + w > room {
                at = Vec2::new(0.0, at.y + H + GAP);
            }
            let r = Rect::from_min_size(at.to_pos2(), Vec2::new(w, H));
            at.x += w + GAP;
            widest = widest.max(r.right());
            r
        })
        .collect();
    let (outer, whole) = ui.allocate_exact_size(Vec2::new(widest, at.y + H), Sense::hover());
    let mut clicked = None;
    for (i, ((on, icon, text), (g, place))) in items.iter().zip(words.into_iter().zip(places)).enumerate() {
        let rect = place.translate(outer.min.to_vec2());
        let r = ui.interact(rect, whole.id.with(i), Sense::click()).on_hover_cursor(egui::CursorIcon::PointingHand);
        let (over, down) = felt(ui, &r, ui.is_enabled());
        let there = ease(ui, r.id, "on", *on);
        let fill = c::panel().lerp_to_gamma(c::hover(), over).lerp_to_gamma(c::chosen(), there);
        let line = if r.has_focus() { c::ink() } else { c::line().lerp_to_gamma(c::edge(), over).lerp_to_gamma(c::GLOW, there) };
        ui.painter().rect(rect.shrink(1.5 * down), CornerRadius::same(20), fill, Stroke::new(1.0, line), egui::StrokeKind::Inside);
        if let Some(icon) = icon {
            icons::draw(ui.painter(), Rect::from_center_size(rect.left_center() + Vec2::new(24.0, 0.0), Vec2::splat(18.0)), icon, if *on { c::ember() } else { c::dim() });
        }
        ui.painter().galley(Pos2::new(rect.left() + 15.0 + icon_w(icon), rect.center().y - g.size().y / 2.0), g, c::ink());
        r.widget_info(|| egui::WidgetInfo::selected(egui::Role::RadioButton, ui.is_enabled(), *on, text));
        if r.clicked() {
            clicked = Some(i);
        }
    }
    clicked
}

/// One line of a list of choices, with a picture.
pub fn pick(ui: &mut egui::Ui, icon: Icon, text: &str, on: bool) -> bool {
    let (rect, r) = ui.allocate_exact_size(Vec2::new(ui.available_width(), 40.0), Sense::click());
    let color = nav_paint(ui, rect, &r, on);
    icons::draw(ui.painter(), Rect::from_center_size(rect.left_center() + Vec2::new(22.0, 0.0), Vec2::splat(18.0)), icon, if on { c::ember() } else { color });
    let g = shrunk(ui, text, medium(15.0), rect.width() - 52.0, color);
    ui.painter().galley(Pos2::new(rect.left() + 42.0, rect.center().y - g.size().y / 2.0), g, color);
    r.widget_info(|| egui::WidgetInfo::selected(egui::Role::RadioButton, true, on, text));
    r.on_hover_cursor(egui::CursorIcon::PointingHand).clicked()
}

/// Yesterday, today, tomorrow: which day the ring shows.
pub fn tabs(ui: &mut egui::Ui, items: &[String], on: usize) -> Option<usize> {
    let words: Vec<_> = items.iter().map(|t| ui.painter().layout_no_wrap(t.clone(), medium(14.5), c::ink())).collect();
    let w: f32 = words.iter().map(|g| g.size().x + 34.0).sum::<f32>() + 6.0;
    let (outer, whole) = ui.allocate_exact_size(Vec2::new(w, 40.0), Sense::hover());
    ui.painter().rect_filled(outer, CornerRadius::same(20), c::hover());
    let (mut x, mut clicked) = (outer.left() + 3.0, None);
    let before: f32 = words.iter().take(on).map(|g| g.size().x + 34.0).sum();
    let place = Rect::from_min_size(Pos2::new(x + before, outer.top() + 3.0), Vec2::new(words[on].size().x + 34.0, 34.0));
    ui.painter().rect_filled(slide(ui, whole.id, outer.min, place), CornerRadius::same(17), c::back());
    for (i, g) in words.into_iter().enumerate() {
        let rect = Rect::from_min_size(Pos2::new(x, outer.top() + 3.0), Vec2::new(g.size().x + 34.0, 34.0));
        x = rect.right();
        let r = ui.interact(rect, whole.id.with(i), Sense::click()).on_hover_cursor(egui::CursorIcon::PointingHand);
        let line = if r.has_focus() { c::ink() } else { Color32::TRANSPARENT };
        ui.painter().rect(rect, CornerRadius::same(17), Color32::TRANSPARENT, Stroke::new(1.0, line), egui::StrokeKind::Inside);
        let over = ease(ui, r.id, "over", i == on || r.hovered());
        let color = c::dim().lerp_to_gamma(c::ink(), over);
        ui.painter().galley_with_override_text_color(rect.center() - g.size() / 2.0, g, color);
        r.widget_info(|| egui::WidgetInfo::selected(egui::Role::RadioButton, true, i == on, &items[i]));
        if r.clicked() {
            clicked = Some(i);
        }
    }
    clicked
}

/// A day of the week or of the past as a small ring with words under it.
#[allow(clippy::too_many_arguments)]
pub fn day(ui: &mut egui::Ui, w: f32, fins: &crate::ring::Fins, now: Option<usize>, solid: bool, name: &str, under: &str, on: bool, label: &str) -> bool {
    let ring = (w - 14.0).min(84.0);
    let (rect, r) = ui.allocate_exact_size(Vec2::new(w, ring + 56.0), Sense::click());
    let fill = if on { c::chosen() } else if r.hovered() { c::hover() } else { Color32::TRANSPARENT };
    let line = if r.has_focus() { c::ink() } else if on { c::GLOW } else { Color32::TRANSPARENT };
    ui.painter().rect(rect, CornerRadius::same(14), fill, Stroke::new(1.0, line), egui::StrokeKind::Inside);
    crate::ring::mini(ui.painter(), Rect::from_center_size(Pos2::new(rect.center().x, rect.top() + 7.0 + ring / 2.0), Vec2::splat(ring)), fins, now, solid);
    for (text, font, color, up) in [(name, medium(14.0), c::ink(), 44.0), (under, FontId::proportional(13.0), if on { c::ink() } else { c::dim() }, 25.0)] {
        let g = shrunk(ui, text, font, w - 4.0, color);
        ui.painter().galley(Pos2::new(rect.center().x - g.size().x / 2.0, rect.bottom() - up), g, color);
    }
    r.widget_info(|| egui::WidgetInfo::selected(egui::Role::RadioButton, true, on, label));
    r.on_hover_cursor(egui::CursorIcon::PointingHand).clicked()
}

/// How wide the menu at the top is.
pub fn nav_width(ui: &egui::Ui, words: &[String], pad: f32, icons: bool) -> f32 {
    words.iter().map(|t| ui.painter().layout_no_wrap(t.clone(), medium(15.0), c::ink()).size().x + nav_extra(pad, icons) + 2.0).sum()
}

fn nav_extra(pad: f32, icons: bool) -> f32 {
    2.0 * pad + if icons { 25.0 } else { 0.0 }
}

/// The pages in the menu at the top. The ground of the chosen one glides to where it is.
/// Returns the one that was clicked.
pub fn nav_top(ui: &mut egui::Ui, items: &[(Icon, &str)], pad: f32, icons: bool, on: Option<usize>) -> Option<usize> {
    let words: Vec<_> = items.iter().map(|i| ui.painter().layout_no_wrap(i.1.into(), medium(15.0), c::ink())).collect();
    let extra = nav_extra(pad, icons);
    let (outer, whole) = ui.allocate_exact_size(Vec2::new(words.iter().map(|g| g.size().x + extra + 2.0).sum(), 44.0), Sense::hover());
    let mut x = outer.left();
    let places: Vec<Rect> = words
        .iter()
        .map(|g| {
            let r = Rect::from_min_size(Pos2::new(x, outer.top() + 2.0), Vec2::new(g.size().x + extra, 40.0));
            x = r.right() + 2.0;
            r
        })
        .collect();
    let mut clicked = None;
    let replies: Vec<_> = places.iter().enumerate().map(|(i, r)| ui.interact(*r, whole.id.with(i), Sense::click())).collect();
    let feel: Vec<_> = replies.iter().map(|r| felt(ui, r, true)).collect();
    for (i, rect) in places.iter().enumerate().filter(|(i, _)| Some(*i) != on) {
        ui.painter().rect_filled(rect.shrink(1.5 * feel[i].1), CornerRadius::same(20), Color32::TRANSPARENT.lerp_to_gamma(c::hover(), feel[i].0));
    }
    if let Some(i) = on {
        ui.painter().rect_filled(slide(ui, whole.id, outer.min, places[i]), CornerRadius::same(20), c::chosen());
    }
    for (i, ((r, g), rect)) in replies.into_iter().zip(words).zip(places).enumerate() {
        let there = ease(ui, r.id, "on", Some(i) == on);
        let color = c::dim().lerp_to_gamma(c::ink(), there.max(feel[i].0));
        let mut x = rect.left() + pad;
        if icons {
            icons::draw(ui.painter(), Rect::from_center_size(Pos2::new(x + 8.5, rect.center().y), Vec2::splat(17.0)), items[i].0, color.lerp_to_gamma(c::ember(), there));
            x += 25.0;
        }
        ui.painter().galley_with_override_text_color(Pos2::new(x, rect.center().y - g.size().y / 2.0), g, color);
        if r.has_focus() {
            ui.painter().rect_stroke(rect, CornerRadius::same(20), Stroke::new(1.5, c::ink()), egui::StrokeKind::Inside);
        }
        r.widget_info(|| egui::WidgetInfo::selected(egui::Role::RadioButton, true, Some(i) == on, items[i].1));
        if r.on_hover_cursor(egui::CursorIcon::PointingHand).clicked() {
            clicked = Some(i);
        }
    }
    clicked
}

/// One page in the menu at the bottom of a narrow window.
pub fn nav_bottom(ui: &mut egui::Ui, w: f32, icon: Icon, text: &str, on: bool) -> bool {
    let (rect, r) = ui.allocate_exact_size(Vec2::new(w, 52.0), Sense::click());
    let color = nav_paint(ui, rect, &r, on);
    icons::draw(ui.painter(), Rect::from_center_size(rect.center_top() + Vec2::new(0.0, 17.0), Vec2::splat(18.0)), icon, if on { c::ember() } else { color });
    let g = fitted(ui, text, 12.0, w - 2.0, color);
    ui.painter().galley(Pos2::new(rect.center().x - g.size().x / 2.0, rect.top() + 31.0), g, color);
    r.widget_info(|| egui::WidgetInfo::selected(egui::Role::RadioButton, true, on, text));
    r.on_hover_cursor(egui::CursorIcon::PointingHand).clicked()
}

fn nav_paint(ui: &egui::Ui, rect: Rect, r: &egui::Response, on: bool) -> Color32 {
    let (over, down) = felt(ui, r, true);
    let there = ease(ui, r.id, "on", on);
    let fill = Color32::TRANSPARENT.lerp_to_gamma(c::hover(), over).lerp_to_gamma(c::chosen(), there);
    ui.painter().rect(rect.shrink(1.5 * down), CornerRadius::same(22), fill, Stroke::new(1.5, if r.has_focus() { c::ink() } else { Color32::TRANSPARENT }), egui::StrokeKind::Inside);
    c::dim().lerp_to_gamma(c::ink(), there.max(over))
}

/// One line of text, smaller when it would not fit.
fn fitted(ui: &egui::Ui, text: &str, size: f32, room: f32, color: Color32) -> std::sync::Arc<egui::Galley> {
    let g = ui.painter().layout_no_wrap(text.into(), medium(size), color);
    if g.size().x <= room { g } else { ui.painter().layout_no_wrap(text.into(), medium((size * room / g.size().x * 0.98).max(8.0)), color) }
}

/// One line of a list where one is chosen: a round mark, the name, and something on the right.
pub fn choice(ui: &mut egui::Ui, on: bool, name: &str, right: &str, right_color: Color32) -> egui::Response {
    let (rect, r) = ui.allocate_exact_size(Vec2::new(ui.available_width(), 40.0), Sense::click());
    let live = ui.is_enabled();
    let p = ui.painter_at(rect);
    if (r.hovered() && live) || r.has_focus() {
        p.rect(rect, CornerRadius::same(8), c::hover(), Stroke::new(1.0, if r.has_focus() { c::ink() } else { Color32::TRANSPARENT }), egui::StrokeKind::Inside);
    }
    let mark = rect.left_center() + Vec2::new(15.0, 0.0);
    if on {
        p.circle_filled(mark, 8.0, c::GLOW);
        p.circle_filled(mark, 3.2, c::back());
    } else {
        p.circle_stroke(mark, 7.3, Stroke::new(1.5, c::edge()));
    }
    let edge = p.text(rect.right_center() - Vec2::new(8.0, 0.0), egui::Align2::RIGHT_CENTER, right, FontId::proportional(13.5), right_color);
    p.with_clip_rect(Rect::from_min_max(rect.min, Pos2::new(edge.left() - 8.0, rect.bottom()))).text(rect.left_center() + Vec2::new(33.0, 0.0), egui::Align2::LEFT_CENTER, name, medium(15.0), c::ink());
    r.widget_info(|| egui::WidgetInfo::selected(egui::Role::RadioButton, live, on, format!("{name}, {right}")));
    r.on_hover_cursor(egui::CursorIcon::PointingHand)
}

/// A list that opens: its scroll bar is always seen, so nobody misses what is below.
pub fn list_style() -> egui::style::StyleModifier {
    egui::style::StyleModifier::new(|s| {
        let bar = &mut s.spacing.scroll;
        (bar.floating_width, bar.floating_allocated_width, bar.dormant_handle_opacity) = (5.0, 9.0, 0.7);
    })
}

pub fn field(text: &mut String) -> egui::TextEdit<'_> {
    egui::TextEdit::singleline(text).align(egui::Align2::LEFT_CENTER).margin(Margin::symmetric(12, 10)).desired_width(f32::INFINITY)
}

#[cfg(test)]
mod tests {
    use super::Span;

    #[test]
    fn a_slider_stands_on_whole_steps() {
        let s = Span { min: 10.0, max: 100.0, step: 5.0 };
        assert_eq!([s.snap(12.4), s.snap(12.6), s.snap(3.0), s.snap(400.0)], [10.0, 15.0, 10.0, 100.0]);
        assert_eq!([s.next(100.0, true), s.next(10.0, false), s.next(50.0, true)], [100.0, 10.0, 55.0]);
        let s = Span { min: 0.0, max: 0.5, step: 0.005 };
        assert_eq!(s.snap(0.1 + 0.2), 0.3);
        assert_eq!(s.next(0.3, true), 0.305);
    }
}
