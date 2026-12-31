// Copyright (c) 2026 Nember developers
// Distributed under the MIT software license, see the accompanying
// file LICENSE or http://www.opensource.org/licenses/mit-license.php.

//! The pictures of the pages: the house with the day's ring around the garden, the card, the
//! pool and the last two weeks. The things themselves are pictures made beforehand
//! (`assets/scene`, one of rest and one of work, dark and light); what moves is drawn over them.
//!
//! Movement says only that something works: power flows while the card mines, and stands
//! still when it does not. It stops while the window cannot be seen, when the system asks
//! for no animations, and when it is switched off in the settings.

use crate::places as at;
use crate::ring::warm;
use crate::theme as c;
use crate::look;
use eframe::egui::{self, Align2, Color32, FontId, Mesh, Painter, Pos2, Rect, Shape, Stroke, Vec2, epaint::Vertex};
use std::collections::HashMap;
use std::f32::consts::TAU;
use std::sync::mpsc::{Receiver, Sender, channel};
use std::time::Duration;

/// Height of the pictures for a width of 1.
pub const HOUSE: f32 = 0.64;
pub const CARD: f32 = 0.62;
pub const POOL: f32 = 0.42;
/// Above the picture of the pool stands what is known about it.
pub const POOL_TOP: f32 = 58.0;
/// Between two pictures.
const FRAME: Duration = Duration::from_millis(50);
const SUN: Color32 = Color32::from_rgb(0xF5, 0xA5, 0x24);

macro_rules! pictures {
    ($($name:literal)*) => {
        fn file(name: &str) -> Option<&'static [u8]> {
            match name {
                $($name => Some(include_bytes!(concat!("../assets/scene/", $name, ".webp"))),)*
                _ => None,
            }
        }
        const NAMES: &[&str] = &[$($name),*];
    };
}

pictures! {
    "house_d0" "house_d1" "house_l0" "house_l1"
    "card_d0" "card_d1" "card_l0" "card_l1"
    "pool_d0" "pool_d1" "pool_l0" "pool_l1"
    "fan_d" "fan_l" "clock_d" "clock_l" "stove_d" "stove_l" "coin_d" "coin_l"
}

/// A point of the garden (metres; x to the right, y away, z up) in the picture of the house.
pub fn project(picture: Rect, x: f32, y: f32, z: f32) -> Pos2 {
    let q = at::VIEW.map(|r| r[0] * x + r[1] * y + r[2] * z + r[3]);
    picture.min + Vec2::new((q[0] / q[3] + 1.0) / 2.0, (1.0 - q[1] / q[3]) / 2.0) * picture.size()
}

/// The other way: where on the ground is this point of the picture? None: above the horizon.
pub fn ground(picture: Rect, p: Pos2) -> Option<(f32, f32)> {
    let d = (p - picture.min) / picture.size();
    let (u, v) = (d.x * 2.0 - 1.0, 1.0 - d.y * 2.0);
    let [a, b, _, w] = at::VIEW;
    let (a0, a1, a2) = (a[0] - u * w[0], a[1] - u * w[1], u * w[3] - a[3]);
    let (b0, b1, b2) = (b[0] - v * w[0], b[1] - v * w[1], v * w[3] - b[3]);
    let det = a0 * b1 - a1 * b0;
    let (x, y) = ((a2 * b1 - a1 * b2) / det, (a0 * b2 - a2 * b0) / det);
    (x.is_finite() && y.is_finite() && w[0] * x + w[1] * y + w[3] > 0.0).then_some((x, y))
}

fn alpha(color: Color32, a: f32) -> Color32 {
    color.gamma_multiply(a.clamp(0.0, 1.0))
}

/// Four corners, each with its colour.
fn quad(p: &Painter, points: [Pos2; 4], colors: [Color32; 4]) {
    let mut m = Mesh::default();
    points.iter().zip(colors).for_each(|(at, color)| m.colored_vertex(*at, color));
    m.add_triangle(0, 1, 2);
    m.add_triangle(0, 2, 3);
    p.add(Shape::mesh(m));
}

/// The same with smooth edges: the colour runs out over one pixel of the screen.
/// The corners go round clockwise.
fn smooth_quad(p: &Painter, points: [Pos2; 4], colors: [Color32; 4]) {
    p.add(Shape::mesh(smooth_mesh(1.0 / p.ctx().pixels_per_point(), points, colors)));
}

