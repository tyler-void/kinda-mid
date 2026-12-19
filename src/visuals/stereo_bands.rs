// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 Tyler
//! Where each band sits between the speakers, and how wide it is: the left and right channels
//! split by the oscilloscope's 3-band crossovers, then per band a pan from the two sides' levels
//! and a width from how much of it is side (L - R) rather than mid (L + R).

use super::envelopes::RELEASE_S;
use super::oscilloscope::bands::{BANDS, Crossover};
use crate::util::audio::smoothing_weight;

/// Below this level (band RMS of mid + side, dBFS) a band is too quiet to place: both ratios
/// divide by almost nothing there and would jitter, so the last values are held.
pub(crate) const GATE_DBFS: [f32; BANDS] = [-55.0, -60.0, -65.0];

/// One frame's placement of the three bands, bass to treble.
#[derive(Debug, Clone, Copy, Default, PartialEq)]
pub(crate) struct Placement {
    /// -1 hard left .. 1 hard right, eased, held below the gate.
    pub pan: [f32; BANDS],
    /// 0 mono .. 1 all side, eased, held below the gate.
    pub width: [f32; BANDS],
    /// This frame's band level, RMS of mid + side, dBFS (not eased, not held).
    pub level_db: [f32; BANDS],
}

pub(crate) struct StereoBands {
    left: Crossover,
    right: Crossover,
    // Per band: sums of L^2, R^2, mid^2, side^2 over the current frame, and the sample count.
    sums: [[f64; 4]; BANDS],
    count: usize,
    placement: Placement,
}

impl StereoBands {
    pub(crate) fn new(sample_rate: f32, crossover_low: f32, crossover_high: f32) -> Self {
        Self {
            left: Crossover::new(crossover_low, crossover_high, sample_rate),
            right: Crossover::new(crossover_low, crossover_high, sample_rate),
            sums: [[0.0; 4]; BANDS],
            count: 0,
            placement: Placement {
                level_db: [-120.0; BANDS],
                ..Placement::default()
            },
        }
    }

    pub(crate) fn feed(&mut self, left: f32, right: f32) {
        let (l, r) = (self.left.process(left), self.right.process(right));
        for band in 0..BANDS {
            let (l, r) = (f64::from(l[band]), f64::from(r[band]));
            let (mid, side) = ((l + r) * 0.5, (l - r) * 0.5);
            let sums = &mut self.sums[band];
            sums[0] += l * l;
            sums[1] += r * r;
            sums[2] += mid * mid;
            sums[3] += side * side;
        }
        self.count += 1;
    }

    /// Ends a frame `dt` seconds long: per band, pan (-1 left .. 1 right) and width (0 mono,
    /// 1 all side), each eased with the band's release from the envelope family, held while the
    /// band is below its gate.
    pub(crate) fn frame(&mut self, dt: f32) -> Placement {
        if self.count > 0 {
            let n = self.count as f64;
            let placement = &mut self.placement;
            for band in 0..BANDS {
                let [ll, rr, mm, ss] = self.sums[band].map(|v| (v / n).sqrt());
                let level_db = (20.0 * (mm + ss).max(1e-6).log10()) as f32;
                placement.level_db[band] = level_db;
                if level_db < GATE_DBFS[band] {
                    continue;
                }
                let pan = ((rr - ll) / (rr + ll)) as f32;
                let width = (ss / (mm + ss)) as f32;
                let weight = smoothing_weight(dt, RELEASE_S[band]);
                placement.pan[band] += (pan - placement.pan[band]) * weight;
                placement.width[band] += (width - placement.width[band]) * weight;
            }
        }
        self.sums = [[0.0; 4]; BANDS];
        self.count = 0;
        self.placement
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const RATE: f32 = 48_000.0;

    fn settle(
        stereo: &mut StereoBands,
        left: impl Fn(f32) -> f32,
        right: impl Fn(f32) -> f32,
    ) -> ([f32; 3], [f32; 3]) {
        let mut out = ([0.0; 3], [0.0; 3]);
        for frame in 0..180 {
            for i in 0..800 {
                let t = (frame * 800 + i) as f32 / RATE;
                stereo.feed(left(t), right(t));
            }
            let placement = stereo.frame(1.0 / 60.0);
            out = (placement.pan, placement.width);
        }
        out
    }

    #[test]
    fn a_band_hard_right_pans_right_and_a_mono_band_sits_centred_and_narrow() {
        let mut stereo = StereoBands::new(RATE, 200.0, 4000.0);
        let bass = |t: f32| 0.5 * (std::f32::consts::TAU * 60.0 * t).sin();
        let mid = |t: f32| 0.5 * (std::f32::consts::TAU * 1000.0 * t).sin();
        // Bass in both channels (mono), mids only on the right.
        let (pan, width) = settle(&mut stereo, bass, move |t| bass(t) + mid(t));
        assert!(
            pan[0].abs() < 0.02 && width[0] < 0.02,
            "bass {pan:?} {width:?}"
        );
        assert!(pan[1] > 0.95, "mid pan {pan:?}");
        assert!(
            (width[1] - 0.5).abs() < 0.05,
            "one side only is half side: {width:?}"
        );
    }

    #[test]
    fn silence_holds_the_last_placement_instead_of_jittering() {
        let mut stereo = StereoBands::new(RATE, 200.0, 4000.0);
        let mid = |t: f32| 0.5 * (std::f32::consts::TAU * 1000.0 * t).sin();
        settle(&mut stereo, |_| 0.0, mid);
        // Near silence, out of phase (pure side): the ratios would swing to anything. Once the
        // crossovers' ringing from the loud part has died away, nothing moves.
        let tiny = |t: f32| 1e-5 * (std::f32::consts::TAU * 1000.0 * t).sin();
        let settled = settle(&mut stereo, tiny, |t| -tiny(t));
        let noise = |t: f32| 1e-5 * (t * 7919.0).sin() * (t * 104_729.0).cos();
        let held = settle(&mut stereo, noise, |t| noise(t + 0.37));
        assert_eq!(held, settled, "below the gate the placement is held");
        assert!(
            settled.0[1] > 0.95,
            "the mids stay where they were: {settled:?}"
        );
    }
}
