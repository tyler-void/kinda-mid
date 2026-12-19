// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 Tyler
//! Onsets: where anything starts, a snare or a chord or a consonant, not only the kick. Spectral
//! flux on log-compressed magnitudes, half-wave rectified, so a quiet attack in the treble counts
//! about as much as a loud one in the bass, and only rises count. It comes out two ways: an
//! envelope for things that pulse, and discrete events, peak-picked, for things that start.

use super::envelopes::{ATTACK_S, ONSET_RELEASE_S, follow};
use crate::util::audio::smoothing_weight;
use realfft::{RealFftPlanner, RealToComplex};
use std::collections::VecDeque;
use std::sync::Arc;

/// FFT size of the onset analysis: short enough to place an attack within a few milliseconds.
const FFT: usize = 2048;
/// Flux frames per second (one every 5 ms).
const FLUX_RATE_HZ: f32 = 200.0;
/// Log compression, log1p(LOG_GAIN * |X|), with |X| scaled so a full-scale sine reads 0.5.
const LOG_GAIN: f32 = 100.0;
/// The running peak the flux is normalised by: rises at once, relaxes over this long.
const PEAK_RELEASE_S: f32 = 1.5;
/// The smallest peak normalised by, so silence and hiss are not lifted to full scale.
const PEAK_FLOOR: f32 = 0.02;
/// Peak picking: a flux frame is an onset when it is the largest within this many frames either
/// side (the look-ahead is the delay: 10 ms), stands this far above the mean of the frames before
/// it, and comes at least this long after the last onset.
const LOOK_FRAMES: usize = 2;
const MEAN_FRAMES: usize = 20;
const MARGIN: f32 = 0.08;
const COOLDOWN_S: f32 = 0.05;

/// One detected onset: when (s since the detector started) and how strong (0..1).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Onset {
    pub at: f32,
    pub strength: f32,
}

pub(crate) struct OnsetDetector {
    hop: usize,
    frame_dt: f32,
    fft: Arc<dyn RealToComplex<f32>>,
    window: Vec<f32>,
    scale: f32,
    input: VecDeque<f32>,
    since_hop: usize,
    // Samples seen so far.
    seen: u64,
    frame_index: u64,
    scratch: Vec<f32>,
    spectrum: Vec<realfft::num_complex::Complex<f32>>,
    previous: Vec<f32>,
    peak: f32,
    // Normalised flux of recent frames, newest last, with their frame indices and the sample
    // each one's window ended at.
    recent: VecDeque<(u64, f32, u64)>,
    last_onset: Option<u64>,
    envelope: f32,
}

impl OnsetDetector {
    pub(crate) fn new(sample_rate: f32) -> Self {
        let fft = RealFftPlanner::<f32>::new().plan_fft_forward(FFT);
        let window: Vec<f32> = (0..FFT)
            .map(|i| 0.5 - 0.5 * (std::f32::consts::TAU * i as f32 / FFT as f32).cos())
            .collect();
        let scale = 1.0 / window.iter().sum::<f32>();
        let hop = (sample_rate / FLUX_RATE_HZ).round().max(1.0) as usize;
        Self {
            hop,
            frame_dt: hop as f32 / sample_rate,
            spectrum: fft.make_output_vec(),
            scratch: vec![0.0; FFT],
            fft,
            window,
            scale,
            input: VecDeque::with_capacity(FFT + hop),
            since_hop: 0,
            seen: 0,
            frame_index: 0,
            previous: vec![0.0; FFT / 2 + 1],
            peak: PEAK_FLOOR,
            recent: VecDeque::new(),
            last_onset: None,
            envelope: 0.0,
        }
    }

    /// The onset envelope now, 0..1, in the shared envelope family.
    pub(crate) fn envelope(&self) -> f32 {
        self.envelope
    }

    /// Feeds mono samples; appends any onsets they confirm to `onsets`.
    pub(crate) fn process(&mut self, samples: impl Iterator<Item = f32>, onsets: &mut Vec<Onset>) {
        for x in samples {
            self.seen += 1;
            self.input.push_back(x);
            if self.input.len() > FFT {
                self.input.pop_front();
            }
            self.since_hop += 1;
            if self.since_hop == self.hop && self.input.len() == FFT {
                self.since_hop = 0;
                let flux = self.flux();
                self.step(flux, onsets);
            } else if self.since_hop >= self.hop {
                self.since_hop = 0;
            }
        }
    }

    // Half-wave rectified difference of log magnitudes, averaged over the bins.
    fn flux(&mut self) -> f32 {
        for ((out, &x), &w) in self.scratch.iter_mut().zip(&self.input).zip(&self.window) {
            *out = x * w;
        }
        if self
            .fft
            .process(&mut self.scratch, &mut self.spectrum)
            .is_err()
        {
            return 0.0;
        }
        let mut sum = 0.0;
        for (bin, previous) in self.spectrum.iter().zip(&mut self.previous) {
            let level = (LOG_GAIN * bin.norm() * self.scale * 2.0).ln_1p();
            sum += (level - *previous).max(0.0);
            *previous = level;
        }
        sum / self.previous.len() as f32
    }

