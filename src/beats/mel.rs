// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 Tyler

//! Live Zero's input, computed as audio arrives: a mono stream at any rate resampled to 22 050 Hz,
//! then a 128-band log-mel frame every 441 samples (50 a second), as torchaudio computes it for
//! the published model (tools/beat-export/README.md, Preprocessing). The committed fixture holds
//! the reference this is tested against.

use realfft::num_complex::Complex;
use realfft::{RealFftPlanner, RealToComplex};
use std::f64::consts::{PI, TAU};
use std::sync::Arc;

pub(super) const SAMPLE_RATE: u32 = 22_050;
pub(super) const HOP: usize = 441;
pub(super) const MELS: usize = 128;
/// Seconds between frames.
pub(super) const FRAME_S: f64 = HOP as f64 / SAMPLE_RATE as f64;
const FFT: usize = 1024;
const MEL_RANGE_HZ: (f64, f64) = (30.0, 11_000.0);
const LOG_MULTIPLIER: f32 = 1000.0;

pub(super) type MelFrame = [f32; MELS];

// The resampler's passband and stopband edges as shares of the lower Nyquist, soxr's HQ values
// (the reference resampler), and its stopband attenuation (dB).
const PASSBAND: f64 = 0.913;
const ATTENUATION_DB: f64 = 100.0;
// Filter phases tabulated between two input samples; between them the taps are interpolated
// linearly, which is about 109 dB below the signal at 256.
const PHASES: usize = 256;

/// A windowed-sinc resampler to 22 050 Hz. Output sample `k` sits exactly at input time
/// `k / 22 050`: the position is kept as a fraction, so nothing drifts however long it runs.
struct Resampler {
    rate: u32,
    // `PHASES + 1` rows of `2 * half` taps.
    table: Vec<f32>,
    half: usize,
    // Input from `half` samples before the next output's left neighbour.
    history: Vec<f32>,
    // The next output's place after that neighbour, in 1/22 050 of an input sample.
    fraction: u32,
}

impl Resampler {
    fn new(rate: u32) -> Self {
        let low = f64::from(rate.min(SAMPLE_RATE));
        let width = (1.0 - PASSBAND) * low * 0.5 / f64::from(rate);
        let cutoff = (1.0 + PASSBAND) * 0.5 * low * 0.5 / f64::from(rate);
        let beta = 0.1102 * (ATTENUATION_DB - 8.7);
        let half = ((ATTENUATION_DB - 7.95) / (14.36 * width) * 0.5).ceil() as usize;
        let mut table = Vec::with_capacity((PHASES + 1) * 2 * half);
        for phase in 0..=PHASES {
            let offset = phase as f64 / PHASES as f64;
            let row = table.len();
            for tap in 0..2 * half {
                let x = tap as f64 - (half as f64 - 1.0) - offset;
                let edge = 1.0 - (x / half as f64).powi(2);
                let window = bessel_i0(beta * edge.max(0.0).sqrt()) / bessel_i0(beta);
                let angle = TAU * cutoff * x;
                let sinc = if x == 0.0 { 1.0 } else { angle.sin() / angle };
                table.push((2.0 * cutoff * sinc * window) as f32);
            }
            // Unity gain at DC for every phase.
            let sum: f32 = table[row..].iter().sum();
            table[row..].iter_mut().for_each(|tap| *tap /= sum);
        }
        Self {
            rate,
            table,
            half,
            history: vec![0.0; half - 1],
            fraction: 0,
        }
    }

    fn push(&mut self, input: &[f32], out: &mut Vec<f32>) {
        if self.rate == SAMPLE_RATE {
            out.extend_from_slice(input);
            return;
        }
        self.history.extend_from_slice(input);
        let taps = 2 * self.half;
        let mut start = 0;
        while start + taps <= self.history.len() {
            let place = self.fraction as f32 / SAMPLE_RATE as f32 * PHASES as f32;
            let row = place as usize;
            let mix = place - row as f32;
            let (a, b) = self.table[row * taps..(row + 2) * taps].split_at(taps);
            out.push(
                self.history[start..start + taps]
                    .iter()
                    .zip(a.iter().zip(b))
                    .map(|(sample, (a, b))| sample * (a + (b - a) * mix))
                    .sum(),
            );
            let next = u64::from(self.fraction) + u64::from(self.rate);
            start += (next / u64::from(SAMPLE_RATE)) as usize;
            self.fraction = (next % u64::from(SAMPLE_RATE)) as u32;
        }
        // Above 22 050 Hz a step can pass the end of what has arrived; it never does by more
        // than the taps kept.
        self.history.drain(..start.min(self.history.len()));
    }
}