fn smooth_mesh(pixel: f32, points: [Pos2; 4], colors: [Color32; 4]) -> Mesh {
    let mut m = Mesh::default();
    let out = |i: usize| {
        let d = (points[(i + 1) % 4] - points[i % 4]).normalized();
        Vec2::new(d.y, -d.x)
    };
    for i in 0..4 {
        let (a, b) = (out(i + 3), out(i));
        let corner = (a + b) / (1.0 + a.dot(b)).max(0.2) * pixel / 2.0;
        m.colored_vertex(points[i] - corner, colors[i]);
        m.colored_vertex(points[i] + corner, Color32::TRANSPARENT);
    }
    m.add_triangle(0, 2, 4);
    m.add_triangle(0, 4, 6);
    for i in 0..4 {
        let (a, b) = (i * 2, (i + 1) % 4 * 2);
        m.add_triangle(a, a + 1, b);
        m.add_triangle(b, a + 1, b + 1);
    }
    m
}

/// The background comes back over the edge of a picture. `from` is covered, `to` is free.
fn fade(p: &Painter, rect: Rect, from: egui::Direction) {
    use egui::Direction::*;
    let (b, n) = (c::back(), Color32::TRANSPARENT);
    let colors = match from {
        LeftToRight => [b, n, n, b],
        RightToLeft => [n, b, b, n],
        TopDown => [b, b, n, n],
        BottomUp => [n, n, b, b],
    };
    quad(p, [rect.left_top(), rect.right_top(), rect.right_bottom(), rect.left_bottom()], colors);
}

fn round_light(p: &Painter, center: Pos2, r: f32, color: Color32) {
    const N: u32 = 18;
    let mut m = Mesh::default();
    m.colored_vertex(center, color);
    for i in 0..N {
        m.colored_vertex(center + Vec2::angled(i as f32 / N as f32 * TAU) * r, Color32::TRANSPARENT);
        m.add_triangle(0, 1 + i, 1 + (i + 1) % N);
    }
    p.add(Shape::mesh(m));
}

/// Power that comes from the grid is blue, from the roof amber.
fn grid_color() -> Color32 {
    if c::light() { Color32::from_rgb(0x3F, 0x86, 0xBD) } else { Color32::from_rgb(0x8F, 0xB8, 0xD8) }
}

/// Words that point at something in a picture: a thin line down to it.
pub struct Mark {
    pub value: String,
    pub label: String,
    pub color: Color32,
}

impl Mark {
    pub fn new(value: String, label: String) -> Mark {
        Mark { value, label, color: c::ink() }
    }

    fn paint(&self, p: &Painter, line: &[Pos2], within: Rect) {
        let (value, label) = (p.layout_no_wrap(self.value.clone(), look::medium(18.0), self.color), p.layout_no_wrap(self.label.clone(), FontId::proportional(13.0), c::dim()));
        let w = value.size().x.max(label.size().x) + 9.0;
        let top = line[0];
        // at the right edge the words stand on the other side of the line
        let x = if top.x + w > within.right() { top.x - w } else { top.x + 9.0 };
        p.add(Shape::line(line.to_vec(), Stroke::new(1.5, c::dim())));
        let end = line[line.len() - 1];
        p.circle_filled(end, 2.6, c::ink());
        let h = value.size().y;
        p.galley(Pos2::new(x, top.y - 2.0), value, self.color);
        p.galley(Pos2::new(x, top.y - 3.0 + h), label, c::dim());
    }

    /// Straight above `to`, `up` points high.
    fn over(&self, p: &Painter, to: Pos2, up: f32, within: Rect) {
        self.paint(p, &[Pos2::new(to.x, (to.y - up.max(42.0)).max(within.top() + 2.0)), to], within);
    }
}

/// Where the power of the card comes from, as far as that is known.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Source {
    Grid,
    Sun,
}

/// One block of the chain, drawn as high as it took to find.
#[derive(Clone, Debug, PartialEq)]
pub struct Found {
    pub height: u64,
    pub seconds: u64,
    pub yours: bool,
}

/// One day of the last two weeks.
pub struct Bar {
    pub name: String,
    pub hours: f32,
    pub block: bool,
    pub label: String,
}

