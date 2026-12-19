// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 Maika Namuo

use iced::Rectangle;
use std::sync::Arc;

use crate::util::color::rgba_scale_alpha;
use crate::visuals::render::common::sdf_primitive;
use crate::visuals::render::common::{
    ClipTransform, GeometryScratch, amplitude_y, bounds_fingerprint, decimate_line,
    extend_filled_line_faded, line_point_budget,
};

/// 0.1's fill under a trace, as a share of the trace's alpha.
pub(in crate::visuals) const FILL_ALPHA: f32 = 0.3;
// The share of the width, at each end, over which the trace fades out.
const END_FADE: f32 = 0.08;
// A scrolling envelope only softens its oldest end a little.
const ENVELOPE_FADE: f32 = 0.03;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TraceKind {
    /// A waveform in -1..1 about the lane's middle.
    Wave,
    /// A level in 0..1 rising from the lane's floor (3-band mode's treble).
    Envelope,
}

/// One line to draw in a lane, oldest first: phosphor ghosts come before the current trace.
#[derive(Debug, Clone)]
pub struct Trace {
    pub samples: Arc<[f32]>,
    pub color: [f32; 4],
    pub kind: TraceKind,
    /// The stroke (px), or `None` for the panel's line width.
    pub width: Option<f32>,
    /// The fill under it, as a share of its alpha (0.1: `FILL_ALPHA`).
    pub fill: f32,
    /// The share of the lane's width it spans, left to right (0.1: all of it).
    pub span: [f32; 2],
    /// How much of its width fades out at each end, or `None` for its kind's.
    pub fade: Option<f32>,
}

impl Trace {
    /// A trace drawn as 0.1 draws one.
    pub fn classic(samples: Arc<[f32]>, color: [f32; 4], kind: TraceKind) -> Self {
        Self {
            samples,
            color,
            kind,
            width: None,
            fill: FILL_ALPHA,
            span: [0.0, 1.0],
            fade: None,
        }
    }
}

#[derive(Debug, Clone)]
pub struct OscilloscopeParams {
    pub geometry: crate::visuals::GeometryKey,
    pub bounds: Rectangle,
    pub traces: Vec<Trace>,
    pub line_width: f32,
}

impl OscilloscopeParams {
    fn build_vertices(&self, scratch: &mut GeometryScratch) {
        let stroke_width = self.line_width;
        let edge_inset = stroke_width * 0.5 + 0.5;
        let bounds = self.bounds;
        let clip = ClipTransform::from_bounds(bounds);
        let lane = bounds.shrink(iced::padding::vertical(edge_inset.min(bounds.height * 0.5)));
        let vertices = &mut scratch.instances;
        let positions = &mut scratch.points;

        for trace in &self.traces {
            let count = trace.samples.len();
            if count < 2 {
                continue;
            }
            let left = bounds.x + trace.span[0] * bounds.width;
            let width = (trace.span[1] - trace.span[0]) * bounds.width;
            let step = width.max(1.0) / (count - 1) as f32;
            let (baseline, fade) = match trace.kind {
                TraceKind::Wave => (amplitude_y(lane, 0.0), END_FADE),
                TraceKind::Envelope => (lane.y + lane.height, ENVELOPE_FADE),
            };
            let fade = trace.fade.unwrap_or(fade);
            let stroke_width = trace.width.unwrap_or(stroke_width);
            let y_of = |sample: f32| match trace.kind {
                TraceKind::Wave => amplitude_y(lane, sample.clamp(-1.0, 1.0)),
                TraceKind::Envelope => baseline - sample.clamp(0.0, 1.0) * lane.height,
            };
            positions.clear();
            positions.extend(
                trace
                    .samples
                    .iter()
                    .enumerate()
                    .filter(|(_, sample)| sample.is_finite())
                    .map(|(i, &sample)| (left + i as f32 * step, y_of(sample))),
            );
            decimate_line(positions, line_point_budget(width));

            // The trace dissolves at both ends instead of stopping at the pane's edge.
            extend_filled_line_faded(
                vertices,
                positions,
                baseline,
                stroke_width,
                trace.color,
                [
                    rgba_scale_alpha(trace.color, trace.fill),
                    rgba_scale_alpha(trace.color, 0.0),
                ],
                clip,
                fade,
            );
        }
    }
}

sdf_primitive!(
    OscilloscopeParams,
    "Oscilloscope",
    |self| self.geometry.id,
    Some({
        let mut fingerprint = bounds_fingerprint(self.geometry.revision, self.bounds);
        fingerprint[0] ^= u64::from(self.line_width.to_bits()) << 1;
        fingerprint
    })
);

#[cfg(test)]
mod tests {
    use super::*;
    use iced::{Point, Size};

    #[test]
    fn trace_spans_lane_edge_to_edge() {
        let bounds = Rectangle::new(Point::new(10.25, 20.5), Size::new(300.5, 50.5));
        let params = OscilloscopeParams {
            geometry: crate::visuals::GeometryKey::new(),
            bounds,
            traces: vec![Trace::classic(
                (0..4096).map(|i| [1.0, -1.0][i % 2]).collect(),
                [1.0; 4],
                TraceKind::Wave,
            )],
            line_width: 1.0,
        };
        let mut scratch = GeometryScratch::default();
        params.build_vertices(&mut scratch);
        let points = &scratch.points;
        let assert_near = |actual: f32, edge: f32| assert!((actual - edge).abs() < 1e-3);
        assert_near(points[0].0, bounds.x);
        assert_near(points[points.len() - 1].0, bounds.x + bounds.width);
        let top = points.iter().map(|p| p.1).fold(f32::INFINITY, f32::min);
        let bottom = points.iter().map(|p| p.1).fold(f32::NEG_INFINITY, f32::max);
        assert_near(top, bounds.y + 1.0);
        assert_near(bottom, bounds.y + bounds.height - 1.0);
    }
}
