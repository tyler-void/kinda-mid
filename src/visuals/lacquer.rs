// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 Tyler
//! Lacquer (docs/design/desk-deltas.md, delta 10, son mai): the treble sets how glossy the
//! lava's wax is. Little treble leaves 0.1's matte wax; a section full of it turns the wax to
//! lacquer, with a tight highlight from one fixed key light and a faint clear-coat sheen at
//! grazing angles. The highlight is pinned to the light, so it moves only as the wax moves.
//!
//! The shading is in halo.wgsl's `lava()`. This module holds the gloss: the treble envelope's
//! section peak, eased over about a second, so the wax changes with sections, never with a hat.

/// The treble envelope's peak is held and let go over this long, so the gaps between hats do
/// not pull the gloss down.
pub(crate) const HOLD_S: f32 = 0.6;
/// The gloss eases toward the held peak over about this long, both ways: per section.
pub(crate) const EASE_S: f32 = 1.0;
/// The held treble at which the wax starts to shine, and at which it is full lacquer.
pub(crate) const MATTE: f32 = 0.2;
pub(crate) const LACQUER: f32 = 0.7;

/// How glossy the wax is: 0 is 0.1's matte wax, 1 full lacquer.
#[derive(Debug, Clone, Copy, Default, PartialEq)]
pub(crate) struct Gloss {
    peak: f32,
    gloss: f32,
}

impl Gloss {
    /// One frame, `dt` seconds after the last, with the treble envelope at `treble` (0..1).
    /// Returns the gloss (0..1).
    pub(crate) fn step(&mut self, dt: f32, treble: f32) -> f32 {
        let dt = dt.max(0.0);
        self.peak = treble.clamp(0.0, 1.0).max(self.peak * (-dt / HOLD_S).exp());
        let t = ((self.peak - MATTE) / (LACQUER - MATTE)).clamp(0.0, 1.0);
        let target = t * t * (3.0 - 2.0 * t);
        self.gloss += (target - self.gloss) * (1.0 - (-dt / EASE_S).exp());
        self.gloss
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const DT: f32 = 1.0 / 60.0;

    fn run(gloss: &mut Gloss, seconds: f32, treble: impl Fn(usize) -> f32) -> Vec<f32> {
        (0..(seconds / DT).round() as usize)
            .map(|i| gloss.step(DT, treble(i)))
            .collect()
    }

    #[test]
    fn little_treble_leaves_the_wax_matte_and_a_full_section_turns_it_to_lacquer() {
        let mut gloss = Gloss::default();
        let quiet = run(&mut gloss, 10.0, |_| 0.15);
        assert_eq!(*quiet.last().unwrap(), 0.0, "0.1's matte wax");
        let full = run(&mut gloss, 6.0, |_| 0.85);
        assert!(*full.last().unwrap() > 0.99);
    }

    #[test]
    fn the_gloss_changes_per_section_never_per_hat() {
        let mut gloss = Gloss::default();
        // A section starts: after a second the wax is about two-thirds of the way to lacquer.
        let rise = run(&mut gloss, 1.0, |_| 0.85);
        let one_second = *rise.last().unwrap();
        assert!((0.55..0.72).contains(&one_second), "{one_second}");
        run(&mut gloss, 5.0, |_| 0.85);
        // Hats on eighth notes (the envelope pulsing 0.4..0.9 at 4.7 Hz): the gloss holds.
        let hats = run(&mut gloss, 4.0, |i| {
            if (i as f32 * DT * 4.7).fract() < 0.3 {
                0.9
            } else {
                0.4
            }
        });
        let swing = hats.iter().copied().fold(f32::MIN, f32::max)
            - hats.iter().copied().fold(f32::MAX, f32::min);
        assert!(swing < 0.05, "the gloss followed the hats: {swing}");
        // The section ends: it fades back over seconds, not at once.
        let fall = run(&mut gloss, 0.5, |_| 0.0);
        assert!(*fall.last().unwrap() > 0.5, "{}", fall.last().unwrap());
        assert!(*run(&mut gloss, 8.0, |_| 0.0).last().unwrap() < 0.01);
    }

    #[test]
    fn the_highlight_comes_from_the_top_left_and_stays_under_white() {
        let shader = include_str!("render/shaders/halo.wgsl");
        let value = |name: &str| -> &str {
            let start = shader
                .find(&format!("const {name}: "))
                .unwrap_or_else(|| panic!("{name}"));
            let rest = &shader[start..];
            rest[rest.find('=').unwrap() + 1..rest.find(';').unwrap()].trim()
        };
        let numbers = |text: &str| -> Vec<f32> {
            text.trim_start_matches("vec3<f32>(")
                .trim_end_matches(')')
                .split(',')
                .map(|n| n.trim().parse().unwrap())
                .collect()
        };
        // Screen y runs down: a light from the top left has x < 0 and y < 0, and faces the viewer.
        let light = numbers(value("KEY_LIGHT"));
        assert!(
            light[0] < 0.0 && light[1] < 0.0 && light[2] > 0.0,
            "{light:?}"
        );
        // Gloss, not a sticker: the highlight's peak is capped well short of the sheen colour, and
        // that colour is rosewater, not white.
        let peak: f32 = value("LACQUER_PEAK").parse().unwrap();
        assert!(peak <= 0.6, "{peak}");
        let rosewater = numbers(value("ROSEWATER"));
        assert!(rosewater.iter().any(|&c| c < 0.95), "{rosewater:?}");
    }
}
