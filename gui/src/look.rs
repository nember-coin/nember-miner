// Copyright (c) 2026 Nember developers
// Distributed under the MIT software license, see the accompanying
// file LICENSE or http://www.opensource.org/licenses/mit-license.php.

//! The look shared with the Nember web wallet: an ember glow over heatsink fins,
//! glass cards and a glowing main button. Everything is still: nothing here asks for
//! a repaint, so the card is left to the miner.

use crate::{BACK, COAL, EMBER_HI, GLOW, SNOW, SNOW_DIM};
use eframe::egui::{self, Color32, CornerRadius, FontFamily, FontId, Margin, Mesh, Pos2, Rect, Sense, Shape, Stroke, Vec2};
use std::f32::consts::TAU;

pub const CARD: Color32 = Color32::from_rgba_premultiplied(18, 20, 24, 185);
/// Snow at 10 %: the hairline around cards.
pub const LINE: Color32 = Color32::from_rgba_premultiplied(24, 24, 23, 26);

fn ember(alpha: f32) -> Color32 {
    Color32::from_rgba_unmultiplied(GLOW.r(), GLOW.g(), GLOW.b(), (alpha.clamp(0.0, 1.0) * 255.0).round() as u8)
}

/// A soft round light, bright in the middle.
fn glow(painter: &egui::Painter, center: Pos2, radius: Vec2, strength: f32) {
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

/// Heatsink fins running towards the viewer, fading at both ends.
fn fins(painter: &egui::Painter, center: Pos2, width: f32, strength: f32) {
    let mut m = Mesh::default();
    let (top, bottom) = (center.y + 14.0, center.y + 104.0);
    let half = (width / 2.0 / 17.0) as i32 + 1;
    for i in -half..=half {
        let x = |t: f32| center.x + i as f32 * (17.0 + 27.0 * t);
        let side = 1.0 - (i.abs() as f32 / (half as f32 + 1.0)).powi(2);
        for (t, alpha) in [(0.0, 0.0), (0.45, 1.0), (1.0, 0.0)] {
            let (p, c) = (Pos2::new(x(t), top + (bottom - top) * t), ember(strength * alpha * side));
            let w = 0.7 + 0.6 * t;
            let n = m.vertices.len() as u32;
            m.colored_vertex(p - Vec2::new(w + 0.6, 0.0), ember(0.0));
            m.colored_vertex(p, c);
            m.colored_vertex(p + Vec2::new(w + 0.6, 0.0), ember(0.0));
            if t > 0.0 {
                for k in 0..2 {
                    m.add_triangle(n - 3 + k, n - 2 + k, n + k);
                    m.add_triangle(n - 2 + k, n + k, n + 1 + k);
                }
            }
        }
    }
    painter.add(Shape::mesh(m));
}

/// Behind the whole window. The ember is brighter while the card works.
pub fn backdrop(ui: &egui::Ui, center: Pos2, working: bool) {
    let rect = ui.max_rect();
    let p = ui.painter();
    p.rect_filled(rect, CornerRadius::ZERO, BACK);
    let k = if working { 1.0 } else { 0.6 };
    glow(p, center, Vec2::new((rect.width() * 0.62).min(420.0), 210.0), 0.34 * k);
    fins(p, center, rect.width().min(760.0), 0.42 * k);
}

/// The same light in the small desktop widget.
pub fn widget_backdrop(ui: &egui::Ui, rect: Rect, k: f32, working: bool) {
    let p = ui.painter();
    p.rect_filled(rect, CornerRadius::ZERO, BACK);
    let strength = if working { 0.36 } else { 0.14 };
    glow(p, rect.left_top() + Vec2::new(82.0, 50.0) * k, Vec2::new(190.0, 90.0) * k, strength);
    p.rect_stroke(rect, CornerRadius::ZERO, Stroke::new(1.0, Color32::from_rgb(0x34, 0x30, 0x2E)), egui::StrokeKind::Inside);
}

/// Keeps the contents of a wide window in one centred column.
pub fn column(ui: &mut egui::Ui, add: impl FnOnce(&mut egui::Ui)) {
    let mut rect = ui.available_rect_before_wrap();
    let extra = (rect.width() - 640.0).max(0.0) / 2.0;
    rect.min.x += extra;
    rect.max.x -= extra;
    ui.scope_builder(egui::UiBuilder::new().max_rect(rect), add);
}

pub fn card_frame(fill: Color32, stroke: Color32) -> egui::Frame {
    egui::Frame::new().fill(fill).stroke(Stroke::new(1.0, stroke)).corner_radius(CornerRadius::same(14)).inner_margin(Margin::symmetric(14, 12))
}

pub fn card<R>(ui: &mut egui::Ui, add: impl FnOnce(&mut egui::Ui) -> R) -> R {
    card_frame(CARD, LINE)
        .show(ui, |ui| {
            ui.set_width(ui.available_width());
            add(ui)
        })
        .inner
}

/// A rounded box whose colour runs from top to bottom.
fn gradient_box(painter: &egui::Painter, rect: Rect, radius: f32, top: Color32, bottom: Color32) {
    let mut m = Mesh::default();
    let color = |y: f32| top.lerp_to_gamma(bottom, ((y - rect.top()) / rect.height()).clamp(0.0, 1.0));
    m.colored_vertex(rect.center(), color(rect.center().y));
    let inner = rect.shrink(radius);
    let corners = [inner.right_bottom(), inner.left_bottom(), inner.left_top(), inner.right_top()];
    for (i, c) in corners.iter().enumerate() {
        for step in 0..=8 {
            let a = (i as f32 + step as f32 / 8.0) * TAU / 4.0;
            let p = *c + Vec2::angled(a) * radius;
            m.colored_vertex(p, color(p.y));
        }
    }
    let n = m.vertices.len() as u32 - 1;
    for i in 0..n {
        m.add_triangle(0, 1 + i, 1 + (i + 1) % n);
    }
    painter.add(Shape::mesh(m));
}

/// The Start / Stop button, always in the same place. `ready`: a click will do something.
pub fn main_button(ui: &mut egui::Ui, label: &str, primary: bool, ready: bool) -> egui::Response {
    let (rect, r) = ui.allocate_exact_size(Vec2::new(ui.available_width(), 52.0), Sense::click());
    let radius = CornerRadius::same(14);
    let p = ui.painter();
    let pressed = r.is_pointer_button_down_on();
    if primary && ready {
        let halo = egui::Shadow { offset: [0, 5], blur: if r.hovered() { 26 } else { 20 }, spread: 0, color: ember(0.34) };
        p.with_clip_rect(rect.expand(40.0)).add(halo.as_shape(rect, radius));
        let (top, bottom) = if pressed { (GLOW, Color32::from_rgb(0xE4, 0x58, 0x1E)) } else { (EMBER_HI, GLOW) };
        gradient_box(p, rect.shrink(0.5), 13.5, top, bottom);
        p.rect_stroke(rect, radius, Stroke::new(1.0, if r.hovered() { Color32::from_rgb(0xFF, 0xA8, 0x74) } else { EMBER_HI }), egui::StrokeKind::Inside);
    } else if primary {
        p.rect(rect, radius, Color32::from_rgb(0x4A, 0x2A, 0x1C), Stroke::NONE, egui::StrokeKind::Inside);
    } else {
        let fill = if r.hovered() && !pressed { Color32::from_rgb(0x26, 0x29, 0x30) } else { Color32::from_rgb(0x1B, 0x1E, 0x23) };
        p.rect(rect, radius, fill, Stroke::new(1.0, Color32::from_rgb(0x3C, 0x3F, 0x45)), egui::StrokeKind::Inside);
    }
    if r.has_focus() {
        p.rect_stroke(rect.shrink(3.0), CornerRadius::same(11), Stroke::new(1.5, if primary && ready { COAL } else { SNOW }), egui::StrokeKind::Inside);
    }
    let color = match (primary, ready) {
        (true, true) => COAL,
        (true, false) => Color32::from_rgb(0xC9, 0xB3, 0xA8),
        _ => SNOW,
    };
    p.text(rect.center(), egui::Align2::CENTER_CENTER, label, FontId::new(17.0, FontFamily::Name("medium".into())), color);
    r.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Button, ready, label));
    r.on_hover_cursor(if ready { egui::CursorIcon::PointingHand } else { egui::CursorIcon::Default })
}

