// SPDX-License-Identifier: GPL-3.0-or-later
//! The oscilloscope's 3-band mode: the selected channel split by Linkwitz-Riley crossovers into
//! bass, mid and treble lanes. Bass and mid stay waveforms, each on its own trigger and window;
//! the treble, too fast to read as a wave, becomes an envelope scrolling over 1.5 s. Every lane has
//! its own automatic gain, reported so the display never misstates a level.

use super::processor::{PeriodEstimator, StableTrigger, downsample_trace, stable_history_frames};
use crate::util::audio::{MAX_DSP_BUFFER_LEN, smoothing_weight};
use std::collections::VecDeque;
use std::sync::Arc;

pub const BANDS: usize = 3;
pub const BASS: usize = 0;
pub const MID: usize = 1;
pub const TREBLE: usize = 2;

/// The treble envelope's attack and release time constants, and the window it scrolls over.
pub const ENVELOPE_ATTACK_S: f32 = 0.003;
pub const ENVELOPE_RELEASE_S: f32 = 0.040;
pub const TREBLE_WINDOW_S: f32 = 1.5;
/// The envelope is kept at this rate (the maximum of each slice), enough for 3 ms attacks.
const ENVELOPE_RATE_HZ: f32 = 1000.0;
/// Points drawn per waveform lane.
const TRACE_POINTS: usize = 1024;

// --- Linkwitz-Riley crossovers ------------------------------------------------------------------

#[derive(Clone, Copy, Debug)]
enum Pass {
    Low,
    High,
    All,
}

/// A biquad (RBJ cookbook) in transposed direct form II, in f64 so deep bass stays exact.
#[derive(Clone, Copy, Debug, Default)]
struct Biquad {
    b: [f64; 3],
    a: [f64; 2],
    z: [f64; 2],
}

impl Biquad {
    fn new(pass: Pass, hz: f64, rate: f64) -> Self {
        let w = std::f64::consts::TAU * hz / rate;
        let (sin, cos) = w.sin_cos();
        let alpha = sin / (2.0 * std::f64::consts::FRAC_1_SQRT_2); // Butterworth Q
        let b = match pass {
            Pass::Low => [(1.0 - cos) / 2.0, 1.0 - cos, (1.0 - cos) / 2.0],
            Pass::High => [(1.0 + cos) / 2.0, -(1.0 + cos), (1.0 + cos) / 2.0],
            Pass::All => [1.0 - alpha, -2.0 * cos, 1.0 + alpha],
        };
        let a0 = 1.0 + alpha;
        Self {
            b: b.map(|v| v / a0),
            a: [-2.0 * cos / a0, (1.0 - alpha) / a0],
            z: [0.0; 2],
        }
    }

    fn process(&mut self, x: f64) -> f64 {
        let y = self.b[0] * x + self.z[0];
        self.z[0] = self.b[1] * x - self.a[0] * y + self.z[1];
        self.z[1] = self.b[2] * x - self.a[1] * y;
        y
    }
}

/// A 4th-order Linkwitz-Riley filter: two identical Butterworth sections.
#[derive(Clone, Copy, Debug, Default)]
struct Lr4([Biquad; 2]);

impl Lr4 {
    fn new(pass: Pass, hz: f64, rate: f64) -> Self {
        Self([Biquad::new(pass, hz, rate); 2])
    }

    fn process(&mut self, x: f64) -> f64 {
        let first = self.0[0].process(x);
        self.0[1].process(first)
    }
}

/// Splits a signal into bass, mid and treble. LR4 low-pass plus high-pass at one frequency is a
/// 2nd-order all-pass, so the bass also passes the upper crossover's all-pass: the three bands then
/// sum to AP(low) x AP(high), flat in magnitude.
#[derive(Clone, Copy, Debug, Default)]
pub struct Crossover {
    bass: Lr4,
    bass_allpass: Biquad,
    upper: Lr4,
    mid: Lr4,
    treble: Lr4,
}

