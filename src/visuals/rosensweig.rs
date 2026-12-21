// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 Tyler
//! Rosensweig (docs/design/desk-deltas.md, delta 10): the treble as the normal-field
//! instability of a ferrofluid. On the open floor, a low pool of dark fluid lies along the
//! window's bottom edge; past a critical field its surface stands up in a lattice of spikes.
//! The pool is still: the lattice never moves sideways, only the spikes' height and sharpness
//! change, slowly, with the music's sections (each hat stays in the scope's mauve shimmer).
//!
//! The pool is drawn in halo.wgsl. This module holds what runs on the CPU (the field, its
//! hysteresis gate and its slow envelope) and, for the tests, a copy of the shader's geometry
//! (a test keeps their constants equal to the shader's).

/// The critical field, with hysteresis: spikes rise once the treble envelope passes `ON` and
/// stay until it falls below `OFF`, so an envelope wavering between the two never flickers
/// them.
pub(crate) const ON: f32 = 0.35;
pub(crate) const OFF: f32 = 0.22;
/// The spikes' height follows a slow envelope, slower than the backdrop's envelope family on
/// purpose: about this long to rise and to settle, so they change with sections, not with each
/// hat.
pub(crate) const RISE_S: f32 = 0.3;
pub(crate) const FALL_S: f32 = 0.6;
/// What the height eases toward is the section's treble peak, held and let go over this long, so
/// the gaps between hats do not pull it down.
pub(crate) const HOLD_S: f32 = 0.6;

/// The lattice's spacing (a capillary length) as a share of the window's height: fixed in
/// pixels, scaled with the window.
#[cfg(test)]
pub(crate) const SPACING: f32 = 0.03;
/// A front-row spike's height at full field, in spacings.
#[cfg(test)]
pub(crate) const HEIGHT: f32 = 3.0;
/// How much sharper a spike gets with the field: the profile's exponent is 1 + this x field.
#[cfg(test)]
pub(crate) const SHARPENING: f32 = 3.5;
/// The pool's depth (its front edge above the window's bottom) as a share of the height.
#[cfg(test)]
pub(crate) const POOL_DEPTH: f32 = 0.035;
/// The back row: this much higher on screen (in spacings) and this share of the front's height.
#[cfg(test)]
pub(crate) const BACK_LIFT: f32 = 0.3;
#[cfg(test)]
pub(crate) const BACK_SCALE: f32 = 0.6;
/// The stereometer's dome on the open floor: its radius (share of the height; the open floor
/// gives it 330 of 1440 rows), and how far beside it (share of the height, ~50 px at 1440) the
/// spikes taper to nothing.
#[cfg(test)]
pub(crate) const DOME: f32 = 330.0 / 1440.0;
#[cfg(test)]
pub(crate) const DOME_PARTING: f32 = 50.0 / 1440.0;
/// The share of the width over which the spikes taper out at each window edge.
#[cfg(test)]
pub(crate) const EDGE: f32 = 0.05;

/// The field the pool feels: the treble envelope, gated by the critical field and eased slowly.
#[derive(Debug, Clone, Copy, Default, PartialEq)]
pub(crate) struct Field {
    on: bool,
    peak: f32,
    strength: f32,
}

