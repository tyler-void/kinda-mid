// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 Maika Namuo

use super::bands::{BANDS, BASS, BandFrame, MID, TREBLE};
use super::processor::{OscilloscopeSnapshot, TRACE_COUNT};
use super::render::{KEYLINE_WIDTH, OscilloscopeParams, Trace, TraceKind};
use super::styles::{SEGMENT_EDGES, SegmentsFrame};
use crate::persistence::settings::OscilloscopeSettings;
use crate::util::{
    audio::{Channel, smoothing_weight},
    color::{color_to_rgba, rgba_scale_alpha},
    lerp,
};
use crate::visuals::options::BandLayout;
use crate::visuals::palettes;
use crate::visuals::render::common::{
    KEYLINE_REFERENCE_HEIGHT, keyline_width, lane_bounds, paragraph,
};
use iced::advanced::graphics::text::Paragraph;
use iced::advanced::text;
use iced::{Color, Point, Rectangle, Size};
use std::collections::VecDeque;
use std::sync::Arc;

// Phosphor: at most this many earlier traces per lane, dropped once fainter than GHOST_FLOOR.
const GHOSTS: usize = 8;
const GHOST_FLOOR: f32 = 0.04;
// A ghost starts at this share of the trace's alpha, then fades as e^(-age / phosphor).
const GHOST_ALPHA: f32 = 0.55;
// Overlaid band traces are translucent, so the others show through.
const OVERLAY_ALPHA: f32 = 0.75;
const LABEL_SIZE: f32 = 10.0;
const LABEL_INSET: f32 = 6.0;
const BAND_NAMES: [&str; BANDS] = ["bass", "mid", "treble"];

/// An earlier trace of a band lane and how long ago it was replaced (s).
#[derive(Debug, Clone)]
struct Ghost {
    samples: Arc<[f32]>,
    age: f32,
}

crate::macros::default_struct! {
    pub(crate) struct OscilloscopeState {
        snapshot: OscilloscopeSnapshot = OscilloscopeSnapshot::default(),
        palette: [Color; TRACE_COUNT] = palettes::oscilloscope::COLORS,
        settings: OscilloscopeSettings = OscilloscopeSettings::default(),
        // The height of the window this visual is in (the keyline scales with it).
        window_height: f32 = KEYLINE_REFERENCE_HEIGHT,
        geometry: crate::visuals::GeometryKey = crate::visuals::GeometryKey::new(),
        lane_keys: [u64; BANDS] = std::array::from_fn(|_| crate::visuals::next_key()),
        ghosts: [VecDeque<Ghost>; 2] = Default::default(),
        // Each label's text and its laid-out paragraph, rebuilt only when the text changes.
        labels: Vec<(String, Paragraph)> = Vec::new(),
    }
}

impl OscilloscopeState {
    pub fn reset_audio(&mut self) {
        self.snapshot = OscilloscopeSnapshot::default();
        self.ghosts.iter_mut().for_each(VecDeque::clear);
        self.geometry.invalidate();
    }

    pub fn update_view_settings(&mut self, settings: &OscilloscopeSettings) {
        if settings.bands != self.settings.bands || settings.phosphor.get() == 0.0 {
            self.ghosts.iter_mut().for_each(VecDeque::clear);
        }
        self.settings = *settings;
        if self.ignores_audio() {
            self.snapshot = OscilloscopeSnapshot::default();
        }
        self.geometry.invalidate();
    }

    crate::visuals::palette_setter!(oscilloscope => geometry);

    pub fn apply_snapshot(&mut self, mut snapshot: OscilloscopeSnapshot) {
        self.geometry.invalidate();
        if snapshot.bands.is_some() {
            self.age_ghosts(snapshot.epoch, snapshot.elapsed);
            self.snapshot = snapshot;
            return;
        }
        let time_constant = self.settings.persistence_time_constant.get();
        let weight = smoothing_weight(snapshot.elapsed, time_constant);
        if weight < 1.0
            && !self.snapshot.samples.is_empty()
            && snapshot.epoch == self.snapshot.epoch
            && snapshot.channels == self.snapshot.channels
            && snapshot.samples_per_channel == self.snapshot.samples_per_channel
            && snapshot.slots[..snapshot.channels] == self.snapshot.slots[..self.snapshot.channels]
        {
            // Blended in the incoming buffer: the shown one is shared with the last frame drawn.
            for (current, &previous) in Arc::make_mut(&mut snapshot.samples)
                .iter_mut()
                .zip(self.snapshot.samples.iter())
            {
                let incoming = *current;
                *current = lerp(previous, incoming, weight);
                crate::util::audio::flush_denormal_f32(current);
                // A trace fading into silence ends below half a pixel, so the visual can go quiet.
                if incoming == 0.0 && current.abs() < 1.0e-3 {
                    *current = 0.0;
                }
            }
        }

        self.snapshot = snapshot;
    }

