// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 Maika Namuo

use crate::dsp::{AudioBlock, SampleRate, ThreeBand};
pub(super) use crate::util::audio::BAND_COUNT;
use crate::util::audio::{MAX_DSP_BUFFER_LEN, Seconds, flush_denormal_f64, smoothing_weight};
use crate::util::{Finite, lerp};
use crate::visuals::Configurable;
use std::{collections::VecDeque, sync::Arc};

// Split-band display only; correlation is unscaled.
const BAND_DISPLAY_GAIN: f32 = 0.8;
// Per cloud, including full-band.
const MAX_SNAPSHOT_POINTS: usize = 16_384;

// StereoField (docs/design/desk-deltas.md): its own band edges, the trail behind the window,
// how each band is scaled against its own recent peak, and the loudness that drives the rim.
pub(super) const FIELD_SPLITS_HZ: [f32; 2] = [250.0, 4_000.0];
const FIELD_TRAIL_S: f32 = 0.06;
// The time constant over which a band's (and the window's) remembered peak lets go: about
// the last 8 s.
const FIELD_MEMORY_S: f32 = 8.0;
// A band's recent peak is drawn at this amplitude (0.1's split-band display gain), but never
// gained more than this, so a band that is quiet against its last ~8 s stays quiet.
const FIELD_BAND_TARGET: f32 = BAND_DISPLAY_GAIN;
const FIELD_MAX_GAIN: f32 = 8.0;
const FIELD_LOUDNESS_RISE_S: f32 = 0.03;
const FIELD_LOUDNESS_FALL_S: f32 = 0.3;
// Below this remembered RMS (-80 dBFS) the window is silence, not a quiet passage.
const FIELD_SILENCE_RMS: f32 = 1.0e-4;

// Takens (docs/design/desk-deltas.md, delta 11). On a mono source every StereoField point sits
// on the mid axis: correct, but one vertical line. While the whole mix is mono, the bass band is
// drawn as the delay embedding (m(t), m(t - tau)) of its own mid signal instead of (L, R): a
// tone at f draws an ellipse of width/height tan(pi f tau), a circle at tau = 1/(4f). The mix
// counts as mono once its side power, averaged over TAKENS_AVERAGE_S, stays below
// TAKENS_ENTER_DB re its mid for TAKENS_ENTER_S, and stops as soon as it rises above
// TAKENS_LEAVE_DB; between, the embedding crossfades in over TAKENS_FADE_S. Only the drawn bass
// points change: the correlation, the rim and the other bands keep the real L/R.
//
// The averaging and the levels are for lossy audio: a streamed mono source is not L = R. On a
// YouTube mono/stereo test (Opus) the mono part's side sat 49 dB under its mid in the median
// 21 ms block but 30 dB or less in one block of ten, so a count that restarts at any block above
// the brief's -50 dB never reached 2 s. Averaged over a second, that part sits at -30 to -44 dB
// and its stereo part at -5 to -14; of the owner's fifteen tracks the most mono 2 s held is
// -33 dB, so -40 enters on the first and never on the music.
const TAKENS_ENTER_DB: f32 = -40.0;
const TAKENS_LEAVE_DB: f32 = -25.0;
const TAKENS_ENTER_S: f32 = 2.0;
const TAKENS_AVERAGE_S: f32 = 1.0;
const TAKENS_FADE_S: f32 = 1.0;

crate::macros::default_struct! {
    #[derive(Debug, Clone, Copy)]
    pub struct StereometerConfig {
        pub sample_rate: SampleRate = SampleRate::DEFAULT,
        pub segment_duration: Finite = Finite::must(0.02),
        pub target_sample_count: usize = 2_000,
        pub correlation_window: Seconds = Seconds::must(0.3),
        pub bands: Bands = Bands::Off,
        // StereoField: bands split at `FIELD_SPLITS_HZ`, every sample of the window and its
        // trail, each band scaled against its own last ~8 s, and the window's loudness.
        pub field: bool = false,
        // Takens: the bass's delay embedding while the mix is mono (s); 0 is 0.1.
        pub takens_tau: f32 = 0.0,
    }
}

// What the split bands feed; each level includes the one before.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Bands {
    Off,
    Correlations,
    Points,
}

impl Bands {
    pub fn analyzed(self) -> bool {
        self != Self::Off
    }
}

pub struct StereometerSnapshot {
    pub elapsed: f32,
    pub points: [Arc<[(f32, f32)]>; BAND_COUNT + 1],
    pub correlations: [f32; BAND_COUNT + 1],
    pub field: Option<FieldFrame>,
}

