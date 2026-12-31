// Copyright (c) 2026 Nember developers
// Distributed under the MIT software license, see the accompanying
// file LICENSE or http://www.opensource.org/licenses/mit-license.php.

//! The card's temperature over the last three hours.

use crate::theme as c;
use eframe::egui::{self, FontId, Mesh, Pos2, Sense, Shape, Stroke, Vec2};

/// Small words under a chart, spread from edge to edge.
pub fn axis(ui: &mut egui::Ui, labels: &[String], right: f32) {
    let (rect, _) = ui.allocate_exact_size(Vec2::new(ui.available_width(), 16.0), Sense::hover());
    let last = labels.len() - 1;
    for (i, l) in labels.iter().enumerate() {
        let x = rect.left() + (rect.width() - right) * i as f32 / last as f32;
        let align = if i == 0 { egui::Align2::LEFT_TOP } else if i == last { egui::Align2::RIGHT_TOP } else { egui::Align2::CENTER_TOP };
        ui.painter().text(Pos2::new(x, rect.top()), align, l, FontId::proportional(13.0), c::dim());
    }
}

/// Room for the last value beside the temperature line.
pub const TEMP_RIGHT: f32 = 56.0;

/// `values`: oldest first, the last one is now; `room` is how many fit. Returns the value
/// under the pointer: how many steps ago, and the temperature.
pub fn temperature(ui: &mut egui::Ui, height: f32, values: &[Option<u32>], room: usize, limit: u32, label: &str) -> (egui::Response, Option<(usize, u32)>) {
    let (rect, r) = ui.allocate_exact_size(Vec2::new(ui.available_width(), height), Sense::hover());
    let p = ui.painter();
    let (low, high) = (30.0, 92.0);
    let y = |t: f32| rect.bottom() - (t.clamp(low, high) - low) / (high - low) * rect.height();
    let w = rect.width() - TEMP_RIGHT;
    let x = |i: usize| rect.left() + w * (1.0 - (values.len() - 1 - i) as f32 / (room - 1) as f32);
    for t in [40.0, 60.0] {
        p.hline(rect.left()..=rect.left() + w, y(t), Stroke::new(1.0, c::line()));
        p.text(Pos2::new(rect.right(), y(t)), egui::Align2::RIGHT_CENTER, format!("{t} °C"), FontId::proportional(12.5), c::dim());
    }
    p.extend(Shape::dashed_line(&[Pos2::new(rect.left(), y(limit as f32)), Pos2::new(rect.left() + w, y(limit as f32))], Stroke::new(1.0, c::dim()), 4.0, 5.0));
    p.text(Pos2::new(rect.right(), y(limit as f32)), egui::Align2::RIGHT_CENTER, format!("{limit} °C"), FontId::proportional(12.5), c::dim());
    let mut line: Vec<Pos2> = Vec::new();
    let flush = |line: &mut Vec<Pos2>| match line.len() {
        0 => {}
        1 => {
            p.circle_filled(line.pop().unwrap(), 1.5, c::GLOW);
        }
        _ => {
            // the warmth under the line
            let mut m = Mesh::default();
            for (i, at) in line.iter().enumerate() {
                m.colored_vertex(*at, crate::look::ember(0.22));
                m.colored_vertex(Pos2::new(at.x, rect.bottom()), crate::look::ember(0.05));
                if i > 0 {
                    let n = i as u32 * 2;
                    m.add_triangle(n - 2, n - 1, n);
                    m.add_triangle(n - 1, n, n + 1);
                }
            }
            p.add(Shape::mesh(m));
            p.add(Shape::line(std::mem::take(line), Stroke::new(2.0, c::GLOW)));
        }
    };
    for (i, v) in values.iter().enumerate() {
        match v {
            Some(t) => line.push(Pos2::new(x(i), y(*t as f32))),
            None => flush(&mut line),
        }
    }
    flush(&mut line);
    if let Some(Some(t)) = values.last() {
        p.circle_filled(Pos2::new(rect.left() + w, y(*t as f32)), 4.5, c::GLOW);
    }
    r.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Label, true, label));
    let over = r.hover_pos().filter(|_| !values.is_empty()).and_then(|h| {
        let ago = (((rect.left() + w - h.x) / w * (room - 1) as f32).round().max(0.0)) as usize;
        let t = (*values.get(values.len().checked_sub(1 + ago)?)?)?;
        p.vline(x(values.len() - 1 - ago), rect.y_range(), Stroke::new(1.0, c::dim()));
        Some((ago, t))
    });
    (r, over)
}