impl Crossover {
    pub fn new(low_hz: f32, high_hz: f32, rate: f32) -> Self {
        let (low, high) = crossover_frequencies(low_hz, high_hz, rate);
        let rate = f64::from(rate);
        Self {
            bass: Lr4::new(Pass::Low, low, rate),
            bass_allpass: Biquad::new(Pass::All, high, rate),
            upper: Lr4::new(Pass::High, low, rate),
            mid: Lr4::new(Pass::Low, high, rate),
            treble: Lr4::new(Pass::High, high, rate),
        }
    }

    pub fn process(&mut self, x: f32) -> [f32; BANDS] {
        let x = f64::from(x);
        let bass = self.bass_allpass.process(self.bass.process(x));
        let upper = self.upper.process(x);
        [bass, self.mid.process(upper), self.treble.process(upper)].map(|v| v as f32)
    }
}

/// Keeps both crossovers inside the band and at least a fifth apart.
fn crossover_frequencies(low_hz: f32, high_hz: f32, rate: f32) -> (f64, f64) {
    let nyquist = f64::from(rate) * 0.45;
    let low = f64::from(low_hz).clamp(20.0, nyquist / 1.5);
    let high = f64::from(high_hz).clamp(low * 1.5, nyquist);
    (low, high)
}

// --- Treble envelope ----------------------------------------------------------------------------

/// A full-wave rectifying envelope follower: one pole, its own time constant for rises and falls.
#[derive(Clone, Copy, Debug)]
pub struct Envelope {
    value: f32,
    attack: f32,
    release: f32,
}

impl Envelope {
    pub fn new(rate: f32, attack_s: f32, release_s: f32) -> Self {
        let coefficient = |seconds: f32| 1.0 - (-1.0 / (seconds * rate).max(1.0)).exp();
        Self {
            value: 0.0,
            attack: coefficient(attack_s),
            release: coefficient(release_s),
        }
    }

    pub fn process(&mut self, x: f32) -> f32 {
        let level = x.abs();
        let coefficient = if level > self.value {
            self.attack
        } else {
            self.release
        };
        self.value += (level - self.value) * coefficient;
        crate::util::audio::flush_denormal_f32(&mut self.value);
        self.value
    }
}

// --- Automatic gain -----------------------------------------------------------------------------

/// A band's automatic gain, smoothed like the backdrop's band gains: the peak it follows rises at
/// once (nothing clips) and relaxes over 1.5 s. The gain is capped, so silence and noise are not
/// blown up: -60 dBFS noise reaches at most -36 dBFS.
#[derive(Clone, Copy, Debug, Default)]
pub struct BandGain {
    peak: f32,
}

impl BandGain {
    pub const TARGET: f32 = 0.8;
    pub const MAX: f32 = 16.0;
    pub const MIN: f32 = 0.25;
    const RELEASE_S: f32 = 1.5;

    pub fn update(&mut self, frame_peak: f32, dt: f32) -> f32 {
        if frame_peak >= self.peak {
            self.peak = frame_peak;
        } else {
            self.peak += (frame_peak - self.peak) * smoothing_weight(dt, Self::RELEASE_S);
        }
        (Self::TARGET / self.peak.max(f32::MIN_POSITIVE)).clamp(Self::MIN, Self::MAX)
    }
}

// --- The band processor -------------------------------------------------------------------------

/// What the band processor is set to; every value is one of OscilloscopeConfig's.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct BandSettings {
    pub sample_rate: f32,
    pub crossover_low: f32,
    pub crossover_high: f32,
    pub bass_window: f32,
    pub mid_window: f32,
    pub auto_gain: bool,
}

/// One frame of the three lanes, gains applied. Waveform lanes are in -1..1, the treble envelope
/// in 0..1.
#[derive(Clone, Debug, Default)]
pub struct BandFrame {
    pub lanes: [Arc<[f32]>; BANDS],
    pub gains: [f32; BANDS],
}

pub struct BandProcessor {
    settings: BandSettings,
    crossover: Crossover,
    envelope: Envelope,
    buffers: [VecDeque<f32>; 2],
    triggers: [StableTrigger; 2],
    gains: [BandGain; BANDS],
    // The envelope at ENVELOPE_RATE_HZ, the newest last, and the slice being reduced.
    treble: VecDeque<f32>,
    slice_max: f32,
    slice_len: usize,
    scratch: Vec<f32>,
}