    // Phosphor: the bass and mid traces just replaced become ghosts; older ones age and fade out.
    fn age_ghosts(&mut self, epoch: u64, elapsed: f32) {
        let phosphor = self.settings.phosphor.get();
        let previous = self.snapshot.bands.as_ref();
        for (lane, ghosts) in [BASS, MID].into_iter().zip(&mut self.ghosts) {
            // A new epoch (the processor was reset or reconfigured) starts the phosphor afresh.
            if phosphor <= 0.0 || self.snapshot.epoch != epoch {
                ghosts.clear();
                continue;
            }
            ghosts.iter_mut().for_each(|ghost| ghost.age += elapsed);
            if let Some(frame) = previous {
                ghosts.push_back(Ghost {
                    samples: Arc::clone(&frame.lanes[lane]),
                    age: elapsed,
                });
            }
            while ghosts.len() > GHOSTS
                || ghosts
                    .front()
                    .is_some_and(|ghost| ghost_alpha(ghost.age, phosphor) < GHOST_FLOOR)
            {
                ghosts.pop_front();
            }
        }
    }

    pub(in crate::visuals) fn ignores_audio(&self) -> bool {
        if self.settings.bands {
            return self.settings.channel_1 == Channel::None;
        }
        [self.settings.channel_1, self.settings.channel_2] == [Channel::None; 2]
    }

    pub(in crate::visuals) fn is_quiescent(&self) -> bool {
        if self.settings.bands {
            return self.snapshot.bands.as_ref().is_some_and(|frame| {
                frame
                    .lanes
                    .iter()
                    .all(|lane| lane.iter().all(|&v| v == 0.0))
            }) && self.ghosts.iter().all(VecDeque::is_empty);
        }
        let channels = usize::from(self.settings.channel_1 != Channel::None)
            + usize::from(self.settings.channel_2 != Channel::None);
        self.snapshot.channels == channels
            && self.snapshot.samples.iter().all(|&sample| sample == 0.0)
    }

    fn params(&self, lane: usize, bounds: Rectangle, traces: Vec<Trace>) -> OscilloscopeParams {
        OscilloscopeParams {
            geometry: crate::visuals::GeometryKey {
                id: if lane == 0 {
                    self.geometry.id
                } else {
                    self.lane_keys[lane]
                },
                ..self.geometry
            },
            bounds,
            traces,
            line_width: self.settings.line_width.get().clamp(0.5, 4.0),
            keyline: self
                .settings
                .keyline
                .then(|| keyline_width(KEYLINE_WIDTH, self.window_height)),
        }
    }

    /// The height of the window this visual is drawn in.
    pub(crate) fn set_window_height(&mut self, height: f32) {
        if (height - self.window_height).abs() > 0.5 {
            self.window_height = height;
            self.geometry.invalidate();
        }
    }

