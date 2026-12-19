// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 Maika Namuo

use crate::util::audio::{BAND_SPLITS_HZ, Channel, flush_denormal_f64};

pub const MAX_AUDIO_CHANNELS: usize = 8;

crate::macros::bounded! {
    #[derive(Eq)]
    pub struct SampleRate(u32) in 1..=768_000;
}

impl SampleRate {
    pub const DEFAULT: Self = Self::must(48_000);

    // Exact: every supported rate is below 2^24.
    pub const fn hz(self) -> f32 {
        self.get() as f32
    }

    // The last complete DSP batch is the interpolation interval for scrolling views.
    pub fn batch_frames(self) -> usize {
        self.frames(256.0 / 48_000.0)
    }

    // Whole frames spanning `seconds`, at least one.
    pub fn frames(self, seconds: f32) -> usize {
        (self.hz() * seconds).round().max(1.0) as usize
    }
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Hash)]
#[cfg_attr(
    not(target_os = "linux"),
    allow(dead_code, reason = "only PipeWire reports these")
)]
pub enum ChannelPosition {
    FrontLeft,
    FrontRight,
    FrontCenter,
    LowFrequency,
    RearLeft,
    RearRight,
    SideLeft,
    SideRight,
    FrontLeftCenter,
    FrontRightCenter,
    RearCenter,
    Mono,
    Aux(u8),
    #[default]
    Unknown,
}

impl ChannelPosition {
    pub const SURROUND: [Self; MAX_AUDIO_CHANNELS] = [
        Self::FrontLeft,
        Self::FrontRight,
        Self::FrontCenter,
        Self::LowFrequency,
        Self::RearLeft,
        Self::RearRight,
        Self::SideLeft,
        Self::SideRight,
    ];

    pub(crate) fn fallback(channels: usize) -> [Self; MAX_AUDIO_CHANNELS] {
        let channels = channels.min(MAX_AUDIO_CHANNELS);
        let mut positions = [Self::Unknown; MAX_AUDIO_CHANNELS];
        positions[..channels].copy_from_slice(&Self::SURROUND[..channels]);
        match channels {
            1 => positions[0] = Self::Mono,
            4 => positions[2..4].copy_from_slice(&[Self::RearLeft, Self::RearRight]),
            5 => positions[3..5].copy_from_slice(&[Self::RearLeft, Self::RearRight]),
            _ => {}
        }
        positions
    }

    pub(crate) fn normalize(
        channels: usize,
        mut positions: [Self; MAX_AUDIO_CHANNELS],
    ) -> [Self; MAX_AUDIO_CHANNELS] {
        positions[channels..].fill(Self::Unknown);
        for index in 0..channels {
            if positions[..index].contains(&positions[index]) {
                positions[index] = Self::Unknown;
            }
        }

        let fallback = Self::fallback(channels);
        for index in 0..channels {
            if positions[index] != Self::Unknown {
                continue;
            }
            positions[index] = std::iter::once(fallback[index])
                .chain(fallback)
                .find(|candidate| {
                    *candidate != Self::Unknown && !positions[..channels].contains(candidate)
                })
                .expect("channel fallback must have an unused position");
        }
        positions
    }

    pub(crate) fn resolve_surrounds(positions: &mut [Self]) {
        // Legacy quad/5.x calls its surround pair RL/RR. Only layouts with
        // SL/SR distinguish those surrounds from the rear pair of 7.x.
        if !positions
            .iter()
            .any(|position| matches!(position, Self::SideLeft | Self::SideRight))
        {
            for position in positions {
                *position = match *position {
                    Self::RearLeft => Self::SideLeft,
                    Self::RearRight => Self::SideRight,
                    other => other,
                };
            }
        }
    }

    /// This position's share of the left and right sides of a stereo downmix.
    pub(crate) fn stereo_weights(self) -> [f32; 2] {
        let half_power = std::f32::consts::FRAC_1_SQRT_2;
        match self {
            Self::FrontLeft | Self::FrontLeftCenter => [1.0, 0.0],
            Self::FrontRight | Self::FrontRightCenter => [0.0, 1.0],
            Self::FrontCenter | Self::RearCenter => [half_power; 2],
            Self::RearLeft | Self::SideLeft => [half_power, 0.0],
            Self::RearRight | Self::SideRight => [0.0, half_power],
            Self::Mono => [1.0; 2],
            Self::LowFrequency | Self::Aux(_) | Self::Unknown => [0.0; 2],
        }
    }
}

/// One to `MAX_AUDIO_CHANNELS` channels, each at a distinct known position.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ChannelLayout {
    channels: usize,
    // Unknown past the last channel.
    positions: [ChannelPosition; MAX_AUDIO_CHANNELS],
}