/// The modified Bessel function of the first kind, order 0 (the Kaiser window).
fn bessel_i0(x: f64) -> f64 {
    let quarter = x * x / 4.0;
    let (mut term, mut sum) = (1.0, 1.0);
    for k in 1..64 {
        term *= quarter / f64::from(k * k);
        sum += term;
    }
    sum
}

/// Slaney's mel scale: linear to 1 kHz, logarithmic above.
fn hz_to_mel(hz: f64) -> f64 {
    if hz >= 1000.0 {
        15.0 + (hz / 1000.0).ln() * 27.0 / 6.4f64.ln()
    } else {
        hz * 3.0 / 200.0
    }
}

fn mel_to_hz(mel: f64) -> f64 {
    if mel >= 15.0 {
        1000.0 * ((mel - 15.0) * 6.4f64.ln() / 27.0).exp()
    } else {
        mel * 200.0 / 3.0
    }
}

/// Each band's first FFT bin and its triangle's weights from there, unnormalised.
fn mel_filters() -> Vec<(usize, Vec<f32>)> {
    let (low, high) = (hz_to_mel(MEL_RANGE_HZ.0), hz_to_mel(MEL_RANGE_HZ.1));
    let corner = |k: usize| mel_to_hz(low + (high - low) * k as f64 / (MELS + 1) as f64);
    let bin_hz = f64::from(SAMPLE_RATE) / FFT as f64;
    (0..MELS)
        .map(|band| {
            let (left, centre, right) = (corner(band), corner(band + 1), corner(band + 2));
            let weight = |bin: usize| {
                let hz = bin as f64 * bin_hz;
                ((hz - left) / (centre - left)).min((right - hz) / (right - centre))
            };
            let first = (0..=FFT / 2).find(|&bin| weight(bin) > 0.0).unwrap_or(0);
            let weights = (first..=FFT / 2)
                .map(weight)
                .take_while(|&weight| weight > 0.0)
                .map(|weight| weight as f32)
                .collect();
            (first, weights)
        })
        .collect()
}

/// Audio in, log-mel frames out. Frame `n` is centred `n * FRAME_S` seconds into the stream and is
/// ready about 26 ms after that (half a window and the resampler's reach).
pub(super) struct MelStream {
    resampler: Resampler,
    fft: Arc<dyn RealToComplex<f32>>,
    window: Vec<f32>,
    filters: Vec<(usize, Vec<f32>)>,
    // Resampled audio from half a window before the next frame's centre.
    audio: Vec<f32>,
    scratch: Vec<f32>,
    bins: Vec<Complex<f32>>,
    fft_scratch: Vec<Complex<f32>>,
}

impl MelStream {
    /// A stream that starts from silence, for mono audio at `rate` Hz.
    pub(super) fn new(rate: u32) -> Self {
        let fft = RealFftPlanner::<f32>::new().plan_fft_forward(FFT);
        // Periodic Hann, scaled by 1/sqrt(FFT): torch.stft's `normalized`.
        let scale = 1.0 / (FFT as f64).sqrt();
        let window = (0..FFT)
            .map(|n| ((0.5 - 0.5 * (2.0 * PI * n as f64 / FFT as f64).cos()) * scale) as f32)
            .collect();
        Self {
            resampler: Resampler::new(rate),
            window,
            filters: mel_filters(),
            audio: vec![0.0; FFT / 2],
            scratch: vec![0.0; FFT],
            bins: fft.make_output_vec(),
            fft_scratch: fft.make_scratch_vec(),
            fft,
        }
    }

    /// A stream for a clip at 22 050 Hz as the reference frames it: centred, its ends mirrored.
    /// Returns what to push after the clip.
    #[cfg(test)]
    pub(super) fn mirrored(clip: &[f32]) -> (Self, Vec<f32>) {
        let mut stream = Self::new(SAMPLE_RATE);
        stream.audio = (1..=FFT / 2).rev().map(|i| clip[i]).collect();
        let last = clip.len() - 1;
        (stream, (1..=FFT / 2).map(|i| clip[last - i]).collect())
    }