    fn step(&mut self, flux: f32, onsets: &mut Vec<Onset>) {
        let index = self.frame_index;
        self.frame_index += 1;
        self.peak = if flux >= self.peak {
            flux
        } else {
            (self.peak + (flux - self.peak) * smoothing_weight(self.frame_dt, PEAK_RELEASE_S))
                .max(PEAK_FLOOR)
        };
        let level = (flux / self.peak).min(1.0);
        self.envelope = follow(self.envelope, level, self.frame_dt, ONSET_RELEASE_S);
        self.recent.push_back((index, level, self.seen));
        if self.recent.len() > MEAN_FRAMES + 2 * LOOK_FRAMES + 1 {
            self.recent.pop_front();
        }
        // The candidate is LOOK_FRAMES back: its neighbours on both sides are now known.
        let n = self.recent.len();
        if n < 2 * LOOK_FRAMES + 1 {
            return;
        }
        let centre = n - 1 - LOOK_FRAMES;
        let (candidate_index, candidate, window_end) = self.recent[centre];
        let around = &self.recent;
        let is_max =
            (centre - LOOK_FRAMES..=centre + LOOK_FRAMES).all(|i| around[i].1 <= candidate);
        let before: Vec<f32> = around
            .range(..centre.saturating_sub(LOOK_FRAMES))
            .map(|&(_, v, _)| v)
            .collect();
        let mean = if before.is_empty() {
            0.0
        } else {
            before.iter().sum::<f32>() / before.len() as f32
        };
        let cooled = self
            .last_onset
            .is_none_or(|last| (candidate_index - last) as f32 * self.frame_dt >= COOLDOWN_S);
        if is_max && candidate > 0.0 && candidate >= mean + MARGIN && cooled {
            self.last_onset = Some(candidate_index);
            // A rise shows once the attack reaches the window's middle, where the Hann window
            // weighs it fully: the onset is stamped at the window's centre.
            let at = (window_end as f32 - FFT as f32 / 2.0) * self.frame_dt / self.hop as f32;
            onsets.push(Onset {
                at: at.max(0.0),
                strength: candidate,
            });
        }
    }

    /// The delay before an onset is confirmed: the peak-picking look-ahead.
    pub(crate) fn latency_s(&self) -> f32 {
        LOOK_FRAMES as f32 * self.frame_dt
    }

    /// The constants, for analysis headers.
    pub(crate) fn describe() -> serde_json::Value {
        serde_json::json!({
            "method": "spectral flux: mean over bins of max(0, L_t - L_{t-1}), L = log1p(100 |X|), |X| from a 2048-point Hann FFT scaled so a full-scale sine reads 0.5",
            "fft": FFT, "flux_rate_hz": FLUX_RATE_HZ, "log_gain": LOG_GAIN,
            "normalised_by": {"running_peak_release_s": PEAK_RELEASE_S, "peak_floor": PEAK_FLOOR},
            "envelope": {"attack_s": ATTACK_S, "release_s": ONSET_RELEASE_S},
            "events": {"local_max_frames_either_side": LOOK_FRAMES, "mean_of_frames_before": MEAN_FRAMES, "margin_above_mean": MARGIN, "cooldown_s": COOLDOWN_S},
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const RATE: f32 = 48_000.0;

    #[test]
    fn clicks_on_silence_are_found_once_each_near_where_they_are() {
        let mut detector = OnsetDetector::new(RATE);
        let mut signal = vec![0.0f32; (RATE * 2.0) as usize];
        let clicks = [0.5f32, 1.0, 1.5];
        for &t in &clicks {
            let start = (t * RATE) as usize;
            for (i, sample) in signal[start..start + 480].iter_mut().enumerate() {
                // A 10 ms burst of a decaying 3 kHz tone.
                let x = i as f32 / RATE;
                *sample = 0.8 * (-x * 400.0).exp() * (std::f32::consts::TAU * 3000.0 * x).sin();
            }
        }
        let mut onsets = Vec::new();
        detector.process(signal.into_iter(), &mut onsets);
        assert_eq!(onsets.len(), clicks.len(), "{onsets:?}");
        for (onset, &t) in onsets.iter().zip(&clicks) {
            assert!(
                (onset.at - t).abs() < 0.03,
                "onset at {} for a click at {t}",
                onset.at
            );
        }
    }

    #[test]
    fn a_steady_tone_gives_no_onsets_after_it_starts_and_silence_none_at_all() {
        let mut detector = OnsetDetector::new(RATE);
        let mut onsets = Vec::new();
        detector.process(std::iter::repeat_n(0.0, (RATE * 0.5) as usize), &mut onsets);
        assert!(onsets.is_empty(), "silence: {onsets:?}");
        let tone = (0..(RATE * 2.0) as usize)
            .map(|i| 0.5 * (std::f32::consts::TAU * 440.0 * i as f32 / RATE).sin());
        detector.process(tone, &mut onsets);
        assert!(onsets.len() <= 1, "a held tone starts once: {onsets:?}");
    }
}
