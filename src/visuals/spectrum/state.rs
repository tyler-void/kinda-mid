// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 Maika Namuo

use super::afterglow;
use super::processor::{
    SpectrumSnapshot, SpectrumTraceSnapshot, a_weight, tilt_octaves, tilt_span, trace_slots,
};
use super::render;
use super::render::{
    MelodyParams, MelodyThread, RAMP_SIZE, SpectrumParams, cartesian_to_normalized, interpolate,
    line_level_at, normalized_to_cartesian,
};
use crate::dsp::{MelodyPitch, MixPitch, PITCH_CLASSES, chroma};
use crate::persistence::settings::SpectrumSettings;
use crate::util::audio::{Channel, FrequencyScale, WindowKind, fmt_freq, smoothing_weight};
use crate::util::color::{color_to_rgba, with_alpha};
use crate::util::{lerp, set_if_changed};
use crate::visuals::options::{PeakLabelMode, SpectrumDisplayMode, SpectrumWeightingMode};
use crate::visuals::palettes::{
    self,
    spectrum::{SIZE as PALETTE_SIZE, slot},
};
use crate::visuals::render::common::{
    KEYLINE_REFERENCE_HEIGHT, QuarterTurn, fill_rect, fill_vertical_gradient, keyline_width,
    paragraph,
};
use crate::visuals::render::readout::{self, Inspect, Readout};
use iced::advanced::Renderer as _;
use iced::advanced::graphics::text::Paragraph;
use iced::advanced::text::{Paragraph as _, Renderer as _};
use iced::theme::palette::is_dark;
use iced::{Color, Point, Rectangle, Size};
use iced_wgpu::primitive::Renderer as _;
use std::ops::Range;
use std::sync::{Arc, LazyLock};
use std::time::Instant;

const MAX_DB: f32 = 0.0;
// The automatic range's top may rise past 0 dB: a band's level is its summed power, which loud,
// dense music takes above full scale, and a capped top would flatten those peaks.
const AUTO_CEILING_DB: f32 = 24.0;
const MIN_TRACE_POINTS: usize = 2;
// Lower ticks crowd together, and a tick at the 1 Hz edge reads as a bound.
const MIN_GRID_HZ: f32 = 10.0;
const GRID_LABEL_SIZE: f32 = 10.0;
// The share of the plot's height, at the bottom, over which grid lines fade out.
const GRID_FADE: f32 = 0.45;
const GRID_LABEL_GAP: f32 = 6.0;
const GRID_LABEL_PADDING_X: f32 = 4.0;
const GRID_LABEL_PADDING_Y: f32 = 2.0;
const MIN_PEAK_OPACITY: f32 = 0.01;
const PEAK_CARET_HEIGHT: f32 = 5.0;
const PEAK_CARET_GAP: f32 = 3.0;
const PEAK_READOUT_INSET: f32 = 6.0;
const PEAK_FOLLOW_OFFSET: f32 = PEAK_CARET_HEIGHT + 6.0;

#[derive(Default)]
struct PeakLabel {
    readout: Readout,
    marker_pos: [f32; 2],
    label_pos: [f32; 2],
    opacity: f32,
    on_left: bool,
    stacked: bool,
}

type PeakUpdate = (readout::Lines, [f32; 2]);
type GridTick = (f32, bool, Option<Paragraph>);
#[derive(Clone, Copy)]
struct GridLabelLayout {
    tick_index: usize,
    // In the unturned frame.
    bounds: Rectangle,
}
#[derive(Clone, Copy, PartialEq, Eq)]
struct GridLayoutKey {
    bounds: [u32; 4],
    range: [u32; 2],
    scale: FrequencyScale,
    reverse: bool,
    turn: QuarterTurn,
}
type SharedPoints = Arc<Vec<[f32; 2]>>;
static EMPTY_POINTS: LazyLock<SharedPoints> = LazyLock::new(|| Arc::new(Vec::new()));

crate::macros::default_struct! {
    pub(crate) struct SpectrumState {
        settings: SpectrumSettings = SpectrumSettings::default(),
        palette: [Color; PALETTE_SIZE] = palettes::spectrum::COLORS,
        // The share of the widget's height the plot fills; below its floor the curve may keep
        // falling (the stacked layout lets it sink behind the row beneath).
        plot_fraction: f32 = 1.0,
        // The height of the window this visual is in (the keyline scales with it).
        window_height: f32 = KEYLINE_REFERENCE_HEIGHT,
        // Whether it is on the open floor, where the line fades out below the plot's floor.
        open_floor: bool = false,
        // Where the bass, mids and treble sit between the speakers, from the latest snapshot.
        stereo: crate::visuals::stereo_bands::Placement = Default::default(),
        // Bass, mid and treble levels for the backdrop, 0..1 on the displayed level scale.
        voices: [f32; 3] = [0.0; 3],
        // The mids in fine detail for the backdrop's strings, low to high, 0..1 like `voices`.
        mid_detail: [f32; MID_DETAIL] = [0.0; MID_DETAIL],
        // The pitch classes' energies (C first) for the backdrop's chord colours, unsmoothed.
        chroma: [f32; PITCH_CLASSES] = [0.0; PITCH_CLASSES],
        // Each voice's own automatic gain, so it swings fully whatever the mix's loudness.
        gains: [VoiceGain; 3] = [VoiceGain::default(); 3],
        attacks: BassAttack = BassAttack::default(),
        // The theme's `spectrum_line`; `None` draws the main line in the theme's text colour.
        line_color: Option<Color> = None,
        stop_positions: [f32; RAMP_SIZE] = palettes::spectrum::DEFAULT_POSITIONS,
        stop_spreads: [f32; RAMP_SIZE] = [1.0; RAMP_SIZE],
        points: [SharedPoints; 2] = std::array::repeat(Arc::clone(&EMPTY_POINTS)),
        // The buffers shown before `points`, free to refill once their frame is gone.
        spare_points: [SharedPoints; 2] = std::array::repeat(Arc::clone(&EMPTY_POINTS)),
        geometry: crate::visuals::GeometryKey = crate::visuals::GeometryKey::new(),
        peak: Option<PeakLabel> = None,
        tooltip: Readout = Readout::default(),
        pub(in crate::visuals) inspected: bool = false,
        effective_range: Option<(f32, f32)> = None,
        // The dB span drawn from the floor (0) to the top (1): fixed, or followed by `auto_range`.
        db_range: (f32, f32) = (SpectrumSettings::default().floor_db.get(), MAX_DB),
        auto_range: AutoRange = AutoRange::default(),
        // Smooth mode's drawn band levels, per trace, eased by `smooth_rise` / `smooth_fall`.
        eases: [BandEase; 2] = [BandEase::default(), BandEase::default()],
        x_cache_key: (usize, u32, u32, FrequencyScale, bool) =
            (0, 0, 0, FrequencyScale::default(), false),
        x_cache: Vec<f32> = Vec::new(),
        bin_octaves: Vec<f32> = Vec::new(),
        tilt_span: [f32; 2] = [0.0; 2],
        grid_ticks: Vec<GridTick> = Vec::new(),
        grid_labels: Vec<GridLabelLayout> = Vec::new(),
        grid_layout_key: Option<GridLayoutKey> = None,
        // When the line last left the floor with the afterglow on: its glow is still fading.
        afterglow_lit: Option<Instant> = None,
        // MelodyThread: the mix's pitch tracker, the ring of points the melody left on the line,
        // and what the next frame draws of them (None while the option is off).
        mix_pitch: MixPitch = MixPitch::default(),
        thread: MelodyThread = MelodyThread::default(),
        melody: Option<MelodyParams> = None,
    }
}

impl SpectrumState {
    pub fn update_view_settings(
        &mut self,
        settings: &SpectrumSettings,
        snapshot: &SpectrumSnapshot,
    ) {
        self.settings = *settings;
        self.peak = None;
        self.apply_snapshot(snapshot);
    }

    crate::visuals::palette_setter!(spectrum, ramp => geometry);

    /// How loud the bass (30-120 Hz), the mids where voices sit (250 Hz-4 kHz) and the treble
    /// (4-16 kHz) are on the displayed scale: 0 when silent, 1 at the top of the display.
    pub(in crate::visuals) fn voices(&self) -> [f32; 3] {
        self.voices
    }

    /// Where the treble sits between the speakers: -1 hard left .. 1 hard right.
    pub(in crate::visuals) fn treble_pan(&self) -> f32 {
        self.stereo.pan[2]
    }

    /// The mids (250 Hz-4 kHz) at `MID_DETAIL` log-spaced points, low to high, on the same scale.
    pub(in crate::visuals) fn mid_detail(&self) -> [f32; MID_DETAIL] {
        self.mid_detail
    }

    /// The dB span drawn from the plot's floor (0) to its top (1), for offline analysis.
    pub(in crate::visuals) fn db_range_for_analysis(&self) -> [f32; 2] {
        [self.db_range.0, self.db_range.1]
    }

    /// The main curve's points as drawn, x and y in 0..1, for offline analysis.
    pub(in crate::visuals) fn points_for_analysis(&self) -> &[[f32; 2]] {
        &self.points[0]
    }

    /// The energy of each pitch class (C first) in the latest spectrum, from the primary
    /// trace's unweighted levels: what the backdrop's chord estimate listens to.
    pub(in crate::visuals) fn chroma(&self) -> [f32; PITCH_CLASSES] {
        self.chroma
    }

    /// The height of the window this visual is drawn in.
    pub(crate) fn set_window_height(&mut self, height: f32) {
        if (height - self.window_height).abs() > 0.5 {
            self.window_height = height;
            self.geometry.invalidate();
        }
    }

    /// Whether it sits on the open floor: there the line fades out below the plot's floor.
    pub(crate) fn set_open_floor(&mut self, open: bool) {
        if open != self.open_floor {
            self.open_floor = open;
            self.geometry.invalidate();
        }
    }

    /// Lets the curve sink below the plot's floor into the lower `below` share of the widget,
    /// instead of resting on the floor; 0 keeps the plot filling the widget.
    pub(crate) fn set_overflow(&mut self, below: f32) {
        let fraction = (1.0 - below).clamp(0.2, 1.0);
        if (fraction - self.plot_fraction).abs() > f32::EPSILON {
            self.plot_fraction = fraction;
            self.grid_layout_key = None;
            self.geometry.invalidate();
        }
    }

    // The plot on screen: the widget's top part, whose bottom edge is the level floor. The grid,
    // peak label and hover readout all measure against it; only the curve may leave it.
    fn plot_bounds(&self, bounds: Rectangle) -> Rectangle {
        Rectangle {
            height: bounds.height * self.plot_fraction,
            ..bounds
        }
    }

    // How far below the floor, in plot heights, the curve may go.
    fn lowest(&self) -> f32 {
        1.0 - self.plot_fraction.recip()
    }

    pub(in crate::visuals) fn set_line_color(&mut self, color: Option<Color>) {
        if self.line_color != color {
            self.line_color = color;
            self.geometry.invalidate();
        }
    }

    // The afterglow follows the line, so the bar display has none.
    fn afterglow_shown(&self) -> bool {
        self.settings.afterglow && self.settings.display_mode != SpectrumDisplayMode::Bar
    }

    fn turn(&self) -> QuarterTurn {
        QuarterTurn::new(self.settings.rotation)
    }

    fn tilt_at(&self, frequency: f32) -> f32 {
        self.settings.tilt_db.get() * tilt_octaves(self.tilt_span, frequency)
    }

    pub fn reset_audio(&mut self) {
        for points in self.points.iter_mut().chain(&mut self.spare_points) {
            *points = Arc::clone(&EMPTY_POINTS);
        }
        self.effective_range = None;
        self.auto_range = AutoRange::default();
        self.eases = [BandEase::default(), BandEase::default()];
        self.voices = [0.0; 3];
        self.mid_detail = [0.0; MID_DETAIL];
        self.chroma = [0.0; PITCH_CLASSES];
        self.gains = [VoiceGain::default(); 3];
        self.attacks = BassAttack::default();
        self.peak = None;
        self.clear_melody();
        self.geometry.invalidate();
    }

    /// The dB span the traces are drawn in: the fixed floor up to 0 dB, or Easy Effects'
    /// automatic range over the primary trace (the secondary one when it is the only one).
    fn level_range(
        &mut self,
        snap: &SpectrumSnapshot,
        slots: [Option<usize>; 2],
        bands: &[Option<Vec<(f32, f32)>>; 2],
        range: (f32, f32),
    ) -> (f32, f32) {
        let settings = &self.settings;
        let floor = settings.floor_db.get();
        let Some(slot) = (0..2).find(|&slot| slots[slot].is_some()) else {
            return (floor, MAX_DB);
        };
        if !settings.auto_range {
            self.auto_range = AutoRange::default();
            return (floor, MAX_DB);
        }
        let mut levels: Vec<f32> = match &bands[slot] {
            Some(bands) => bands.iter().map(|&(_, db)| db).collect(),
            None => {
                let weighting = [settings.weighting_mode, settings.secondary_weighting_mode][slot];
                let db = trace_db(&snap.traces[slots[slot].unwrap_or(0)], weighting);
                let visible = interior_bins(&snap.frequency_bins, range);
                db[visible.clone()]
                    .iter()
                    .zip(&self.bin_octaves[visible])
                    .map(|(&m, &octaves)| {
                        if m <= snap.floor_db {
                            f32::NEG_INFINITY
                        } else {
                            m + settings.tilt_db.get() * octaves
                        }
                    })
                    .collect()
            }
        };
        let span = settings.auto_range_span_db.get();
        self.auto_range
            .update(&mut levels, snap.elapsed, floor, AUTO_CEILING_DB, span)
    }