impl ChannelLayout {
    pub const STEREO: Self = {
        let mut positions = [ChannelPosition::Unknown; MAX_AUDIO_CHANNELS];
        positions[0] = ChannelPosition::FrontLeft;
        positions[1] = ChannelPosition::FrontRight;
        Self {
            channels: 2,
            positions,
        }
    };
    #[cfg_attr(
        not(target_os = "linux"),
        allow(dead_code, reason = "PipeWire's application tap")
    )]
    pub const SURROUND: Self = Self {
        channels: MAX_AUDIO_CHANNELS,
        positions: ChannelPosition::SURROUND,
    };

    pub fn new(channels: usize, positions: [ChannelPosition; MAX_AUDIO_CHANNELS]) -> Option<Self> {
        (1..=MAX_AUDIO_CHANNELS).contains(&channels).then(|| Self {
            channels,
            positions: ChannelPosition::normalize(channels, positions),
        })
    }

    #[cfg_attr(
        not(target_os = "linux"),
        allow(dead_code, reason = "PipeWire's format request")
    )]
    pub fn positions(&self) -> &[ChannelPosition] {
        &self.positions[..self.channels]
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct AudioFormat {
    layout: ChannelLayout,
    sample_rate: SampleRate,
    pub generation: u64,
}

impl AudioFormat {
    pub(crate) fn new(
        channels: usize,
        sample_rate: SampleRate,
        positions: [ChannelPosition; MAX_AUDIO_CHANNELS],
    ) -> Option<Self> {
        ChannelLayout::new(channels, positions).map(|layout| Self::with_layout(layout, sample_rate))
    }

    pub fn with_layout(layout: ChannelLayout, sample_rate: SampleRate) -> Self {
        Self {
            layout,
            sample_rate,
            generation: 0,
        }
    }

    pub(crate) fn fallback(channels: usize, sample_rate: SampleRate) -> Self {
        let positions = ChannelPosition::fallback(channels);
        Self::new(channels, sample_rate, positions).expect("supported channel count")
    }

    pub fn channels(self) -> usize {
        self.layout.channels
    }

    pub fn sample_rate(self) -> SampleRate {
        self.sample_rate
    }

    #[cfg(test)]
    #[cfg_attr(
        not(target_os = "linux"),
        allow(dead_code, reason = "PipeWire's tests")
    )]
    pub fn positions(self) -> [ChannelPosition; MAX_AUDIO_CHANNELS] {
        self.layout.positions
    }

    pub(crate) fn rate(self) -> u64 {
        u64::from(self.sample_rate.get())
    }
}

pub struct AudioBlock<'a> {
    pub samples: &'a [f32],
    pub channels: usize,
    pub sample_rate: SampleRate,
    pub positions: [ChannelPosition; MAX_AUDIO_CHANNELS],
    stereo: [[f32; 2]; MAX_AUDIO_CHANNELS],
    pub(crate) stereo_channels: usize,
}

fn stereo_matrix(
    channels: usize,
    positions: [ChannelPosition; MAX_AUDIO_CHANNELS],
) -> [[f32; 2]; MAX_AUDIO_CHANNELS] {
    let mut matrix = positions.map(ChannelPosition::stereo_weights);
    let populated = |side| {
        matrix[..channels]
            .iter()
            .any(|weights| weights[side] != 0.0)
    };
    match (populated(0), populated(1)) {
        // No channel maps to either side, so take the first two
        (false, false) => {
            matrix[0][0] = 1.0;
            matrix[usize::from(channels > 1)][1] = 1.0;
        }
        (false, true) => matrix
            .iter_mut()
            .for_each(|weights| weights[0] = weights[1]),
        (true, false) => matrix
            .iter_mut()
            .for_each(|weights| weights[1] = weights[0]),
        (true, true) => {}
    }
    matrix
}

impl<'a> AudioBlock<'a> {
    #[cfg(test)]
    pub fn fallback(samples: &'a [f32], channels: usize, sample_rate: SampleRate) -> Self {
        Self::new(samples, AudioFormat::fallback(channels, sample_rate))
    }

    pub fn new(samples: &'a [f32], format: AudioFormat) -> Self {
        let ChannelLayout {
            channels,
            mut positions,
        } = format.layout;
        ChannelPosition::resolve_surrounds(&mut positions[..channels]);
        let stereo_channels = (2..channels.min(samples.len()))
            .rfind(|&channel| {
                samples[channel..]
                    .iter()
                    .step_by(channels)
                    .any(|sample| sample.to_bits() != 0)
            })
            .map_or(channels.min(2), |channel| channel + 1);
        Self {
            samples,
            channels,
            sample_rate: format.sample_rate,
            positions,
            stereo: stereo_matrix(channels, positions),
            stereo_channels,
        }
    }

