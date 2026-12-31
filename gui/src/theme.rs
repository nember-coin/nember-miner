// Copyright (c) 2026 Nember developers
// Distributed under the MIT software license, see the accompanying
// file LICENSE or http://www.opensource.org/licenses/mit-license.php.

//! The colours, dark and light. Everything drawn asks here, so one switch changes it all.

use eframe::egui::Color32;
use std::sync::atomic::{AtomicBool, Ordering};

static LIGHT: AtomicBool = AtomicBool::new(false);

pub fn set_light(on: bool) {
    LIGHT.store(on, Ordering::Relaxed);
}

pub fn light() -> bool {
    LIGHT.load(Ordering::Relaxed)
}

const fn rgb(v: u32) -> Color32 {
    Color32::from_rgb((v >> 16) as u8, (v >> 8) as u8, v as u8)
}

macro_rules! colors {
    ($($(#[$doc:meta])* $name:ident $dark:literal $light:literal;)*) => {
        $($(#[$doc])* pub fn $name() -> Color32 { if light() { rgb($light) } else { rgb($dark) } })*
        #[cfg(test)]
        const ALL: &[(&str, u32, u32)] = &[$((stringify!($name), $dark, $light)),*];
    };
}

/// The brand's glowing orange, for things that are filled. Words on the page use `alarm`.
pub const GLOW: Color32 = rgb(0xFF6A2B);
/// The same under the pointer, and pressed.
pub const GLOW_UP: Color32 = rgb(0xFF8A4D);
pub const GLOW_DOWN: Color32 = rgb(0xEE5F22);
/// Words and marks on `GLOW`.
pub const ON_GLOW: Color32 = rgb(0x14161A);

colors! {
    /// The window behind everything.
    back 0x101215 0xF2EFEA;
    /// The menu at the bottom of a narrow window.
    side 0x14161A 0xEAE6DF;
    /// Fields, buttons and notices.
    panel 0x181B20 0xFCFBF9;
    /// Under the pointer.
    hover 0x20242A 0xE6E1D9;
    line 0x2A2E35 0xD8D2C8;
    /// Around things that can be clicked.
    edge 0x6F7580 0x857E74;
    ink 0xF2EFEA 0x14161A;
    dim 0xA9A49C 0x5C5850;
    /// Behind the choice that is on.
    chosen 0x3A241A 0xFFDFCF;
    /// The icon of the choice that is on.
    ember 0xFF9465 0xA83A0C;
    /// Words that say something is wrong.
    alarm 0xFF7A40 0xA83A0C;
    amber 0xF5A524 0x7A4E00;
    link 0x8FB8D8 0x27597F;
    good 0x7FDCA4 0x1B6B40;
    /// The card does not work: it rests, or it was stopped.
    halt 0xF08A7E 0xA32A1D;
    /// Only for a card that is too hot, brighter than the red of rest.
    hot 0xFF5A5A 0xB81414;
    /// Behind a warning.
    warn 0x2A1A12 0xFBE6DA;
    /// Ribs of the ring: hours of rest, and hours still planned.
    rest 0x343942 0xCFC8BD;
    plan 0x8A4A2C 0xF3AE8C;
}

#[cfg(test)]
mod tests {
    use super::*;

    fn contrast(a: u32, b: u32) -> f64 {
        let l = |v: u32| {
            let c = |s: u32| {
                let x = (v >> s & 255) as f64 / 255.0;
                if x <= 0.04045 { x / 12.92 } else { ((x + 0.055) / 1.055).powf(2.4) }
            };
            0.2126 * c(16) + 0.7152 * c(8) + 0.0722 * c(0)
        };
        let (a, b) = (l(a).max(l(b)), l(a).min(l(b)));
        (a + 0.05) / (b + 0.05)
    }

    #[test]
    fn words_can_be_read_in_both() {
        let of = |n: &str| ALL.iter().find(|c| c.0 == n).unwrap();
        for ground in ["back", "side", "panel", "chosen", "warn"].map(of) {
            for words in ["ink", "dim", "alarm", "amber", "link", "good", "halt", "hot"].map(of) {
                for (w, g, name) in [(words.1, ground.1, "dark"), (words.2, ground.2, "light")] {
                    let c = contrast(w, g);
                    assert!(c >= 4.5, "{} on {} ({name}): {c:.2}", words.0, ground.0);
                }
            }
        }
        for glow in [0xFF6A2B, 0xFF8A4D, 0xEE5F22] {
            assert!(contrast(0x14161A, glow) >= 4.5);
        }
    }
}