    pub fn apply_snapshot(&mut self, snap: &SpectrumSnapshot) {
        const MIN_DISPLAY_RANGE_FACTOR: f32 = 1.02;
        let bins = snap.frequency_bins.as_slice();
        let Some(&max_f) = bins.last() else {
            self.reset_audio();
            return;
        };
        let slots = trace_slots(self.settings.source, self.settings.secondary_source);
        let (min_f, max_f) = display_range(&self.settings, max_f, MIN_DISPLAY_RANGE_FACTOR);
        self.ensure_x_cache(min_f, max_f, bins);
        let weightings = [
            self.settings.weighting_mode,
            self.settings.secondary_weighting_mode,
        ];
        // Smooth mode draws Easy Effects' log-spaced power bands instead of one point per bin.
        let smooth = self.settings.display_mode == SpectrumDisplayMode::Smooth;
        let mut bands: [Option<Vec<(f32, f32)>>; 2] = std::array::from_fn(|slot| {
            let trace = slots[slot].filter(|_| smooth)?;
            Some(band_levels(
                &self.settings,
                bins,
                trace_db(&snap.traces[trace], weightings[slot]),
                snap.floor_db,
                (min_f, max_f),
                self.tilt_span,
            ))
        });
        // Eased before the automatic range, so the scale follows the curve as drawn.
        let ballistics = (
            self.settings.smooth_rise.get(),
            self.settings.smooth_fall.get(),
        );
        for (ease, bands) in self.eases.iter_mut().zip(&mut bands) {
            match bands {
                Some(bands) => ease.apply(
                    bands,
                    snap.elapsed,
                    ballistics,
                    snap.floor_db,
                    self.settings.adaptive_fall,
                ),
                None => *ease = BandEase::default(),
            }
        }
        self.db_range = self.level_range(snap, slots, &bands, (min_f, max_f));
        let trace = slots
            .iter()
            .zip(weightings)
            .find_map(|(slot, weighting)| Some(trace_db(&snap.traces[(*slot)?], weighting)));
        // Each voice is measured against its own recent average and peak, not the display's
        // scale: the scale's top is set by summed bands elsewhere, which squeezed the bass into
        // the bottom third (measured 2026-12-18), and a mix's loudness would move it further.
        let elapsed = snap.elapsed;
        let mut scales = [None; 3];
        self.voices = std::array::from_fn(|i| {
            let voice = trace.and_then(|db| band_db(bins, db, snap.floor_db, VOICES[i]));
            scales[i] = voice.map(|db| self.gains[i].update(db, elapsed));
            voice
                .zip(scales[i])
                .map_or(0.0, |(db, scale)| scale.level(db))
        });
        // The bass also follows its attacks: a sustained 808 holds its level nearly flat (the
        // long FFT window smears each hit to under 1 dB), so level alone kept the wax swollen.
        let attack = trace.map_or(0.0, |db| {
            self.attacks
                .update(bins, db, snap.floor_db, VOICES[0], elapsed)
        });
        self.voices[0] =
            (BASS_LEVEL_WEIGHT * self.voices[0] + BASS_ATTACK_WEIGHT * attack).min(1.0);
        let (low, high) = VOICES[1];
        self.mid_detail = std::array::from_fn(|k| {
            let (Some(db), Some(scale)) = (trace, scales[1]) else {
                return 0.0;
            };
            let f = low * (high / low).powf((k as f32 + 0.5) / MID_DETAIL as f32);
            let m = value_at(bins, db, f);
            if m > snap.floor_db {
                scale.level(m)
            } else {
                0.0
            }
        });
        // Harmony is read unweighted: A-weighting would thin the bass notes that carry the root.
        self.chroma = slots
            .iter()
            .find_map(|slot| Some(trace_db(&snap.traces[(*slot)?], SpectrumWeightingMode::Raw)))
            .map_or([0.0; PITCH_CLASSES], |db| chroma(bins, db, snap.floor_db));
        let (settings, db_range, lowest) = (&self.settings, self.db_range, self.lowest());
        // On the open floor, where the line has faded out below the floor (render's SINK_DEPTH
        // over the plot's height; the widget spans the window), never deeper than it may sink.
        let sunk = self.open_floor.then(|| {
            let depth = render::SINK_DEPTH / (render::REFERENCE_HEIGHT * self.plot_fraction);
            (-depth).max(lowest)
        });

        for ((((points, spare), trace), weighting), bands) in self
            .points
            .iter_mut()
            .zip(&mut self.spare_points)
            .zip(slots)
            .zip(weightings)
            .zip(&bands)
        {
            let Some(trace) = trace else {
                *points = Arc::clone(&EMPTY_POINTS);
                continue;
            };
            // The frame last drawn still holds the points it shows.
            if Arc::strong_count(points) != 1 {
                std::mem::swap(points, spare);
            }
            if Arc::strong_count(points) != 1 || points.capacity() != self.x_cache.len() {
                *points = Arc::new(Vec::with_capacity(self.x_cache.len()));
            }
            let points = Arc::get_mut(points).expect("unshared spectrum geometry");
            points.clear();
            let rest = FloorRest {
                capture: snap.floor_db,
                sunk,
            };
            match bands {
                Some(bands) => build_band_points_into(
                    points,
                    settings,
                    (min_f, max_f),
                    bands,
                    (db_range, lowest),
                    rest,
                ),
                None => build_single_points_into(
                    points,
                    settings,
                    (min_f, max_f),
                    snap,
                    trace_db(&snap.traces[trace], weighting),
                    (&self.x_cache, &self.bin_octaves),
                    (db_range, lowest),
                    rest,
                ),
            }
        }
        let peak = slots[0]
            .filter(|_| settings.peak_label != PeakLabelMode::Off)
            .and_then(|trace| self.build_peak(snap, &snap.traces[trace], min_f, max_f));
        self.effective_range = Some((min_f, max_f));
        self.update_melody(snap, slots, (min_f, max_f));
        self.fade_peak(peak, snap.elapsed);
        self.stereo = snap.stereo;
        // The afterglow draws the primary line; any of it above the floor lights the sky.
        if self.afterglow_shown() && self.points[0].iter().any(|point| point[1] > 0.0) {
            self.afterglow_lit = Some(Instant::now());
        }
        self.geometry.invalidate();
    }

    /// The melody's pitch this frame: the one place MelodyThread takes it from. For now it is
    /// the whole mix's, from the spectrum's own FFT (the raw levels of `trace`); a pitch from an
    /// isolated vocal replaces this body later.
    fn melody_pitch(&mut self, snap: &SpectrumSnapshot, trace: usize) -> Option<MelodyPitch> {
        let db = trace_db(&snap.traces[trace], SpectrumWeightingMode::Raw);
        self.mix_pitch
            .track(&snap.frequency_bins, db, snap.floor_db, snap.elapsed)
    }

    /// Lets the melody drip off the line drawn for the first shown trace: a point where its
    /// pitch meets the line, every frame it sings. The ring keeps the thread falling after.
    fn update_melody(
        &mut self,
        snap: &SpectrumSnapshot,
        slots: [Option<usize>; 2],
        range: (f32, f32),
    ) {
        let settings = &self.settings;
        let drawn = settings.melody_thread && settings.display_mode != SpectrumDisplayMode::Bar;
        let line = (0..2).find(|&slot| self.points[slot].len() >= MIN_TRACE_POINTS);
        let (true, Some(line), Some(trace)) = (drawn, line, line.and_then(|slot| slots[slot]))
        else {
            self.clear_melody();
            return;
        };
        let pitch = self.melody_pitch(snap, trace);
        let settings = &self.settings;
        let smooth = settings.display_mode == SpectrumDisplayMode::Smooth;
        let (x_of, points) = (view_x(settings, range), &self.points[line]);
        let on_line = |x: f32| Some([x, line_level_at(points, x, smooth)?]);
        let drop = pitch
            .filter(|pitch| (range.0..=range.1).contains(&pitch.hz))
            .and_then(|pitch| Some((on_line(x_of(pitch.hz))?, pitch.loudness)));
        self.thread.advance(snap.elapsed, drop);
        let bead = self
            .thread
            .bead()
            .and_then(|(x, loudness)| Some((on_line(x)?, loudness)));
        self.melody = Some(MelodyParams {
            points: Arc::new(self.thread.points().copied().collect()),
            bead,
        });
    }

    fn clear_melody(&mut self) {
        self.thread.clear();
        self.mix_pitch.reset();
        self.melody = None;
    }

    fn ensure_x_cache(&mut self, min_f: f32, max_f: f32, bins: &[f32]) {
        let settings = &self.settings;
        let key = (
            bins.len(),
            min_f.to_bits(),
            max_f.to_bits(),
            settings.frequency_scale,
            settings.reverse_frequency,
        );
        if self.x_cache_key == key {
            return;
        }

        let range = (min_f, max_f);
        let interior = bins[interior_bins(bins, range)].iter().copied();
        self.x_cache.clear();
        self.x_cache.extend(
            std::iter::once(min_f)
                .chain(interior)
                .chain([max_f])
                .map(view_x(settings, range)),
        );
        self.tilt_span = tilt_span(bins);
        self.bin_octaves.clear();
        self.bin_octaves
            .extend(bins.iter().map(|&bin| tilt_octaves(self.tilt_span, bin)));
        self.grid_ticks.clear();
        // Ticks start at the displayed minimum, which `min_frequency` can raise above 10 Hz.
        let lowest = min_f.max(MIN_GRID_HZ);
        let exponents = lowest.log10().floor() as i32..=max_f.log10().ceil() as i32;
        self.grid_ticks.extend(
            exponents
                .flat_map(|exponent| {
                    let base = 10f32.powi(exponent);
                    (1..10).map(move |multiplier| (base * multiplier as f32, multiplier))
                })
                .filter(|(frequency, _)| (lowest..=max_f).contains(frequency))
                .map(|(frequency, multiplier)| {
                    let label = matches!(multiplier, 1 | 2 | 5).then(|| {
                        paragraph(&fmt_freq(frequency, ""), GRID_LABEL_SIZE, Size::INFINITE)
                    });
                    (frequency, multiplier == 1, label)
                }),
        );
        self.x_cache_key = key;
    }

    fn layout_grid_labels(&mut self, bounds: Rectangle, range: (f32, f32)) {
        let key = GridLayoutKey {
            bounds: [bounds.x, bounds.y, bounds.width, bounds.height].map(f32::to_bits),
            range: [range.0.to_bits(), range.1.to_bits()],
            scale: self.settings.frequency_scale,
            reverse: self.settings.reverse_frequency,
            turn: self.turn(),
        };
        if !set_if_changed(&mut self.grid_layout_key, Some(key)) {
            return;
        }
        self.grid_labels.clear();
        if bounds.width <= 0.0 || bounds.height <= 0.0 {
            return;
        }

        // Labels are laid out in the unturned frame and turned when drawn.
        let turn = self.turn();
        let settings = &self.settings;
        let frame = turn.frame(bounds);
        let label_y = frame.y + GRID_LABEL_GAP;
        let min_label_x = frame.x + GRID_LABEL_GAP;
        let ticks = &self.grid_ticks;
        let labels = &mut self.grid_labels;
        let x_of = view_x(settings, range);
        let mut layout_tick = |(tick_index, tick): (usize, &GridTick)| {
            let (frequency, major, Some(text)) = tick else {
                return;
            };
            let x = frame.x + frame.width * x_of(*frequency);
            let text_bounds = text.min_bounds();
            let label_size = turn.frame_size(Size::new(
                text_bounds.width + GRID_LABEL_PADDING_X * 2.0,
                text_bounds.height + GRID_LABEL_PADDING_Y * 2.0,
            ));
            let max_label_x =
                (frame.x + frame.width - GRID_LABEL_GAP - label_size.width).max(min_label_x);
            let label_x = (x - label_size.width * 0.5).clamp(min_label_x, max_label_x);
            // Placed labels are in frame order, so only a suffix can overlap.
            let keep = labels.partition_point(|placed| {
                placed.bounds.x + placed.bounds.width + GRID_LABEL_GAP <= label_x
            });
            // Decade labels evict overlapping 2x/5x labels; anything else yields.
            let overlapped = &labels[keep..];
            if !overlapped.is_empty()
                && (!major || overlapped.iter().any(|placed| ticks[placed.tick_index].1))
            {
                return;
            }
            labels.truncate(keep);
            labels.push(GridLabelLayout {
                tick_index,
                bounds: Rectangle::new(Point::new(label_x, label_y), label_size),
            });
        };
        if settings.reverse_frequency {
            ticks.iter().enumerate().rev().for_each(&mut layout_tick);
        } else {
            ticks.iter().enumerate().for_each(layout_tick);
        }
    }