    fn stereo_matrix(&self) -> &[[f32; 2]] {
        &self.stereo[..self.stereo_channels]
    }

    pub fn frame_count(&self) -> usize {
        self.samples.len() / self.channels
    }

    pub fn duration(&self) -> f32 {
        self.frame_count() as f32 / self.sample_rate.hz()
    }

    // Samples arrive finite, and the frames mixed from them stay so.
    pub fn stereo_frames(
        &self,
    ) -> impl ExactSizeIterator<Item = [f32; 2]> + DoubleEndedIterator + '_ {
        let matrix = self.stereo_matrix();
        let plain = *matrix == [[1.0, 0.0], [0.0, 1.0]];
        self.samples.chunks_exact(self.channels).map(move |frame| {
            if plain {
                return [frame[0], frame[1]];
            }
            // A fold here measured 1.6x the instructions.
            let mut sides = [0.0_f32; 2];
            for (&sample, weights) in frame.iter().zip(matrix) {
                sides[0] += sample * weights[0];
                sides[1] += sample * weights[1];
            }
            sides.map(|side| side.clamp(f32::MIN, f32::MAX))
        })
    }

    pub fn projected_frames(
        &self,
        channel: Channel,
    ) -> impl ExactSizeIterator<Item = f32> + DoubleEndedIterator + '_ {
        self.stereo_frames()
            .map(move |stereo| channel.project(stereo))
    }
}

pub struct RunningMeans<const VALUES: usize, const WINDOWS: usize> {
    ring: Box<[[f32; VALUES]]>,
    capacities: [usize; WINDOWS],
    blocks: Box<[[f64; VALUES]]>,
    partial: [f64; VALUES],
    head: usize,
}

impl<const VALUES: usize, const WINDOWS: usize> RunningMeans<VALUES, WINDOWS> {
    const BLOCK: usize = 16;
    const ZERO: [f64; VALUES] = [0.0; VALUES];

    // Windows start full of silence, which is what precedes a fresh or reset timeline.
    pub fn new(capacities: [usize; WINDOWS]) -> Self {
        let capacities = capacities.map(|capacity| capacity.max(1));
        let len = capacities.iter().copied().max().unwrap_or(1);
        Self {
            ring: vec![[0.0; VALUES]; len].into_boxed_slice(),
            blocks: vec![Self::ZERO; len.div_ceil(Self::BLOCK) * 2].into_boxed_slice(),
            capacities,
            partial: Self::ZERO,
            head: 0,
        }
    }

    // The same history under new windows; samples older than it read as silence.
    pub fn resized(&self, capacities: [usize; WINDOWS]) -> Self {
        let mut resized = Self::new(capacities);
        let (newest, oldest) = self.ring.split_at(self.head);
        let kept = oldest.iter().chain(newest);
        for &values in kept.skip(self.ring.len().saturating_sub(resized.ring.len())) {
            resized.push_nonnegative_finite(values);
        }
        resized
    }

    #[inline]
    pub fn push_nonnegative_finite(&mut self, values: [f32; VALUES]) {
        debug_assert!(
            values
                .iter()
                .all(|value| value.is_finite() && *value >= 0.0)
        );
        self.ring[self.head] = values;
        for (partial, &sample) in self.partial.iter_mut().zip(&values) {
            *partial += f64::from(sample);
        }
        self.flush();
    }

    #[inline]
    fn flush(&mut self) {
        self.head += 1;
        if self.head.is_multiple_of(Self::BLOCK) || self.head == self.ring.len() {
            let mut node = self.blocks.len() / 2 + (self.head - 1) / Self::BLOCK;
            self.blocks[node] = self.partial;
            self.partial = Self::ZERO;
            while node > 1 {
                node /= 2;
                let left = self.blocks[node * 2];
                let right = self.blocks[node * 2 + 1];
                self.blocks[node] = std::array::from_fn(|i| left[i] + right[i]);
            }
        }
        if self.head == self.ring.len() {
            self.head = 0;
        }
    }

