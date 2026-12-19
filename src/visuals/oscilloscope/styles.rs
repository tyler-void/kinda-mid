// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 Tyler
//! The oscilloscope's styles besides 0.1's classic trace (docs/design/desk-deltas.md):
//! - Calm (CalmScope): a bold line that follows only bass and voice, so it stops shaking
//!   between hits, over 0.1's own trace kept as a ghost that flashes on every hit;
//! - Segments (BandScope): bass, mids and treble side by side along x, each under its own
//!   frequencies on the spectrum line above, each at its own pace and gain.

use super::bands::{BANDS, Crossover};
use std::collections::VecDeque;
use std::sync::Arc;

// --- Calm --------------------------------------------------------------------------------------

/// The body line: the signal through a zero-phase low-pass near 1.1 kHz (two one-pole passes,
/// forward and back), held so it follows a rise within 15 ms and lets go over 90 ms.
const CALM_CUTOFF_HZ: f32 = 1100.0;
const CALM_RISE_S: f32 = 0.015;
const CALM_FALL_S: f32 = 0.09;
/// A hit: the energy above the cutoff in the newest 45% of the window, against its own recent
/// level (followed over 0.18 s, its peak relaxing over 6 s), lifts the ghost; it falls back
/// over 120 ms.
const HIT_NEWEST: f32 = 0.45;
const HIT_SLOW_S: f32 = 0.18;
const HIT_PEAK_S: f32 = 6.0;
const HIT_GAIN: f32 = 3.0;
const HIT_FALL_S: f32 = 0.12;

/// One frame of the calm style: the held body line (same length as the trace) and how hard
/// the newest part of the window hits, 0..1.
#[derive(Debug, Clone)]
pub struct CalmFrame {
    pub body: Arc<[f32]>,
    pub hit: f32,
}

#[derive(Debug, Default)]
pub struct Calm {
    low: Vec<f32>,
    held: Vec<f32>,
    hf_slow: f32,
    hf_peak: f32,
    hit: f32,
}

/// Two passes of a one-pole low-pass, each forward then back: no phase shift, so the body line
/// sits on the trace.
fn zero_phase_lowpass(src: &[f32], dst: &mut Vec<f32>, cutoff_hz: f32, rate: f32) {
    let a = (-std::f32::consts::TAU * cutoff_hz / rate.max(1.0)).exp();
    dst.clear();
    dst.extend_from_slice(src);
    for _ in 0..2 {
        let mut y = dst.first().copied().unwrap_or(0.0);
        for v in dst.iter_mut() {
            y = (1.0 - a) * *v + a * y;
            *v = y;
        }
        let mut y = dst.last().copied().unwrap_or(0.0);
        for v in dst.iter_mut().rev() {
            y = (1.0 - a) * *v + a * y;
            *v = y;
        }
    }
}

impl Calm {
    /// `trace`: 0.1's trace (the captured window) at `rate` samples per second, `dt` s after
    /// the last frame.
    pub fn process(&mut self, trace: &[f32], rate: f32, dt: f32) -> CalmFrame {
        let n = trace.len();
        zero_phase_lowpass(trace, &mut self.low, CALM_CUTOFF_HZ, rate);
        let from = ((1.0 - HIT_NEWEST) * n as f32) as usize;
        let tail = trace.len().saturating_sub(from).max(1) as f32;
        let energy = (trace[from..]
            .iter()
            .zip(&self.low[from..])
            .map(|(x, low)| (x - low) * (x - low))
            .sum::<f32>()
            / tail)
            .sqrt();
        self.hf_peak = energy.max(self.hf_peak * (-dt / HIT_PEAK_S).exp());
        let onset = (HIT_GAIN * (energy - self.hf_slow) / (self.hf_peak + 1e-9)).clamp(0.0, 1.0);
        self.hf_slow += (energy - self.hf_slow) * (1.0 - (-dt / HIT_SLOW_S).exp());
        self.hit = onset.max(self.hit * (-dt / HIT_FALL_S).exp());
        if self.held.len() != n {
            self.held.clone_from(&self.low);
        } else {
            let (up, down) = (
                1.0 - (-dt / CALM_RISE_S).exp(),
                1.0 - (-dt / CALM_FALL_S).exp(),
            );
            for (held, &low) in self.held.iter_mut().zip(&self.low) {
                let rate = if low.abs() > held.abs() { up } else { down };
                *held += (low - *held) * rate;
            }
        }
        CalmFrame {
            body: Arc::from(self.held.as_slice()),
            hit: self.hit,
        }
    }