    fn build_peak(
        &self,
        snap: &SpectrumSnapshot,
        trace: &SpectrumTraceSnapshot,
        min_f: f32,
        max_f: f32,
    ) -> Option<PeakUpdate> {
        const MIN_NORMALIZED_LEVEL: f32 = 0.08;
        let bins = &snap.frequency_bins;
        let weighting = self.settings.weighting_mode;
        let db = trace_db(trace, weighting);
        let (bin, range) = peak_bin(bins, db, min_f, max_f)?;
        if db[bin] <= snap.floor_db {
            return None;
        }
        // Weighting would skew the window's shape, so interpolate the raw trace and weight after.
        let raw = trace_db(trace, SpectrumWeightingMode::Raw);
        let (f, mut m) = interpolated_peak(bins, raw, bin, range, self.settings.window);
        if weighting == SpectrumWeightingMode::AWeighted {
            m += a_weight(f);
        }
        let x = view_x(&self.settings, (min_f, max_f))(f);
        // peak and level are measured un-tilted on purpose.
        let y = level(m + self.tilt_at(f), self.db_range);
        if y < MIN_NORMALIZED_LEVEL {
            return None;
        }
        Some((level_lines(f, m, weighting)?, [x, y]))
    }

    // The frequency and un-tilted level drawn at `cursor`.
    fn point_at(&self, cursor: Point, bounds: Rectangle) -> Option<(f32, f32)> {
        let (min_f, max_f) = self.effective_range?;
        let (settings, turn) = (&self.settings, self.turn());
        let [x, y] = cartesian_to_normalized(turn.frame(bounds), turn.to_frame(bounds, cursor));
        let x = orient(settings, x);
        let frequency = settings.frequency_scale.freq_at(min_f, max_f, x);
        let db = lerp(self.db_range.0, self.db_range.1, y) - self.tilt_at(frequency);
        Some((frequency, db))
    }

    fn inspection_lines(&self, cursor: Point, bounds: Rectangle) -> Option<readout::Lines> {
        let (frequency, db) = self.point_at(cursor, bounds)?;
        let settings = &self.settings;
        // In the unit the peak label uses, or the secondary trace's when it is the only one.
        let weighting = if settings.source != Channel::None {
            settings.weighting_mode
        } else {
            settings.secondary_weighting_mode
        };
        level_lines(frequency, db, weighting)
    }

    fn fade_peak(&mut self, incoming: Option<PeakUpdate>, elapsed: f32) {
        const POSITION_TRACKING: f32 = 0.1;
        const FADE_IN: f32 = 0.05;
        const FADE_OUT: f32 = 0.17;
        match (incoming, &mut self.peak) {
            (Some((text, position)), peak) => {
                let peak = peak.get_or_insert_with(|| PeakLabel {
                    label_pos: position,
                    opacity: 1.0,
                    ..Default::default()
                });
                peak.readout.update(&text);
                let tracking = smoothing_weight(elapsed, POSITION_TRACKING);
                peak.label_pos =
                    std::array::from_fn(|i| lerp(peak.label_pos[i], position[i], tracking));
                peak.marker_pos = position;
                peak.opacity = lerp(peak.opacity, 1.0, smoothing_weight(elapsed, FADE_IN)).min(1.0);
            }
            (None, Some(peak)) => {
                peak.opacity *= 1.0 - smoothing_weight(elapsed, FADE_OUT);
                if peak.opacity < MIN_PEAK_OPACITY {
                    self.peak = None;
                }
            }
            (None, None) => {}
        }
    }

    fn grid_label_band(&self) -> f32 {
        let labels = self.grid_labels.iter().filter(|_| self.settings.show_grid);
        labels
            .map(|label| GRID_LABEL_GAP + label.bounds.height)
            .fold(0.0, f32::max)
    }

    fn place_peak(&mut self, bounds: Rectangle) -> Option<PeakLayout> {
        const MIN_VIEW_SIZE: f32 = 8.0;
        let (turn, band) = (self.turn(), self.grid_label_band());
        let follows = self.settings.peak_label == PeakLabelMode::Follow;
        let shown = self.points[0].len() >= MIN_TRACE_POINTS
            && bounds.width.min(bounds.height) >= MIN_VIEW_SIZE;
        let peak = self.peak.as_mut().filter(|_| shown)?;
        let frame = turn.frame(bounds);
        let (x, y) = normalized_to_cartesian(frame, peak.marker_pos);
        let top = (y - PEAK_CARET_GAP - PEAK_CARET_HEIGHT).floor();
        let caret = Point::new(x.floor(), top.max(frame.y + 1.0));
        let pane = if follows {
            peak.follow(bounds, turn)
        } else {
            peak.dock(bounds, turn, band, caret)
        };
        Some(PeakLayout { pane, caret })
    }

    pub(in crate::visuals) fn ignores_audio(&self) -> bool {
        trace_slots(self.settings.source, self.settings.secondary_source) == [None; 2]
    }

    pub(in crate::visuals) fn is_quiescent(&self) -> bool {
        let quiet = self
            .points
            .iter()
            .all(|points| points.iter().all(|point| point[1] == 0.0));
        // The afterglow keeps fading after the line falls silent, and a thread still falling
        // keeps the frames coming, though the music has gone quiet.
        let glowing =
            self.afterglow_shown() && afterglow::glowing(self.afterglow_lit, Instant::now());
        self.ignores_audio()
            || (self.effective_range.is_some()
                && self.peak.is_none()
                && quiet
                && !glowing
                && self.thread.is_empty())
    }

    /// The line's band colours: the scope's section edges (250 Hz, 4 kHz) placed on this
    /// spectrum's own axis (its scale, range and direction), the colours in left-to-right order.
    fn band_colours(&self) -> Option<render::BandColours> {
        let (min_f, max_f) = self.effective_range?;
        let settings = &self.settings;
        let (low, high) = crate::visuals::oscilloscope::styles::SEGMENT_EDGES;
        // freq_at is monotonic in x for every scale, so bisect for each edge.
        let x_of = |hz: f32| {
            let (mut lo, mut hi) = (0.0_f32, 1.0_f32);
            for _ in 0..32 {
                let mid = 0.5 * (lo + hi);
                if settings.frequency_scale.freq_at(min_f, max_f, mid) < hz {
                    lo = mid;
                } else {
                    hi = mid;
                }
            }
            orient(settings, 0.5 * (lo + hi))
        };
        let mut colors = palettes::BAND_COLORS.map(color_to_rgba);
        let mut edges = [x_of(low), x_of(high)];
        if settings.reverse_frequency {
            colors.reverse();
            edges.reverse();
        }
        Some(render::BandColours { edges, colors })
    }

    fn visual_params(&self, bounds: Rectangle, theme: &iced::Theme) -> Option<SpectrumParams> {
        const AUXILIARY_LINE_ALPHA: f32 = 0.32;
        let settings = &self.settings;
        let [mut primary, mut secondary] = self.points.each_ref().map(|points| {
            let visible = points.len() >= MIN_TRACE_POINTS;
            Arc::clone(if visible { points } else { &EMPTY_POINTS })
        });
        if primary.is_empty() && secondary.is_empty() {
            return None;
        }
        if settings.display_mode == SpectrumDisplayMode::Bar && primary.is_empty() {
            std::mem::swap(&mut primary, &mut secondary);
        }

        let theme_palette = theme.extended_palette();
        let primary_color = self
            .line_color
            .unwrap_or(theme_palette.background.base.text);
        let secondary_color = theme_palette.secondary.weak.text;

        Some(SpectrumParams {
            bounds,
            normalized_points: primary,
            secondary_points: secondary,
            geometry: self.geometry,
            line_color: color_to_rgba(with_alpha(primary_color, 0.92)),
            secondary_line_color: color_to_rgba(with_alpha(secondary_color, AUXILIARY_LINE_ALPHA)),
            ramp: std::array::from_fn(|i| color_to_rgba(self.palette[i])),
            stop_positions: self.stop_positions,
            stop_spreads: self.stop_spreads,
            display_mode: settings.display_mode,
            turn: self.turn(),
            bar_count: settings.bar_count,
            bar_gap: settings.bar_gap.get(),
            line_width: settings.line_width.get().clamp(LINE_WIDTH.0, LINE_WIDTH.1),
            keyline: settings
                .keyline
                .then(|| keyline_width(render::KEYLINE_WIDTH, self.window_height)),
            plot_fraction: self.plot_fraction,
            afterglow: self.afterglow_shown(),
            sink_fade: self.open_floor,
            band_colours: (settings.band_colours
                && settings.display_mode != SpectrumDisplayMode::Bar)
                .then(|| self.band_colours())
                .flatten(),
            melody: self.melody.clone(),
        })
    }
}

crate::visuals::visualization_widget!(Spectrum<Message>, SpectrumState, {
    crate::macros::widget_method!(state Inspect);

    crate::macros::widget_method!(update Message; _this; tree, event, layout, cursor, _, _, shell, _ => {
        if tree.state.downcast_mut::<Inspect>().update(event, cursor, layout.bounds()) {
            shell.request_redraw();
        }
    });

    crate::macros::widget_method!(draw this; tree, r, th, _, layout, cursor, _ => {
        let widget = layout.bounds();
        let mut state = this.state.borrow_mut();
        let b = state.plot_bounds(widget);
        let inspection = tree.state.downcast_ref::<Inspect>().position(cursor, b);
        state.inspected = inspection.is_some();
        let grid_range = state.effective_range.filter(|_| state.settings.show_grid);
        if let Some(range) = grid_range {
            state.layout_grid_labels(b, range);
        }

        if let Some(params) = state.visual_params(widget, th) {
            let peak_layout = state.place_peak(b).filter(|_| inspection.is_none());
            if let Some(range) = grid_range {
                r.with_layer(b, |r| {
                    draw_grid_lines(r, th, b, range, &state);
                    draw_grid_labels(r, th, b, &state);
                });
            }
            r.with_layer(widget, |r| r.draw_primitive(widget, params));
            if let Some((peak, layout)) = state.peak.as_ref().zip(peak_layout) {
                let peak_color = state.palette[slot::PEAK];
                let turn = state.turn();
                r.with_layer(b, |r| draw_peak(r, th, b, turn, peak, layout, peak_color));
            }
        }
        if let Some(point) = inspection {
            let lines = state.inspection_lines(point, b);
            state.tooltip.draw_inspection(r, th, lines, b, b, point);
        }
    });

    crate::macros::widget_method!(mouse_interaction _this; tree, layout, cursor, _, _ => {
        tree.state.downcast_ref::<Inspect>().interaction(cursor, layout.bounds())
    });
});

fn value_at(bins: &[f32], mags: &[f32], f: f32) -> f32 {
    let next = bins.partition_point(|&bin| bin < f);
    interpolate(f, next, bins.len(), |i| [bins[i], mags[i]])
}

fn peak_bin(bins: &[f32], db: &[f32], min_f: f32, max_f: f32) -> Option<(usize, Range<usize>)> {
    let range = bins.partition_point(|&f| f < min_f).max(1)
        ..bins.partition_point(|&f| f <= max_f).min(bins.len() - 1);
    let bin = range
        .clone()
        .filter(|&i| db[i].is_finite())
        .max_by(|&a, &b| db[a].total_cmp(&db[b]))?;
    Some((bin, range))
}

// Exact for an isolated tone: inverts the louder neighbor's magnitude ratio through the
// window's response, then removes the scalloping loss at the peak bin. Weighting can move a
// tone's peak bin across its main lobe, so the raw peak is sought that far, within `range`.
fn interpolated_peak(
    bins: &[f32],
    db: &[f32],
    start: usize,
    range: Range<usize>,
    window: WindowKind,
) -> (f32, f32) {
    let reach = window.main_lobe_half_width();
    let first = range.start.max(start.saturating_sub(reach));
    let last = (range.end - 1).min(start + reach);
    let mut bin = start;
    while bin > first && db[bin - 1] > db[bin] {
        bin -= 1;
    }
    while bin < last && db[bin + 1] > db[bin] {
        bin += 1;
    }
    // Still rising at the bound: no tone peaks near the displayed bin (a leakage skirt, or
    // the edge of the view), so label that bin as drawn.
    if (bin == first && db[bin - 1] > db[bin]) || (bin == last && db[bin + 1] > db[bin]) {
        return (bins[start], db[start]);
    }
    let (left, center, right) = (db[bin - 1], db[bin], db[bin + 1]);
    let ratio = 10.0_f64.powf(f64::from(left.max(right) - center) / 20.0);
    let (mut lo, mut hi) = (0.0, 0.5);
    for _ in 0..32 {
        let mid = f64::midpoint(lo, hi);
        if window.response(mid - 1.0) < ratio * window.response(mid) {
            lo = mid;
        } else {
            hi = mid;
        }
    }
    let offset = f64::midpoint(lo, hi);
    let level = f64::from(center) - 20.0 * window.response(offset).log10();
    let side = if right > left { 1.0 } else { -1.0 };
    let frequency = bins[bin] + side * offset as f32 * (bins[1] - bins[0]);
    (frequency.max(0.0), level as f32)
}

fn level_lines(
    frequency: f32,
    db: f32,
    weighting: SpectrumWeightingMode,
) -> Option<readout::Lines> {
    let unit = match weighting {
        SpectrumWeightingMode::AWeighted => "dBFS(A)",
        SpectrumWeightingMode::Raw => "dBFS",
    };
    readout::lines(frequency, format!("{db:>5.1} {unit}"))
}