    pub fn visual_params(&self, bounds: Rectangle) -> Vec<OscilloscopeParams> {
        if let Some(frame) = &self.snapshot.bands {
            return self.band_params(frame, bounds);
        }
        if let Some(frame) = &self.snapshot.segments {
            return vec![self.params(0, bounds, segment_traces(frame))];
        }
        let snapshot = &self.snapshot;
        let channels = snapshot.channels;
        let stacked = self.settings.stacked;
        let lanes = if stacked { channels.min(1) } else { channels };
        let colors = self.palette.map(color_to_rgba);
        let trace = |channel: usize| {
            let start = channel * snapshot.samples_per_channel;
            Trace::classic(
                snapshot.samples[start..start + snapshot.samples_per_channel].into(),
                colors[snapshot.slots[channel]],
                TraceKind::Wave,
            )
        };
        (0..lanes)
            .filter_map(|lane| {
                let mut traces: Vec<Trace> = if stacked {
                    (0..channels).rev().map(trace).collect()
                } else {
                    vec![trace(lane)]
                };
                // The calm style: 0.1's trace as a ghost that flashes on hits, the body over it.
                if let (Some(calm), Some(first)) = (&snapshot.calm, traces.last().cloned()) {
                    let ghost = CALM_GHOST.0 + (CALM_GHOST.1 - CALM_GHOST.0) * calm.hit;
                    for trace in &mut traces {
                        trace.color = rgba_scale_alpha(trace.color, ghost);
                        trace.fill = 0.0;
                        trace.keyline = false;
                    }
                    traces.push(Trace {
                        width: Some(CALM_BODY_WIDTH),
                        fill: CALM_BODY_FILL,
                        ..Trace::classic(
                            Arc::clone(&calm.body),
                            [
                                first.color[0],
                                first.color[1],
                                first.color[2],
                                CALM_BODY_ALPHA,
                            ],
                            TraceKind::Wave,
                        )
                    });
                }
                Some(self.params(lane, lane_bounds(bounds, lanes, lane)?, traces))
            })
            .collect()
    }

    /// The band colours, from the theme's two oscilloscope colours: bass the first, treble the
    /// second, the mids between them.
    fn band_colors(&self) -> [[f32; 4]; BANDS] {
        let [first, second] = self.palette.map(color_to_rgba);
        let mid = std::array::from_fn(|i| lerp(first[i], second[i], 0.5));
        [first, mid, second]
    }

    fn band_traces(&self, frame: &BandFrame, lane: usize, alpha: f32) -> Vec<Trace> {
        let color = rgba_scale_alpha(self.band_colors()[lane], alpha);
        let phosphor = self.settings.phosphor.get();
        let mut traces = Vec::new();
        if lane != TREBLE {
            traces.extend(self.ghosts[lane].iter().map(|ghost| Trace {
                keyline: false,
                ..Trace::classic(
                    Arc::clone(&ghost.samples),
                    rgba_scale_alpha(color, ghost_alpha(ghost.age, phosphor)),
                    TraceKind::Wave,
                )
            }));
        }
        traces.push(Trace::classic(
            Arc::clone(&frame.lanes[lane]),
            color,
            if lane == TREBLE {
                TraceKind::Envelope
            } else {
                TraceKind::Wave
            },
        ));
        traces
    }

    fn band_params(&self, frame: &BandFrame, bounds: Rectangle) -> Vec<OscilloscopeParams> {
        match self.settings.band_layout {
            // Treble on top, bass at the bottom, as on a spectrum turned upright.
            BandLayout::Stacked => [TREBLE, MID, BASS]
                .into_iter()
                .enumerate()
                .filter_map(|(row, lane)| {
                    let lane_bounds = lane_bounds(bounds, BANDS, row)?;
                    Some(self.params(row, lane_bounds, self.band_traces(frame, lane, 1.0)))
                })
                .collect(),
            // The envelope behind, the waves over it.
            BandLayout::Overlaid => {
                let traces = [TREBLE, BASS, MID]
                    .into_iter()
                    .flat_map(|lane| self.band_traces(frame, lane, OVERLAY_ALPHA))
                    .collect();
                vec![self.params(0, bounds, traces)]
            }
        }
    }

    /// The labels band mode draws: each band's name and the gain applied to it, so a lifted
    /// trace never passes for a loud one. Stacked: one per lane; overlaid: one line.
    fn label_texts(&self) -> Vec<(String, usize)> {
        let Some(frame) = &self.snapshot.bands else {
            return Vec::new();
        };
        let gain = |lane: usize| format!("{} \u{00d7}{:.1}", BAND_NAMES[lane], frame.gains[lane]);
        match self.settings.band_layout {
            BandLayout::Stacked => [TREBLE, MID, BASS]
                .into_iter()
                .enumerate()
                .map(|(row, lane)| (gain(lane), row))
                .collect(),
            BandLayout::Overlaid => vec![([BASS, MID, TREBLE].map(gain).join("  \u{00b7}  "), 0)],
        }
    }