// What StereoField adds to a snapshot. Each band's points (oldest first) end with the newest
// `window` samples; up to `trail` older samples come before them.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct FieldFrame {
    pub window: usize,
    pub trail: usize,
    // The window's RMS against its own last ~8 s, eased (rise 30 ms, fall 300 ms), 0..=1.
    pub loudness: f32,
    // Takens: how far the bass is drawn as its delay embedding (0 the real L/R, 1 embedded).
    pub mono: f32,
}

// Takens: whether the whole mix is mono, with hysteresis, and how far the embedding has faded in.
#[derive(Debug, Clone, Copy, Default, PartialEq)]
struct MonoGate {
    mono: bool,
    below_s: f32,
    blend: f32,
    // The mix's mid and side power per sample, averaged over about TAKENS_AVERAGE_S.
    mid: f64,
    side: f64,
}

impl MonoGate {
    // One block of `frames` samples (`dt` s) whose full mix summed `mid` and `side` power.
    fn update(&mut self, mid: f64, side: f64, frames: usize, dt: f32) {
        // Digital silence says nothing about stereo: hold.
        if mid > 1.0e-12 {
            let weight = f64::from(1.0 - (-dt / TAKENS_AVERAGE_S).exp());
            let frames = frames.max(1) as f64;
            self.mid += (mid / frames - self.mid) * weight;
            self.side += (side / frames - self.side) * weight;
            let side_db = (10.0 * (self.side.max(1.0e-30) / self.mid).log10()) as f32;
            if self.mono {
                self.mono = side_db <= TAKENS_LEAVE_DB;
                self.below_s = 0.0;
            } else if side_db < TAKENS_ENTER_DB {
                self.below_s += dt;
                self.mono = self.below_s >= TAKENS_ENTER_S;
            } else {
                self.below_s = 0.0;
            }
        }
        let step = dt / TAKENS_FADE_S;
        let target = if self.mono { 1.0 } else { 0.0 };
        self.blend += (target - self.blend).clamp(-step, step);
    }
}

// Takens: the bass mid signal's recent past, for m(t - tau).
#[derive(Debug, Clone, Default)]
struct TakensDelay {
    past: VecDeque<f32>,
}

impl TakensDelay {
    // Pushes `m` and returns m(t - delay) (0 until the line has filled).
    fn step(&mut self, m: f32, delay: usize) -> f32 {
        self.past.push_back(m);
        while self.past.len() > delay + 1 {
            self.past.pop_front();
        }
        if self.past.len() == delay + 1 {
            self.past[0]
        } else {
            0.0
        }
    }
}

// One step of a one-pole envelope from `current` toward `target`, `dt` s later: rising with
// `rise`, falling with `fall` (time constants, s), so it behaves the same at any block size.
fn follow(current: f32, target: f32, dt: f32, rise: f32, fall: f32) -> f32 {
    let tau = if target > current { rise } else { fall };
    lerp(current, target, smoothing_weight(dt, tau))
}

// A peak remembered over about the last `FIELD_MEMORY_S`: it jumps to a louder peak and
// relaxes exponentially otherwise.
fn remember_peak(remembered: f32, peak: f32, dt: f32) -> f32 {
    peak.max(remembered * (-dt / FIELD_MEMORY_S).exp())
}

// The gain that draws a band's remembered peak at `FIELD_BAND_TARGET`, capped.
fn field_band_gain(remembered_peak: f32) -> f32 {
    (FIELD_BAND_TARGET / remembered_peak.max(f32::MIN_POSITIVE)).min(FIELD_MAX_GAIN)
}

#[derive(Debug, Clone, Copy, Default)]
struct FieldLevels {
    band_peaks: [f32; BAND_COUNT],
    rms_peak: f32,
    loudness: f32,
}

type BandSplitter = ThreeBand<2>;
type Points = Arc<[(f32, f32)]>;

#[derive(Debug, Clone, Copy, Default)]
struct Correlator {
    moments: [f64; 3],
}

impl Correlator {
    fn update(&mut self, left: f32, right: f32, alpha: f64) {
        let (left, right) = (f64::from(left), f64::from(right));
        let [cross, left_power, right_power] = &mut self.moments;
        *cross = lerp(*cross, left * right, alpha);
        *left_power = lerp(*left_power, left * left, alpha);
        *right_power = lerp(*right_power, right * right, alpha);
    }

    fn value(&self) -> f32 {
        let [cross, left_power, right_power] = self.moments;
        let denom = (left_power * right_power).sqrt();
        if denom <= 1e-12 {
            return 0.0;
        }
        (cross / denom).clamp(-1.0, 1.0) as f32
    }

    fn flush_denormals(&mut self) {
        self.moments.iter_mut().for_each(flush_denormal_f64);
    }
}