fn trace_db(trace: &SpectrumTraceSnapshot, mode: SpectrumWeightingMode) -> &[f32] {
    &trace[match mode {
        SpectrumWeightingMode::AWeighted => 0,
        SpectrumWeightingMode::Raw => 1,
    }]
}

/// One point per bin. `columns` are the cached x positions and tilt octaves per bin;
/// `(db_range, lowest)` the level scale and how far below its floor a point may sink.
#[allow(clippy::too_many_arguments)]
fn build_single_points_into(
    out: &mut Vec<[f32; 2]>,
    settings: &SpectrumSettings,
    range: (f32, f32),
    snap: &SpectrumSnapshot,
    db: &[f32],
    (x_cache, bin_octaves): (&[f32], &[f32]),
    (db_range, lowest): ((f32, f32), f32),
    rest: FloorRest,
) {
    let bins = &snap.frequency_bins;
    let tilt = settings.tilt_db.get();
    // Levels at the captured floor are unknown, so tilt leaves them at rest.
    let mut push = |x, m: f32, octaves: f32| {
        // At or under the capture floor the level is unknown. A NaN is not: it stays NaN, and
        // the point is dropped below, as 0.1 drops it.
        let known = if m <= snap.floor_db {
            None
        } else {
            Some(level_down_to(m + tilt * octaves, db_range, lowest))
        };
        let y = rest.y(known, m - rest.capture);
        if y.is_finite() {
            out.push([x, y]);
        }
    };

    let (interior, span) = (interior_bins(bins, range), tilt_span(bins));
    let end = |frequency| (value_at(bins, db, frequency), tilt_octaves(span, frequency));
    let (m, octaves) = end(range.0);
    push(x_cache[0], m, octaves);
    let inner = x_cache[1..x_cache.len() - 1].iter();
    let levels = db[interior.clone()].iter().zip(&bin_octaves[interior]);
    for (&x, (&m, &octaves)) in inner.zip(levels) {
        push(x, m, octaves);
    }
    let (m, octaves) = end(range.1);
    push(x_cache[x_cache.len() - 1], m, octaves);
    if settings.reverse_frequency {
        out.reverse();
    }
}

/// On the open floor, how many dB above the capture floor a level starts to sink toward where
/// the line has faded out, so it keeps falling into the fade instead of resting on the floor.
const SINK_MARGIN_DB: f32 = 6.0;

/// Where levels at and near the capture floor are drawn.
#[derive(Debug, Clone, Copy, PartialEq)]
struct FloorRest {
    /// The capture floor (dB): at or under it a level is unknown (`NEG_INFINITY` in a band).
    capture: f32,
    /// On the open floor, the y (in plot heights, below 0) at which the line has faded out
    /// (render's SINK_DEPTH); `None` elsewhere.
    sunk: Option<f32>,
}

impl FloorRest {
    /// The y of a level drawn at `y` (`None`: at or under the capture floor), `margin` dB above
    /// the capture floor. 0.1, and the stacked layout: an unknown level rests on the floor (0).
    /// The open floor: it rests at `sunk`, faded out, and the last SINK_MARGIN_DB above the
    /// capture floor lead down to it, so a band falling into silence keeps falling, then fades,
    /// and one hovering at the capture floor does not flip between the floor and the fade.
    fn y(self, y: Option<f32>, margin: f32) -> f32 {
        match (self.sunk, y) {
            (None, y) => y.unwrap_or(0.0),
            (Some(sunk), None) => sunk,
            (Some(sunk), Some(y)) => {
                let t = if margin.is_finite() {
                    (margin / SINK_MARGIN_DB).clamp(0.0, 1.0)
                } else {
                    0.0
                };
                sunk + (y - sunk) * t
            }
        }
    }
}

// Bins strictly inside the displayed range, whose ends take interpolated levels.
fn interior_bins(bins: &[f32], (min_f, max_f): (f32, f32)) -> Range<usize> {
    bins.partition_point(|&f| f <= min_f)..bins.partition_point(|&f| f < max_f)
}

fn level(db: f32, range: (f32, f32)) -> f32 {
    level_down_to(db, range, 0.0)
}

// Like `level`, but a level under the range may go as low as `lowest` (negative: below the floor).
fn level_down_to(db: f32, (low, high): (f32, f32), lowest: f32) -> f32 {
    ((db - low) * (high - low).recip()).clamp(lowest.min(0.0), 1.0)
}

/// The displayed frequency range: the settings' minimum and maximum (a maximum at or below the
/// minimum means up to `top`, the highest bin), kept at least `min_factor` wide.
/// How many points of the mids the backdrop's strings get (16 for each of 8 strings).
pub(crate) const MID_DETAIL: usize = 128;

/// The main line's stroke width limits, in logical pixels.
pub(crate) const LINE_WIDTH: (f32, f32) = (0.5, 4.0);

// Bass, mids and treble, in Hz.
const VOICES: [(f32, f32); 3] = [(30.0, 120.0), (250.0, 4_000.0), (4_000.0, 16_000.0)];

// How the bass drive mixes its level and its attacks (tuned on a sustained-808 section,
// 2026-12-18: the wax pulsed about 31 times in 23 s instead of 3).
const BASS_LEVEL_WEIGHT: f32 = 0.45;
const BASS_ATTACK_WEIGHT: f32 = 0.8;

/// How sharply the bass is rising: spectral flux over the bass bins (the mean rise in dB since
/// the last frame, ignoring falls), on its own gain, 0..1.
#[derive(Clone, Default)]
struct BassAttack {
    previous: Vec<f32>,
    peak: f32,
}

impl BassAttack {
    const PEAK_RELEASE_S: f32 = 2.0;
    // Rises smaller than this never count as a full attack, so noise cannot pump the wax.
    const FLOOR_DB: f32 = 0.3;

    fn update(
        &mut self,
        bins: &[f32],
        db: &[f32],
        capture_floor: f32,
        band: (f32, f32),
        dt: f32,
    ) -> f32 {
        let start = bins.partition_point(|&f| f < band.0);
        let end = bins.partition_point(|&f| f <= band.1).min(db.len());
        let now = &db[start.min(end)..end];
        let flux = if self.previous.len() == now.len() && !now.is_empty() {
            let rise: f32 = now
                .iter()
                .zip(&self.previous)
                .map(|(&level, &before)| {
                    (level.max(capture_floor) - before.max(capture_floor)).max(0.0)
                })
                .sum();
            rise / now.len() as f32
        } else {
            0.0
        };
        self.previous.clear();
        self.previous.extend_from_slice(now);
        let relax = 1.0 - (-dt.max(0.0) / Self::PEAK_RELEASE_S).exp();
        self.peak = flux
            .max(self.peak + (Self::FLOOR_DB - self.peak) * relax)
            .max(Self::FLOOR_DB);
        (flux / self.peak).clamp(0.0, 1.0)
    }
}

/// A voice's own automatic gain: a slow running average and a peak that jumps up at once and
/// relaxes back. A moment's level is placed between a little under the average (0) and the peak
/// (1), so every hit above the average swings fully, in a quiet song or a loud one.
#[derive(Clone, Copy, Default)]
struct VoiceGain {
    average: f32,
    peak: f32,
    ready: bool,
}

/// Where a voice's level falls on its own recent range.
#[derive(Clone, Copy)]
struct VoiceScale {
    low: f32,
    span: f32,
}

impl VoiceScale {
    fn level(self, db: f32) -> f32 {
        ((db - self.low) / self.span).clamp(0.0, 1.0)
    }
}

impl VoiceGain {
    const AVERAGE_S: f32 = 2.0;
    const PEAK_RELEASE_S: f32 = 1.5;
    // 0 sits this far under the average, so a steady sound still glows a little.
    const KNEE_DB: f32 = 3.0;
    // Never narrower, so near-silence or a flat drone cannot swing wildly.
    const MIN_SPAN_DB: f32 = 6.0;

    fn update(&mut self, db: f32, dt: f32) -> VoiceScale {
        if !self.ready {
            (self.average, self.peak, self.ready) = (db, db + Self::MIN_SPAN_DB, true);
        }
        let dt = dt.max(0.0);
        self.average += (db - self.average) * (1.0 - (-dt / Self::AVERAGE_S).exp());
        let resting = (self.average + Self::MIN_SPAN_DB).max(db);
        self.peak = if db > self.peak {
            db
        } else {
            self.peak + (resting - self.peak) * (1.0 - (-dt / Self::PEAK_RELEASE_S).exp())
        };
        let low = self.average - Self::KNEE_DB;
        VoiceScale {
            low,
            span: (self.peak - low).max(Self::MIN_SPAN_DB),
        }
    }
}

// Mean power over the bins in `band` in dB, or None when they are all at the capture floor.
fn band_db(bins: &[f32], db: &[f32], capture_floor: f32, band: (f32, f32)) -> Option<f32> {
    let (power, count) = bins
        .iter()
        .zip(db)
        .filter(|&(&f, &m)| (band.0..=band.1).contains(&f) && m > capture_floor)
        .fold((0.0_f64, 0_u32), |(sum, n), (_, &m)| {
            (sum + 10f64.powf(f64::from(m) / 10.0), n + 1)
        });
    (count > 0).then(|| (10.0 * (power / f64::from(count)).log10()) as f32)
}

fn display_range(settings: &SpectrumSettings, top: f32, min_factor: f32) -> (f32, f32) {
    let min_f = settings.min_frequency.get().clamp(1.0, top / min_factor);
    let wanted = settings.max_frequency.get();
    let max_f = if wanted > min_f { wanted.min(top) } else { top };
    (min_f, max_f.max(min_f * min_factor))
}

/// Easy Effects' spectrum bands: `smooth_points` log-spaced centres across `range`, each band
/// reaching halfway (geometrically) to its neighbours, its level the power integrated across the
/// FFT bins it covers (trapezoids, interpolated at the edges). A band narrower than one bin
/// takes one bin's worth at its density. Returns `(centre Hz, dB)`, tilted at the centre, with
/// `NEG_INFINITY` where the capture floor hides every bin.
fn band_levels(
    settings: &SpectrumSettings,
    bins: &[f32],
    db: &[f32],
    capture_floor: f32,
    (min_f, max_f): (f32, f32),
    tilt_span: [f32; 2],
) -> Vec<(f32, f32)> {
    let count = settings.smooth_points.max(2);
    if bins.len() < 2 || db.len() < bins.len() {
        return Vec::new();
    }
    let bin_width = (bins[1] - bins[0]).max(f32::MIN_POSITIVE);
    let power: Vec<f64> = db[..bins.len()]
        .iter()
        .map(|&m| {
            if m <= capture_floor {
                0.0
            } else {
                10f64.powf(f64::from(m) / 10.0)
            }
        })
        .collect();
    // cumulative[k]: the power integrated from bin 0 to bin k, in bin widths.
    let mut cumulative = vec![0.0; power.len()];
    for k in 1..power.len() {
        cumulative[k] = cumulative[k - 1] + 0.5 * (power[k - 1] + power[k]);
    }
    let last = power.len() - 1;
    let integral_to = |frequency: f32| {
        let x = f64::from(((frequency - bins[0]) / bin_width).clamp(0.0, last as f32));
        let k = (x as usize).min(last - 1);
        let t = x - k as f64;
        let (p0, p1) = (power[k], power[k + 1]);
        cumulative[k] + p0 * t + 0.5 * (p1 - p0) * t * t
    };

    let ratio = max_f / min_f;
    let centers: Vec<f32> = (0..count)
        .map(|n| min_f * ratio.powf(n as f32 / (count - 1) as f32))
        .collect();
    let edge = |n: usize| -> f32 {
        match n {
            0 => centers[0] * centers[0] / (centers[0] * centers[1]).sqrt(),
            n if n == count => {
                centers[count - 1] * centers[count - 1]
                    / (centers[count - 2] * centers[count - 1]).sqrt()
            }
            n => (centers[n - 1] * centers[n]).sqrt(),
        }
    };
    let mut powers: Vec<f64> = (0..count)
        .map(|n| {
            let (low, high) = (edge(n), edge(n + 1));
            let width_bins = f64::from((high - low) / bin_width);
            (integral_to(high) - integral_to(low)) * (1.0 / width_bins).max(1.0)
        })
        .collect();
    if settings.band_smoothing {
        smooth_across_frequency(&centers, &mut powers);
    }
    let tilt = settings.tilt_db.get();
    centers
        .iter()
        .zip(powers)
        .map(|(&center, band)| {
            let level = if band > 0.0 {
                10.0 * band.log10() as f32 + tilt * tilt_octaves(tilt_span, center)
            } else {
                f32::NEG_INFINITY
            };
            (center, level)
        })
        .collect()
}

/// Smooth mode's ballistics. Without averaging every audio hop draws a fresh FFT, and a band's
/// level swings by several dB from one hop to the next, so the curve flickers. Each band's drawn
/// power instead rises toward a louder frame with the `rise` time constant and decays toward a
/// quieter one with `fall`. On linear power an exponential decay is a steady fall in dB,
/// 4.34 dB per `fall` (about 20 dB/s at 220 ms), as in Easy Effects, SPAN and foobar's analyzer.
/// Both zero draws every frame as measured, as before.
#[derive(Debug, Clone, Default, PartialEq)]
struct BandEase {
    // Each band's drawn power (linear); 0 once it has settled into silence.
    levels: Vec<f64>,
    // Adaptive fall: each band's rhythm, as measured from its own level.
    rhythm: Vec<Rhythm>,
    // The first and last band centres, so a changed band layout starts afresh.
    span: (f32, f32),
}

