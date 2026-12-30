// Copyright (c) 2026 Nember developers
// Distributed under the MIT software license, see the accompanying
// file LICENSE or http://www.opensource.org/licenses/mit-license.php.

//! The day as a ring of 96 ribs, one for each quarter of an hour, midnight at the top.
//! It shows what the card did and will do, and it is where hours are chosen: click or drag
//! over them, or use the arrow keys and the space bar.

use crate::history::QUARTERS;
use crate::theme as c;
use eframe::egui::{self, Color32, FontId, Painter, Pos2, Rect, Response, Sense, Shape, Stroke, Ui, Vec2};
use std::f32::consts::{PI, TAU};

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Fin {
    Worked,
    Planned,
    /// Behind us, the card rested.
    Rested,
    /// Still ahead, nothing planned.
    Ahead,
}

pub type Fins = [Fin; QUARTERS];

/// The ring is drawn in a square of this many units, the hours' names included.
const UNITS: f32 = 444.0;
/// Where the ribs begin; the words are inside.
pub const INSIDE: f32 = 2.0 * 138.0 / UNITS;
/// The pointer counts from here to here.
const TOUCH: std::ops::Range<f32> = 112.0..214.0;

/// The hand on the ring: a drag in progress (marking or clearing, and the last hour), and the
/// hour chosen with the keys.
#[derive(Default)]
pub struct Hand {
    pub drag: Option<(bool, usize)>,
    key: Option<usize>,
}

/// What happened on the ring in this frame.
#[derive(Default, PartialEq, Debug)]
pub struct Touch {
    /// The quarter under the pointer, or the first one of the hour chosen with the keys.
    pub over: Option<usize>,
    /// One bit an hour: these become `mark`.
    pub hours: u32,
    pub mark: bool,
    /// A change is complete: the button was released.
    pub done: bool,
}

fn angle(part: f32) -> f32 {
    part * TAU - PI / 2.0
}

/// The hour in the direction of `d`, midnight up.
fn hour_of(d: Vec2) -> f32 {
    ((d.y.atan2(d.x) / TAU + 1.25) % 1.0 * 24.0).min(23.999)
}

/// Where the ring is: flat in the window, on the ground of the garden in the picture of the
/// house, or on its way from there to the window.
#[derive(Clone, Copy)]
pub struct Face {
    pub flat: Rect,
    /// The picture, and how far the ring has risen from it: 0 lies on the ground, 1 is flat.
    pub garden: Option<(Rect, f32)>,
}

impl Face {
    pub fn flat(rect: Rect) -> Face {
        Face { flat: rect, garden: None }
    }

    pub fn lying(picture: Rect) -> Face {
        Face { flat: picture, garden: Some((picture, 0.0)) }
    }

    fn k(&self) -> f32 {
        self.flat.width() / UNITS
    }

    /// The ribs begin at 5.85 m from the middle of the garden and are at most 0.9 m long.
    fn metres(r: f32) -> f32 {
        5.85 + (r - 150.0) * 0.9 / 35.0
    }

    /// `turn`: the angle on the ring, `r`: units from its middle, `up`: metres above the ground.
    fn at(&self, turn: f32, r: f32, up: f32) -> Pos2 {
        let dir = Vec2::angled(turn);
        let flat = self.flat.center() + dir * r * self.k();
        match self.garden {
            Some((picture, rise)) if rise < 1.0 => {
                let m = Face::metres(r);
                crate::scene::project(picture, dir.x * m, -dir.y * m, up * (1.0 - rise)).lerp(flat, rise)
            }
            _ => flat,
        }
    }

    /// From a place in the window to the direction and the distance on the ring.
    fn back(&self, p: Pos2) -> Option<(Vec2, f32)> {
        if let Some((picture, rise)) = self.garden.filter(|g| g.1 < 1.0) {
            let (x, y) = crate::scene::ground(picture, p).filter(|_| rise == 0.0)?;
            let d = Vec2::new(x, -y);
            return Some((d, 150.0 + (d.length() - 5.85) * 35.0 / 0.9));
        }
        let d = p - self.flat.center();
        Some((d, d.length() / self.k()))
    }