impl Field {
    /// One frame, `dt` seconds after the last, with the treble envelope at `treble` (0..1).
    /// Returns the field (0..1) the spikes stand with.
    pub(crate) fn step(&mut self, dt: f32, treble: f32) -> f32 {
        let treble = treble.clamp(0.0, 1.0);
        if self.on {
            self.on = treble >= OFF;
        } else {
            self.on = treble > ON;
        }
        let dt = dt.max(0.0);
        self.peak = treble.max(self.peak * (-dt / HOLD_S).exp());
        let target = if self.on { self.peak } else { 0.0 };
        let tau = if target > self.strength {
            RISE_S
        } else {
            FALL_S
        };
        self.strength += (target - self.strength) * (1.0 - (-dt / tau).exp());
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

/// How much room the spikes have at `x` in a `width` x `height` window (0..1): tapering out at
/// the window's edges and parting around the stereometer's dome.
#[cfg(test)]
pub(crate) fn room(x: f32, width: f32, height: f32) -> f32 {
    let smooth = |e0: f32, e1: f32, v: f32| {
        let t = ((v - e0) / (e1 - e0)).clamp(0.0, 1.0);
        t * t * (3.0 - 2.0 * t)
    };
    let dome = (DOME * height).min(width * 0.5);
    let beside = (x - width * 0.5).abs() - dome;
    smooth(0.0, DOME_PARTING * height, beside)
        * smooth(0.0, EDGE * width, x)
        * smooth(0.0, EDGE * width, width - x)
}

/// The front row's spike tip (y, px from the top) at `x` with the field at `field`: its base on
/// the pool's front edge, its crests at fixed x.
#[cfg(test)]
pub(crate) fn front_tip(x: f32, width: f32, height: f32, field: f32) -> f32 {
    let spacing = SPACING * height;
    let base = height * (1.0 - POOL_DEPTH);
    let shape = profile(x / spacing, sharpness(field));
    base - HEIGHT * spacing * field * room(x, width, height) * shape
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_gate_does_not_flicker_between_the_thresholds() {
        let dt = 1.0 / 60.0;
        let mut field = Field::default();
        for frame in 0..600 {
            let wobble = 0.285 + 0.06 * (frame as f32 * 0.9).sin();
            field.step(dt, wobble);
            assert!(!field.is_on(), "switched on at frame {frame}");
        }
        field.step(dt, 0.5);
        assert!(field.is_on());
        for frame in 0..600 {
            let wobble = 0.285 + 0.06 * (frame as f32 * 0.9).sin();
            field.step(dt, wobble);
            assert!(field.is_on(), "switched off at frame {frame}");
        }
        field.step(dt, 0.1);
        assert!(!field.is_on());
    }

    #[test]
    fn the_spikes_follow_sections_not_hats() {
        let dt = 1.0 / 60.0;
        let at = |field: &mut Field, seconds: f32, treble: f32| {
            (0..(seconds / dt).round() as usize)
                .map(|_| field.step(dt, treble))
                .last()
                .unwrap()
        };
        let mut field = Field::default();
        // A section starts: after 0.3 s the spikes are about two-thirds up, after a second and a
        // half all the way.
        let third = at(&mut field, 0.3, 0.8);
        assert!((0.45..0.6).contains(&third), "{third}");
        assert!(at(&mut field, 1.2, 0.8) > 0.78);
        // Hats on eighth notes (the envelope pulsing 0.5..0.9 at 4.7 Hz): the height barely
        // moves with them.
        let pulse: Vec<f32> = (0..120)
            .map(|i| {
                let phase = (i as f32 * dt * 4.7).fract();
                field.step(dt, if phase < 0.3 { 0.9 } else { 0.5 })
            })
            .collect();
        let swing = pulse.iter().copied().fold(f32::MIN, f32::max)
            - pulse.iter().copied().fold(f32::MAX, f32::min);
        assert!(swing < 0.12, "the spikes followed the hats: {swing}");
        // The section ends: they settle over about a second, not at once.
        let after = at(&mut field, 0.2, 0.0);
        assert!(after > 0.35, "{after}");
        assert!(at(&mut field, 3.0, 0.0) < 0.01);
    }

    #[test]
    fn the_lattice_never_moves_sideways() {
        // Crests sit at whole multiples of the spacing, whatever the field.
        let (width, height) = (1720.0, 1440.0);
        let crest = |field: f32| {
            (300..700)
                .map(|x| x as f32)
                .min_by(|a, b| {
                    front_tip(*a, width, height, field)
                        .total_cmp(&front_tip(*b, width, height, field))
                })
                .unwrap()
        };
        let spacing = SPACING * height;
        for field in [0.4, 0.7, 1.0] {
            let x = crest(field);
            let off = (x / spacing - (x / spacing).round()).abs();
            assert!(off * spacing < 1.0, "field {field}: crest at {x}");
        }
        assert_eq!(crest(0.4), crest(1.0));
    }

    #[test]
    fn spike_tips_stay_under_the_scope() {
        // The open floor's scope lane ends at 1190 of 1440 rows.
        for height in [900.0, 1440.0, 2160.0] {
            let width = height * 1720.0 / 1440.0;
            let highest = (0..width as usize)
                .map(|x| front_tip(x as f32, width, height, 1.0))
                .fold(f32::MAX, f32::min);
            assert!(highest > 1190.0 / 1440.0 * height, "{height}: {highest}");
        }
    }

    #[test]
    fn the_dome_parts_the_pool_and_the_edges_taper() {
        let (width, height) = (1720.0, 1440.0);
        let dome = DOME * height;
        assert_eq!(room(width * 0.5, width, height), 0.0);
        assert_eq!(room(width * 0.5 + dome, width, height), 0.0);
        let clear = width * 0.5 + dome + DOME_PARTING * height;
        assert_eq!(room(clear, width, height), 1.0);
        assert_eq!(room(0.0, width, height), 0.0);
        assert_eq!(room(width, width, height), 0.0);
        assert_eq!(room(width * 0.2, width, height), 1.0);
    }

    #[test]
    fn spikes_sharpen_as_the_field_rises() {
        let ks: Vec<f32> = [0.0, 0.35, 0.6, 1.0].map(sharpness).to_vec();
        assert!(ks.windows(2).all(|pair| pair[1] > pair[0]), "{ks:?}");
        assert!(profile(0.25, sharpness(1.0)) < profile(0.25, sharpness(0.35)));
    }

    #[test]
    fn the_shader_uses_the_same_shape() {
        let shader = include_str!("render/shaders/halo.wgsl");
        let constant = |name: &str| -> f32 {
            let start = shader
                .find(&format!("const {name}: f32 = "))
                .unwrap_or_else(|| panic!("{name}"));
            let rest = &shader[start..];
            let value = &rest[rest.find('=').unwrap() + 1..rest.find(';').unwrap()];
            value.trim().parse().unwrap()
        };
        assert_eq!(constant("POOL_SPACING"), SPACING);
        assert_eq!(constant("POOL_HEIGHT"), HEIGHT);
        assert_eq!(constant("POOL_SHARPENING"), SHARPENING);
        assert_eq!(constant("POOL_DEPTH"), POOL_DEPTH);
        assert_eq!(constant("POOL_BACK_LIFT"), BACK_LIFT);
        assert_eq!(constant("POOL_BACK_SCALE"), BACK_SCALE);
        assert!((constant("POOL_DOME") - DOME).abs() < 1e-6);
        assert!((constant("POOL_DOME_PARTING") - DOME_PARTING).abs() < 1e-6);
        assert_eq!(constant("POOL_EDGE"), EDGE);
    }
}
