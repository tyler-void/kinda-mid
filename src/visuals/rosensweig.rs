// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 Tyler
//! Rosensweig (docs/design/desk-deltas.md, delta 10): the treble as the normal-field
//! instability of a ferrofluid. The lava's wax is the fluid and the treble the magnet: past a
//! critical field its upward-facing surface breaks into a lattice of spikes.
//!
//! The spikes themselves are drawn in halo.wgsl, from the wax's own field. This module holds
//! what runs on the CPU (the field and its hysteresis gate) and, for the tests, a copy of the
//! shader's shape rules (a test keeps their constants equal to the shader's).

use crate::visuals::envelopes::follow;

/// The critical field, with hysteresis: spikes switch on once the treble envelope rises past
/// `ON` and off only once it falls below `OFF`, so an envelope wavering between the two never
/// flickers them.
pub(crate) const ON: f32 = 0.35;
pub(crate) const OFF: f32 = 0.22;
/// Spikes appear with a finite height, as the real bifurcation does, but eased in over the
/// envelope family's 40 ms attack, never inside one frame, and settle back over this long.
pub(crate) const RELEASE_S: f32 = 0.25;
/// The lattice's spacing (a capillary length), as a share of the window's height: fixed, so a
/// swelling blob grows more spikes, not wider ones.
#[cfg(test)]
pub(crate) const SPACING: f32 = 0.03;
/// A spike's height at full field, in spacings.
#[cfg(test)]
pub(crate) const HEIGHT: f32 = 1.5;
/// How much sharper a spike gets with the field: the profile's exponent is 1 + this x field.
#[cfg(test)]
pub(crate) const SHARPENING: f32 = 3.5;

/// The field the wax feels: the treble envelope, gated by the critical field and eased.
#[derive(Debug, Clone, Copy, Default, PartialEq)]
pub(crate) struct Field {
    on: bool,
    strength: f32,
}

impl Field {
    /// One frame, `dt` seconds after the last, with the treble envelope at `treble` (0..1).
    /// Returns the field (0..1) the spikes grow with.
    pub(crate) fn step(&mut self, dt: f32, treble: f32) -> f32 {
        let treble = treble.clamp(0.0, 1.0);
        if self.on {
            self.on = treble >= OFF;
        } else {
            self.on = treble > ON;
        }
        let target = if self.on { treble } else { 0.0 };
        self.strength = follow(self.strength, target, dt.max(0.0), RELEASE_S);
        self.strength
    }

    #[cfg(test)]
    pub(crate) fn is_on(&self) -> bool {
        self.on
    }
}

/// The profile's exponent at `field`: near the critical field a soft bump (the fundamental
/// mode), at full field a sharp cone.
#[cfg(test)]
pub(crate) fn sharpness(field: f32) -> f32 {
    1.0 + SHARPENING * field.clamp(0.0, 1.0)
}

/// A spike's height (0..1 of its peak) at lattice phase `u` (in spacings from a crest) for
/// exponent `k`: ((1 + cos 2πu) / 2)^k.
#[cfg(test)]
pub(crate) fn profile(u: f32, k: f32) -> f32 {
    ((1.0 + (std::f32::consts::TAU * u).cos()) * 0.5).powf(k)
}

