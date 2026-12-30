// Copyright (c) 2026 Nember developers
// Distributed under the MIT software license, see the accompanying
// file LICENSE or http://www.opensource.org/licenses/mit-license.php.

//! The desktop widget: a small second window with the card and the mining at a
//! glance, in large type. It only shows what the main window already knows, and is
//! drawn again only when something in it changed, so it costs the card nothing.
//! Round it is the ring of the day with a few words inside, otherwise a box with more lines.

use crate::{look, platform, ring, theme as c};
use eframe::egui::{self, Color32, CornerRadius, FontFamily, FontId, Pos2, RichText, Sense, Stroke, Vec2, ViewportBuilder, ViewportCommand, ViewportId, WindowLevel};
use std::sync::{Arc, Mutex};

const TITLE: &str = "Nember Miner widget";
/// How wide the round one is.
const ROUND: f32 = 250.0;

/// What is shown. Texts are ready to draw, in the user's language.
#[derive(Clone, Default, PartialEq)]
pub struct Data {
    pub state: String,
    pub state_color: Color32,
    pub speed: String,
    /// The card works: the ember behind the speed is bright.
    pub working: bool,
    pub temp: String,
    pub temp_color: Color32,
    /// (label, value)
    pub rows: Vec<(String, String)>,
    /// A new version is out: the last row tells it, in this colour.
    pub update: Option<Color32>,
    pub close_tip: String,
    pub open_tip: String,
    pub large: bool,
    pub round: bool,
    /// The ring: today, and the quarter it is now.
    pub fins: Vec<ring::Fin>,
    pub now: usize,
    /// The round one's line under the speed: power and price.
    pub brief: String,
}

#[derive(Default)]
pub struct Shared {
    pub data: Data,
    /// Set by the widget, read by the main window.
    pub open_main: bool,
    pub close: bool,
    pub pos: Option<Pos2>,
}

/// Two windows: one that exists cannot become see-through.
pub fn id(round: bool) -> ViewportId {
    ViewportId::from_hash_of(("nember-widget", round))
}

fn scale(large: bool) -> f32 {
    if large { 1.35 } else { 1.0 }
}

pub fn size(large: bool, round: bool, rows: usize) -> Vec2 {
    if round {
        return Vec2::splat(ROUND) * scale(large);
    }
    Vec2::new(300.0, 118.0 + 24.0 * rows as f32) * scale(large)
}

/// `pos` is only the starting place: it stays the same while the widget is open, so
/// egui does not move the window back after the user dragged it.
pub fn builder(pos: Option<Pos2>, on_top: bool, large: bool, round: bool, rows: usize) -> ViewportBuilder {
    let size = size(large, round, rows);
    let mut b = ViewportBuilder::default()
        .with_title(TITLE)
        .with_transparent(round)
        .with_decorations(false)
        .with_resizable(false)
        .with_taskbar(false)
        .with_active(false)
        .with_inner_size(size)
        .with_window_level(if on_top { WindowLevel::AlwaysOnTop } else { WindowLevel::Normal });
    if let Some(p) = pos {
        b = b.with_position(p);
    }
    b
}