/// Lets the text run out softly above the main button instead of being cut.
pub fn fade_bottom(ui: &egui::Ui, rect: Rect) {
    let mut m = Mesh::default();
    let clear = Color32::from_rgba_unmultiplied(BACK.r(), BACK.g(), BACK.b(), 0);
    let (top, x) = (rect.bottom() - 22.0, rect.x_range().expand(4.0));
    for (y, c) in [(top, clear), (rect.bottom(), BACK)] {
        m.colored_vertex(Pos2::new(x.min, y), c);
        m.colored_vertex(Pos2::new(x.max, y), c);
    }
    m.add_triangle(0, 1, 2);
    m.add_triangle(1, 2, 3);
    ui.painter().add(Shape::mesh(m));
}

/// A few choices side by side, one of them on. Under each other when the words are too long
/// for one row. Returns the one that was clicked.
pub fn segments(ui: &mut egui::Ui, items: &[(bool, String)]) -> Option<usize> {
    const H: f32 = 34.0;
    const PAD: f32 = 3.0;
    let font = FontId::new(14.0, FontFamily::Name("medium".into()));
    let galleys: Vec<_> = items.iter().map(|(on, t)| ui.painter().layout_no_wrap(t.clone(), font.clone(), if *on { SNOW } else { SNOW_DIM })).collect();
    let words: f32 = galleys.iter().map(|g| g.size().x).sum();
    let room = ui.available_width() - 2.0 * PAD;
    let spare = (room - words) / items.len() as f32;
    let row = spare >= 14.0;
    let h = if row { H } else { H * items.len() as f32 } + 2.0 * PAD;
    let (outer, whole) = ui.allocate_exact_size(Vec2::new(ui.available_width(), h), Sense::hover());
    ui.painter().rect(outer, CornerRadius::same(12), COAL, Stroke::new(1.0, LINE), egui::StrokeKind::Inside);
    let mut at = outer.min + Vec2::splat(PAD);
    let mut clicked = None;
    for (i, ((on, text), g)) in items.iter().zip(galleys).enumerate() {
        let size = if row { Vec2::new(g.size().x + spare, H) } else { Vec2::new(room, H) };
        let rect = Rect::from_min_size(at, size);
        at += if row { Vec2::new(size.x, 0.0) } else { Vec2::new(0.0, H) };
        let r = ui.interact(rect, whole.id.with(i), Sense::click()).on_hover_cursor(egui::CursorIcon::PointingHand);
        let (fill, line) = match (*on, r.hovered()) {
            (true, _) => (Color32::from_rgb(0x4A, 0x28, 0x1A), GLOW),
            (false, true) => (Color32::from_rgb(0x22, 0x25, 0x2B), Color32::TRANSPARENT),
            _ => (Color32::TRANSPARENT, Color32::TRANSPARENT),
        };
        let line = if r.has_focus() { SNOW } else { line };
        ui.painter().rect(rect, CornerRadius::same(9), fill, Stroke::new(1.0, line), egui::StrokeKind::Inside);
        ui.painter().galley(rect.center() - g.size() / 2.0, g, SNOW);
        r.widget_info(|| egui::WidgetInfo::selected(egui::Role::RadioButton, ui.is_enabled(), *on, text));
        if r.clicked() {
            clicked = Some(i);
        }
    }
    clicked
}

/// A label on the left and its value on the right.
pub fn fact(ui: &mut egui::Ui, label: &str, value: &str, color: Color32) {
    egui::Sides::new().shrink_right().truncate().show(
        ui,
        |ui| ui.label(egui::RichText::new(label).color(SNOW_DIM)),
        |ui| ui.label(egui::RichText::new(value).family(FontFamily::Name("medium".into())).color(color)),
    );
}

pub fn divider(ui: &mut egui::Ui) {
    let (r, _) = ui.allocate_exact_size(Vec2::new(ui.available_width(), 1.0), Sense::hover());
    ui.painter().hline(r.x_range(), r.center().y, Stroke::new(1.0, LINE));
}