    #[inline]
    pub fn mean(&self, window: usize) -> [f64; VALUES] {
        let count = self.capacities[window];
        // Nonnegative samples make this a valid silence shortcut even when
        // the tree still holds the previous contents of the partial block.
        if self.blocks[1] == Self::ZERO && self.partial == Self::ZERO {
            return Self::ZERO;
        }
        let len = self.ring.len();
        let start = (self.head + len - count) % len;
        let end = start + count;
        let mut sum = Self::ZERO;
        for range in [start..end.min(len), 0..end.saturating_sub(len)] {
            let first = range.start.next_multiple_of(Self::BLOCK).min(range.end);
            let last = (range.end / Self::BLOCK * Self::BLOCK).max(first);
            for index in (range.start..first).chain(last..range.end) {
                let samples = self.ring[index];
                sum = std::array::from_fn(|i| sum[i] + f64::from(samples[i]));
            }
            let mut left = self.blocks.len() / 2 + first / Self::BLOCK;
            let mut right = self.blocks.len() / 2 + last / Self::BLOCK;
            while left < right {
                if left % 2 == 1 {
                    sum = std::array::from_fn(|i| sum[i] + self.blocks[left][i]);
                    left += 1;
                }
                if right % 2 == 1 {
                    right -= 1;
                    sum = std::array::from_fn(|i| sum[i] + self.blocks[right][i]);
                }
                left /= 2;
                right /= 2;
            }
        }
        let count = count as f64;
        sum.map(|value| value / count)
    }
}

#[derive(Debug, Clone, Copy)]
struct Biquad {
    b: [f64; 3],
    a: [f64; 2],
    z: [[f64; 2]; 2],
}

impl Biquad {
    fn low_high(sample_rate: f32, frequency: f32) -> [Self; 2] {
        let ratio = (f64::from(frequency) / f64::from(sample_rate)).clamp(1.0e-6, 0.49);
        let (half_sin, half_cos) = (core::f64::consts::PI * ratio).sin_cos();
        let sin = 2.0 * half_sin * half_cos;
        let cos = half_cos.mul_add(half_cos, -half_sin * half_sin);
        let alpha = sin * core::f64::consts::FRAC_1_SQRT_2;
        let inv_a0 = 1.0 / (1.0 + alpha);
        [
            (2.0 * half_sin * half_sin, 1.0),
            (2.0 * half_cos * half_cos, -1.0),
        ]
        .map(|(gain, sign)| Self {
            b: [
                gain * 0.5 * inv_a0,
                gain * inv_a0 * sign,
                gain * 0.5 * inv_a0,
            ],
            a: [-2.0 * cos * inv_a0, (1.0 - alpha) * inv_a0],
            z: [[0.0; 2]; 2],
        })
    }

    #[inline(always)]
    fn process(&mut self, sample: [f32; 2]) -> [f32; 2] {
        let sample = sample.map(f64::from);
        let (b, a) = (self.b, self.a);
        let [z0, z1] = self.z;
        let output: [f64; 2] = std::array::from_fn(|i| b[0] * sample[i] + z0[i]);
        let mut state = [
            std::array::from_fn(|i| b[1] * sample[i] - a[0] * output[i] + z1[i]),
            std::array::from_fn(|i| b[2] * sample[i] - a[1] * output[i]),
        ];
        let output = std::array::from_fn(|channel| {
            if output[channel].abs() <= f64::from(f32::MAX) {
                output[channel] as f32
            } else {
                state[0][channel] = 0.0;
                state[1][channel] = 0.0;
                0.0
            }
        });
        self.z = state;
        output
    }

    fn flush_denormals(&mut self) {
        self.z.iter_mut().flatten().for_each(flush_denormal_f64);
    }

    fn clear(&mut self) {
        self.z = [[0.0; 2]; 2];
    }
}

// Stereo bands split at `BAND_SPLITS_HZ`, each slope `STAGES` Butterworth sections steep.
pub struct ThreeBand<const STAGES: usize> {
    filters: [[Biquad; STAGES]; 4],
}

impl<const STAGES: usize> ThreeBand<STAGES> {
    pub fn new(sample_rate: SampleRate) -> Self {
        Self::with_splits(sample_rate, BAND_SPLITS_HZ)
    }

    // The same bands split at other edges, low to high.
    pub fn with_splits(sample_rate: SampleRate, [low_hz, high_hz]: [f32; 2]) -> Self {
        let [low, above_low] = Biquad::low_high(sample_rate.hz(), low_hz);
        let [mid, high] = Biquad::low_high(sample_rate.hz(), high_hz);
        Self {
            filters: [low, above_low, mid, high].map(|filter| [filter; STAGES]),
        }
    }

    #[inline(always)]
    pub fn process(&mut self, sample: [f32; 2]) -> [[f32; 2]; 3] {
        let process = |stages: &mut [Biquad; STAGES], sample| {
            stages
                .iter_mut()
                .fold(sample, |sample, filter| filter.process(sample))
        };
        let [low, above_low, mid, high] = &mut self.filters;
        let low = process(low, sample);
        let above_low = process(above_low, sample);
        [low, process(mid, above_low), process(high, above_low)]
    }