    pub(super) fn push(&mut self, mono: &[f32], mut frame: impl FnMut(&MelFrame)) {
        self.resampler.push(mono, &mut self.audio);
        let mut start = 0;
        while start + FFT <= self.audio.len() {
            let samples = &self.audio[start..start + FFT];
            for ((out, sample), window) in self.scratch.iter_mut().zip(samples).zip(&self.window) {
                *out = sample * window;
            }
            self.fft
                .process_with_scratch(&mut self.scratch, &mut self.bins, &mut self.fft_scratch)
                .expect("buffers made by the plan");
            let mel: MelFrame = std::array::from_fn(|band| {
                let (first, weights) = &self.filters[band];
                let sum: f32 = self.bins[*first..]
                    .iter()
                    .zip(weights)
                    .map(|(bin, weight)| bin.norm() * weight)
                    .sum();
                (LOG_MULTIPLIER * sum).ln_1p()
            });
            frame(&mel);
            start += HOP;
        }
        self.audio.drain(..start);
    }
}

#[cfg(test)]
mod tests {
    use super::super::fixture;
    use super::*;

    #[test]
    fn log_mel_matches_the_reference_on_the_fixture() {
        let audio = fixture::floats("audio_22050.f32");
        let reference = fixture::floats("logmel_512x128.f32");
        let (mut stream, tail) = MelStream::mirrored(&audio);
        let mut frames = Vec::new();
        // In uneven pieces, as capture delivers them.
        for piece in audio.chunks(700).chain([&tail[..]]) {
            stream.push(piece, |frame| frames.extend_from_slice(frame));
        }
        assert_eq!(frames.len(), reference.len());
        let worst = frames
            .iter()
            .zip(&reference)
            .map(|(a, b)| (a - b).abs())
            .fold(0.0, f32::max);
        assert!(worst < 1e-3, "max abs diff {worst}");
    }

    // The RMS of `hz` at `rate` after resampling, against the ideal sine at 22 050 Hz.
    fn resampled(rate: u32, hz: f64) -> (f32, f32) {
        let input: Vec<f32> = (0..rate)
            .map(|n| (TAU * hz * f64::from(n) / f64::from(rate)).sin() as f32)
            .collect();
        let mut resampler = Resampler::new(rate);
        let mut out = Vec::new();
        for piece in input.chunks(331) {
            resampler.push(piece, &mut out);
        }
        assert!(out.len() > 21_900, "{} samples from a second", out.len());
        let rms = |values: &mut dyn Iterator<Item = f32>| {
            (values.map(|v| v * v).sum::<f32>() / 20_000.0).sqrt()
        };
        let ideal = |k: usize| (TAU * hz * k as f64 / f64::from(SAMPLE_RATE)).sin() as f32;
        let middle = 1_000..21_000;
        (
            rms(&mut middle.clone().map(|k| out[k])),
            rms(&mut middle.map(|k| out[k] - ideal(k))),
        )
    }

    #[test]
    fn resampling_keeps_time_and_level_and_rejects_aliases() {
        for rate in [44_100, 48_000, 96_000, 192_000, 48_001] {
            for hz in [50.0, 1_000.0, 9_000.0] {
                let (_, error) = resampled(rate, hz);
                assert!(error < 1e-3, "{rate} Hz, {hz} Hz: error {error}");
            }
            let (level, _) = resampled(rate, 13_000.0);
            assert!(level < 1e-4, "{rate} Hz: 13 kHz aliases at {level}");
        }
    }

    #[test]
    fn frames_come_fifty_a_second_whatever_the_capture_rate() {
        for rate in [44_100u32, 48_000, 192_000] {
            let mut stream = MelStream::new(rate);
            let mut frames = 0;
            for _ in 0..10 {
                stream.push(&vec![0.0; rate as usize], |frame| {
                    assert_eq!(*frame, [0.0; MELS], "digital silence is exactly zero");
                    frames += 1;
                });
            }
            assert!((498..=500).contains(&frames), "{rate}: {frames}");
        }
    }
}