impl BandProcessor {
    pub fn new(settings: BandSettings) -> Self {
        Self {
            settings,
            crossover: Crossover::new(
                settings.crossover_low,
                settings.crossover_high,
                settings.sample_rate,
            ),
            envelope: Envelope::new(settings.sample_rate, ENVELOPE_ATTACK_S, ENVELOPE_RELEASE_S),
            buffers: Default::default(),
            triggers: Default::default(),
            gains: [BandGain::default(); BANDS],
            treble: VecDeque::new(),
            slice_max: 0.0,
            slice_len: 0,
            scratch: Vec::new(),
        }
    }

    pub fn settings(&self) -> BandSettings {
        self.settings
    }

    /// Feeds one block of the selected channel; returns the lanes once there is enough history.
    pub fn process(
        &mut self,
        samples: impl Iterator<Item = f32>,
        elapsed: f32,
    ) -> Option<BandFrame> {
        let rate = self.settings.sample_rate;
        let slice = (rate / ENVELOPE_RATE_HZ).round().max(1.0) as usize;
        let treble_points = (TREBLE_WINDOW_S * ENVELOPE_RATE_HZ) as usize;
        let max_period = (rate / PeriodEstimator::MIN_HZ).ceil() as usize;
        let windows = [self.settings.bass_window, self.settings.mid_window];
        let history: [usize; 2] = std::array::from_fn(|lane| {
            let frames = window_frames(windows[lane], rate);
            let cycles = self.window_cycles(lane, frames);
            frames
                .max(stable_history_frames(max_period, cycles, rate).0)
                .min(MAX_DSP_BUFFER_LEN)
        });

        for x in samples {
            let [bass, mid, treble] = self.crossover.process(x);
            self.buffers[BASS].push_back(bass);
            self.buffers[MID].push_back(mid);
            let level = self.envelope.process(treble);
            self.slice_max = self.slice_max.max(level);
            self.slice_len += 1;
            if self.slice_len == slice {
                self.treble.push_back(self.slice_max);
                (self.slice_max, self.slice_len) = (0.0, 0);
            }
        }
        for (buffer, &keep) in self.buffers.iter_mut().zip(&history) {
            let excess = buffer.len().saturating_sub(keep);
            buffer.drain(..excess);
        }
        let excess = self.treble.len().saturating_sub(treble_points);
        self.treble.drain(..excess);

        let mut lanes: [Option<Arc<[f32]>>; BANDS] = Default::default();
        let mut peaks = [0.0f32; BANDS];
        for lane in [BASS, MID] {
            let frames = window_frames(windows[lane], rate);
            if self.buffers[lane].len() < frames {
                return None;
            }
            let cycles = self.window_cycles(lane, frames);
            let probe = max_period * 2;
            let data = self.buffers[lane].make_contiguous();
            let capture = self.triggers[lane].capture(data, rate, probe, frames, cycles, elapsed);
            self.scratch.clear();
            downsample_trace(&mut self.scratch, data, capture, TRACE_POINTS);
            peaks[lane] = self.scratch.iter().fold(0.0, |peak, v| peak.max(v.abs()));
            lanes[lane] = Some(Arc::from(self.scratch.as_slice()));
        }
        let treble: Vec<f32> = self.treble.iter().copied().collect();
        peaks[TREBLE] = treble.iter().fold(0.0, |peak: f32, &v| peak.max(v));
        lanes[TREBLE] = Some(Arc::from(treble));

        let gains: [f32; BANDS] = std::array::from_fn(|lane| {
            let gain = self.gains[lane].update(peaks[lane], elapsed);
            if self.settings.auto_gain { gain } else { 1.0 }
        });
        let lanes = std::array::from_fn(|lane| {
            let samples = lanes[lane].take().unwrap_or_default();
            if gains[lane] == 1.0 {
                return samples;
            }
            let (low, high) = if lane == TREBLE {
                (0.0, 1.0)
            } else {
                (-1.0, 1.0)
            };
            samples
                .iter()
                .map(|v| (v * gains[lane]).clamp(low, high))
                .collect()
        });
        Some(BandFrame { lanes, gains })
    }