    pub fn flush_denormals(&mut self) {
        self.filters
            .iter_mut()
            .flatten()
            .for_each(Biquad::flush_denormals);
    }

    pub fn clear(&mut self) {
        self.filters.iter_mut().flatten().for_each(Biquad::clear);
    }
}

/// The twelve pitch classes, C first.
pub const PITCH_CLASSES: usize = 12;
/// The span the chroma listens to (Hz): from the bass's low C up through most melodies'
/// harmonics, above which cymbals and sibilance would only add noise.
pub const CHROMA_RANGE_HZ: (f32, f32) = (65.0, 4_200.0);

/// The energy of each pitch class (C, C#, ... B) in one spectrum. Each bin within
/// `CHROMA_RANGE_HZ` joins the class of its nearest equal-tempered semitone (A = 440 Hz),
/// weighted by its magnitude (the square root of its power), so a loud partial counts without
/// drowning the rest. `db` holds each bin's level at the frequencies in `bins` (Hz); bins at or
/// under `floor_db` are silent.
pub fn chroma(bins: &[f32], db: &[f32], floor_db: f32) -> [f32; PITCH_CLASSES] {
    let mut classes = [0.0; PITCH_CLASSES];
    let (low, high) = CHROMA_RANGE_HZ;
    let end = bins.partition_point(|&f| f <= high).min(db.len());
    let start = bins.partition_point(|&f| f < low).min(end);
    let sounding = bins[start..end]
        .iter()
        .zip(&db[start..end])
        .filter(|&(_, &level)| level > floor_db);
    for (&f, &level) in sounding {
        // Semitones from A, then A is class 9.
        let semitone = (12.0 * (f / 440.0).log2()).round() as i32 + 9;
        classes[semitone.rem_euclid(PITCH_CLASSES as i32) as usize] += 10f32.powf(level / 20.0);
    }
    classes
}

/// The melody's pitch in one frame, and how loud the voice band is against its recent peak.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct MelodyPitch {
    pub hz: f32,
    // The voice band's level over its slowly decaying peak, 0..=1.
    pub loudness: f32,
}

/// A rough melody pitch from a whole mix's magnitude spectrum, as the design prototype takes it:
/// a harmonic sum over candidate fundamentals from MIDI 45 to 81 (110-880 Hz) in quarter-semitone
/// steps. A candidate scores its first six harmonics below 4 kHz, weighted 1/h^0.6, less half the
/// magnitude at 0.5 and 1.5 times itself (so neither its octave below nor its fifth above wins).
/// It counts as a pitch only when the best score stands 2.2 times over the mean score and the voice
/// band (300 Hz-3 kHz) is above 0.18 of its slowly decaying peak.
///
/// From a mix this picks whatever harmonic sound leads; an isolated vocal tracked with YIN or
/// pYIN is the better source, and replaces this one behind `SpectrumState::melody_pitch`.
#[derive(Debug, Clone, Default)]
pub struct MixPitch {
    voice_peak: f32,
    scores: Vec<f32>,
}

impl MixPitch {
    const LOWEST_MIDI: f32 = 45.0;
    const STEPS_PER_SEMITONE: f32 = 4.0;
    const CANDIDATES: usize = 36 * 4 + 1;
    const HARMONICS: usize = 6;
    const HARMONIC_CEILING_HZ: f32 = 4_000.0;
    const HARMONIC_WEIGHT_EXPONENT: f32 = 0.6;
    const NEIGHBOUR_PENALTY: f32 = 0.5;
    const MIN_CONFIDENCE: f32 = 2.2;
    const VOICE_BAND_HZ: (f32, f32) = (300.0, 3_000.0);
    const MIN_LOUDNESS: f32 = 0.18;
    // The prototype's peak decays by this much per animation frame, at 60 frames a second.
    const PEAK_DECAY_PER_FRAME: f32 = 0.997;
    const PROTOTYPE_FPS: f32 = 60.0;