pub(super) const FULL_BAND: usize = 0;
pub struct StereometerProcessor {
    config: StereometerConfig,
    histories: [VecDeque<(f32, f32)>; BAND_COUNT + 1],
    band_splitter: BandSplitter,
    correlators: [Correlator; BAND_COUNT + 1],
    silent_frames: usize,
    field: FieldLevels,
    mono: MonoGate,
    takens: TakensDelay,
}

fn band_splitter(config: &StereometerConfig) -> BandSplitter {
    if config.field {
        BandSplitter::with_splits(config.sample_rate, FIELD_SPLITS_HZ)
    } else {
        BandSplitter::new(config.sample_rate)
    }
}

impl StereometerProcessor {
    pub fn new(config: StereometerConfig) -> Self {
        Self {
            histories: Default::default(),
            band_splitter: band_splitter(&config),
            correlators: Default::default(),
            silent_frames: 0,
            field: FieldLevels::default(),
            mono: MonoGate::default(),
            takens: TakensDelay::default(),
            config,
        }
    }

    pub fn reset_audio(&mut self) {
        self.histories.iter_mut().for_each(VecDeque::clear);
        self.band_splitter.clear();
        self.correlators = Default::default();
        self.silent_frames = 0;
        self.field = FieldLevels::default();
        self.mono = MonoGate::default();
        self.takens = TakensDelay::default();
    }

    // Each band's window and trail, every sample, scaled against the band's own last ~8 s;
    // and the window's loudness. `frames` is the window's length.
    fn field_frame(
        &mut self,
        frames: usize,
        trail: usize,
        dt: f32,
    ) -> ([Points; BAND_COUNT], FieldFrame) {
        let levels = &mut self.field;
        let points = std::array::from_fn(|band| {
            let history = &mut self.histories[band + 1];
            if history.len() < frames {
                return Arc::default();
            }
            history.retain_back(frames + trail);
            let data = history.make_contiguous();
            let peak = data[data.len() - frames..]
                .iter()
                .fold(0.0_f32, |peak, &(left, right)| {
                    peak.max(left.abs()).max(right.abs())
                });
            levels.band_peaks[band] = remember_peak(levels.band_peaks[band], peak, dt);
            let gain = field_band_gain(levels.band_peaks[band]);
            data.iter()
                .map(|&(left, right)| (left * gain, right * gain))
                .collect()
        });

        let window = &self.histories[FULL_BAND];
        let window = window.range(window.len() - frames..);
        let power = window
            .map(|&(left, right)| f64::from(left).powi(2) + f64::from(right).powi(2))
            .sum::<f64>()
            / (2 * frames) as f64;
        let rms = power.sqrt() as f32;
        levels.rms_peak = remember_peak(levels.rms_peak, rms, dt);
        let target = if levels.rms_peak > FIELD_SILENCE_RMS {
            (rms / levels.rms_peak).clamp(0.0, 1.0)
        } else {
            0.0
        };
        levels.loudness = follow(
            levels.loudness,
            target,
            dt,
            FIELD_LOUDNESS_RISE_S,
            FIELD_LOUDNESS_FALL_S,
        );
        let frame = FieldFrame {
            window: frames,
            trail,
            loudness: levels.loudness,
            mono: self.mono.blend,
        };
        (points, frame)
    }