    /// How many whole cycles of the locked period come nearest to the lane's window, so a
    /// periodic band holds still; before a lock, one. A later beat-locked mode replaces this with
    /// one beat or bar starting at the detected beat.
    fn window_cycles(&self, lane: usize, frames: usize) -> usize {
        self.triggers[lane].locked_period().map_or(1, |period| {
            ((frames as f32 / period).round() as usize).max(1)
        })
    }

    pub fn reset(&mut self) {
        *self = Self::new(self.settings);
    }
}

fn window_frames(seconds: f32, rate: f32) -> usize {
    ((seconds * rate).round() as usize).clamp(16, MAX_DSP_BUFFER_LEN)
}

#[cfg(test)]
mod tests {
    use super::*;

    const RATE: f32 = 48_000.0;

    fn band_signals(signal: &[f32]) -> [Vec<f32>; BANDS] {
        let mut crossover = Crossover::new(200.0, 4000.0, RATE);
        let mut out: [Vec<f32>; BANDS] = Default::default();
        for &x in signal {
            for (band, v) in out.iter_mut().zip(crossover.process(x)) {
                band.push(v);
            }
        }
        out
    }

    fn rms(x: &[f32]) -> f32 {
        (x.iter().map(|v| v * v).sum::<f32>() / x.len() as f32).sqrt()
    }

    #[test]
    fn the_three_bands_sum_flat_in_magnitude() {
        // The impulse response of bass + mid + treble, through an FFT: |H| within 0.1 dB.
        let n = 1 << 16;
        let mut impulse = vec![0.0f32; n];
        impulse[0] = 1.0;
        let [bass, mid, treble] = band_signals(&impulse);
        let sum: Vec<f32> = (0..n).map(|i| bass[i] + mid[i] + treble[i]).collect();
        let mut fft = realfft::RealFftPlanner::<f32>::new();
        let r2c = fft.plan_fft_forward(n);
        let mut input = sum.clone();
        let mut spectrum = r2c.make_output_vec();
        r2c.process(&mut input, &mut spectrum).unwrap();
        let worst = spectrum
            .iter()
            .enumerate()
            .filter(|(k, _)| {
                let hz = *k as f32 * RATE / n as f32;
                (20.0..20_000.0).contains(&hz)
            })
            .map(|(_, c)| (20.0 * c.norm().log10()).abs())
            .fold(0.0f32, f32::max);
        eprintln!("bass + mid + treble, 20 Hz-20 kHz: at most {worst:.5} dB from flat");
        assert!(
            worst < 0.1,
            "summed magnitude strays {worst:.4} dB from flat"
        );
    }

    #[test]
    fn tones_and_noise_bursts_land_in_their_lanes() {
        // 60 Hz + 1 kHz, with a noise burst every 250 ms.
        let n = (RATE * 1.0) as usize;
        let mut seed = 0x2545_f491u32;
        let mut noise = || {
            seed ^= seed << 13;
            seed ^= seed >> 17;
            seed ^= seed << 5;
            seed as f32 / u32::MAX as f32 * 2.0 - 1.0
        };
        let burst = |i: usize| (i % 12_000) < 480; // 10 ms every 250 ms
        let signal: Vec<f32> = (0..n)
            .map(|i| {
                let t = i as f32 / RATE;
                0.4 * (std::f32::consts::TAU * 60.0 * t).sin()
                    + 0.3 * (std::f32::consts::TAU * 1000.0 * t).sin()
                    + if burst(i) { 0.3 * noise() } else { 0.0 }
            })
            .collect();
        let [bass, mid, treble] = band_signals(&signal);
        let settled = 4800..n; // after 100 ms
        let goertzel = |x: &[f32], hz: f32| {
            let w = std::f32::consts::TAU * hz / RATE;
            let (mut re, mut im) = (0.0f32, 0.0f32);
            for (i, &v) in x.iter().enumerate() {
                re += v * (w * i as f32).cos();
                im -= v * (w * i as f32).sin();
            }
            2.0 * (re * re + im * im).sqrt() / x.len() as f32
        };
        let (b, m) = (&bass[settled.clone()], &mid[settled.clone()]);
        // Each tone keeps (nearly) its full amplitude in its own lane and little in the other.
        assert!(
            (goertzel(b, 60.0) - 0.4).abs() < 0.02,
            "60 Hz in bass {}",
            goertzel(b, 60.0)
        );
        assert!(
            goertzel(m, 60.0) < 0.02,
            "60 Hz leaks into mid {}",
            goertzel(m, 60.0)
        );
        assert!(
            (goertzel(m, 1000.0) - 0.3).abs() < 0.02,
            "1 kHz in mid {}",
            goertzel(m, 1000.0)
        );
        assert!(
            goertzel(b, 1000.0) < 0.01,
            "1 kHz leaks into bass {}",
            goertzel(b, 1000.0)
        );
        // The treble is the bursts: loud inside them, near silent between.
        let inside: Vec<f32> = (settled.clone())
            .filter(|&i| burst(i))
            .map(|i| treble[i])
            .collect();
        let between: Vec<f32> = (settled)
            .filter(|&i| (i % 12_000) > 2400) // 40 ms after each burst ends
            .map(|i| treble[i])
            .collect();
        assert!(
            rms(&inside) > 20.0 * rms(&between),
            "bursts {} vs between {}",
            rms(&inside),
            rms(&between)
        );
    }