    pub fn reset(&mut self) {
        *self = Self::default();
    }
}

// --- Segments ----------------------------------------------------------------------------------

/// 0.1's band edges (Hz): bass below the first, treble above the second.
pub const SEGMENT_EDGES: (f32, f32) = (250.0, 4000.0);
/// Each part's window (s): bass, mids, treble.
const WINDOWS_S: [f32; BANDS] = [0.05, 0.012, 0.003];
/// Bass and mids start on a rising zero crossing searched over this long before the window.
const SEARCH_S: f32 = 0.008;
/// Points per part.
pub const SEGMENT_POINTS: usize = 256;
/// Each part's gain: toward this share of the amplitude, within these bounds; a part quiet
/// against its own last ~8 s stays quiet (so hiss is not blown up).
const TARGET: [f32; BANDS] = [0.85, 0.85, 0.6];
const GAIN: (f32, f32) = (0.4, 6.0);
const PEAK_RISE_S: f32 = 0.08;
const PEAK_FALL_S: f32 = 1.5;
const LONG_S: f32 = 8.0;
/// Each column's hold: rises in 12 ms, falls over 70 ms (30 ms in the treble).
const HOLD_RISE_S: f32 = 0.012;
const HOLD_FALL_S: [f32; BANDS] = [0.07, 0.07, 0.03];

/// One frame of the segments style: bass, mids and treble, `SEGMENT_POINTS` each, gained and
/// held, in -1..1 (the treble as each column's signed peak).
#[derive(Debug, Clone)]
pub struct SegmentsFrame {
    pub parts: [Arc<[f32]>; BANDS],
}

#[derive(Debug, Default)]
pub struct Segments {
    split: Option<(f32, Crossover)>,
    buffers: [VecDeque<f32>; BANDS],
    peak: [f32; BANDS],
    long: [f32; BANDS],
    held: [Vec<f32>; BANDS],
}

impl Segments {
    /// Feeds `samples` (the selected channel at `rate`); `dt` s since the last frame.
    pub fn process(
        &mut self,
        samples: impl Iterator<Item = f32>,
        rate: f32,
        dt: f32,
    ) -> Option<SegmentsFrame> {
        if self.split.as_ref().is_none_or(|(at, _)| *at != rate) {
            let (low, high) = SEGMENT_EDGES;
            self.split = Some((rate, Crossover::new(low, high, rate)));
            self.buffers.iter_mut().for_each(VecDeque::clear);
        }
        let (_, split) = self.split.as_mut()?;
        let keep = ((WINDOWS_S[0] + SEARCH_S) * rate).ceil() as usize + 1;
        for x in samples {
            for (buffer, band) in self.buffers.iter_mut().zip(split.process(x)) {
                buffer.push_back(band);
            }
        }
        for buffer in &mut self.buffers {
            let excess = buffer.len().saturating_sub(keep);
            buffer.drain(..excess);
        }
        let mut parts: [Option<Arc<[f32]>>; BANDS] = Default::default();
        for band in 0..BANDS {
            let len = ((WINDOWS_S[band] * rate) as usize).max(SEGMENT_POINTS.min(8));
            let data = self.buffers[band].make_contiguous();
            if data.len() < len + 1 {
                return None;
            }
            let mut start = data.len() - len;
            if band < 2 {
                let reach = (SEARCH_S * rate) as usize;
                if let Some(at) = (start.saturating_sub(reach).max(1)..=start)
                    .rev()
                    .find(|&i| data[i - 1] < 0.0 && data[i] >= 0.0)
                {
                    start = at;
                }
            }
            let window = &data[start..start + len];
            let peak = window.iter().fold(1e-6f32, |p, &v| p.max(v.abs()));
            let toward = if peak > self.peak[band] {
                PEAK_RISE_S
            } else {
                PEAK_FALL_S
            };
            self.peak[band] += (peak - self.peak[band]) * (1.0 - (-dt / toward).exp());
            self.long[band] = peak.max(self.long[band] * (-dt / LONG_S).exp());
            let reference = self.peak[band].max(0.3 * self.long[band]).max(0.01);
            let gain = (TARGET[band] / reference).clamp(GAIN.0, GAIN.1);
            let held = &mut self.held[band];
            if held.len() != SEGMENT_POINTS {
                *held = vec![0.0; SEGMENT_POINTS];
            }
            let (up, down) = (
                1.0 - (-dt / HOLD_RISE_S).exp(),
                1.0 - (-dt / HOLD_FALL_S[band]).exp(),
            );
            let step = len as f32 / SEGMENT_POINTS as f32;
            for (c, held) in held.iter_mut().enumerate() {
                let (a, b) = (
                    (c as f32 * step) as usize,
                    (((c + 1) as f32 * step) as usize)
                        .max((c as f32 * step) as usize + 1)
                        .min(len),
                );
                let column = &window[a..b];
                let value = if band == 2 {
                    // The treble shimmers: each column's peak, signed.
                    column
                        .iter()
                        .copied()
                        .fold(0.0f32, |p, v| if v.abs() > p.abs() { v } else { p })
                } else {
                    column.iter().sum::<f32>() / column.len().max(1) as f32
                };
                let value = (value * gain).clamp(-1.15, 1.15);
                let rate = if value.abs() > held.abs() { up } else { down };
                *held += (value - *held) * rate;
            }
            parts[band] = Some(Arc::from(held.as_slice()));
        }
        Some(SegmentsFrame {
            parts: parts.map(Option::unwrap_or_default),
        })
    }