    pub fn process_block(&mut self, block: &AudioBlock<'_>) -> Option<StereometerSnapshot> {
        let sample_rate = block.sample_rate;
        self.set_config_field(|config| &mut config.sample_rate, sample_rate);

        let mode = self.config.bands;
        let field = self.config.field;
        let band_gain = if field { 1.0 } else { BAND_DISPLAY_GAIN };
        let frame = sample_rate.hz().recip();
        // A zero window would pin correlation to +/-1.
        let window = self.config.correlation_window.get().max(frame);
        let alpha = f64::from(smoothing_weight(frame, window));
        // Takens: the bass's delay and how far it is embedded, for this block.
        let takens = field && mode == Bands::Points && self.config.takens_tau > 0.0;
        let delay = (self.config.takens_tau * sample_rate.hz()).round() as usize;
        let blend = if takens { self.mono.blend } else { 0.0 };
        let (mut mid_power, mut side_power) = (0.0_f64, 0.0_f64);
        for [left, right] in block.stereo_frames() {
            let (mid, side) = (f64::from(left + right) * 0.5, f64::from(left - right) * 0.5);
            mid_power += mid * mid;
            side_power += side * side;
            self.histories[FULL_BAND].push_back((left, right));
            self.correlators[FULL_BAND].update(left, right, alpha);
            self.silent_frames = if [left, right] == [0.0; 2] {
                self.silent_frames + 1
            } else {
                0
            };

            if mode.analyzed() {
                let bands = self.band_splitter.process([left, right]);
                for (band, ((correlator, history), [left, right])) in self.correlators[1..]
                    .iter_mut()
                    .zip(&mut self.histories[1..])
                    .zip(bands)
                    .enumerate()
                {
                    correlator.update(left, right, alpha);
                    if mode == Bands::Points {
                        // Takens: the bass drawn as (m(t), m(t - tau)), faded in while mono;
                        // the correlator above keeps the real pair.
                        let (left, right) = if takens && band == 0 {
                            let m = (left + right) * 0.5;
                            let past = self.takens.step(m, delay);
                            (lerp(left, m, blend), lerp(right, past, blend))
                        } else {
                            (left, right)
                        };
                        history.push_back((left * band_gain, right * band_gain));
                    }
                }
            }
        }
        self.correlators
            .iter_mut()
            .for_each(Correlator::flush_denormals);
        self.band_splitter.flush_denormals();
        if takens {
            self.mono
                .update(mid_power, side_power, block.frame_count(), block.duration());
        } else {
            self.mono = MonoGate::default();
        }
        // A window of only digital silence holds no signal: its correlation is undefined.
        let silent = self.silent_frames as f32 >= window * sample_rate.hz();

        let frames = sample_rate
            .frames(self.config.segment_duration.get())
            .min(MAX_DSP_BUFFER_LEN);
        if self.histories[FULL_BAND].len() < frames {
            return None;
        }

        let target = self
            .config
            .target_sample_count
            .clamp(1, frames)
            .min(MAX_SNAPSHOT_POINTS);
        let elapsed = block.duration();
        let field = (field && mode == Bands::Points).then(|| {
            let trail = sample_rate
                .frames(FIELD_TRAIL_S)
                .min(MAX_SNAPSHOT_POINTS.saturating_sub(frames));
            self.field_frame(frames.min(MAX_SNAPSHOT_POINTS), trail, elapsed)
        });
        // The field's bands come with their trail; the other clouds are 0.1's window.
        let (mut field_points, field) = field.unzip();
        Some(StereometerSnapshot {
            elapsed,
            points: std::array::from_fn(|index| {
                if let Some(points) = field_points.as_mut().filter(|_| index != FULL_BAND) {
                    return std::mem::take(&mut points[index - 1]);
                }
                let history = &mut self.histories[index];
                if history.len() < frames {
                    return Arc::default();
                }
                history.retain_back(frames);
                if target == 1 {
                    return Arc::from([history[frames - 1]]);
                }
                let data = history.make_contiguous();
                if target == frames {
                    return Arc::from(&*data);
                }
                let scale = (frames - 1) as f64 / (target - 1) as f64;
                (0..target)
                    .map(|i| data[(i as f64 * scale).round() as usize])
                    .collect()
            }),
            // Band correlators hold zero moments, and read 0, while bands are not analyzed.
            correlations: self
                .correlators
                .map(|correlator| if silent { 0.0 } else { correlator.value() }),
            field,
        })
    }
}

impl Configurable for StereometerProcessor {
    type Config = StereometerConfig;

    fn config(&self) -> StereometerConfig {
        self.config
    }