    #[test]
    fn the_envelope_rises_in_3_ms_and_falls_in_40_ms() {
        let mut envelope = Envelope::new(RATE, ENVELOPE_ATTACK_S, ENVELOPE_RELEASE_S);
        // A full-scale step: one time constant reaches 1 - 1/e.
        let rise = (0..)
            .map(|_| envelope.process(-1.0)) // rectified: the sign does not matter
            .position(|v| v >= 1.0 - (-1.0f32).exp())
            .unwrap() as f32
            / RATE;
        assert!((rise - ENVELOPE_ATTACK_S).abs() < 0.0002, "rise {rise}");
        for _ in 0..(RATE as usize / 10) {
            envelope.process(1.0);
        }
        let fall = (0..)
            .map(|_| envelope.process(0.0))
            .position(|v| v <= (-1.0f32).exp())
            .unwrap() as f32
            / RATE;
        assert!((fall - ENVELOPE_RELEASE_S).abs() < 0.0005, "fall {fall}");
    }

    #[test]
    fn auto_gain_lifts_quiet_bands_but_not_silence_past_its_cap() {
        let mut gain = BandGain::default();
        assert_eq!(gain.update(0.1, 0.01), 8.0);
        // Louder at once: no clipping.
        assert_eq!(gain.update(0.8, 0.01), 1.0);
        // Silence: the peak relaxes, but the gain stops at its cap.
        let mut g = 0.0;
        for _ in 0..1000 {
            g = gain.update(0.0, 0.05);
        }
        assert_eq!(g, BandGain::MAX);
    }

    #[test]
    fn the_band_processor_reports_three_lanes_with_their_gains() {
        let mut processor = BandProcessor::new(BandSettings {
            sample_rate: RATE,
            crossover_low: 200.0,
            crossover_high: 4000.0,
            bass_window: 0.08,
            mid_window: 0.015,
            auto_gain: true,
        });
        let quiet_bass =
            (0..48_000).map(|i| 0.05 * (std::f32::consts::TAU * 60.0 * i as f32 / RATE).sin());
        let frame = processor
            .process(quiet_bass, 1.0)
            .expect("a second of audio is enough history");
        // One second of envelope at 1 kHz, of the 1.5 s window.
        assert_eq!(frame.lanes[TREBLE].len(), 1000);
        // A quiet bass is lifted toward the target, and its lane says by how much.
        assert!(
            frame.gains[BASS] > 10.0 && frame.gains[BASS] <= BandGain::MAX,
            "{:?}",
            frame.gains
        );
        let peak = frame.lanes[BASS].iter().fold(0.0f32, |p, v| p.max(v.abs()));
        assert!(
            (peak - BandGain::TARGET).abs() < 0.1,
            "bass peak after gain {peak}"
        );
    }
}