    pub fn reset(&mut self) {
        *self = Self::default();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const RATE: f32 = 48_000.0;

    #[test]
    fn the_calm_body_follows_the_bass_and_drops_the_treble_and_a_hit_lifts_the_ghost() {
        let window = |t0: usize, treble: f32| -> Vec<f32> {
            (0..2400)
                .map(|i| {
                    let t = (t0 + i) as f32 / RATE;
                    0.5 * (std::f32::consts::TAU * 80.0 * t).sin()
                        + treble * (std::f32::consts::TAU * 8000.0 * t).sin()
                })
                .collect()
        };
        // Windows start on whole periods of the bass (600 samples at 80 Hz), as the trigger
        // aligns them in the app; a second lets the hit detector settle on the steady bass.
        let mut calm = Calm::default();
        let mut frame = calm.process(&window(0, 0.0), RATE, 1.0 / 60.0);
        for k in 1..60 {
            frame = calm.process(&window(k * 600, 0.0), RATE, 1.0 / 60.0);
        }
        assert!(frame.hit < 0.05, "a steady bass is no hit: {}", frame.hit);
        // A burst of treble: the body barely moves, the ghost flashes.
        let quiet_body = frame.body.clone();
        let burst = calm.process(&window(60 * 600, 0.4), RATE, 1.0 / 60.0);
        assert!(burst.hit > 0.5, "{}", burst.hit);
        let moved = burst
            .body
            .iter()
            .zip(quiet_body.iter())
            .map(|(a, b)| (a - b).abs())
            .fold(0.0f32, f32::max);
        assert!(moved < 0.2, "the body ignores the treble: {moved}");
        // And it falls back with a 120 ms time constant: under a fifth after 300 ms.
        let mut later = burst.hit;
        for k in 61..79 {
            later = calm.process(&window(k * 600, 0.0), RATE, 1.0 / 60.0).hit;
        }
        assert!(later < 0.2 * burst.hit, "{later}");
    }

    #[test]
    fn each_segment_shows_its_own_band() {
        let mut segments = Segments::default();
        let mut frame = None;
        let tones = [(60.0, 0.0, 0.0), (0.0, 1000.0, 0.0), (0.0, 0.0, 9000.0)];
        for (bass, mid, treble) in tones {
            segments.reset();
            for k in 0..60 {
                let samples = (0..800).map(|i| {
                    let t = (k * 800 + i) as f32 / RATE;
                    [bass, mid, treble]
                        .iter()
                        .filter(|f| **f > 0.0)
                        .map(|f| 0.5 * (std::f32::consts::TAU * f * t).sin())
                        .sum::<f32>()
                });
                frame = segments.process(samples, RATE, 1.0 / 60.0).or(frame);
            }
            let frame = frame.clone().unwrap();
            let level: Vec<f32> = frame
                .parts
                .iter()
                .map(|p| p.iter().fold(0.0f32, |m, v| m.max(v.abs())))
                .collect();
            let lit = level
                .iter()
                .enumerate()
                .max_by(|a, b| a.1.total_cmp(b.1))
                .unwrap()
                .0;
            let expected = [bass, mid, treble].iter().position(|f| *f > 0.0).unwrap();
            assert_eq!(lit, expected, "{level:?}");
        }
    }
}