pub fn draw(ui: &mut egui::Ui, shared: &Arc<Mutex<Shared>>) {
    let ctx = ui.ctx().clone();
    let d = shared.lock().unwrap().data.clone();
    let k = scale(d.large);
    let medium = FontFamily::Name("medium".into());
    let (outer, closing) = ctx.input(|i| (i.viewport().outer_rect, i.viewport().close_requested()));
    let mut wake_main = false;
    {
        let mut s = shared.lock().unwrap();
        // a minimised window reports a place far off the screen
        if let Some(r) = outer.filter(|r| r.min.x > -30_000.0) {
            s.pos = Some(r.min);
        }
        if closing {
            s.close = true;
            wake_main = true;
        }
    }

    let rect = ui.max_rect();
    if d.round {
        platform::round_window(TITLE);
        look::round_backdrop(ui, rect, k, d.working);
    } else {
        look::widget_backdrop(ui, rect, k, d.working);
    }
    // Drag anywhere, double-click for the main window. Added first, so the × stays on top of it.
    let whole = ui.interact(rect, ui.scope_id().with("drag"), Sense::click_and_drag());
    if whole.drag_started() {
        ctx.send_viewport_cmd(ViewportCommand::StartDrag);
    }
    if whole.double_clicked() {
        shared.lock().unwrap().open_main = true;
        wake_main = true;
    }
    if d.round {
        if face(ui, rect, k, &d) {
            shared.lock().unwrap().close = true;
            wake_main = true;
        }
        if wake_main {
            ctx.request_repaint_of(ViewportId::ROOT);
        }
        return;
    }
    whole.on_hover_text(&d.open_tip);

    let inner = rect.shrink2(Vec2::new(14.0, 11.0) * k);
    let mut ui = ui.new_child(egui::UiBuilder::new().max_rect(inner).layout(egui::Layout::top_down(egui::Align::Min)));
    ui.style_mut().interaction.selectable_labels = false;
    ui.spacing_mut().item_spacing = Vec2::new(8.0, 4.0) * k;
    // smaller controls than in the main window
    ui.spacing_mut().button_padding = Vec2::splat(4.0 * k);
    ui.spacing_mut().interact_size.y = 20.0 * k;
    ui.horizontal(|ui| {
        let (r, _) = ui.allocate_exact_size(Vec2::splat(11.0 * k), Sense::hover());
        ui.painter().circle_filled(r.center(), 5.0 * k, d.state_color);
        let w = ui.available_width() - 34.0 * k;
        ui.allocate_ui_with_layout(Vec2::new(w, 24.0 * k), egui::Layout::left_to_right(egui::Align::Center), |ui| {
            ui.set_width(w);
            ui.add(egui::Label::new(RichText::new(&d.state).size(16.0 * k).family(medium.clone()).color(c::ink())).truncate());
        });
        let x = egui::Button::new(RichText::new("×").size(17.0 * k).color(c::dim())).fill(c::panel()).stroke(Stroke::NONE).corner_radius(CornerRadius::same(8)).min_size(Vec2::splat(24.0 * k));
        let r = ui.add(x).on_hover_text(&d.close_tip);
        ui.ctx().accesskit_node_builder(r.id, |n| n.set_label(d.close_tip.clone()));
        if r.clicked() {
            shared.lock().unwrap().close = true;
            wake_main = true;
        }
    });
    ui.horizontal(|ui| {
        let head = FontFamily::Name("head".into());
        let (number, unit) = d.speed.split_once(' ').unwrap_or((&d.speed, ""));
        let mut job = egui::text::LayoutJob::default();
        job.append(number, 0.0, egui::TextFormat::simple(FontId::new(32.0 * k, head.clone()), c::ink()));
        job.append(unit, 6.0 * k, egui::TextFormat::simple(FontId::new(17.0 * k, head), c::dim()));
        ui.label(job);
        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
            ui.label(RichText::new(&d.temp).size(28.0 * k).family(FontFamily::Name("head".into())).color(d.temp_color));
        });
    });
    for (i, (label, value)) in d.rows.iter().enumerate() {
        let color = d.update.filter(|_| i + 1 == d.rows.len());
        ui.horizontal(|ui| {
            ui.set_height(20.0 * k);
            ui.label(RichText::new(label).size(16.0 * k).color(color.unwrap_or(c::dim())));
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                ui.add(egui::Label::new(RichText::new(value).size(16.0 * k).family(medium.clone()).color(color.unwrap_or(c::ink()))).truncate());
            });
        });
    }
    if wake_main {
        ctx.request_repaint_of(ViewportId::ROOT);
    }
}