    /// Where the pointer can be on it: the picture of the garden is lower than the flat ring.
    fn area(&self) -> Rect {
        self.garden.filter(|g| g.1 < 1.0).map_or(self.flat, |g| g.0)
    }

    /// The pointer counts here. On the ground the house stands in the middle.
    fn touches(&self, r: f32) -> bool {
        if self.garden.is_some_and(|g| g.1 < 1.0) { (140.0..TOUCH.end).contains(&r) } else { TOUCH.contains(&r) }
    }

    /// Only to be seen, no hour can be chosen.
    pub fn show(&self, p: &Painter, fins: &Fins) {
        self.paint(p, fins, None, false);
    }

    fn paint(&self, p: &Painter, fins: &Fins, now: Option<usize>, solid: bool) {
        let rise = self.garden.map_or(1.0, |g| g.1);
        if rise >= 1.0 {
            return paint(p, self.flat, fins, now, solid);
        }
        for low in [true, false] {
            for (i, f) in fins.iter().enumerate() {
                let turn = angle((i as f32 + 0.5) / QUARTERS as f32);
                let (from, to, _, color) = look(f, now == Some(i), solid, turn);
                let (from, half) = (from.max(150.0), 0.0135);
                let up = if low { -0.06 } else { 0.05 };
                let color = if low { color.lerp_to_gamma(Color32::BLACK, if c::light() { 0.28 } else { 0.45 }) } else { color };
                let points = [(from, -half), (from, half), (to, half), (to, -half)].map(|(r, a)| self.at(turn + a, r, up));
                p.add(Shape::convex_polygon(points.to_vec(), color, Stroke::NONE));
            }
        }
        for (i, h) in ["00", "06", "12", "18"].iter().enumerate() {
            // midnight is behind the house
            if i > 0 {
                p.text(self.at(angle(i as f32 / 4.0), 207.0, 0.0), egui::Align2::CENTER_CENTER, h, FontId::proportional(13.0), c::dim());
            }
        }
    }
}

/// A rib with round ends.
fn rib(p: &Painter, center: Pos2, a: f32, from: f32, to: f32, width: f32, color: Color32) {
    let dir = Vec2::angled(a);
    let half = width / 2.0;
    let mut points = Vec::with_capacity(14);
    for (at, turn) in [(to - half, a - PI / 2.0), (from + half, a + PI / 2.0)] {
        for i in 0..=6 {
            points.push(center + dir * at + Vec2::angled(turn + PI * i as f32 / 6.0) * half);
        }
    }
    p.add(Shape::convex_polygon(points, color, Stroke::NONE));
}

/// `share`: 0 at the top of the ring, 1 at the bottom.
pub fn warm(share: f32) -> Color32 {
    Color32::from_rgb(0xF5, 0xA5, 0x24).lerp_to_gamma(c::GLOW, share.clamp(0.0, 1.0))
}

/// `now`: the quarter it is now. `solid`: planned hours are what this ring is about, so they
/// are as bright as hours worked.
pub fn paint(p: &Painter, rect: Rect, fins: &Fins, now: Option<usize>, solid: bool) {
    let k = rect.width() / UNITS;
    let center = rect.center();
    ribs(p, center, k, fins, now, solid);
    let font = FontId::proportional((12.0 * k).clamp(12.0, 17.0));
    for (i, h) in ["00", "06", "12", "18"].iter().enumerate() {
        p.text(center + Vec2::angled(angle(i as f32 / 4.0)) * 207.0 * k, egui::Align2::CENTER_CENTER, h, font.clone(), c::dim());
    }
}

/// The same ring without the hours' names, for the round widget: its outer end is at `radius`.
/// Returns the radius that is free inside.
pub fn bare(p: &Painter, center: Pos2, radius: f32, fins: &Fins, now: usize) -> f32 {
    let k = radius / 192.0;
    ribs(p, center, k, fins, Some(now), false);
    144.0 * k
}