impl BandEase {
    fn apply(
        &mut self,
        bands: &mut [(f32, f32)],
        dt: f32,
        (rise, fall): (f32, f32),
        capture_floor: f32,
        adaptive: bool,
    ) {
        let span = match (bands.first(), bands.last()) {
            (Some(&(first, _)), Some(&(last, _))) => (first, last),
            _ => (0.0, 0.0),
        };
        let power = |db: f32| {
            if db.is_finite() && db > capture_floor {
                10f64.powf(f64::from(db) / 10.0)
            } else {
                0.0
            }
        };
        if (rise <= 0.0 && fall <= 0.0) || self.levels.len() != bands.len() || self.span != span {
            self.levels.clear();
            self.rhythm = vec![Rhythm::default(); bands.len()];
            if rise > 0.0 || fall > 0.0 {
                self.levels.extend(bands.iter().map(|&(_, db)| power(db)));
                self.span = span;
            }
            return;
        }
        let dt = dt.max(0.0);
        let floor = 10f64.powf(f64::from(capture_floor) / 10.0);
        for ((shown, band), rhythm) in self.levels.iter_mut().zip(bands).zip(&mut self.rhythm) {
            let wanted = power(band.1);
            let fall = if adaptive {
                rhythm.fall(band.1, dt, fall)
            } else {
                fall
            };
            let time_constant = if wanted > *shown { rise } else { fall };
            *shown += (wanted - *shown) * f64::from(smoothing_weight(dt, time_constant));
            if *shown > floor {
                band.1 = (10.0 * shown.log10()) as f32;
            } else {
                // At the floor the band shows as measured, so silence draws as silent again.
                *shown = wanted;
            }
        }
    }
}

/// Adaptive fall: how much a band's own level is pulsing. A band that keeps rising sharply,
/// several times a second (a wobble, a breakcore roll), falls fast so the line shows each swing;
/// a steady band, and a merely noisy one, keeps the set fall (0.1's 220 ms falls about 20 dB/s,
/// which at a 140 BPM eighth-note wobble leaves 2 of 24 dB on screen).
///
/// A rise counts when the band climbs `RISE_DB` above its recent trough, and only once until it
/// falls back within `REARM_DB` of it, so one swing is one rise however many frames it spans.
/// The trough follows the level down at once and drifts up at `TROUGH_DRIFT_DB_S`. The rises
/// are counted with a one-second leak; between `PULSE_RATE.0` and `.1` rises a second the fall
/// eases from the set one toward `FAST_FALL_S`, short enough (a 20 ms time constant) for a
/// 140 BPM eighth-note swing to fall about 23 of its 24 dB before the next rise.
#[derive(Debug, Clone, Copy, PartialEq)]
struct Rhythm {
    trough: f32,
    armed: bool,
    rate: f32,
}

impl Default for Rhythm {
    fn default() -> Self {
        Self {
            trough: f32::INFINITY,
            armed: true,
            rate: 0.0,
        }
    }
}

const RISE_DB: f32 = 3.0;
const REARM_DB: f32 = 1.5;
const TROUGH_DRIFT_DB_S: f32 = 12.0;
const RATE_LEAK_S: f32 = 1.0;
const PULSE_RATE: (f32, f32) = (1.5, 3.5);
const FAST_FALL_S: f32 = 0.02;

impl Rhythm {
    /// The fall (s) for a band measured at `db` this frame, `dt` s after the last, set to `fall`.
    fn fall(&mut self, db: f32, dt: f32, fall: f32) -> f32 {
        self.rate *= (-dt / RATE_LEAK_S).exp();
        if db.is_finite() {
            self.trough = db.min(self.trough + TROUGH_DRIFT_DB_S * dt);
            let above = db - self.trough;
            if self.armed && above > RISE_DB {
                self.rate += 1.0;
                self.armed = false;
            } else if above < REARM_DB {
                self.armed = true;
            }
        }
        let t = ((self.rate - PULSE_RATE.0) / (PULSE_RATE.1 - PULSE_RATE.0)).clamp(0.0, 1.0);
        let pulsing = t * t * (3.0 - 2.0 * t);
        fall + (FAST_FALL_S.min(fall) - fall) * pulsing
    }
}

/// The ear's critical bandwidth at `frequency`, in octaves (Glasberg and Moore's ERB,
/// 24.7 (4.37 f/kHz + 1) Hz): about an octave at 50 Hz, a third at 200 Hz, a sixth above
/// 1 kHz. Capped at one octave, as below 40 Hz the ERB outgrows the band itself.
fn erb_octaves(frequency: f32) -> f32 {
    let erb = 24.7 * (4.37 * frequency / 1000.0 + 1.0);
    let low = (frequency - erb * 0.5).max(frequency * 0.5);
    ((frequency + erb * 0.5) / low).log2().min(1.0)
}

/// Spreads each band's power over its neighbours with a Gaussian one ERB wide (full width at
/// half maximum), so the few FFT bins under each bass band stop flickering on their own while
/// the treble keeps its detail, like REW's psychoacoustic smoothing.
fn smooth_across_frequency(centers: &[f32], powers: &mut [f64]) {
    let octaves: Vec<f32> = centers.iter().map(|&c| c.max(1.0).log2()).collect();
    let source = powers.to_vec();
    for (n, power) in powers.iter_mut().enumerate() {
        let fwhm = erb_octaves(centers[n]).max(1e-3);
        let reach = fwhm * 1.2;
        let (mut sum, mut weights) = (0.0, 0.0);
        for (m, &level) in source.iter().enumerate() {
            let d = (octaves[m] - octaves[n]).abs();
            if d > reach {
                continue;
            }
            let w = f64::from((-4.0 * std::f32::consts::LN_2 * (d / fwhm).powi(2)).exp());
            sum += w * level;
            weights += w;
        }
        if weights > 0.0 {
            *power = sum / weights;
        }
    }
}

/// Smooth-mode points from `band_levels`, in display order like the per-bin points.
fn build_band_points_into(
    out: &mut Vec<[f32; 2]>,
    settings: &SpectrumSettings,
    range: (f32, f32),
    bands: &[(f32, f32)],
    (db_range, lowest): ((f32, f32), f32),
    rest: FloorRest,
) {
    let x_of = view_x(settings, range);
    out.extend(bands.iter().filter_map(|&(center, db)| {
        let y = rest.y(
            db.is_finite().then(|| level_down_to(db, db_range, lowest)),
            db - rest.capture,
        );
        let point = [x_of(center), y];
        point.iter().all(|v| v.is_finite()).then_some(point)
    }));
    if settings.reverse_frequency {
        out.reverse();
    }
}

/// Easy Effects' automatic level range (spectrum_dsp.cpp, `AutoRange::update`): the bottom
/// follows the 10th-percentile band, the top the loudest band plus 3 dB; the top rises at once
/// and falls back over 2 s, the bottom moves over 1.5 s; the span stays at least `min_span`
/// and inside `floor..=ceiling`.
#[derive(Debug, Clone, Copy, Default, PartialEq)]
struct AutoRange {
    low: f32,
    high: f32,
    ready: bool,
}

impl AutoRange {
    const LOW_PERCENTILE: f32 = 0.1;
    const TOP_HEADROOM_DB: f32 = 3.0;
    const TOP_RELEASE_S: f32 = 2.0;
    const BOTTOM_S: f32 = 1.5;

    fn update(
        &mut self,
        levels: &mut [f32],
        dt: f32,
        floor: f32,
        ceiling: f32,
        min_span: f32,
    ) -> (f32, f32) {
        let min_span = min_span.clamp(1.0, (ceiling - floor).max(1.0));
        if !levels.is_empty() {
            for level in levels.iter_mut() {
                *level = if level.is_finite() {
                    level.clamp(floor, ceiling)
                } else {
                    floor
                };
            }
            let low_index = (Self::LOW_PERCENTILE * (levels.len() - 1) as f32) as usize;
            let (_, &mut frame_low, _) = levels.select_nth_unstable_by(low_index, f32::total_cmp);
            let loudest = levels.iter().copied().fold(floor, f32::max);
            let frame_high = (loudest + Self::TOP_HEADROOM_DB).clamp(floor, ceiling);
            if self.ready {
                let dt = dt.max(0.0);
                let k_high = (-dt / Self::TOP_RELEASE_S).exp();
                let k_low = (-dt / Self::BOTTOM_S).exp();
                self.high = frame_high.max(frame_high + k_high * (self.high - frame_high));
                self.low = frame_low + k_low * (self.low - frame_low);
            } else {
                (self.low, self.high, self.ready) = (frame_low, frame_high, true);
            }
        } else if !self.ready {
            return (floor, ceiling);
        }
        let high = self.high.clamp(floor + min_span, ceiling);
        let low = self.low.min(high - min_span).clamp(floor, high - min_span);
        (low, high)
    }
}

fn view_x(settings: &SpectrumSettings, (min_f, max_f): (f32, f32)) -> impl Fn(f32) -> f32 {
    let pos_of = settings.frequency_scale.positioner(min_f, max_f);
    move |frequency| orient(settings, pos_of(frequency).clamp(0.0, 1.0))
}

fn orient(settings: &SpectrumSettings, t: f32) -> f32 {
    if settings.reverse_frequency {
        1.0 - t
    } else {
        t
    }
}

fn draw_grid_lines(
    r: &mut iced::Renderer,
    th: &iced::Theme,
    bounds: Rectangle,
    range: (f32, f32),
    state: &SpectrumState,
) {
    if bounds.width <= 0.0 || bounds.height <= 0.0 {
        return;
    }
    let text_color = th.extended_palette().background.base.text;
    let major_color = with_alpha(text_color, 0.25);
    let minor_color = with_alpha(text_color, 0.10);
    let turn = state.turn();
    let upright = turn == QuarterTurn::default();
    let frame = turn.frame(bounds);
    let x_of = view_x(&state.settings, range);

    for (frequency, major, _) in &state.grid_ticks {
        let x = frame.x + frame.width * x_of(*frequency);
        let x = (x - 0.5).clamp(frame.x, (frame.x + frame.width - 1.0).max(frame.x));
        let bottom = frame.y + frame.height;
        // A line stops at a label rather than run under it.
        let label = state
            .grid_labels
            .iter()
            .map(|label| label.bounds)
            .find(|label| label.x < x + 1.0 && x < label.x + label.width)
            .map_or(bottom..bottom, |label| label.y..label.y + label.height);
        let color = if *major { major_color } else { minor_color };
        for (top, end) in [(frame.y, label.start), (label.end, bottom)] {
            if top >= end {
                continue;
            }
            // Unturned, the lower part of each line fades out, so the plot has no floor edge.
            let fade_from = (frame.y + frame.height * (1.0 - GRID_FADE)).max(top);
            if !upright || fade_from >= end {
                let line = Rectangle::new(Point::new(x, top), Size::new(1.0, end - top));
                fill_rect(r, turn.to_screen(bounds, line), color);
                continue;
            }
            if top < fade_from {
                let line = Rectangle::new(Point::new(x, top), Size::new(1.0, fade_from - top));
                fill_rect(r, line, color);
            }
            let fade = |y: f32| {
                let t = ((y - fade_from) / (bottom - fade_from).max(1.0)).clamp(0.0, 1.0);
                with_alpha(color, color.a * (1.0 - t))
            };
            let line = Rectangle::new(Point::new(x, fade_from), Size::new(1.0, end - fade_from));
            fill_vertical_gradient(r, line, fade(fade_from), fade(end));
        }
    }
}

fn draw_grid_labels(
    r: &mut iced::Renderer,
    th: &iced::Theme,
    bounds: Rectangle,
    state: &SpectrumState,
) {
    let text_color = th.extended_palette().background.base.text;
    let major_color = with_alpha(text_color, 0.75);
    let minor_color = with_alpha(text_color, 0.20);
    for layout in &state.grid_labels {
        let (_, major, Some(text)) = &state.grid_ticks[layout.tick_index] else {
            continue;
        };
        let label = state.turn().to_screen(bounds, layout.bounds);
        r.fill_paragraph(
            text,
            Point::new(
                label.x + GRID_LABEL_PADDING_X,
                label.y + GRID_LABEL_PADDING_Y,
            ),
            if *major { major_color } else { minor_color },
            label,
        );
    }
}

struct PeakLayout {
    pane: Rectangle,
    caret: Point,
}

fn settle_side(on_left: &mut bool, blocked: impl Fn(bool) -> bool) {
    *on_left ^= blocked(*on_left) && !blocked(!*on_left);
}

fn keep_inside(rect: Rectangle, area: Rectangle) -> Rectangle {
    let max_x = (area.x + area.width - rect.width).max(area.x);
    let max_y = (area.y + area.height - rect.height).max(area.y);
    Rectangle {
        x: rect.x.clamp(area.x, max_x),
        y: rect.y.clamp(area.y, max_y),
        ..rect
    }
}