type Loaded = (&'static str, egui::ColorImage);

pub struct Scene {
    pictures: HashMap<&'static str, Option<egui::TextureHandle>>,
    post: (Sender<Loaded>, Receiver<Loaded>),
    /// Pictures being unpacked.
    waiting: usize,
    /// Pictures of this frame; the others are let go, the card's memory is for mining.
    used: Vec<&'static str>,
    /// 0 the card rests, 1 it works.
    heat: f32,
    /// How far the ring has risen from the garden.
    rise: f32,
    t: f32,
    fan: f32,
    last: Option<f64>,
    working: bool,
    motion: bool,
    /// Something in this frame moves.
    alive: bool,
}

impl Default for Scene {
    fn default() -> Scene {
        Scene { pictures: HashMap::new(), post: channel(), waiting: 0, used: Vec::new(), heat: 0.0, rise: 0.0, t: 0.0, fan: 0.0, last: None, working: false, motion: false, alive: false }
    }
}

impl Scene {
    /// Before the page is drawn. `moving`: the user wants it.
    pub fn begin(&mut self, ctx: &egui::Context, working: bool, moving: bool) {
        self.motion = moving && ctx.global_style().animation_time > 0.0;
        self.working = working;
        self.alive = false;
        self.used.clear();
        let now = ctx.input(|i| i.time);
        // after a pause it goes on from where it was
        let d = self.last.replace(now).map_or(0.0, |l| (now - l) as f32).clamp(0.0, 0.1);
        let goal = if working { 1.0 } else { 0.0 };
        if self.motion {
            self.t = (self.t + d) % 3600.0;
            self.fan = (self.fan + d * 14.3 * self.heat) % 20.0;
            self.heat += (goal - self.heat) * (d * 2.2).min(1.0);
        }
        if !self.motion || (goal - self.heat).abs() < 0.004 {
            self.heat = goal;
        }
        if self.waiting > 0 {
            while let Some((name, image)) = self.post.1.try_recv().ok() {
                self.waiting -= 1;
                // mipmaps: most pictures are drawn smaller than they are
                let how = egui::TextureOptions { mipmap_mode: Some(egui::TextureFilter::Linear), ..egui::TextureOptions::LINEAR };
                self.pictures.insert(name, Some(ctx.load_texture(name, image, how)));
            }
        }
    }

    /// After the page is drawn: let go what was not needed, and ask for the next frame.
    pub fn end(&mut self, ctx: &egui::Context) {
        let used = std::mem::take(&mut self.used);
        self.pictures.retain(|name, tex| tex.is_none() || used.contains(name));
        self.used = used;
        let changing = self.motion && self.heat != if self.working { 1.0 } else { 0.0 } && !self.used.is_empty();
        if self.motion && (self.alive || changing) {
            ctx.request_repaint_after(FRAME);
        }
    }

    /// The picture, if it is there already. It is unpacked beside the window's own work.
    fn picture(&mut self, ctx: &egui::Context, name: &str) -> Option<egui::TextureId> {
        let name = NAMES.iter().copied().find(|n| *n == name)?;
        if !self.used.contains(&name) {
            self.used.push(name);
        }
        if let Some(t) = self.pictures.get(name) {
            return t.as_ref().map(|t| t.id());
        }
        self.pictures.insert(name, None);
self.waiting += 1;
        let (ctx, send) = (ctx.clone(), self.post.0.clone());
        std::thread::spawn(move || {
            if let Some(image) = unpack(name) {
                let _ = send.send((name, image));
                ctx.request_repaint();
            }
        });
        None
    }

    fn draw(&mut self, p: &Painter, name: &str, rect: Rect, a: f32) {
        if let Some(id) = self.picture(p.ctx(), name).filter(|_| a > 0.004) {
            p.image(id, rect, Rect::from_min_max(Pos2::ZERO, Pos2::new(1.0, 1.0)), Color32::WHITE.gamma_multiply(a.min(1.0)));
        }
    }

    /// The thing at rest and at work, one over the other.
    fn thing(&mut self, p: &Painter, name: &str, rect: Rect, a: f32) {
        let theme = if c::light() { 'l' } else { 'd' };
        let on = self.glow();
        self.draw(p, &format!("{name}_{theme}0"), rect, a * (1.0 - on * 0.98));
        self.draw(p, &format!("{name}_{theme}1"), rect, a * on);
    }

    fn glow(&self) -> f32 {
        self.heat * (0.95 + 0.05 * (self.t * 0.9).sin())
    }

    /// Light that runs along a cable of the picture. `u`: how large the picture is.
    fn flow(&mut self, p: &Painter, line: &[Pos2], color: Color32, k: f32, speed: f32, u: f32) {
        if k < 0.01 || line.len() < 2 {
            return;
        }
        self.alive = true;
        let mut far = vec![0.0];
        for w in line.windows(2) {
            far.push(far[far.len() - 1] + w[0].distance(w[1]));
        }
        let total = far[far.len() - 1];
        let place = |s: f32| {
            let i = far.partition_point(|f| *f < s).clamp(1, far.len() - 1);
            line[i - 1].lerp(line[i], ((s - far[i - 1]) / (far[i] - far[i - 1]).max(0.001)).clamp(0.0, 1.0))
        };
        p.add(Shape::line(line.to_vec(), Stroke::new(2.2 * u, alpha(color, 0.55 * k))));
        const TAIL: usize = 9;
        let gap = (total / 6.0).max(58.0);
        let len = 34.0 * u;
        let phase = (self.t * 46.0 * speed * u) % gap;
        for j in 0..=(total / gap).ceil() as usize {
            let head = j as f32 * gap + phase;
            // it comes up softly where the line begins
            let k = k * (head / (40.0 * u)).min(1.0);
            for q in (0..TAIL).rev() {
                let (b, a) = (head - len * q as f32 / TAIL as f32, head - len * (q + 1) as f32 / TAIL as f32);
                if a < 0.0 || b > total {
                    continue;
                }
                let color = if q < 3 { color.lerp_to_gamma(Color32::WHITE, 0.6 - q as f32 * 0.18) } else { color };
                p.line_segment([place(a), place(b)], Stroke::new((3.4 - q as f32 * 0.16) * u, alpha(color, k * (1.0 - q as f32 / TAIL as f32) * 0.95)));
            }
            if head < total {
                round_light(p, place(head), 11.0 * u, alpha(color, k * if c::light() { 0.37 } else { 0.6 }));
            }
        }
    }

    /// The ring's way from the garden to the window, when the page of the hours is opened.
    pub fn risen(&mut self, flat: bool, ctx: &egui::Context) -> f32 {
        let goal = if flat { 1.0 } else { 0.0 };
        if !self.motion || (goal - self.rise).abs() < 0.004 {
            self.rise = goal;
        } else {
            let d = ctx.input(|i| i.stable_dt).min(0.05);
            self.rise += (goal - self.rise) * (d * 6.0).min(1.0);
            ctx.request_repaint();
        }
        self.rise * self.rise * (3.0 - 2.0 * self.rise)
    }

    /// The house, over the ring that is already there. `source`: while the card works.
    pub fn house(&mut self, p: &Painter, rect: Rect, source: Source, a: f32) {
        self.thing(p, "house", rect, a);
        if a < 0.9 {
            return;
        }
        let (k, u) = (self.heat, rect.width() / 825.0);
        let on = |line: &[[f32; 2]]| -> Vec<Pos2> { line.iter().map(|q| rect.min + Vec2::from(*q) * rect.size()).collect() };
        match source {
            Source::Sun => {
                self.flow(p, &on(at::SOLAR), SUN, k, 1.0, u);
                self.flow(p, &on(at::INVERTER), SUN, k, 1.0, u);
            }
            Source::Grid => {
                for (i, wire) in wires(rect).iter().enumerate() {
                    self.flow(p, wire, grid_color(), if i == 1 { k } else { k * 0.5 }, 1.4, u * 0.8);
                }
                let down: Vec<_> = at::GRID.iter().copied().filter(|q| q[1] > 0.504).collect();
                self.flow(p, &on(&down), grid_color(), k, 1.0, u);
                self.flow(p, &on(at::METER), grid_color(), k, 1.0, u);
            }
        }
        // the power lines come out of the distance
        fade(p, Rect::from_min_size(rect.min, rect.size() * Vec2::new(0.13, 0.45)), egui::Direction::LeftToRight);
    }

    /// Numbers at the house: the grid, the sun, the room and the card.
    pub fn house_marks(&self, p: &Painter, rect: Rect, within: Rect, grid: Option<Mark>, sun: Option<Mark>, room: Option<Mark>, card: Option<Mark>) {
        let on = |q: [f32; 2]| rect.min + Vec2::from(q) * rect.size();
        if let Some(m) = grid {
            // clear of the line of the room
            let right = if room.is_some() { rect.left() + rect.width() * 0.43 - 4.0 } else { within.right() };
            m.over(p, on(at::AT_GRID), 46.0, Rect::from_min_max(within.min, Pos2::new(right, within.bottom())));
        }
        if let Some(m) = sun {
            m.over(p, on(at::AT_SUN), rect.height() * (at::AT_SUN[1] - 0.16), within);
        }
        if let Some(m) = room {
            let (to, x) = (on(at::AT_ROOM), rect.left() + rect.width() * 0.43);
            let y = rect.top() + rect.height() * 0.1;
            m.paint(p, &[Pos2::new(x, y), Pos2::new(x, to.y), to], within);
        }
        if let Some(m) = card {
            let (to, x) = (on(at::AT_CARD), rect.left() + rect.width() * 0.79);
            m.paint(p, &[Pos2::new(x, rect.top() + rect.height() * 0.2), Pos2::new(x, to.y), to], within);
        }
    }

    pub fn card(&mut self, p: &Painter, rect: Rect) {
        self.thing(p, "card", rect, 1.0);
        let on = self.glow();
        let sheet = if c::light() { "fan_l" } else { "fan_d" };
        if self.heat > 0.03
            && let Some(id) = self.picture(p.ctx(), sheet)
        {
            self.alive = true;
            let (i, part) = (self.fan as usize % 20, self.fan.fract());
            for (fan, tile) in at::FANS.iter().zip(at::SHEET) {
                let area = Rect::from_min_max(rect.min + Vec2::new(fan[0], fan[1]) * rect.size(), rect.min + Vec2::new(fan[2], fan[3]) * rect.size());
                for (n, a) in [(i, 1.0), ((i + 1) % 20, part)] {
                    turned(p, id, area, tile, n, alpha(Color32::WHITE, a * on));
                }
            }
        }
        let line: Vec<_> = at::CARD_POWER.iter().map(|q| rect.min + Vec2::from(*q) * rect.size()).collect();
        self.flow(p, &line, SUN, self.heat, 0.9, rect.width() / 825.0 * 1.1);
    }

    pub fn card_marks(&self, p: &Painter, rect: Rect, within: Rect, fan: Mark, temp: Mark, power: Mark) {
        let x = |q: [f32; 2]| rect.left() + q[0] * rect.width();
        // long words that would reach the next line go to the other side
        for (m, q, top, right) in [(fan, at::CARD_AT_FAN, 0.24, x(at::CARD_AT_TEMP) - 4.0), (temp, at::CARD_AT_TEMP, 0.13, x(at::CARD_AT_POWER) - 4.0), (power, at::CARD_AT_POWER, 0.08, within.right())] {
            let within = Rect::from_min_max(within.min, Pos2::new(right, within.bottom()));
            m.over(p, rect.min + Vec2::from(q) * rect.size(), rect.height() * (q[1] - top), within);
        }
    }

    /// The computer, the pool and, below, the way to the newest block at `end`.
    pub fn pool(&mut self, p: &Painter, rect: Rect, end: f32, marks: Option<[Mark; 2]>) {
        self.thing(p, "pool", rect, 1.0);
        let r = rect;
        fade(p, Rect::from_min_max(Pos2::new(r.left(), r.bottom() - r.height() * 0.1), r.max), egui::Direction::BottomUp);
        fade(p, Rect::from_min_max(Pos2::new(r.right() - r.width() * 0.06, r.top()), r.max), egui::Direction::RightToLeft);
        let on = |q: &[f32; 2]| r.min + Vec2::from(*q) * r.size();
        let u = r.width() / 825.0;
        let link: Vec<_> = at::POOL_LINK.iter().map(on).collect();
        self.flow(p, &link, c::GLOW, self.heat, 1.0, u);
        let mut out: Vec<_> = at::POOL_OUT.iter().map(on).filter(|q| q.y < r.top() + r.height() * 0.93).collect();
        if let Some(l) = out.last().copied() {
            out.push(Pos2::new(l.x, end));
        }
        self.flow(p, &out, SUN, self.heat * 0.9, 1.0, u);
        if let Some([pc, rack]) = marks {
            let within = Rect::from_min_max(r.min - Vec2::new(0.0, POOL_TOP), r.max);
            pc.over(p, on(&at::POOL_AT_PC), 48.0, within);
            rack.over(p, on(&at::POOL_AT_RACK), 44.0, within);
        }
    }

    /// The latest blocks, like on nember.org: the taller, the longer it took. Returns the one
    /// under the pointer. The dashes are at one minute.
    pub fn blocks(&mut self, p: &Painter, area: Rect, found: &[Found], coin: Option<egui::TextureId>, pointer: Option<Pos2>) -> Option<usize> {
        let n = found.len().max(1);
        let bw = (area.width() / n as f32).min(46.0);
        let (left, base) = (area.right() - bw * n as f32, area.bottom());
        let most = area.height() - 32.0;
        let top = |s: f32| base - (s / 105.0).min(1.0).max(7.0 / most) * most;
        p.extend(Shape::dashed_line(&[Pos2::new(area.left(), top(60.0)), Pos2::new(area.right(), top(60.0))], Stroke::new(1.0, alpha(c::dim(), 0.6)), 4.0, 4.0));
        let over = pointer.filter(|q| area.contains(*q) && q.x >= left).map(|q| (((q.x - left) / bw) as usize).min(n - 1)).filter(|_| !found.is_empty());
        let light = c::light();
        let rgb = |v: u32| Color32::from_rgb((v >> 16) as u8, (v >> 8) as u8, v as u8);
        let mix = |a: u32, b: u32, k: f32| rgb(a).lerp_to_gamma(rgb(b), k);
        for (i, f) in found.iter().enumerate() {
            let (x, y, newest) = (left + i as f32 * bw + 2.0, top(f.seconds as f32), i + 1 == n);
            let age = i as f32 / (n - 1).max(1) as f32;
            let (mut a, mut b) = if newest || f.yours {
                (rgb(0xF9AE2B), rgb(0xFF6426))
            } else if light {
                (mix(0xE9CFA8, 0xF2B25C, age * age), mix(0xDDBB90, 0xEE8F4A, age * age))
            } else {
                (mix(0x6B563B, 0xC07F2C, age * age), mix(0x473A2C, 0x8E4A24, age * age))
            };
            if over == Some(i) {
                (a, b) = (a.lerp_to_gamma(Color32::WHITE, 0.22), b.lerp_to_gamma(Color32::WHITE, 0.22));
            }
            let w = (bw - 4.0).max(3.0);
            let lean = (base - y) / most * (bw * 0.33).min(9.0) + 1.0;
            let points = [Pos2::new(x + lean, y), Pos2::new(x + w + lean, y), Pos2::new(x + w, base), Pos2::new(x, base)];
            if newest {
                self.alive |= self.motion;
                let k = 0.7 + 0.3 * (self.t * 1.6).sin();
                look::glow(p, Pos2::new(x + (w + lean) / 2.0, (y + base) / 2.0), Vec2::new(w * 1.5 + 14.0, (base - y) / 2.0 + 20.0), if light { 0.25 } else { 0.4 } * k);
            }
            smooth_quad(p, points, [a, a, b, b]);
            if let Some(id) = coin.filter(|_| f.yours) {
                let size = (bw * 1.05).min(24.0);
                self.coin(p, id, Pos2::new(x + lean + w / 2.0, y - size / 2.0 - 4.0), size, i);
            }
        }
        over
    }

    fn coin(&mut self, p: &Painter, id: egui::TextureId, center: Pos2, size: f32, i: usize) {
        self.alive |= self.motion;
        let center = center + Vec2::new(0.0, (self.t * 1.4 + i as f32).sin() * 1.3);
        p.circle_filled(center, size / 2.0 + 1.3, SUN);
        p.image(id, Rect::from_center_size(center, Vec2::splat(size)), Rect::from_min_max(Pos2::ZERO, Pos2::new(1.0, 1.0)), Color32::WHITE);
    }

    /// The last days: every glowing rib is an hour the card worked. Returns the day clicked.
    pub fn days(&mut self, ui: &mut egui::Ui, area: Rect, bars: &[Bar], on: usize, coin: Option<egui::TextureId>) -> Option<usize> {
        let light = c::light();
        let n = bars.len();
        let bw = area.width() / n as f32;
        let base = area.bottom() - 30.0;
        let most = bars.iter().map(|b| b.hours.round() as usize).max().unwrap_or(0);
        let slots = if most <= 12 { 12 } else if most <= 18 { 18 } else { 24 };
        let coins = bars.iter().any(|b| b.block) && coin.is_some();
        let room = base - area.top() - if coins && most + 2 > slots { 44.0 } else { 14.0 };
        let step = room / slots as f32;
        let h = (step - 3.0).max(3.0);
        let share = bars.iter().map(|b| b.hours).sum::<f32>() / (n * slots) as f32;
        look::glow(ui.painter(), Pos2::new(area.center().x, base), Vec2::new(area.width() * 0.55, area.height() * 0.95), if light { 0.22 } else { 0.05 + 0.25 * share.min(0.6) });
        let mut clicked = None;
        for (i, b) in bars.iter().enumerate() {
            let column = Rect::from_min_size(Pos2::new(area.left() + i as f32 * bw, area.top()), Vec2::new(bw, area.height()));
            let r = ui.interact(column, ui.scope_id().with(("day", i)), egui::Sense::click()).on_hover_cursor(egui::CursorIcon::PointingHand);
            r.widget_info(|| egui::WidgetInfo::selected(egui::Role::Button, true, i == on, &b.label));
            if r.clicked() {
                clicked = Some(i);
            }
            let p = ui.painter();
            if i == on || r.hovered() || r.has_focus() {
                let fill = if light { Color32::from_white_alpha(if i == on { 170 } else { 90 }) } else { Color32::from_white_alpha(if i == on { 14 } else { 7 }) };
                p.rect(column.shrink2(Vec2::new(1.0, 0.0)), 10.0, fill, if r.has_focus() { Stroke::new(2.0, SUN) } else { Stroke::NONE }, egui::StrokeKind::Inside);
            }
            let (x, w, d) = (column.left() + bw * 0.16, bw * 0.6, (bw * 0.13).min(9.0));
            let hours = if b.hours > 0.0 { (b.hours.round() as usize).max(1) } else { 0 };
            for q in 0..slots {
                let y = base - (q + 1) as f32 * step + 3.0;
                let front = Rect::from_min_size(Pos2::new(x, y), Vec2::new(w, h));
                if q >= hours {
                    p.rect_filled(front, 2.0, if light { Color32::from_rgba_unmultiplied(120, 100, 70, 23) } else { Color32::from_white_alpha(9) });
                    continue;
                }
                let mut color = warm(1.0 - q as f32 / (slots - 1) as f32);
                if i + 1 == n && self.heat > 0.0 {
                    self.alive = true;
                    color = color.lerp_to_gamma(Color32::WHITE, 0.09 * self.heat * (0.5 + 0.5 * (self.t * 2.0 - q as f32 * 0.5).sin()));
                }
                let up = Vec2::new(d, -d * 0.55);
                p.add(Shape::convex_polygon(vec![front.right_top(), front.right_top() + up, front.right_bottom() + up, front.right_bottom()], color.lerp_to_gamma(Color32::from_rgb(0x5A, 0x1A, 0x08), 0.42), Stroke::NONE));
                if q + 1 == hours {
                    p.add(Shape::convex_polygon(vec![front.left_top(), front.left_top() + up, front.right_top() + up, front.right_top()], color.lerp_to_gamma(Color32::WHITE, 0.38), Stroke::NONE));
                }
                let pale = color.lerp_to_gamma(Color32::WHITE, 0.22);
                quad(p, [front.left_top(), front.right_top(), front.right_bottom(), front.left_bottom()], [pale, color, color, pale]);
            }
            if let Some(id) = coin.filter(|_| b.block) {
                let size = (bw * 0.6).min(32.0);
                self.coin(p, id, Pos2::new(x + (w + d) / 2.0, (base - hours as f32 * step - size / 2.0 - 8.0).max(area.top() + size / 2.0)), size, i);
            }
            let (font, color) = if i == on { (look::medium(13.0), c::ink()) } else { (FontId::proportional(13.0), c::dim()) };
            p.text(Pos2::new(column.center().x, base + 16.0), Align2::CENTER_CENTER, &b.name, font, color);
        }
        clicked
    }

    /// A small picture beside a number: "clock", "stove" or "coin".
    pub fn small(&mut self, p: &Painter, name: &str, rect: Rect) {
        self.draw(p, &format!("{name}_{}", if c::light() { 'l' } else { 'd' }), rect, 1.0);
    }
}

/// The wires from the pylon to the edge of the picture, hanging a little.
fn wires(rect: Rect) -> Vec<Vec<Pos2>> {
    let mut all = Vec::new();
    for (z, l) in [(3.5, 1.25), (4.2, 1.02), (4.9, 0.8)] {
        for s in [-1.0, 1.0] {
            let (x, y, z) = (-4.35 + 0.94 * s * l, 0.55 - 0.34 * s * l, z - 0.4);
            let wire = (0..=40).rev().map(|i| i as f32 / 40.0).map(|u| project(rect, x - 17.0 * u, y + 2.5 * u, z + 0.9 * u - 5.2 * u * (1.0 - u)));
            all.push(wire.filter(|p| p.x > rect.left() && p.x < rect.left() + rect.width() * 0.331).collect());
        }
    }
    all
}

/// One moment of a turning fan: only the round part of its picture, so the edge stays still.
fn turned(p: &Painter, id: egui::TextureId, area: Rect, tile: [f32; 4], n: usize, color: Color32) {
    const N: u32 = 40;
    let uv = |q: Vec2| Pos2::new((tile[0] + ((n % 10) as f32 + q.x) * tile[2]) / at::SHEET_SIZE[0], (tile[1] + ((n / 10) as f32 + q.y) * tile[3]) / at::SHEET_SIZE[1]);
    let mut m = Mesh::with_texture(id);
    let mut add = |q: Vec2, color| m.vertices.push(Vertex { pos: area.min + q * area.size(), uv: uv(q), color });
    let middle = Vec2::new(0.575, 0.523);
    let turn = egui::emath::Rot2::from_angle(0.06);
    let edge = |i: u32, r: f32| {
        let (s, c) = (i as f32 / N as f32 * TAU).sin_cos();
        // turned in points, not in parts of the picture
        let d = turn * (Vec2::new(c * 0.41, s * 0.46) * r * area.size());
        middle + d / area.size()
    };
    add(middle, color);
    (0..N).for_each(|i| add(edge(i, 0.97), color));
    (0..N).for_each(|i| add(edge(i, 1.0), Color32::TRANSPARENT));
    for i in 0..N {
        let next = (i + 1) % N;
        m.add_triangle(0, 1 + i, 1 + next);
        m.add_triangle(1 + i, 1 + N + i, 1 + next);
        m.add_triangle(1 + next, 1 + N + i, 1 + N + next);
    }
    p.add(Shape::mesh(m));
}

fn unpack(name: &str) -> Option<egui::ColorImage> {
    let i = image::load_from_memory(file(name)?).ok()?.to_rgba8();
    Some(egui::ColorImage::from_rgba_unmultiplied([i.width() as usize, i.height() as usize], i.as_raw()))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_bar_has_smooth_edges_all_round() {
        // leaning, as the latest blocks are
        let points = [Pos2::new(8.0, 0.0), Pos2::new(24.0, 0.0), Pos2::new(16.0, 60.0), Pos2::new(0.0, 60.0)];
        let m = smooth_mesh(1.0, points, [Color32::WHITE; 4]);
        assert!(m.is_valid());
        for (i, v) in m.vertices.iter().enumerate() {
            assert_eq!(v.color, if i % 2 == 0 { Color32::WHITE } else { Color32::TRANSPARENT });
            let inside = v.pos.y > 0.0 && v.pos.y < 60.0;
            assert_eq!(inside, i % 2 == 0, "{:?}", v.pos);
            // half a pixel to each side of the edge, a little more at a corner
            assert!((v.pos.y - points[i / 2].y).abs() - 0.5 < 0.001 && (v.pos - points[i / 2]).length() < 1.0);
        }
    }

    #[test]
    fn every_picture_opens_and_has_its_shape() {
        for name in NAMES {
            let [w, h] = unpack(name).unwrap_or_else(|| panic!("{name}")).resolution();
            let want = match name.split('_').next().unwrap() {
                "house" => HOUSE,
                "card" => CARD,
                "pool" => POOL,
                "fan" => at::SHEET_SIZE[1] / at::SHEET_SIZE[0],
                _ => 1.0,
            };
            assert!((h as f32 / w as f32 - want).abs() < 0.002, "{name}: {w}x{h}");
        }
    }

    #[test]
    fn the_ground_is_found_under_the_pointer() {
        let r = Rect::from_min_size(Pos2::new(40.0, 70.0), Vec2::new(900.0, 576.0));
        for (x, y) in [(0.0, 0.0), (6.3, 0.0), (-6.3, 1.0), (0.5, 6.3), (3.0, -6.0)] {
            let (a, b) = ground(r, project(r, x, y, 0.0)).unwrap();
            assert!((a - x).abs() < 0.01 && (b - y).abs() < 0.01, "{x} {y}: {a} {b}");
        }
    }

    #[test]
    fn everything_marked_is_in_its_picture() {
        let lines = [at::SOLAR, at::INVERTER, at::GRID, at::METER, at::CARD_POWER, at::POOL_LINK, at::POOL_OUT];
        assert!(lines.iter().all(|l| l.len() > 2 && l.iter().flatten().all(|v| (0.0..=1.05).contains(v))));
        assert_eq!(wires(Rect::from_min_size(Pos2::ZERO, Vec2::new(800.0, 512.0))).iter().filter(|w| w.len() > 5).count(), 6);
    }
}