    fn update_labels(&mut self) -> Vec<usize> {
        let texts = self.label_texts();
        self.labels.truncate(texts.len());
        let mut rows = Vec::with_capacity(texts.len());
        for (i, (text, row)) in texts.into_iter().enumerate() {
            let stale = self.labels.get(i).is_none_or(|(shown, _)| *shown != text);
            if stale {
                let laid_out = paragraph(&text, LABEL_SIZE, Size::new(600.0, LABEL_SIZE * 2.0));
                if i < self.labels.len() {
                    self.labels[i] = (text, laid_out);
                } else {
                    self.labels.push((text, laid_out));
                }
            }
            rows.push(row);
        }
        rows
    }
}

fn ghost_alpha(age: f32, phosphor: f32) -> f32 {
    if phosphor <= 0.0 {
        0.0
    } else {
        GHOST_ALPHA * (-age / phosphor).exp()
    }
}

crate::visuals::visualization_widget!(
    Oscilloscope,
    OscilloscopeState,
    |this, renderer, theme, bounds| {
        let mut state = this.state.borrow_mut();
        let params = state.visual_params(bounds);
        for params in params {
            renderer.draw_primitive(params.bounds, params);
        }
        let rows = state.update_labels();
        if rows.is_empty() {
            return;
        }
        let lanes = match state.settings.band_layout {
            BandLayout::Stacked => BANDS,
            BandLayout::Overlaid => 1,
        };
        let color = Color {
            a: 0.6,
            ..theme.extended_palette().background.base.text
        };
        for ((_, label), row) in state.labels.iter().zip(rows) {
            let Some(lane) = lane_bounds(bounds, lanes, row) else {
                continue;
            };
            let at = Point::new(lane.x + LABEL_INSET, lane.y + LABEL_INSET * 0.5);
            text::Renderer::fill_paragraph(renderer, label, at, color, lane);
        }
    }
);

/// The calm style (docs/design/desk-deltas.md, CalmScope): 0.1's trace as a ghost at 16%, lifted
/// to 78% by a hit; the body line 1.7 px at 95%, its fill at 13%.
const CALM_GHOST: (f32, f32) = (0.16, 0.78);
const CALM_BODY_WIDTH: f32 = 1.7;
const CALM_BODY_ALPHA: f32 = 0.95;
const CALM_BODY_FILL: f32 = 0.13;

/// The segments style (docs/design/desk-deltas.md, BandScope): bass, mids and treble side by
/// side, each under its own frequencies (the spectrum's log axis, 20 Hz-20 kHz: 250 Hz at
/// 36.6%, 4 kHz at 76.7%), in Catppuccin Mocha peach, pink and mauve, each tapering to the
/// baseline over 7% at its ends so the three join as one line, filled at 13%.
const SEGMENT_COLORS: [[f32; 4]; 3] = [
    [
        0xFA as f32 / 255.0,
        0xB3 as f32 / 255.0,
        0x87 as f32 / 255.0,
        0.92,
    ],
    [
        0xF5 as f32 / 255.0,
        0xC2 as f32 / 255.0,
        0xE7 as f32 / 255.0,
        0.95,
    ],
    [
        0xCB as f32 / 255.0,
        0xA6 as f32 / 255.0,
        0xF7 as f32 / 255.0,
        0.92,
    ],
];
const SEGMENT_TAPER: f32 = 0.07;
const SEGMENT_FILL: f32 = 0.13;

fn log_x(hz: f32) -> f32 {
    (hz / 20.0).ln() / 1000f32.ln()
}

fn segment_traces(frame: &SegmentsFrame) -> Vec<Trace> {
    let (low, high) = SEGMENT_EDGES;
    let edges = [0.0, log_x(low), log_x(high), 1.0];
    frame
        .parts
        .iter()
        .enumerate()
        .map(|(band, part)| {
            let n = part.len().max(2);
            let taper = |i: usize| {
                let u = (i as f32 + 0.5) / n as f32;
                let smooth = |t: f32| {
                    let t = t.clamp(0.0, 1.0);
                    t * t * (3.0 - 2.0 * t)
                };
                smooth(u / SEGMENT_TAPER) * smooth((1.0 - u) / SEGMENT_TAPER)
            };
            let samples: Arc<[f32]> = part.iter().enumerate().map(|(i, v)| v * taper(i)).collect();
            Trace {
                fill: SEGMENT_FILL,
                span: [edges[band], edges[band + 1]],
                fade: Some(0.0),
                ..Trace::classic(samples, SEGMENT_COLORS[band], TraceKind::Wave)
            }
        })
        .collect()
}