/// How a rib looks: from where to where, how wide and in which colour.
fn look(f: &Fin, now: bool, solid: bool, a: f32) -> (f32, f32, f32, Color32) {
    match f {
        _ if now => (144.0, 192.0, 4.0, c::ink()),
        Fin::Worked => (150.0, 185.0, 6.4, warm(0.5 + a.sin() / 2.0)),
        Fin::Planned if solid => (150.0, 185.0, 6.4, warm(0.5 + a.sin() / 2.0)),
        Fin::Planned => (150.0, 177.0, 6.4, c::plan()),
        Fin::Rested => (150.0, 167.0, 6.4, c::rest()),
        Fin::Ahead => (150.0, 167.0, 6.4, c::back().lerp_to_gamma(c::rest(), 0.55)),
    }
}

fn ribs(p: &Painter, center: Pos2, k: f32, fins: &Fins, now: Option<usize>, solid: bool) {
    for (i, f) in fins.iter().enumerate() {
        let a = angle((i as f32 + 0.5) / QUARTERS as f32);
        let (from, to, width, color) = look(f, now == Some(i), solid, a);
        rib(p, center, a, from * k, to * k, width * k, color);
    }
}

/// The ring one can point at. `on`: is this hour chosen; `may`: can it be changed here.
#[allow(clippy::too_many_arguments)]
pub fn clock(ui: &mut Ui, face: Face, hand: &mut Hand, fins: &Fins, now: Option<usize>, solid: bool, on: &dyn Fn(usize) -> bool, may: &dyn Fn(usize) -> bool, label: &dyn Fn(Option<usize>) -> String) -> (Response, Touch) {
    let r = ui.interact(face.area(), ui.scope_id().with("ring"), Sense::click_and_drag());
    let mut t = Touch::default();
    let hour = |p: Pos2| face.back(p).map(|(d, r)| (hour_of(d), face.touches(r)));

    if r.is_pointer_button_down_on() {
        if let Some((h, touches)) = r.interact_pointer_pos().and_then(hour) {
            let h = h as usize;
            // a drag begins on a rib that can be changed, and then only the angle counts
            let begun = hand.drag.or_else(|| (touches && may(h)).then(|| (!on(h), h)));
            if let Some((mark, last)) = begun {
                // A quick drag jumps over hours between two frames: take the shorter way there.
                let ahead = (h + 24 - last) % 24;
                let (from, steps) = if ahead <= 12 { (last, ahead) } else { (h, 24 - ahead) };
                t.hours = (0..=steps).map(|i| (from + i) % 24).filter(|h| may(*h)).fold(0, |bits, h| bits | 1 << h);
                t.mark = mark;
                hand.drag = Some((mark, h));
                hand.key = None;
            }
        }
    } else if hand.drag.take().is_some() {
        t.done = true;
    } else if r.clicked_by(egui::PointerButton::Primary) {
        // a tap so short that it began and ended between two frames
        if let Some((h, true)) = r.interact_pointer_pos().and_then(hour) {
            let h = h as usize;
            if may(h) {
                (t.hours, t.mark, t.done) = (1 << h, !on(h), true);
            }
        }
    }

    if r.has_focus() {
        let keep = egui::EventFilter { horizontal_arrows: true, vertical_arrows: true, ..Default::default() };
        ui.memory_mut(|m| m.set_focus_lock_filter(r.id, keep));
        let key = |k| ui.input(|i| i.key_pressed(k));
        use egui::Key::{ArrowDown, ArrowLeft, ArrowRight, ArrowUp, Enter, Space};
        let step = (key(ArrowRight) || key(ArrowDown)) as usize + 23 * (key(ArrowLeft) || key(ArrowUp)) as usize;
        let at = hand.key.unwrap_or(now.unwrap_or(0) / 4);
        let at = (at + step) % 24;
        hand.key = Some(at);
        if (key(Space) || key(Enter)) && may(at) {
            (t.hours, t.mark, t.done) = (1 << at, !on(at), true);
        }
        t.over = Some(at * 4);
    } else {
        hand.key = None;
    }
    if let Some((h, true)) = r.hover_pos().and_then(hour) {
        let q = (h * 4.0) as usize;
        t.over = Some(q);
        if may(q / 4) {
            ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
        }
    }

    face.paint(ui.painter(), fins, now, solid);
    // the hour that a click would change, or that the keys are on
    let shown = hand.key.or(t.over.map(|q| q / 4).filter(|h| may(*h)));
    if let Some(h) = shown {
        let arc: Vec<Pos2> = (0..=8).map(|i| face.at(angle((h as f32 + 0.06 + 0.88 * i as f32 / 8.0) / 24.0), 195.0, 0.05)).collect();
        ui.painter().add(Shape::line(arc, Stroke::new((2.5 * face.k()).clamp(2.0, 3.0), c::ink())));
    }
    let key = hand.key;
    r.widget_info(|| egui::WidgetInfo::selected(egui::Role::CheckBox, true, key.is_some_and(on), label(key)));
    (r, t)
}