    fn update_config(&mut self, config: StereometerConfig) {
        if self.config.sample_rate != config.sample_rate || self.config.field != config.field {
            *self = Self::new(config);
            return;
        }
        if self.config.bands.analyzed() != config.bands.analyzed() {
            self.band_splitter.clear();
            self.correlators[1..].fill(Correlator::default());
        }
        if config.bands != Bands::Points {
            self.histories[1..].fill_with(VecDeque::new);
        }
        self.config = config;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    // Takens: a processor with StereoField and the given delay, fed `seconds` of a stereo signal
    // `at(t) -> (left, right)` at 48 kHz in 1024-frame blocks; each snapshot's field frame and
    // bass points.
    fn takens_run(
        tau: f32,
        seconds: f32,
        at: impl Fn(f32) -> (f32, f32),
    ) -> Vec<(FieldFrame, Points)> {
        let rate = SampleRate::must(48_000);
        let mut processor = StereometerProcessor::new(StereometerConfig {
            sample_rate: rate,
            bands: Bands::Points,
            field: true,
            takens_tau: tau,
            ..Default::default()
        });
        let block = 1024;
        let mut out = Vec::new();
        let mut n = 0usize;
        while (n as f32) < seconds * 48_000.0 {
            let samples: Vec<f32> = (n..n + block)
                .flat_map(|i| {
                    let (left, right) = at(i as f32 / 48_000.0);
                    [left, right]
                })
                .collect();
            n += block;
            if let Some(snapshot) =
                processor.process_block(&AudioBlock::fallback(&samples, 2, rate))
            {
                out.push((snapshot.field.unwrap(), Arc::clone(&snapshot.points[1])));
            }
        }
        out
    }

    fn tone(f: f32) -> impl Fn(f32) -> (f32, f32) {
        move |t| {
            let v = 0.5 * (std::f32::consts::TAU * f * t).sin();
            (v, v)
        }
    }

    #[test]
    fn takens_at_tau_zero_is_0_1() {
        // A delay that rounds to no samples is the embedding at tau = 0: (m, m), which on a mono
        // source is exactly 0.1's (L, R).
        let off = takens_run(0.0, 4.0, tone(100.0));
        let zero = takens_run(1.0e-7, 4.0, tone(100.0));
        assert!(zero.last().unwrap().0.mono > 0.99, "it entered");
        assert_eq!(off.len(), zero.len());
        for ((_, a), (_, b)) in off.iter().zip(&zero) {
            assert_eq!(a, b);
        }
    }

    #[test]
    fn takens_draws_a_100_hz_tone_as_a_circle_at_2_5_ms() {
        // tan(pi f tau) = tan(pi / 4) = 1: as wide (side) as tall (mid), before any projection.
        let run = takens_run(0.0025, 4.0, tone(100.0));
        let (frame, points) = run.last().unwrap();
        assert!(frame.mono > 0.99, "{}", frame.mono);
        let window = &points[points.len() - frame.window..];
        let rms = |f: &dyn Fn(f32, f32) -> f32| {
            (window.iter().map(|&(l, r)| f(l, r).powi(2)).sum::<f32>() / window.len() as f32).sqrt()
        };
        let side = rms(&|l, r| l - r);
        let mid = rms(&|l, r| l + r);
        assert!((side / mid - 1.0).abs() < 0.05, "side/mid {}", side / mid);
        // And at 1 ms, taller than wide: tan(pi 100 0.001) = 0.32.
        let run = takens_run(0.001, 4.0, tone(100.0));
        let (frame, points) = run.last().unwrap();
        let window = &points[points.len() - frame.window..];
        let ratio = (window.iter().map(|&(l, r)| (l - r).powi(2)).sum::<f32>()
            / window.iter().map(|&(l, r)| (l + r).powi(2)).sum::<f32>())
        .sqrt();
        assert!((ratio - 0.325).abs() < 0.03, "{ratio}");
    }

    #[test]
    fn takens_enters_on_lossy_mono() {
        // A mono tone as a lossy codec returns it: side 55 dB under the mid, and every 250 ms a
        // 21 ms burst of side 32 dB under it (Opus on the owner's mono/stereo test: median -49,
        // one block in ten at -30 or more). No 2 s run of blocks stays under -40 dB, but the
        // second's average does (about -42.5 dB): it enters, and stays in.
        let (quiet, burst) = (
            0.5 * 10f32.powf(-55.0 / 20.0),
            0.5 * 10f32.powf(-32.0 / 20.0),
        );
        let lossy = move |t: f32| {
            let m = 0.5 * (std::f32::consts::TAU * 100.0 * t).sin();
            let level = if (t * 4.0).fract() < 0.084 {
                burst
            } else {
                quiet
            };
            let side = level * (std::f32::consts::TAU * 3_000.0 * t).sin();
            (m + side, m - side)
        };
        let run = takens_run(0.001, 8.0, lossy);
        let first = run
            .iter()
            .position(|(frame, _)| frame.mono > 0.0)
            .expect("it enters");
        assert!(
            run[first..].iter().all(|(frame, _)| frame.mono > 0.0),
            "and stays"
        );
        assert!(run.last().unwrap().0.mono > 0.99);
    }

    #[test]
    fn takens_never_enters_on_stereo() {
        // Two tones a third of a turn apart: side about 5 dB under mid, far from mono.
        let stereo = |t: f32| {
            let w = std::f32::consts::TAU * 100.0 * t;
            (0.5 * w.sin(), 0.5 * (w + 1.0).sin())
        };
        assert!(
            takens_run(0.0025, 6.0, stereo)
                .iter()
                .all(|(frame, _)| frame.mono == 0.0)
        );
    }

    #[test]
    fn takens_does_not_flap_on_a_stereo_track_with_a_mono_intro() {
        // 3 s of mono, then stereo whose side wavers around -20 dB (-16 to -26: above the -25 dB
        // exit, far above a fresh entry's -40 dB): it enters once, leaves once, and stays out.
        let track = |t: f32| {
            let v = 0.5 * (std::f32::consts::TAU * 80.0 * t).sin();
            if t < 3.0 {
                (v, v)
            } else {
                let side = 0.5
                    * 0.1
                    * (1.0 + 0.5 * (t * 3.0).sin())
                    * (std::f32::consts::TAU * 3_000.0 * t).sin();
                (v + side, v - side)
            }
        };
        let states: Vec<bool> = takens_run(0.0025, 12.0, track)
            .iter()
            .map(|(frame, _)| frame.mono > 0.5)
            .collect();
        let flips = states.windows(2).filter(|pair| pair[0] != pair[1]).count();
        assert_eq!(flips, 2, "entered and left once each");
        assert!(!states.last().unwrap());
    }

    const RATE: SampleRate = SampleRate::must(4);

    fn correlation(pairs: &[(f32, f32)]) -> f32 {
        let mut meter = Correlator::default();
        pairs
            .iter()
            .for_each(|&(left, right)| meter.update(left, right, 0.5));
        meter.value()
    }

    fn assert_close(a: f32, b: f32) {
        assert!((a - b).abs() <= 1e-6, "{a} != {b}");
    }

    #[test]
    fn snapshot_downsampling_and_mode_transition_preserve_stereo_pairs() {
        let mut processor = StereometerProcessor::new(StereometerConfig {
            segment_duration: Finite::must(1.0),
            target_sample_count: 2,
            correlation_window: Seconds::must(1.0),
            ..Default::default()
        });
        let samples = [1.0, -1.0, -1.0, 1.0, 1.0, -1.0, -1.0, 1.0];
        for (target_sample_count, expected) in [
            (1, vec![(-1.0, 1.0)]),
            (2, vec![(1.0, -1.0), (-1.0, 1.0)]),
            (3, vec![(1.0, -1.0), (1.0, -1.0), (-1.0, 1.0)]),
            (
                usize::MAX,
                vec![(1.0, -1.0), (-1.0, 1.0), (1.0, -1.0), (-1.0, 1.0)],
            ),
        ] {
            let mut processor = StereometerProcessor::new(StereometerConfig {
                target_sample_count,
                ..processor.config()
            });
            for block in [samples.as_slice(), &samples[..2]] {
                let snapshot = processor
                    .process_block(&AudioBlock::fallback(block, 2, RATE))
                    .unwrap();
                if block.len() == samples.len() {
                    assert_eq!(&*snapshot.points[FULL_BAND], expected);
                } else {
                    assert_eq!(snapshot.points[FULL_BAND].last(), Some(&(1.0, -1.0)));
                }
            }
        }
        for bands in [Bands::Off, Bands::Points] {
            processor.update_config(StereometerConfig {
                bands,
                ..processor.config()
            });
            let snapshot = processor
                .process_block(&AudioBlock::fallback(&samples, 2, RATE))
                .unwrap();
            assert_eq!(&*snapshot.points[FULL_BAND], &[(1.0, -1.0), (-1.0, 1.0)]);
            assert_close(snapshot.correlations[FULL_BAND], -1.0);
            assert!(
                snapshot.points[1..]
                    .iter()
                    .all(|points| points.len() == if bands == Bands::Points { 2 } else { 0 })
            );
        }
        processor.update_config(StereometerConfig {
            bands: Bands::Correlations,
            ..processor.config()
        });
        // A single new frame must retain the full-band history from before the mode change.
        let snapshot = processor
            .process_block(&AudioBlock::fallback(&[1.0, -1.0], 2, RATE))
            .unwrap();
        assert_eq!(&*snapshot.points[FULL_BAND], &[(-1.0, 1.0), (1.0, -1.0)]);
        assert_close(snapshot.correlations[FULL_BAND], -1.0);
        assert!(snapshot.points[1..].iter().all(|points| points.is_empty()));
        processor.reset_audio();
        let snapshot = processor
            .process_block(&AudioBlock::fallback(&[1.0; 4], 1, RATE))
            .unwrap();
        assert_close(snapshot.correlations[FULL_BAND], 1.0);
    }

    #[test]
    fn band_points_match_lr4_response_and_correlations_follow_each_band() {
        let config = StereometerConfig {
            sample_rate: SampleRate::DEFAULT,
            segment_duration: Finite::must(0.1),
            target_sample_count: 4_800,
            bands: Bands::Points,
            ..Default::default()
        };
        let tone = |frequency: f64, frame| {
            (std::f64::consts::TAU * frequency * f64::from(frame) / 48_000.0).sin() as f32
        };
        for frequency in [80.0, 200.0, 500.0, 2_000.0, 5_000.0] {
            let samples: Vec<_> = (0..24_000)
                .flat_map(|frame| {
                    let sample = tone(frequency, frame);
                    [sample, -sample * 0.5]
                })
                .collect();
            let snapshot = StereometerProcessor::new(config)
                .process_block(&AudioBlock::fallback(&samples, 2, SampleRate::DEFAULT))
                .unwrap();
            // Bilinear LR4 amplitude: two cascaded Butterworth sections.
            let warp = |frequency: f64| (std::f64::consts::PI * frequency / 48_000.0).tan();
            let lowpass = |cutoff| 1.0 / (1.0 + (warp(frequency) / warp(cutoff)).powi(4));
            let (low, high) = (lowpass(200.0), lowpass(2_000.0));
            for (band, gain) in [low, (1.0 - low) * high, (1.0 - low) * (1.0 - high)]
                .into_iter()
                .enumerate()
            {
                let points = &snapshot.points[band + 1];
                assert_eq!(points.len(), 4_800);
                let rms = (points
                    .iter()
                    .map(|&(left, _)| f64::from(left).powi(2))
                    .sum::<f64>()
                    / 4_800.0)
                    .sqrt();
                let expected = gain * 0.8 / 2.0_f64.sqrt();
                assert!(
                    (rms - expected).abs() < 1.0e-6,
                    "{frequency} Hz, band {band}: {rms} vs {expected}"
                );
                assert!(
                    points
                        .iter()
                        .all(|&(left, right)| (right + left * 0.5).abs() < 1.0e-6)
                );
            }
        }
        let samples: Vec<_> = (0..48_000)
            .flat_map(|frame| {
                let [low, mid, high] =
                    [80.0, 700.0, 8_000.0].map(|frequency| tone(frequency, frame));
                [low + mid + high, low - mid + high]
            })
            .collect();
        let mut processor = StereometerProcessor::new(StereometerConfig {
            bands: Bands::Correlations,
            ..config
        });
        for bands in [Bands::Correlations, Bands::Points, Bands::Correlations] {
            processor.update_config(StereometerConfig {
                bands,
                ..processor.config()
            });
            let snapshot = processor
                .process_block(&AudioBlock::fallback(&samples, 2, SampleRate::DEFAULT))
                .unwrap();
            for (&actual, expected) in snapshot.correlations[1..].iter().zip([1.0, -1.0, 1.0]) {
                assert!(
                    (actual - expected).abs() < 0.02,
                    "{bands:?}, band correlation: {actual} vs {expected}"
                );
            }
        }
    }

    fn field_config() -> StereometerConfig {
        StereometerConfig {
            bands: Bands::Points,
            field: true,
            ..Default::default()
        }
    }

    // `frames` of a sine at `frequency` and `amplitude` on both channels, from frame `start`.
    fn stereo_tone(frequency: f64, amplitude: f32, start: usize, frames: usize) -> Vec<f32> {
        (start..start + frames)
            .flat_map(|frame| {
                let phase = std::f64::consts::TAU * frequency * frame as f64 / 48_000.0;
                let sample = amplitude * phase.sin() as f32;
                [sample, sample]
            })
            .collect()
    }

    fn band_rms(points: &[(f32, f32)]) -> f64 {
        (points
            .iter()
            .map(|&(left, _)| f64::from(left).powi(2))
            .sum::<f64>()
            / points.len() as f64)
            .sqrt()
    }

    #[test]
    fn field_splits_at_250_hz_and_4_khz() {
        // An LR4 crossover passes half the amplitude to each side at its edge.
        for (frequency, halves) in [(250.0, [0, 1]), (4_000.0, [1, 2])] {
            let mut splitter = BandSplitter::with_splits(SampleRate::DEFAULT, FIELD_SPLITS_HZ);
            let mut bands = [const { Vec::new() }; BAND_COUNT];
            for (frame, &sample) in stereo_tone(frequency, 1.0, 0, 48_000)
                .as_chunks::<2>()
                .0
                .iter()
                .enumerate()
            {
                let split = splitter.process(sample);
                if frame >= 24_000 {
                    for (band, [left, right]) in bands.iter_mut().zip(split) {
                        band.push((left, right));
                    }
                }
            }
            for half in halves {
                let rms = band_rms(&bands[half]);
                let expected = 0.5 / 2.0_f64.sqrt();
                assert!(
                    (rms - expected).abs() < 0.01,
                    "{frequency} Hz, band {half}: {rms} vs {expected}"
                );
            }
        }
    }

    #[test]
    fn field_bands_carry_their_trail_and_are_scaled_against_their_own_peak() {
        let window = SampleRate::DEFAULT.frames(0.02);
        let trail = SampleRate::DEFAULT.frames(FIELD_TRAIL_S);
        for (amplitude, expected_peak) in [(0.2, FIELD_BAND_TARGET), (0.01, 0.01 * FIELD_MAX_GAIN)]
        {
            let mut processor = StereometerProcessor::new(field_config());
            let samples = stereo_tone(1_000.0, amplitude, 0, 48_000);
            let snapshot = processor
                .process_block(&AudioBlock::fallback(&samples, 2, SampleRate::DEFAULT))
                .unwrap();
            let field = snapshot.field.unwrap();
            assert_eq!((field.window, field.trail), (window, trail));
            // 0.1's full-band cloud is untouched.
            assert_eq!(snapshot.points[FULL_BAND].len(), window);
            let mid = &snapshot.points[2];
            assert_eq!(mid.len(), window + trail);
            let peak = mid
                .iter()
                .fold(0.0_f32, |peak, &(left, _)| peak.max(left.abs()));
            assert!(
                (peak - expected_peak).abs() < 0.01 * expected_peak,
                "{amplitude}: {peak} vs {expected_peak}"
            );
        }

        // Off again, the bands are 0.1's split-band window.
        let mut processor = StereometerProcessor::new(field_config());
        processor.update_config(StereometerConfig {
            field: false,
            ..processor.config()
        });
        let samples = stereo_tone(1_000.0, 0.5, 0, 4_800);
        let snapshot = processor
            .process_block(&AudioBlock::fallback(&samples, 2, SampleRate::DEFAULT))
            .unwrap();
        assert!(snapshot.field.is_none());
        assert!(
            snapshot.points[1..]
                .iter()
                .all(|points| points.len() == window)
        );
    }

    #[test]
    fn follow_rises_and_falls_in_one_time_constant_at_any_step() {
        let e = (-1.0_f32).exp();
        let up = follow(0.0, 1.0, 0.03, 0.03, 0.3);
        assert!((up - (1.0 - e)).abs() < 1e-6, "{up}");
        let down = follow(1.0, 0.0, 0.3, 0.03, 0.3);
        assert!((down - e).abs() < 1e-6, "{down}");
        let halves = follow(follow(0.0, 1.0, 0.01, 0.03, 0.3), 1.0, 0.01, 0.03, 0.3);
        assert!((halves - follow(0.0, 1.0, 0.02, 0.03, 0.3)).abs() < 1e-6);
    }

    #[test]
    fn field_loudness_is_the_window_against_its_last_8_s() {
        const BLOCK: usize = 240;
        let mut processor = StereometerProcessor::new(field_config());
        let mut frame = 0;
        let mut run = |processor: &mut StereometerProcessor, amplitude: f32, seconds: f32| {
            let mut loudness = 0.0;
            for _ in 0..(seconds * 48_000.0) as usize / BLOCK {
                let samples = stereo_tone(100.0, amplitude, frame, BLOCK);
                frame += BLOCK;
                if let Some(snapshot) =
                    processor.process_block(&AudioBlock::fallback(&samples, 2, SampleRate::DEFAULT))
                {
                    loudness = snapshot.field.unwrap().loudness;
                }
            }
            loudness
        };
        // A steady tone is as loud as its own recent peak.
        let loud = run(&mut processor, 0.5, 1.0);
        assert!(loud > 0.97, "{loud}");
        // Silence lets go over 300 ms, not at once.
        let after_100_ms = run(&mut processor, 0.0, 0.1);
        assert!((0.6..0.9).contains(&after_100_ms), "{after_100_ms}");
        let settled = run(&mut processor, 0.0, 2.0);
        assert!(settled < 1e-3, "{settled}");
        // 20 dB below what was loud a moment ago reads quiet; after ~30 s it is the new loud.
        let quieter = run(&mut processor, 0.05, 1.0);
        assert!((0.08..0.15).contains(&quieter), "{quieter}");
        let adapted = run(&mut processor, 0.05, 30.0);
        assert!(adapted > 0.97, "{adapted}");
    }

    #[test]
    fn correlator_matches_reference_points() {
        assert_close(correlation(&[(1.0, 1.0), (-1.0, -1.0)]), 1.0);
        assert_close(correlation(&[(1.0, -1.0), (-1.0, 1.0)]), -1.0);
        assert_close(correlation(&[(1.0, 0.25), (-1.0, -0.25)]), 1.0);
        assert_close(correlation(&[(1., 0.), (0., 1.), (-1., 0.), (0., -1.)]), 0.);
        assert_close(correlation(&[(0.0, 0.0)]), 0.0);
    }

    #[test]
    fn overflowing_downmix_leaves_correlation_finite() {
        let mut processor = StereometerProcessor::new(StereometerConfig {
            segment_duration: Finite::must(1.0),
            ..Default::default()
        });
        // Front left and center both feed the left side, so their sum overflows.
        let samples = [[f32::MAX, 0.0, f32::MAX], [0.5; 3], [0.5; 3], [0.5; 3]];
        let snapshot = processor
            .process_block(&AudioBlock::fallback(samples.as_flattened(), 3, RATE))
            .unwrap();
        assert!(snapshot.correlations[FULL_BAND].is_finite());
    }
}