    /// The pitch in the spectrum `db` (dBFS per bin of the evenly spaced `bins`, in Hz; levels at
    /// or below `floor_db` are silence) and `elapsed` seconds after the previous frame, or None
    /// when nothing sings.
    pub fn track(
        &mut self,
        bins: &[f32],
        db: &[f32],
        floor_db: f32,
        elapsed: f32,
    ) -> Option<MelodyPitch> {
        let decay = Self::PEAK_DECAY_PER_FRAME.powf(Self::PROTOTYPE_FPS * elapsed.max(0.0));
        let level = voice_level(bins, db, floor_db, Self::VOICE_BAND_HZ);
        self.voice_peak = (self.voice_peak * decay).max(level);
        let loudness = if self.voice_peak > 0.0 {
            (level / self.voice_peak).min(1.0)
        } else {
            0.0
        };
        let (Some(&first), Some(&second)) = (bins.first(), bins.get(1)) else {
            return None;
        };
        let bin_hz = second - first;
        if loudness <= Self::MIN_LOUDNESS || bin_hz <= 0.0 || db.len() < bins.len() {
            return None;
        }
        // The largest magnitude within half a step of `hz` (at least its nearest bin), so a
        // fundamental between two candidates still finds its upper harmonics.
        let half_step = 2f32.powf(0.5 / (12.0 * Self::STEPS_PER_SEMITONE));
        let last = bins.len() - 1;
        let magnitude = |hz: f32| {
            let bin = |hz: f32| (((hz - first) / bin_hz).round().max(0.0) as usize).min(last);
            db[bin(hz / half_step)..=bin(hz * half_step)]
                .iter()
                .map(|&m| amplitude(m, floor_db))
                .fold(0.0, f32::max)
        };
        self.scores.clear();
        self.scores.extend((0..Self::CANDIDATES).map(|step| {
            let f0 = Self::candidate_hz(step as f32);
            let harmonics: f32 = (1..=Self::HARMONICS)
                .map(|h| (h as f32, h as f32 * f0))
                .take_while(|&(_, hz)| hz < Self::HARMONIC_CEILING_HZ)
                .map(|(h, hz)| magnitude(hz) / h.powf(Self::HARMONIC_WEIGHT_EXPONENT))
                .sum();
            harmonics - Self::NEIGHBOUR_PENALTY * (magnitude(0.5 * f0) + magnitude(1.5 * f0))
        }));
        let scores = &self.scores;
        let (best, &score) = scores
            .iter()
            .enumerate()
            .max_by(|a, b| a.1.total_cmp(b.1))?;
        let mean = scores.iter().sum::<f32>() / scores.len() as f32;
        if score <= 0.0 || (mean > 0.0 && score < Self::MIN_CONFIDENCE * mean) {
            return None;
        }
        // Between the grid's steps: the vertex of a parabola through the best score and its
        // neighbours, so vibrato glides instead of stepping a quarter semitone at a time.
        let offset = match (best.checked_sub(1), scores.get(best + 1)) {
            (Some(below), Some(&above)) => {
                let below = scores[below];
                let curve = below - 2.0 * score + above;
                if curve < 0.0 {
                    (0.5 * (below - above) / curve).clamp(-0.5, 0.5)
                } else {
                    0.0
                }
            }
            _ => 0.0,
        };
        Some(MelodyPitch {
            hz: Self::candidate_hz(best as f32 + offset),
            loudness,
        })
    }

    fn candidate_hz(step: f32) -> f32 {
        let midi = Self::LOWEST_MIDI + step / Self::STEPS_PER_SEMITONE;
        440.0 * 2f32.powf((midi - 69.0) / 12.0)
    }

    pub fn reset(&mut self) {
        self.voice_peak = 0.0;
    }
}

fn amplitude(db: f32, floor_db: f32) -> f32 {
    if db > floor_db {
        10f32.powf(db / 20.0)
    } else {
        0.0
    }
}