/// The lattice's phase at `x` (px) for a blob centred at `center_x`, in a window `height` px
/// tall: crests sit at whole numbers, a fixed spacing apart and anchored to the blob, so they
/// ride with it and never slide across it.
#[cfg(test)]
pub(crate) fn phase(x: f32, center_x: f32, height: f32) -> f32 {
    (x - center_x) / (SPACING * height)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_gate_does_not_flicker_between_the_thresholds() {
        let dt = 1.0 / 60.0;
        let mut field = Field::default();
        // Wavering between the thresholds from below: it never switches on.
        for frame in 0..600 {
            let wobble = 0.285 + 0.06 * (frame as f32 * 0.9).sin();
            assert!(wobble > OFF && wobble < ON);
            field.step(dt, wobble);
            assert!(!field.is_on(), "switched on at frame {frame}");
        }
        // Past the critical field it switches on, and wavering between the thresholds keeps it
        // on: one switch, not a flicker.
        field.step(dt, 0.5);
        assert!(field.is_on());
        for frame in 0..600 {
            let wobble = 0.285 + 0.06 * (frame as f32 * 0.9).sin();
            field.step(dt, wobble);
            assert!(field.is_on(), "switched off at frame {frame}");
        }
        // Below the lower threshold it switches off.
        field.step(dt, 0.1);
        assert!(!field.is_on());
    }

    #[test]
    fn spikes_appear_with_a_finite_height_but_never_inside_one_frame() {
        let dt = 1.0 / 60.0;
        let mut field = Field::default();
        let first = field.step(dt, 0.6);
        assert!(first > 0.0 && first < 0.6 * 0.5, "one frame in: {first}");
        // Within about a tenth of a second it is most of the way there.
        let soon = (0..6).map(|_| field.step(dt, 0.6)).last().unwrap();
        assert!(soon > 0.6 * 0.9, "{soon}");
        // Off, it settles back over the release, not at once.
        let after = field.step(dt, 0.0);
        assert!(after > soon * 0.9, "{after}");
        let gone = (0..90).map(|_| field.step(dt, 0.0)).last().unwrap();
        assert!(gone < 0.01, "{gone}");
    }

    #[test]
    fn spacing_stays_fixed_as_the_wax_grows() {
        let height = 1440.0;
        let crests = |center: f32, half_width: f32| -> Vec<f32> {
            // The crests (whole-number phases) across a blob's top, `half_width` either side.
            let (lo, hi) = (
                phase(center - half_width, center, height).ceil() as i32,
                phase(center + half_width, center, height).floor() as i32,
            );
            (lo..=hi)
                .map(|n| center + n as f32 * SPACING * height)
                .collect()
        };
        let small = crests(700.0, 120.0);
        let swollen = crests(700.0, 120.0 * 1.55);
        assert!(
            swollen.len() > small.len(),
            "{} vs {}",
            swollen.len(),
            small.len()
        );
        for row in [&small, &swollen] {
            for pair in row.windows(2) {
                assert!((pair[1] - pair[0] - SPACING * height).abs() < 1e-3);
            }
        }
        // The crests ride with the blob: moved 37 px, they all move 37 px.
        let moved = crests(737.0, 120.0);
        for (a, b) in small.iter().zip(&moved) {
            assert!((b - a - 37.0).abs() < 1e-3);
        }
    }

    #[test]
    fn spikes_sharpen_as_the_field_rises() {
        let ks: Vec<f32> = [0.0, 0.35, 0.6, 1.0].map(sharpness).to_vec();
        assert!(ks.windows(2).all(|pair| pair[1] > pair[0]), "{ks:?}");
        assert_eq!(sharpness(0.0), 1.0);
        assert!((sharpness(1.0) - 4.5).abs() < 1e-6);
        // Sharper means narrower: at a quarter spacing from the crest a sharp spike has fallen
        // further than a soft bump.
        assert!(profile(0.25, sharpness(1.0)) < profile(0.25, sharpness(0.35)));
        assert_eq!(profile(0.0, 3.0), 1.0);
        assert!(profile(0.5, 2.0) < 1e-6);
    }

    #[test]
    fn the_shader_uses_the_same_shape() {
        let shader = include_str!("render/shaders/halo.wgsl");
        let constant = |name: &str| -> f32 {
            let start = shader.find(&format!("const {name}: f32 = ")).unwrap();
            let rest = &shader[start..];
            let value = &rest[rest.find('=').unwrap() + 1..rest.find(';').unwrap()];
            value.trim().parse().unwrap()
        };
        assert_eq!(constant("SPIKE_SPACING"), SPACING);
        assert_eq!(constant("SPIKE_HEIGHT"), HEIGHT);
        assert_eq!(constant("SPIKE_SHARPENING"), SHARPENING);
    }
}