/// The round one. True when it is to be closed.
fn face(ui: &mut egui::Ui, rect: egui::Rect, k: f32, d: &Data) -> bool {
    let center = rect.center();
    let radius = rect.width() / 2.0;
    let free = match <&ring::Fins>::try_from(&d.fins[..]) {
        Ok(fins) => ring::bare(ui.painter(), center, radius - 9.0 * k, fins, d.now),
        Err(_) => return false,
    };
    ui.style_mut().interaction.selectable_labels = false;
    let medium = FontFamily::Name("medium".into());
    let head = FontFamily::Name("head".into());
    // A line at that height, as wide as the circle is there; long words get smaller, then cut.
    let line = |ui: &mut egui::Ui, y: f32, size: f32, family: &FontFamily, text: &str, color: Color32, dot: Option<Color32>| {
        let high = size * 0.6 * k;
        let far = (y * k).abs() + high;
        let room = 2.0 * (free * free - far * far).max(0.0).sqrt() - 10.0 * k - if dot.is_some() { 16.0 * k } else { 0.0 };
        let full = ui.painter().layout_no_wrap(text.into(), FontId::new(size * k, family.clone()), color).size().x;
        let font = FontId::new(size * k * (room / full.max(1.0)).clamp(0.72, 1.0), family.clone());
        let wide = ui.painter().layout_no_wrap(text.into(), font.clone(), color).size().x.min(room).ceil() + 1.0;
        let at = center + Vec2::new(if dot.is_some() { 8.0 * k } else { 0.0 }, y * k);
        if let Some(dot) = dot {
            ui.painter().circle_filled(at - Vec2::new(wide / 2.0 + 10.0 * k, 0.0), 4.5 * k, dot);
        }
        ui.put(egui::Rect::from_center_size(at, Vec2::new(wide, high * 2.0)), egui::Label::new(RichText::new(text).font(font).color(color)).truncate());
    };
    let shown = |t: &str| !t.is_empty() && t != "–";
    if shown(&d.temp) {
        line(ui, -49.0, 14.5, &medium, &d.state, c::ink(), Some(d.state_color));
        line(ui, -14.0, 42.0, &head, &d.temp, d.temp_color, None);
        if shown(&d.speed) {
            line(ui, 19.0, 17.0, &medium, &d.speed, c::ink(), None);
        }
    } else {
        // nothing is measured: the state is what there is to tell
        line(ui, -8.0, 23.0, &head, &d.state, c::ink(), Some(d.state_color));
    }
    if !d.brief.is_empty() {
        line(ui, 40.0, 13.5, &medium, &d.brief, c::dim(), None);
    }
    if let (Some(color), Some((label, value))) = (d.update, d.rows.last()) {
        // where both words do not fit, the new version's name says enough
        let both = format!("{label} {value}");
        let wide = ui.painter().layout_no_wrap(both.clone(), FontId::new(13.0 * k, medium.clone()), color).size().x;
        line(ui, 59.0, 13.0, &medium, if wide > 116.0 * k { value } else { &both }, color, None);
    }
    // The × shows while the pointer is over the widget.
    let at = egui::Rect::from_center_size(center - Vec2::new(0.0, 72.0 * k), Vec2::splat(22.0 * k));
    let r = ui.interact(at, ui.scope_id().with("close"), Sense::click());
    r.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Button, true, &d.close_tip));
    if ui.input(|i| i.pointer.has_pointer()) || r.has_focus() {
        let color = if r.hovered() || r.has_focus() { c::ink() } else { c::dim() };
        if r.hovered() {
            ui.painter().circle_filled(at.center(), 11.0 * k, c::hover());
        }
        let h = 4.0 * k;
        for y in [-h, h] {
            ui.painter().line_segment([at.center() + Vec2::new(-h, y), at.center() + Vec2::new(h, -y)], Stroke::new(1.6 * k, color));
        }
    }
    r.clicked()
}

#[cfg(test)]
mod tests {
    use super::*;
    use egui::{Event, Modifiers, PointerButton, RawInput, Rect};

    /// The widget as a page of its own, driven like by a mouse.
    fn after(round: bool, clicks: &[Pos2]) -> (bool, bool) {
        let ctx = egui::Context::default();
        let mut fonts = egui::FontDefinitions::default();
        for name in ["medium", "head"] {
            fonts.families.insert(FontFamily::Name(name.into()), fonts.families[&FontFamily::Proportional].clone());
        }
        ctx.set_fonts(fonts);
        let data = Data { round, fins: vec![ring::Fin::Ahead; crate::history::QUARTERS], state: "Mining".into(), temp: "55 °C".into(), speed: "7 MH/s".into(), brief: "68 W".into(), ..Default::default() };
        let shared = Arc::new(Mutex::new(Shared { data, ..Default::default() }));
        let mut time = 0.0;
        let mut frame = |events: Vec<Event>| {
            time += 0.05;
            let screen_rect = Some(Rect::from_min_size(Pos2::ZERO, size(false, round, 0)));
            let _ = ctx.run_ui(RawInput { screen_rect, events, time: Some(time), ..Default::default() }, |ui| draw(ui, &shared));
        };
        frame(vec![]);
        frame(vec![]);
        for pos in clicks {
            frame(vec![Event::PointerMoved(*pos)]);
            for pressed in [true, false] {
                frame(vec![Event::PointerButton { pos: *pos, button: PointerButton::Primary, pressed, modifiers: Modifiers::NONE }]);
            }
        }
        frame(vec![]);
        let s = shared.lock().unwrap();
        (s.close, s.open_main)
    }

    #[test]
    fn close_and_double_click() {
        let middle = Pos2::new(125.0, 125.0);
        assert_eq!(after(true, &[]), (false, false));
        assert_eq!(after(true, &[Pos2::new(125.0, 53.0)]), (true, false));
        assert_eq!(after(true, &[middle]), (false, false));
        assert_eq!(after(true, &[middle, middle]), (false, true));
        // also on the words
        assert_eq!(after(true, &[Pos2::new(125.0, 111.0); 2]), (false, true));
        assert_eq!(after(false, &[Pos2::new(273.0, 23.0)]), (true, false));
        assert_eq!(after(false, &[Pos2::new(150.0, 100.0); 2]), (false, true));
    }
}