// The RMS amplitude over the bins inside `band`.
fn voice_level(bins: &[f32], db: &[f32], floor_db: f32, band: (f32, f32)) -> f32 {
    let (power, count) = bins
        .iter()
        .zip(db)
        .filter(|&(&hz, _)| (band.0..=band.1).contains(&hz))
        .fold((0.0_f64, 0_u32), |(sum, n), (_, &m)| {
            let a = f64::from(amplitude(m, floor_db));
            (sum + a * a, n + 1)
        });
    if count == 0 {
        0.0
    } else {
        (power / f64::from(count)).sqrt() as f32
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const RATE: SampleRate = SampleRate::DEFAULT;

    #[test]
    fn channel_layouts_fill_unknown_and_duplicate_positions_without_collisions() {
        use ChannelPosition::*;

        for (channels, expected) in [
            (1, &[Mono][..]),
            (4, &[FrontLeft, FrontRight, RearLeft, RearRight]),
            (
                6,
                &[
                    FrontLeft,
                    FrontRight,
                    FrontCenter,
                    LowFrequency,
                    RearLeft,
                    RearRight,
                ],
            ),
            (8, &ChannelPosition::SURROUND[..]),
        ] {
            let layout = ChannelLayout::new(channels, [Unknown; MAX_AUDIO_CHANNELS]);
            assert_eq!(layout.unwrap().positions(), expected);
        }

        let mut partial = [Unknown; MAX_AUDIO_CHANNELS];
        partial[..2].copy_from_slice(&[FrontRight, Unknown]);
        let layout = ChannelLayout::new(2, partial).unwrap();
        assert_eq!(layout.positions(), [FrontRight, FrontLeft]);

        partial[..3].copy_from_slice(&[FrontLeft, FrontLeft, FrontRight]);
        let layout = ChannelLayout::new(3, partial).unwrap();
        assert_eq!(layout.positions(), [FrontLeft, FrontCenter, FrontRight]);
    }

    #[test]
    fn stereo_matrix_folds_semantic_channels_and_ignores_lfe() {
        use ChannelPosition::*;

        let samples = [1.0, 2.0, 3.0, 100.0, 4.0, 5.0, 6.0, 7.0];
        let surround = AudioFormat::new(8, RATE, ChannelPosition::SURROUND).unwrap();
        let block = AudioBlock::new(&samples, surround);
        let mixed = block.stereo_frames().next().unwrap();
        let gain = std::f32::consts::FRAC_1_SQRT_2;
        assert_eq!(mixed, [1.0 + gain * 13.0, 2.0 + gain * 15.0]);

        let mut mono = [Unknown; MAX_AUDIO_CHANNELS];
        mono[0] = Mono;
        let mono = AudioBlock::new(&[0.25], AudioFormat::new(1, RATE, mono).unwrap());
        assert_eq!(mono.stereo_matrix()[0], [1.0; 2]);

        let mut unsupported = [Unknown; MAX_AUDIO_CHANNELS];
        unsupported[..2].copy_from_slice(&[LowFrequency, Aux(0)]);
        let unsupported = AudioFormat::new(2, RATE, unsupported).unwrap();
        assert_eq!(
            AudioBlock::new(&[], unsupported).stereo_matrix(),
            &[[1.0, 0.0], [0.0, 1.0]]
        );
    }

    #[test]
    fn nonnegative_running_means_preserve_small_values_after_a_large_value_expires() {
        let mut means = RunningMeans::<3, 1>::new([2]);
        for value in [2.0_f32.powi(53), 1.0, 1.0] {
            means.push_nonnegative_finite([value, value * 2.0, value * 0.25]);
        }
        assert_eq!(means.mean(0), [1.0, 2.0, 0.25]);
    }

    #[test]
    fn windowed_means_match_direct_sums_across_ring_boundaries() {
        for len in [0_usize, 1, 2, 15, 16, 17, 31, 32, 33, 129] {
            let capacities = [len, len / 2, 1, len * 3 / 4];
            let mut means = RunningMeans::<3, 4>::new(capacities);
            let capacities = capacities.map(|capacity| capacity.max(1));
            let len = len.max(1);
            let mut history = std::collections::VecDeque::from(vec![[0.0_f32; 3]; len]);
            for window in 0..4 {
                assert_eq!(means.mean(window), [0.0; 3]);
            }
            for step in 0..len * 4 + 33 {
                // Dyadic values keep sums exact, including independent silent lanes.
                let values = std::array::from_fn(|lane| {
                    if step > len * 3 || (step + lane) % 7 < 3 {
                        0.0
                    } else {
                        ((step * 37 + lane * 13) % 251) as f32 / 256.0
                    }
                });
                means.push_nonnegative_finite(values);
                history.push_back(values);
                history.pop_front();
                let resizes = [len * 2, len / 3, 1, len].map(|capacity| capacity.max(1));
                let resized = means.resized(resizes);
                for (means, capacities) in [(&means, capacities), (&resized, resizes)] {
                    for (window, capacity) in capacities.into_iter().enumerate() {
                        let expected = history
                            .iter()
                            .rev()
                            .take(capacity)
                            .fold([0.0_f64; 3], |acc, values| {
                                std::array::from_fn(|i| acc[i] + f64::from(values[i]))
                            })
                            .map(|sum| sum / capacity as f64);
                        assert_eq!(
                            means.mean(window),
                            expected,
                            "len={len}, step={step}, window={window}"
                        );
                    }
                }
            }
        }
    }

    #[test]
    fn biquad_response_and_clear_are_precise() {
        use rustfft::num_complex::Complex64;
        let filter = Biquad::low_high(768_000.0, 200.0)[0];
        let z = Complex64::from_polar(1.0, -core::f64::consts::TAU * 200.0 / 768_000.0);
        let ([b0, b1, b2], [a1, a2]) = (filter.b, filter.a);
        let magnitude = ((b0 + b1 * z + b2 * z * z) / (1.0 + a1 * z + a2 * z * z)).norm();
        assert!((magnitude - core::f64::consts::FRAC_1_SQRT_2).abs() < 1.0e-9);
        let mut used = Biquad::low_high(48_000.0, 1_000.0)[0];
        let mut fresh = used;
        used.process([1.0, -1.0]);
        used.clear();
        assert_eq!(used.process([0.25, 0.5]), fresh.process([0.25, 0.5]));
    }

    #[test]
    fn chroma_gathers_a_triad_and_its_octaves_into_three_classes() {
        // The spectrum's own grid: a 16 384-point FFT at 48 kHz, every bin at the -120 dB floor.
        let bins: Vec<f32> = (0..8_192).map(|k| k as f32 * 48_000.0 / 16_384.0).collect();
        let mut db = vec![-120.0; bins.len()];
        let mut sound = |hz: f32, level: f32| {
            let nearest = (hz * 16_384.0 / 48_000.0).round() as usize;
            db[nearest] = level;
        };
        // C major in two octaves (C3 E3 G3, C4 E4 G4), plus a cymbal far above the range and a
        // rumble below it, which must not count.
        for hz in [130.81, 164.81, 196.0, 261.63, 329.63, 392.0] {
            sound(hz, -20.0);
        }
        sound(8_000.0, 0.0);
        sound(40.0, 0.0);
        let classes = chroma(&bins, &db, -120.0);
        let amplitude = 10f32.powf(-20.0 / 20.0);
        for (class, &energy) in classes.iter().enumerate() {
            let expected = if [0, 4, 7].contains(&class) {
                2.0 * amplitude
            } else {
                0.0
            };
            assert!((energy - expected).abs() < 1e-6, "class {class}: {energy}");
        }
        // Silence, and mismatched or empty inputs, give nothing.
        assert_eq!(chroma(&bins, &vec![-120.0; bins.len()], -120.0), [0.0; 12]);
        assert_eq!(chroma(&bins, &db[..10], -120.0), [0.0; 12]);
        assert_eq!(chroma(&[], &[], -120.0), [0.0; 12]);
    }

    // Each frame's pitch for `samples` (mono at `RATE`), through the spectrum's own FFT.
    fn pitches(samples: &[f32]) -> Vec<Option<MelodyPitch>> {
        use crate::visuals::spectrum::processor::{SpectrumConfig, SpectrumProcessor};
        let mut processor = SpectrumProcessor::new(SpectrumConfig {
            sample_rate: RATE,
            source: Channel::Left,
            secondary_source: Channel::None,
            ..SpectrumConfig::default()
        });
        let hop = SpectrumConfig::default().hop_size.get();
        let mut pitch = MixPitch::default();
        samples
            .chunks(hop)
            .filter_map(|chunk| {
                let snap = processor.process_block(&AudioBlock::fallback(chunk, 1, RATE))?;
                Some(pitch.track(
                    &snap.frequency_bins,
                    &snap.traces[0][1],
                    snap.floor_db,
                    snap.elapsed,
                ))
            })
            .collect()
    }

    #[test]
    fn mix_pitch_finds_a_harmonic_tone_and_nothing_in_noise() {
        let seconds = 1.5;
        let count = RATE.frames(seconds);
        for f0 in [220.0, 311.0, 587.0] {
            // A sung-like tone: falling harmonics, the second louder than the fundamental.
            let gains = [0.5, 0.7, 0.4, 0.3, 0.2, 0.15, 0.1, 0.05];
            let mut tone = vec![0.0; count];
            for (h, gain) in gains.iter().enumerate() {
                let partial = crate::util::audio::sine_wave(
                    f0 * (h + 1) as f32,
                    RATE.hz(),
                    count,
                    0.1 * gain,
                );
                tone.iter_mut().zip(partial).for_each(|(sum, x)| *sum += x);
            }
            let found = pitches(&tone);
            assert!(found.len() > 10, "{f0} Hz: {} frames", found.len());
            for pitch in &found {
                let hz = pitch.expect("a pitch in every frame").hz;
                let cents = 1200.0 * (hz / f0).log2();
                assert!(
                    cents.abs() < 15.0,
                    "{f0} Hz: found {hz} Hz ({cents:.1} cents)"
                );
            }
        }

        let noise: Vec<f32> = crate::util::audio::white_noise(count)
            .into_iter()
            .map(|x| 0.3 * x)
            .collect();
        let found = pitches(&noise);
        assert!(found.len() > 10);
        assert!(found.iter().all(Option::is_none), "{found:?}");
        assert!(pitches(&vec![0.0; count]).iter().all(Option::is_none));
    }
}