/// The same day very small, as 24 ribs.
pub fn mini(p: &Painter, rect: Rect, fins: &Fins, now: Option<usize>, solid: bool) {
    let (k, center) = (rect.width() / 400.0, rect.center());
    for h in 0..24 {
        let quarters = &fins[h * 4..h * 4 + 4];
        let (to, color) = if quarters.iter().filter(|f| **f == Fin::Worked).count() >= if now.map(|q| q / 4) == Some(h) { 1 } else { 2 } {
            (192.0, c::GLOW)
        } else if quarters.contains(&Fin::Planned) {
            (192.0, if solid { c::GLOW } else { c::plan() })
        } else {
            (164.0, c::rest())
        };
        let dir = Vec2::angled(angle((h as f32 + 0.5) / 24.0));
        p.line_segment([center + dir * 112.0 * k, center + dir * to * k], Stroke::new((26.0 * k).max(1.6), color));
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::schedule::Week;
    use egui::{Event, Key, Modifiers, PointerButton, RawInput};

    /// One ring in a window of its own, driven like by a mouse and by keys.
    struct Ring {
        ctx: egui::Context,
        week: Week,
        hand: Hand,
        done: u32,
        /// The first hour that can be changed.
        from: usize,
        over: Option<usize>,
        focus: bool,
        face: Face,
    }

    const RECT: Rect = Rect { min: Pos2::new(8.0, 8.0), max: Pos2::new(452.0, 452.0) };

    impl Ring {
        fn new(from: usize) -> Ring {
            let mut r = Ring { ctx: egui::Context::default(), week: Week::default(), hand: Hand::default(), done: 0, from, over: None, focus: false, face: Face::flat(RECT) };
            r.frame(vec![]);
            r.frame(vec![]);
            r
        }

        fn frame(&mut self, events: Vec<Event>) {
            let input = RawInput { screen_rect: Some(Rect::from_min_size(Pos2::ZERO, Vec2::splat(460.0))), events, ..Default::default() };
            let Ring { ctx, week, hand, done, from, over, focus, face } = self;
            let _ = ctx.run_ui(input, |ui| {
                let w = *week;
                let (r, t) = clock(ui, *face, hand, &[Fin::Ahead; QUARTERS], None, true, &|h| w.on(2, h), &|h| h >= *from, &|_| String::new());
                if *focus {
                    r.request_focus();
                }
                for h in (0..24).filter(|h| t.hours >> h & 1 == 1) {
                    week.set(2, h, t.mark);
                }
                *done += t.done as u32;
                *over = t.over;
            });
        }

        fn at(&self, hour: usize, radius: f32) -> Pos2 {
            self.face.at(angle((hour as f32 + 0.5) / 24.0), radius, 0.0)
        }

        fn drag(&mut self, hours: &[usize], radius: f32) {
            let button = |pos, pressed| Event::PointerButton { pos, button: PointerButton::Primary, pressed, modifiers: Modifiers::NONE };
            let first = self.at(hours[0], radius);
            self.frame(vec![Event::PointerMoved(first)]);
            self.frame(vec![button(first, true)]);
            for h in &hours[1..] {
                self.frame(vec![Event::PointerMoved(self.at(*h, radius))]);
            }
            self.frame(vec![button(self.at(hours[hours.len() - 1], radius), false)]);
            self.frame(vec![]);
        }

        fn text(&self) -> String {
            self.week.day_text(2).unwrap_or_default()
        }
    }

    #[test]
    fn hours_are_marked_by_clicking_and_dragging() {
        let mut r = Ring::new(0);
        // jumps between frames: nothing in between is missed
        r.drag(&[2, 9, 15], 165.0);
        assert_eq!((r.text().as_str(), r.done), ("2–16", 1));
        // starting on a marked hour clears
        r.drag(&[10, 12], 165.0);
        assert_eq!(r.text(), "2–10, 13–16");
        // over midnight, and only this day
        r.drag(&[22, 1], 165.0);
        assert_eq!((r.text().as_str(), r.week.hours()), ("0–10, 13–16, 22–24", 15));
        // a single click
        r.drag(&[18], 165.0);
        assert!(r.week.on(2, 18));
        // a tap that begins and ends between two frames
        let tap = |pos, pressed| Event::PointerButton { pos, button: PointerButton::Primary, pressed, modifiers: Modifiers::NONE };
        let pos = r.at(20, 165.0);
        r.frame(vec![Event::PointerMoved(pos)]);
        r.frame(vec![tap(pos, true), tap(pos, false)]);
        r.frame(vec![]);
        assert!(r.week.on(2, 20));
        // the words in the middle are not a rib
        let (before, done) = (r.week, r.done);
        r.drag(&[5], 60.0);
        assert_eq!((r.week, r.done, r.over), (before, done, None));
    }

    #[test]
    fn hours_are_marked_on_the_ground_of_the_garden() {
        let mut r = Ring::new(0);
        r.face = Face::lying(Rect::from_min_size(Pos2::new(8.0, 8.0), Vec2::new(440.0, 281.6)));
        r.drag(&[4, 9, 15], 165.0);
        assert_eq!((r.text().as_str(), r.done), ("4–16", 1));
        r.drag(&[20], 165.0);
        assert!(r.week.on(2, 20));
        // the house is not a rib
        let before = r.week;
        r.drag(&[12], 90.0);
        assert_eq!(r.week, before);
    }

    #[test]
    fn the_risen_ring_is_touched_above_and_below_the_garden() {
        let mut r = Ring::new(0);
        let low = Rect::from_center_size(RECT.center(), Vec2::new(RECT.width(), RECT.width() * crate::scene::HOUSE));
        r.face = Face { flat: RECT, garden: Some((low, 1.0)) };
        r.drag(&[0], 165.0);
        r.drag(&[12], 165.0);
        assert!(r.week.on(2, 0) && r.week.on(2, 12));
    }

    #[test]
    fn the_past_stays_as_it_was() {
        let mut r = Ring::new(12);
        r.drag(&[5, 8], 165.0);
        assert_eq!((r.text().as_str(), r.done), ("", 0));
        r.drag(&[14, 10], 165.0);
        assert_eq!(r.text(), "12–15");
        r.drag(&[7], 165.0);
        assert_eq!(r.over.map(|q| q / 4), Some(7));
    }

    #[test]
    fn hours_are_marked_with_the_keys() {
        let mut r = Ring::new(0);
        r.focus = true;
        let mut press = |key| r.frame(vec![Event::Key { key, physical_key: None, pressed: true, repeat: false, modifiers: Modifiers::NONE }]);
        press(Key::F1);
        press(Key::ArrowLeft);
        press(Key::Space);
        press(Key::ArrowRight);
        press(Key::ArrowDown);
        press(Key::Space);
        assert_eq!((r.text().as_str(), r.done), ("1–2, 23–24", 2));
    }
}
