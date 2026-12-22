// Copyright (c) 2026 Nember developers
// Distributed under the MIT software license, see the accompanying
// file LICENSE or http://www.opensource.org/licenses/mit-license.php.

//! The desktop widget: a small second window with the card and the mining at a
//! glance, in large type. It only shows what the main window already knows, and is
//! drawn again only when something in it changed, so it costs the card nothing.

use crate::{COAL_2, SNOW, SNOW_DIM, look};
use eframe::egui::{self, Color32, CornerRadius, FontFamily, FontId, Pos2, RichText, Sense, Stroke, Vec2, ViewportBuilder, ViewportCommand, ViewportId, WindowLevel};
use std::sync::{Arc, Mutex};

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
    pub close_tip: String,
    pub open_tip: String,
    pub large: bool,
}

#[derive(Default)]
pub struct Shared {
    pub data: Data,
    /// Set by the widget, read by the main window.
    pub open_main: bool,
    pub close: bool,
    pub pos: Option<Pos2>,
}

pub fn id() -> ViewportId {
    ViewportId::from_hash_of("nember-widget")
}

fn scale(large: bool) -> f32 {
    if large { 1.35 } else { 1.0 }
}

pub fn size(large: bool, rows: usize) -> Vec2 {
    Vec2::new(300.0, 118.0 + 24.0 * rows as f32) * scale(large)
}

/// `pos` is only the starting place: it stays the same while the widget is open, so
/// egui does not move the window back after the user dragged it.
pub fn builder(pos: Option<Pos2>, on_top: bool, large: bool, rows: usize) -> ViewportBuilder {
    let size = size(large, rows);
    let mut b = ViewportBuilder::default()
        .with_title("Nember Miner widget")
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
    look::widget_backdrop(ui, rect, k, d.working);
    // Drag anywhere, double-click for the main window. Added first, so the × stays on top of it.
    let whole = ui.interact(rect, ui.scope_id().with("drag"), Sense::click_and_drag());
    if whole.drag_started() {
        ctx.send_viewport_cmd(ViewportCommand::StartDrag);
    }
    if whole.double_clicked() {
        shared.lock().unwrap().open_main = true;
        wake_main = true;
    }
    whole.on_hover_text(&d.open_tip);

    let inner = rect.shrink2(Vec2::new(14.0, 11.0) * k);
    let mut ui = ui.new_child(egui::UiBuilder::new().max_rect(inner).layout(egui::Layout::top_down(egui::Align::Min)));
    ui.style_mut().interaction.selectable_labels = false;
    ui.spacing_mut().item_spacing = Vec2::new(8.0, 4.0) * k;
    ui.horizontal(|ui| {
        let (r, _) = ui.allocate_exact_size(Vec2::splat(11.0 * k), Sense::hover());
        ui.painter().circle_filled(r.center(), 5.0 * k, d.state_color);
        let w = ui.available_width() - 34.0 * k;
        ui.allocate_ui_with_layout(Vec2::new(w, 24.0 * k), egui::Layout::left_to_right(egui::Align::Center), |ui| {
            ui.set_width(w);
            ui.add(egui::Label::new(RichText::new(&d.state).size(16.0 * k).family(medium.clone()).color(SNOW)).truncate());
        });
        let x = egui::Button::new(RichText::new("×").size(17.0 * k).color(SNOW_DIM)).fill(COAL_2).stroke(Stroke::NONE).corner_radius(CornerRadius::same(8)).min_size(Vec2::splat(24.0 * k));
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
        job.append(number, 0.0, egui::TextFormat::simple(FontId::new(32.0 * k, head.clone()), SNOW));
        job.append(unit, 6.0 * k, egui::TextFormat::simple(FontId::new(17.0 * k, head), SNOW_DIM));
        ui.label(job);
        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
            ui.label(RichText::new(&d.temp).size(28.0 * k).family(FontFamily::Name("head".into())).color(d.temp_color));
        });
    });
    for (label, value) in &d.rows {
        ui.horizontal(|ui| {
            ui.set_height(20.0 * k);
            ui.label(RichText::new(label).size(16.0 * k).color(SNOW_DIM));
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                ui.add(egui::Label::new(RichText::new(value).size(16.0 * k).family(medium.clone()).color(SNOW)).truncate());
            });
        });
    }
    if wake_main {
        ctx.request_repaint_of(ViewportId::ROOT);
    }
}