impl PeakLabel {
    // `clear` is the widest line that can still step off its peak. Quarter turns step along
    // the other axis, and a short pane cannot hold the stacked readout.
    fn fit(&mut self, bounds: Rectangle, turn: QuarterTurn, clear: f32) -> Size {
        const SPARE: f32 = 48.0;
        let [wide, tall] = [false, true].map(|stacked| self.readout.size(stacked));
        let room = if turn.swaps_axes() || tall.height > bounds.height {
            bounds.width
        } else {
            clear
        };
        let spare = if self.stacked { SPARE } else { 0.0 };
        self.stacked = wide.width + spare > room;
        if self.stacked { tall } else { wide }
    }

    fn dock(
        &mut self,
        bounds: Rectangle,
        turn: QuarterTurn,
        label_band: f32,
        caret: Point,
    ) -> Rectangle {
        let frame = turn.frame(bounds);
        let column = Rectangle {
            x: caret.x - PEAK_CARET_HEIGHT,
            y: caret.y - 1.0,
            width: PEAK_CARET_HEIGHT * 2.0 + 1.0,
            height: frame.y + frame.height - caret.y + 1.0,
        };
        let clear = (frame.width - column.width) / 2.0 - PEAK_READOUT_INSET;
        let size = turn.frame_size(self.fit(bounds, turn, clear));
        let at = |left| {
            let x = if left {
                frame.x + PEAK_READOUT_INSET
            } else {
                frame.x + frame.width - size.width - PEAK_READOUT_INSET
            };
            let y = frame.y + label_band + PEAK_READOUT_INSET;
            keep_inside(Rectangle::new(Point::new(x, y), size), frame)
        };
        settle_side(&mut self.on_left, |left| at(left).intersects(&column));
        turn.to_screen(bounds, at(self.on_left))
    }

    // Rides above its peak, so a side only blocks once the pane would slide over it.
    fn follow(&mut self, bounds: Rectangle, turn: QuarterTurn) -> Rectangle {
        let frame = turn.frame(bounds);
        let clear = frame.width / 2.0 - PEAK_FOLLOW_OFFSET;
        let size = turn.frame_size(self.fit(bounds, turn, clear));
        let (caret, _) = normalized_to_cartesian(frame, self.marker_pos);
        settle_side(&mut self.on_left, |left| {
            if left {
                caret - size.width < frame.x
            } else {
                caret + size.width > frame.x + frame.width
            }
        });
        let (x, y) = normalized_to_cartesian(frame, self.label_pos);
        let x = if self.on_left {
            x - PEAK_FOLLOW_OFFSET - size.width
        } else {
            x + PEAK_FOLLOW_OFFSET
        };
        let pane = Rectangle::new(Point::new(x, y - PEAK_FOLLOW_OFFSET - size.height), size);
        turn.to_screen(bounds, keep_inside(pane, frame))
    }
}

fn draw_peak(
    r: &mut iced::Renderer,
    th: &iced::Theme,
    bounds: Rectangle,
    turn: QuarterTurn,
    peak: &PeakLabel,
    PeakLayout { pane, caret }: PeakLayout,
    peak_color: Color,
) {
    peak.readout
        .draw(r, th, pane.position(), peak.stacked, peak.opacity);
    // Rings the caret against its own color, since a theme background can match it.
    let contrast = if is_dark(peak_color) {
        Color::WHITE
    } else {
        Color::BLACK
    };
    let outline_color = with_alpha(contrast, 0.9 * peak_color.a);
    for (outline, color) in [(1.0, outline_color), (0.0, peak_color)] {
        for row in 0..(PEAK_CARET_HEIGHT + outline * 2.0) as usize {
            let row = row as f32 - outline;
            let half =
                (PEAK_CARET_HEIGHT - 1.0 - row).clamp(0.0, PEAK_CARET_HEIGHT - 1.0) + outline;
            let line = Rectangle::new(
                Point::new(caret.x - half, caret.y + row),
                Size::new(half * 2.0 + 1.0, 1.0),
            );
            let color = color.scale_alpha(peak.opacity);
            fill_rect(r, turn.to_screen(bounds, line), color);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::domain::visuals::VisualKind;
    use crate::dsp::{AudioBlock, AudioFormat, SampleRate};
    use crate::persistence::settings::VisualConfig;
    use crate::util::Finite;
    use crate::util::audio::DISPLAY_MIN_HZ;
    use crate::util::audio::{NegativeDb, sine_wave};
    use crate::visuals::registry::{VisualContent, VisualManager};
    use std::rc::Rc;

    #[test]
    fn melody_thread_drips_off_the_line_only_when_on() {
        use crate::visuals::spectrum::processor::{SpectrumConfig, SpectrumProcessor};
        let rate = SampleRate::DEFAULT;
        let count = rate.frames(1.0);
        let mut tone = vec![0.0; count];
        for (h, gain) in [0.5, 0.7, 0.4, 0.3, 0.2].into_iter().enumerate() {
            let partial = sine_wave(220.0 * (h + 1) as f32, rate.hz(), count, 0.1 * gain);
            tone.iter_mut().zip(partial).for_each(|(sum, x)| *sum += x);
        }
        let silence = vec![0.0; rate.frames(4.0)];
        for mode in [SpectrumDisplayMode::Line, SpectrumDisplayMode::Smooth] {
            for on in [false, true] {
                let settings = SpectrumSettings {
                    display_mode: mode,
                    melody_thread: on,
                    min_frequency: Finite::must(20.0),
                    max_frequency: Finite::must(20_000.0),
                    ..Default::default()
                };
                let mut config = SpectrumConfig {
                    sample_rate: rate,
                    ..Default::default()
                };
                settings.apply_to(&mut config);
                let mut processor = SpectrumProcessor::new(config);
                let mut state = SpectrumState {
                    settings,
                    ..Default::default()
                };
                let mut play = |state: &mut SpectrumState, samples: &[f32]| {
                    for chunk in samples.chunks(1024) {
                        let block = AudioBlock::fallback(chunk, 1, rate);
                        if let Some(snap) = processor.process_block(&block) {
                            state.apply_snapshot(snap);
                        }
                    }
                };
                play(&mut state, &tone);
                let bounds = Rectangle::new(Point::ORIGIN, Size::new(1720.0, 1440.0));
                let params = state.visual_params(bounds, &iced::Theme::Dark).unwrap();
                if !on {
                    assert!(
                        params.melody.is_none() && state.thread.is_empty(),
                        "{mode:?}"
                    );
                    continue;
                }
                let melody = params.melody.expect("the thread is on");
                let ([x, y], _) = melody.bead.expect("a bead while the tone sings");
                let expected = view_x(&settings, state.effective_range.unwrap())(220.0);
                assert!(
                    (x - expected).abs() < 2e-3,
                    "{mode:?}: bead at {x}, 220 Hz at {expected}"
                );
                let smooth = mode == SpectrumDisplayMode::Smooth;
                assert_eq!(Some(y), line_level_at(&state.points[0], x, smooth));
                assert!(melody.points.len() > 10);

                // The voice stops: the bead goes, the thread falls away, then all is quiet.
                play(&mut state, &silence[..rate.frames(0.5)]);
                assert!(state.melody.as_ref().unwrap().bead.is_none());
                assert!(!state.thread.is_empty() && !state.is_quiescent());
                play(&mut state, &silence);
                assert!(state.thread.is_empty() && state.is_quiescent(), "{mode:?}");
            }
        }
    }

    #[test]
    fn grid_starts_at_the_displayed_minimum_frequency() {
        let mut state = SpectrumState::default();
        state.settings.min_frequency = Finite::must(20.0);
        state.ensure_x_cache(20.0, 20_000.0, &[0.0, 24_000.0]);
        assert_eq!(state.grid_ticks.first().map(|tick| tick.0), Some(20.0));
        assert!(
            state
                .grid_ticks
                .iter()
                .all(|tick| (20.0..=20_000.0).contains(&tick.0))
        );
    }

    #[test]
    fn voice_gain_swings_widely_and_the_same_at_any_loudness() {
        let run = |offset: f32| {
            let mut gain = VoiceGain::default();
            (0..600)
                .map(|frame| {
                    // A steady sound with a 6 dB hit every 25 frames.
                    let db = offset - 30.0 + if frame % 25 < 3 { 6.0 } else { 0.0 };
                    gain.update(db, 0.0107).level(db)
                })
                .collect::<Vec<_>>()
        };
        let (loud, quiet) = (run(0.0), run(-30.0));
        let settled = &loud[300..];
        let high = settled.iter().copied().fold(0.0, f32::max);
        let low = settled.iter().copied().fold(1.0, f32::min);
        assert!(high > 0.8 && low < 0.2, "{low}..{high}");
        // 30 dB quieter, the same song swings exactly the same.
        assert!(loud.iter().zip(&quiet).all(|(a, b)| (a - b).abs() < 1e-3));
    }

    #[test]
    fn bass_attacks_register_on_a_sustained_tone() {
        let bins: Vec<f32> = (0..64).map(|k| k as f32 * 5.86).collect();
        let mut attack = BassAttack::default();
        let mut frame =
            |db: f32| attack.update(&bins, &vec![db; 64], -120.0, (30.0, 120.0), 0.0107);
        // A held tone barely registers; a 3 dB hit on top of it is a full attack.
        let held: Vec<f32> = (0..50).map(|_| frame(-25.0)).collect();
        assert!(held[10..].iter().all(|&a| a < 0.05), "{:?}", &held[10..14]);
        assert!(frame(-22.0) > 0.9);
        assert!(frame(-22.0) < 0.05);
    }

    #[test]
    fn theme_line_colour_replaces_the_text_colour_until_unset() {
        let mut state = SpectrumState::default();
        state.settings.secondary_source = Channel::None;
        state.apply_snapshot(&SpectrumSnapshot {
            floor_db: state.settings.floor_db.get(),
            frequency_bins: vec![0.0, 20.0, 40.0],
            traces: [[vec![-20.0; 3], vec![-20.0; 3]], Default::default()],
            ..Default::default()
        });
        let bounds = Rectangle::new(Point::ORIGIN, Size::new(100.0, 50.0));
        let line = |state: &SpectrumState| {
            state
                .visual_params(bounds, &iced::Theme::Dark)
                .unwrap()
                .line_color
        };
        let text_coloured = line(&state);
        let pink = Color::from_rgb8(0xF5, 0xC2, 0xE7);
        state.set_line_color(Some(pink));
        assert_eq!(line(&state), color_to_rgba(with_alpha(pink, 0.92)));
        state.set_line_color(None);
        assert_eq!(line(&state), text_coloured);
    }

    #[test]
    fn secondary_trace_renders_without_primary_source() {
        let trace = [vec![-20.0; 3], vec![-20.0; 3]];
        let mut state = SpectrumState::default();
        state.settings.source = Channel::None;
        state.settings.secondary_source = Channel::Left;
        state.apply_snapshot(&SpectrumSnapshot {
            floor_db: state.settings.floor_db.get(),
            frequency_bins: vec![0.0, 20.0, 40.0],
            traces: [SpectrumTraceSnapshot::default(), trace],
            ..Default::default()
        });
        let bounds = Rectangle::new(Point::ORIGIN, Size::new(100.0, 50.0));

        let line = state.visual_params(bounds, &iced::Theme::Dark).unwrap();
        assert!(line.normalized_points.is_empty());
        assert!(line.secondary_points.len() >= 2);
        assert!(state.peak.is_none());

        state.settings.display_mode = SpectrumDisplayMode::Bar;
        let bars = state.visual_params(bounds, &iced::Theme::Dark).unwrap();
        assert!(bars.normalized_points.len() >= 2);
        assert!(bars.secondary_points.is_empty());
    }

    #[test]
    fn view_changes_rebuild_frozen_traces_and_labels() {
        let snapshot = SpectrumSnapshot {
            floor_db: -120.0,
            frequency_bins: vec![0.0, 6_000.0, 12_000.0, 18_000.0, 24_000.0],
            traces: std::array::repeat([
                vec![-120.0, -60.0, -30.0, -90.0, -120.0],
                vec![-120.0, -30.0, -12.0, -60.0, -120.0],
            ]),
            ..Default::default()
        };
        let baseline = SpectrumSettings {
            peak_label: PeakLabelMode::Docked,
            ..Default::default()
        };
        let mut state = SpectrumState {
            settings: baseline,
            ..Default::default()
        };
        state.apply_snapshot(&snapshot);
        let original = state.points.clone();
        let bounds = Rectangle::new(Point::new(5.0, 7.0), Size::new(400.0, 300.0));
        let peak = |s: &SpectrumState| {
            s.peak
                .as_ref()
                .map(|p| (p.readout.content(), p.marker_pos, p.label_pos))
        };
        let changes: [fn(&mut SpectrumSettings); 9] = [
            |s| s.reverse_frequency = true,
            |s| s.rotation = 1,
            |s| s.rotation = -1,
            |s| s.frequency_scale = FrequencyScale::Linear,
            |s| s.frequency_scale = FrequencyScale::Erb,
            |s| s.weighting_mode = SpectrumWeightingMode::Raw,
            |s| s.secondary_weighting_mode = SpectrumWeightingMode::Raw,
            |s| s.peak_label = PeakLabelMode::Off,
            |s| s.tilt_db = Finite::must(4.5),
        ];
        for change in changes {
            let mut settings = baseline;
            change(&mut settings);
            let revision = state.geometry.revision;
            state.update_view_settings(&settings, &snapshot);
            let mut expected = SpectrumState {
                settings,
                ..Default::default()
            };
            expected.apply_snapshot(&snapshot);
            assert_ne!(state.geometry.revision, revision);
            assert_eq!(state.points, expected.points);
            assert_eq!(peak(&state), peak(&expected));
            // A point reads back as the frequency and level drawn there.
            let (frequency, db) = (9_000.0, -40.0);
            let x = view_x(&settings, state.effective_range.unwrap())(frequency);
            let y = level(
                db + state.tilt_at(frequency),
                (settings.floor_db.get(), MAX_DB),
            );
            let turn = state.turn();
            let (x, y) = normalized_to_cartesian(turn.frame(bounds), [x, y]);
            let cursor = turn.to_screen(bounds, Rectangle::new(Point::new(x, y), Size::ZERO));
            let read = state.point_at(cursor.position(), bounds).unwrap();
            assert!((read.0 - frequency).abs() < 1.0 && (read.1 - db).abs() < 0.01);
            state.update_view_settings(&baseline, &snapshot);
            assert_eq!(state.points, original);
            assert!(state.peak.is_some());
        }
    }

    #[test]
    fn view_changes_reach_cached_spectrum_without_new_audio() {
        let mut settings = SpectrumSettings {
            peak_label: PeakLabelMode::Docked,
            ..Default::default()
        };
        let original_floor = settings.floor_db.get();
        let mut manager = VisualManager::default();
        manager.apply_config(VisualConfig::Spectrum(settings));
        manager.set_enabled(VisualKind::Spectrum, true);
        let fft_size = settings.fft_size.get();
        let format = AudioFormat::fallback(1, SampleRate::DEFAULT);
        // Tilt draws the quieter 8 kHz tone above the 1 kHz one, but the label stays on the louder.
        let tone = |frequency, amplitude| sine_wave(frequency, 48_000.0, fft_size, amplitude);
        let samples: Vec<f32> = tone(1_000.0, 0.5)
            .into_iter()
            .zip(tone(8_000.0, 0.125))
            .map(|(a, b)| a + b)
            .collect();
        manager.ingest_samples(&samples, format);
        let state = manager
            .slots()
            .find_map(|slot| match &slot.content {
                VisualContent::Spectrum(state) => Some(Rc::clone(state)),
                _ => None,
            })
            .unwrap();
        let original = state.borrow().points.clone();
        let bin_hz = SampleRate::DEFAULT.hz() / fft_size as f32;
        let bins: Vec<f32> = (0..=fft_size / 2).map(|bin| bin as f32 * bin_hz).collect();
        let range = state.borrow().effective_range.unwrap();
        let octaves: Vec<f32> = std::iter::once(range.0)
            .chain(bins[interior_bins(&bins, range)].iter().copied())
            .chain([range.1])
            .map(|frequency| tilt_octaves(tilt_span(&bins), frequency))
            .collect();
        let content = state.borrow().peak.as_ref().unwrap().readout.content();
        assert!(original[0].len() > 2 && original[0].iter().any(|point| point[1] > 0.5));
        assert!(original[0].array_windows().all(|[a, b]| a[0] < b[0]));
        for (floor, peak_visible) in [(-60.0, true), (-3.0, false), (-140.0, true), (-120.0, true)]
        {
            for (reverse, rotation, tilt) in [
                (false, 0, 0.0),
                (true, 1, 6.0),
                (false, 2, -6.0),
                (true, -1, 0.0),
            ] {
                settings.floor_db = NegativeDb::must(floor);
                settings.reverse_frequency = reverse;
                settings.rotation = rotation;
                settings.tilt_db = Finite::must(tilt);
                manager.apply_config(VisualConfig::Spectrum(settings));
                let state = state.borrow();
                for (before, after) in original.iter().zip(&state.points) {
                    let mut expected: Vec<_> = before
                        .iter()
                        .zip(&octaves)
                        .map(|(&[x, y], octaves)| {
                            let db = original_floor + y * -original_floor;
                            let y = if y == 0.0 {
                                0.0
                            } else {
                                ((db + tilt * octaves - floor) / -floor).clamp(0.0, 1.0)
                            };
                            [if reverse { 1.0 - x } else { x }, y]
                        })
                        .collect();
                    if reverse {
                        expected.reverse();
                    }
                    assert_eq!(after.len(), expected.len());
                    for (actual, expected) in after.iter().zip(expected) {
                        assert_eq!(actual[0], expected[0]);
                        assert!(
                            (actual[1] - expected[1]).abs() < 1.0e-6,
                            "floor={floor} tilt={tilt}"
                        );
                    }
                }
                assert_eq!(
                    state.peak.as_ref().map(|peak| peak.readout.content()),
                    peak_visible.then(|| content.clone()),
                );
            }
        }

        manager.ingest_samples(&vec![0.0; settings.fft_size.get()], format);
        settings.floor_db = NegativeDb::must(-140.0);
        manager.apply_config(VisualConfig::Spectrum(settings));
        assert!(state.borrow().is_quiescent());
    }

    #[test]
    fn theme_colors_invalidate_cached_geometry_without_audio_update() {
        let mut state = SpectrumState::default();
        state.points[0] = Arc::new(vec![[0.0, 0.0], [1.0, 1.0]]);
        let bounds = Rectangle::new(Point::ORIGIN, Size::new(100.0, 50.0));
        let [dark, light] = [iced::Theme::Dark, iced::Theme::Light]
            .map(|theme| state.visual_params(bounds, &theme).unwrap());
        assert_eq!(dark.geometry.revision, light.geometry.revision);
        assert_ne!(dark.line_color, light.line_color);
        assert_ne!(dark.geometry_fingerprint(), light.geometry_fingerprint());
    }

    #[test]
    fn grid_labels_stay_in_screen_order_across_projections() {
        let range = (DISPLAY_MIN_HZ, 24_000.0);
        let majors = |state: &SpectrumState| -> Vec<usize> {
            let ticks = &state.grid_ticks;
            let labels = state.grid_labels.iter().map(|label| label.tick_index);
            labels.filter(|&index| ticks[index].1).collect()
        };
        let mut state = SpectrumState::default();
        let mut majors_only = SpectrumState::default();
        for scale in [
            FrequencyScale::Logarithmic,
            FrequencyScale::Linear,
            FrequencyScale::Erb,
        ] {
            for reverse in [false, true] {
                for state in [&mut state, &mut majors_only] {
                    state.settings.frequency_scale = scale;
                    state.settings.reverse_frequency = reverse;
                    state.ensure_x_cache(range.0, range.1, &[0.0, range.1]);
                }
                for tick in majors_only.grid_ticks.iter_mut().filter(|tick| !tick.1) {
                    tick.2 = None;
                }
                assert_eq!(state.grid_ticks.first().map(|tick| tick.0), Some(10.0));
                for width in [150.0, 600.0] {
                    let bounds = Rectangle::new(Point::ORIGIN, Size::new(width, 100.0));
                    state.layout_grid_labels(bounds, range);
                    majors_only.layout_grid_labels(bounds, range);
                    let context = format!("scale={scale:?}, reverse={reverse}, width={width}");
                    assert!(state.grid_labels.len() >= if width > 300.0 { 3 } else { 1 });
                    assert!(
                        state
                            .grid_labels
                            .array_windows()
                            .all(|[a, b]| a.bounds.x + a.bounds.width <= b.bounds.x),
                        "{context}"
                    );
                    assert_eq!(majors(&state), majors(&majors_only), "{context}");

                    // Turned labels stay upright, inside the pane, and in order.
                    let pane = Rectangle::new(Point::ORIGIN, Size::new(100.0, width));
                    state.settings.rotation = 1;
                    state.layout_grid_labels(pane, range);
                    let turned: Vec<_> = state
                        .grid_labels
                        .iter()
                        .map(|label| state.turn().to_screen(pane, label.bounds))
                        .collect();
                    state.settings.rotation = 0;
                    assert!(!turned.is_empty(), "{context}");
                    for (label, on_screen) in state.grid_labels.iter().zip(&turned) {
                        let text = state.grid_ticks[label.tick_index].2.as_ref().unwrap();
                        let text_width = text.min_bounds().width + GRID_LABEL_PADDING_X * 2.0;
                        assert_eq!(on_screen.width, text_width, "{context}");
                        assert!(on_screen.is_within(&pane), "{context}");
                    }
                    assert!(
                        turned.array_windows().all(|[a, b]| a.y + a.height <= b.y),
                        "{context}"
                    );
                }
            }
        }
    }

    #[test]
    fn grid_layout_is_kept_until_its_inputs_change() {
        let mut state = SpectrumState::default();
        state.ensure_x_cache(DISPLAY_MIN_HZ, 24_000.0, &[0.0, 24_000.0]);
        let bounds = Rectangle::new(Point::ORIGIN, Size::new(600.0, 100.0));
        let range = (DISPLAY_MIN_HZ, 24_000.0);
        state.layout_grid_labels(bounds, range);
        assert!(!state.grid_labels.is_empty());

        // Emptied labels show which calls lay them out again.
        state.grid_labels.clear();
        state.layout_grid_labels(bounds, range);
        assert!(state.grid_labels.is_empty());

        state.layout_grid_labels(bounds.expand(1.0), range);
        assert!(!state.grid_labels.is_empty());

        state.grid_labels.clear();
        state.settings.rotation = 1;
        state.layout_grid_labels(bounds.expand(1.0), range);
        assert!(!state.grid_labels.is_empty());
    }

    fn peak_text() -> readout::Lines {
        ["B5 -2", "987 Hz", "-19.3 dB"].map(String::from)
    }

    fn with_peak(follows: bool) -> SpectrumState {
        let mut state = SpectrumState::default();
        state.points[0] = Arc::new(vec![[0.0, 0.0], [1.0, 1.0]]);
        state.settings.peak_label = if follows {
            PeakLabelMode::Follow
        } else {
            PeakLabelMode::Docked
        };
        state.fade_peak(Some((peak_text(), [0.5, 0.5])), 0.0);
        state
    }

    #[test]
    fn turned_peak_label_stays_upright_inside_pane() {
        let range = (DISPLAY_MIN_HZ, 24_000.0);
        let bounds = Rectangle::new(Point::new(5.0, 7.0), Size::new(500.0, 300.0));
        for follows in [false, true] {
            let mut upright = None;
            for rotation in [0, 1, 2, -1] {
                let mut state = with_peak(follows);
                state.settings.rotation = rotation;
                state.ensure_x_cache(range.0, range.1, &[0.0, range.1]);
                state.layout_grid_labels(bounds, range);
                let pane = state.place_peak(bounds).unwrap().pane;
                let context = format!("follows={follows}, rotation={rotation}");
                assert!(pane.is_within(&bounds), "{context}");
                assert_eq!(
                    pane.size(),
                    *upright.get_or_insert(pane.size()),
                    "{context}"
                );
                let turn = state.turn();
                let mut labels = state.grid_labels.iter();
                assert!(
                    follows
                        || labels.all(|label| {
                            !pane.intersects(&turn.to_screen(bounds, label.bounds))
                        }),
                    "{context}"
                );
                let headroom = turn.to_frame(bounds, pane.center()).y;
                assert!(
                    follows || headroom < turn.frame(bounds).center_y(),
                    "{context}"
                );
            }
        }
    }

    #[test]
    fn docked_peak_label_changes_corner_only_to_uncover_its_peak() {
        let bounds = Rectangle::new(Point::new(5.0, 7.0), Size::new(400.0, 300.0));
        let range = (DISPLAY_MIN_HZ, 24_000.0);
        let mut state = with_peak(false);
        state.ensure_x_cache(range.0, range.1, &[0.0, range.1]);
        state.layout_grid_labels(bounds, range);
        let mut dock = |marker_pos| {
            state.peak.as_mut().unwrap().marker_pos = marker_pos;
            state.place_peak(bounds).unwrap().pane
        };
        let right = dock([0.5, 0.5]).x;
        let left = dock([0.9, 0.85]).x;
        assert!(left < right);
        assert_eq!(dock([0.5, 0.5]).x, left);
        assert_eq!(dock([0.1, 0.85]).x, right);
        assert_eq!(dock([0.9, 0.99]).x, left);
        let tall_middle = dock([0.5, 0.99]);
        let peak_x = bounds.center_x();
        assert!(peak_x < tall_middle.x || peak_x > tall_middle.x + tall_middle.width);
    }

    #[test]
    fn following_peak_label_stays_clear_of_its_peak() {
        let bounds = Rectangle::new(Point::new(5.0, 7.0), Size::new(500.0, 300.0));
        let mut state = with_peak(true);
        let mut sides = Vec::new();
        for step in (1..100).chain((1..100).rev()) {
            state.fade_peak(Some((peak_text(), [step as f32 / 100.0, 0.5])), 10.0);
            let PeakLayout { pane, caret } = state.place_peak(bounds).unwrap();
            let ring = Rectangle::new(caret - iced::Vector::new(6.0, 1.0), Size::new(13.0, 7.0));
            assert!(!pane.intersects(&ring), "step={step}");
            sides.push(state.peak.as_ref().unwrap().on_left);
        }
        sides.dedup();
        assert_eq!(sides, [false, true, false]);
    }

    #[test]
    fn point_build_emits_only_finite_coordinates() {
        let mut points = Vec::new();
        build_single_points_into(
            &mut points,
            &SpectrumSettings::default(),
            (20.0, 40.0),
            &SpectrumSnapshot {
                floor_db: -120.0,
                frequency_bins: vec![0.0, 20.0, 30.0, 40.0],
                ..Default::default()
            },
            &[0.0, f32::NAN, -10.0, f32::INFINITY],
            (&[0.0, 0.5, 1.0], &[0.0; 4]),
            ((SpectrumSettings::default().floor_db.get(), MAX_DB), 0.0),
            FloorRest {
                capture: -120.0,
                sunk: None,
            },
        );

        assert_eq!(points.len(), 2);
        assert!(points.iter().flatten().all(|value| value.is_finite()));
    }

    #[test]
    fn off_the_open_floor_a_level_at_the_capture_floor_still_rests_on_the_floor() {
        let rest = FloorRest {
            capture: -98.0,
            sunk: None,
        };
        assert_eq!(rest.y(None, f32::NEG_INFINITY), 0.0);
        for (y, margin) in [(-0.3, 0.5), (0.02, 1.0), (0.4, 40.0)] {
            assert_eq!(
                rest.y(Some(y), margin),
                y,
                "0.1 draws a known level as it is"
            );
        }
    }

    #[test]
    fn on_the_open_floor_silence_rests_faded_and_near_it_leads_down_there() {
        let sunk = -0.05;
        let rest = FloorRest {
            capture: -98.0,
            sunk: Some(sunk),
        };
        assert_eq!(rest.y(None, f32::NEG_INFINITY), sunk, "unknown: fully sunk");
        assert_eq!(
            rest.y(Some(0.3), SINK_MARGIN_DB),
            0.3,
            "well above the capture floor"
        );
        assert_eq!(rest.y(Some(0.3), 40.0), 0.3);
        assert_eq!(
            rest.y(Some(0.01), 0.0),
            sunk,
            "at the capture floor: as sunk as silence"
        );
        let halfway = rest.y(Some(0.01), SINK_MARGIN_DB * 0.5);
        assert!((halfway - (sunk + 0.01) * 0.5).abs() < 1e-6, "{halfway}");
    }

    #[test]
    fn on_the_open_floor_a_band_easing_into_silence_keeps_falling_then_fades_without_a_jump() {
        // The worst case: the tilt lifts the capture floor to the display floor (the top
        // octave), so a band just above the capture floor would draw on the floor itself.
        let capture = -98.0;
        let db_range = (capture, 0.0);
        let sunk = -0.05;
        let rest = FloorRest {
            capture,
            sunk: Some(sunk),
        };
        let dt = 1.0 / 60.0;
        let mut ease = BandEase::default();
        let mut ys = Vec::new();
        for frame in 0..900 {
            let mut bands = vec![(16_000.0, if frame == 0 { -60.0 } else { f32::NEG_INFINITY })];
            ease.apply(&mut bands, dt, (0.03, 0.22), capture, false);
            let db = bands[0].1;
            let y = rest.y(
                db.is_finite().then(|| level_down_to(db, db_range, -0.8)),
                db - capture,
            );
            ys.push(y);
        }
        assert_eq!(*ys.last().unwrap(), sunk, "it ends silent, fully sunk");
        let steps: Vec<f32> = ys.array_windows().map(|[a, b]| b - a).collect();
        assert!(
            steps.iter().all(|&step| step <= 1e-6),
            "it never rises while it falls"
        );
        let biggest = steps.iter().fold(0.0_f32, |big, &step| big.max(-step));
        // About 20 dB/s over a 98 dB scale is ~0.0034 a frame; the lead-down adds ~0.006.
        assert!(
            biggest < 0.3 * -sunk,
            "no jump: the biggest step was {biggest}"
        );
        // Before reaching the fade's depth it passes through the fade, over several frames.
        let in_fade = ys.iter().filter(|&&y| y < 0.0 && y > sunk).count();
        assert!(in_fade >= 10, "{in_fade} frames in the fade");
    }

    // One band eased at 94 updates a second (hop 512 at 48 kHz); the drawn dB, frame by frame.
    fn eased(levels: &[f32], adaptive: bool) -> Vec<f32> {
        let dt = 512.0 / 48_000.0;
        let mut ease = BandEase::default();
        levels
            .iter()
            .map(|&db| {
                let mut bands = vec![(110.0, db)];
                ease.apply(&mut bands, dt, (0.03, 0.22), -120.0, adaptive);
                bands[0].1
            })
            .collect()
    }

    // The drawn swing (max - min, dB) over the last second.
    fn last_second_swing(drawn: &[f32]) -> f32 {
        let tail = &drawn[drawn.len() - 94..];
        tail.iter().copied().fold(f32::MIN, f32::max)
            - tail.iter().copied().fold(f32::MAX, f32::min)
    }

    #[test]
    fn adaptive_fall_lets_a_wobble_show_its_swing() {
        // A 24 dB square-ish wobble at 140 BPM eighth notes (about 4.7 swings a second), 6 s.
        let dt = 512.0 / 48_000.0;
        let wobble: Vec<f32> = (0..564)
            .map(|i| {
                let phase = (i as f32 * dt * 140.0 / 60.0 * 2.0).fract();
                if phase < 0.5 { -20.0 } else { -44.0 }
            })
            .collect();
        let set = last_second_swing(&eased(&wobble, false));
        let adaptive = last_second_swing(&eased(&wobble, true));
        assert!(set < 6.0, "the set 220 ms fall hides most of it: {set} dB");
        assert!(
            adaptive > 18.0,
            "adaptive shows most of the 24 dB: {adaptive} dB"
        );
    }

    #[test]
    fn adaptive_fall_leaves_a_steady_noisy_band_alone() {
        // A steady band with calm music's frame-to-frame noise (River Flows In You's raw bands
        // jitter 0.77 dB RMS a frame: uniform +-1.3 dB), 6 s: no rhythm, so it falls as set.
        let levels: Vec<f32> = (0..564)
            .map(|i| {
                -40.0
                    + 1.3
                        * ((i as f32 * 12.9898).sin() * 43_758.547)
                            .rem_euclid(1.0)
                            .mul_add(2.0, -1.0)
            })
            .collect();
        assert_eq!(eased(&levels, true), eased(&levels, false));
    }

    // Bins 0..=n at a 10 Hz spacing, every one at `db`.
    #[test]
    fn band_ease_rises_quickly_and_falls_at_a_steady_rate_in_db() {
        let floor = -120.0;
        let frame = |db: f32| vec![(100.0, db), (1000.0, db)];
        let dt = 1.0 / 60.0;
        let step = |ease: &mut BandEase, db: f32| {
            let mut bands = frame(db);
            ease.apply(&mut bands, dt, (0.03, 0.22), floor, false);
            bands[0].1
        };

        // Off: every frame drawn as measured.
        let mut ease = BandEase::default();
        for db in [-40.0, -10.0, -60.0] {
            let mut bands = frame(db);
            ease.apply(&mut bands, dt, (0.0, 0.0), floor, false);
            assert_eq!(bands, frame(db));
        }

        let mut ease = BandEase::default();
        assert_eq!(
            step(&mut ease, -40.0),
            -40.0,
            "the first frame shows as measured"
        );
        // A 20 dB jump up is all but there after 0.1 s.
        let up = (0..6).map(|_| step(&mut ease, -20.0)).last().unwrap();
        assert!(up > -20.5, "rise reached {up} dB");
        // Into silence it falls about 20 dB/s, the same in every stretch of the fall.
        let first = (0..60)
            .map(|_| step(&mut ease, f32::NEG_INFINITY))
            .last()
            .unwrap();
        let second = (0..60)
            .map(|_| step(&mut ease, f32::NEG_INFINITY))
            .last()
            .unwrap();
        for (drop, from) in [(up - first, "first"), (first - second, "second")] {
            assert!((18.0..22.0).contains(&drop), "{from} second fell {drop} dB");
        }
        // It ends at the floor and is drawn as silent, so the meter can go quiet.
        let last = (0..600)
            .map(|_| step(&mut ease, f32::NEG_INFINITY))
            .last()
            .unwrap();
        assert_eq!(last, f32::NEG_INFINITY);
    }

    #[test]
    fn frequency_smoothing_spreads_the_bass_more_than_the_treble() {
        assert!(
            (erb_octaves(50.0) - 0.85).abs() < 0.1,
            "{}",
            erb_octaves(50.0)
        );
        assert!(
            (erb_octaves(200.0) - 0.33).abs() < 0.05,
            "{}",
            erb_octaves(200.0)
        );
        assert!(erb_octaves(5_000.0) < 0.2);
        assert_eq!(erb_octaves(10.0), 1.0);
        // One loud band among quiet ones, at 60 Hz and at 6 kHz (100 bands, 20 Hz-20 kHz).
        let centers: Vec<f32> = (0..100)
            .map(|n| 20.0 * 1000f32.powf(n as f32 / 99.0))
            .collect();
        let spread = |at: usize| {
            let mut powers = vec![1e-6; 100];
            powers[at] = 1.0;
            smooth_across_frequency(&centers, &mut powers);
            powers.iter().filter(|&&p| p > 0.05).count()
        };
        let (bass, treble) = (spread(16), spread(85));
        assert!(
            bass > treble + 2,
            "bass spread over {bass} bands, treble over {treble}"
        );
        // Flat power stays flat.
        let mut flat = vec![0.25; 100];
        smooth_across_frequency(&centers, &mut flat);
        assert!(flat.iter().all(|&p| (p - 0.25).abs() < 1e-9));
    }

    fn flat_bins(n: usize, db: f32) -> (Vec<f32>, Vec<f32>) {
        ((0..=n).map(|k| k as f32 * 10.0).collect(), vec![db; n + 1])
    }

    #[test]
    fn bands_integrate_power_across_the_bins_they_cover() {
        let (bins, db) = flat_bins(2400, -40.0);
        let settings = SpectrumSettings {
            smooth_points: 50,
            ..SpectrumSettings::default()
        };
        let bands = band_levels(
            &settings,
            &bins,
            &db,
            -200.0,
            (20.0, 20_000.0),
            [10.0, 24_000.0],
        );
        assert_eq!(bands.len(), 50);
        // Log-spaced centres from the range's bottom to its top.
        assert!((bands[0].0 - 20.0).abs() < 1e-3 && (bands[49].0 - 20_000.0).abs() < 1.0);
        // A band narrower than one bin holds one bin's worth; a wide one, the sum over its width.
        assert!(
            (bands[0].1 - -40.0).abs() < 0.1,
            "narrow band: {}",
            bands[0].1
        );
        let (low, high) = (
            (bands[48].0 * bands[49].0).sqrt(),
            bands[49].0 * bands[49].0 / (bands[48].0 * bands[49].0).sqrt(),
        );
        let width_bins = (high - low) / 10.0;
        let expected = -40.0 + 10.0 * width_bins.log10();
        assert!(
            (bands[49].1 - expected).abs() < 0.2,
            "{} vs {expected}",
            bands[49].1
        );
        // Louder than any single bin: power adds up, unlike a mean of dB values.
        assert!(bands[49].1 > -40.0 + 10.0);
    }

    #[test]
    fn bands_hidden_by_the_capture_floor_read_as_silence() {
        let (bins, db) = flat_bins(2400, -150.0);
        let bands = band_levels(
            &SpectrumSettings::default(),
            &bins,
            &db,
            -120.0,
            (20.0, 20_000.0),
            [10.0, 24_000.0],
        );
        assert!(bands.iter().all(|&(_, level)| level == f32::NEG_INFINITY));
    }

    #[test]
    fn auto_range_follows_the_music_inside_the_limits() {
        let mut range = AutoRange::default();
        // Quiet bands around -60 dB, the loudest at -20 dB.
        let mut levels: Vec<f32> = (0..100)
            .map(|i| if i == 50 { -20.0 } else { -60.0 })
            .collect();
        let (low, high) = range.update(&mut levels.clone(), 0.016, -90.0, 0.0, 30.0);
        assert_eq!((low, high), (-60.0, -17.0));
        // The top rises at once...
        levels[50] = -5.0;
        let (_, high) = range.update(&mut levels.clone(), 0.016, -90.0, 0.0, 30.0);
        assert_eq!(high, -2.0);
        // ...and falls back slowly: after 0.5 s it is still well above the new -17 dB target.
        levels[50] = -20.0;
        let mut high = 0.0;
        for _ in 0..31 {
            high = range.update(&mut levels.clone(), 0.016, -90.0, 0.0, 30.0).1;
        }
        assert!(high > -6.0 && high < -2.0, "{high}");
    }

    #[test]
    fn auto_range_keeps_its_minimum_span_and_clamps_to_floor_and_ceiling() {
        let mut flat = vec![-40.0; 100];
        let (low, high) = AutoRange::default().update(&mut flat, 0.016, -90.0, 0.0, 30.0);
        assert!((high - low - 30.0).abs() < 1e-4, "{low}..{high}");
        let mut silent = vec![f32::NEG_INFINITY; 100];
        let (low, high) = AutoRange::default().update(&mut silent, 0.016, -90.0, 0.0, 30.0);
        assert_eq!((low, high), (-90.0, -60.0));
        let mut loud = vec![10.0; 100];
        let (low, high) = AutoRange::default().update(&mut loud, 0.016, -90.0, 0.0, 30.0);
        assert_eq!((low, high), (-30.0, 0.0));
    }
}
