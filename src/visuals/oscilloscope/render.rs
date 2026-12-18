// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 Maika Namuo

use iced::Rectangle;
use std::ops::Range;
use std::sync::Arc;

use super::processor::TRACE_COUNT;
use crate::util::color::rgba_scale_alpha;
use crate::visuals::render::common::sdf_primitive;
use crate::visuals::render::common::{
    ClipTransform, GeometryScratch, amplitude_y, bounds_fingerprint, decimate_line,
    extend_filled_line_faded, line_point_budget,
};

const FILL_ALPHA: f32 = 0.3;
// The share of the width, at each end, over which the trace fades out.
const END_FADE: f32 = 0.08;

#[derive(Debug, Clone)]
pub struct OscilloscopeParams {
    pub geometry: crate::visuals::GeometryKey,
    pub bounds: Rectangle,
    pub channels: Range<usize>,
    pub samples_per_channel: usize,
    pub slots: [usize; TRACE_COUNT],
    pub samples: Arc<[f32]>,
    pub colors: [[f32; 4]; TRACE_COUNT],
    pub line_width: f32,
}

impl OscilloscopeParams {
    fn build_vertices(&self, scratch: &mut GeometryScratch) {
        let stroke_width = self.line_width;
        let edge_inset = stroke_width * 0.5 + 0.5;

        let samples_per_channel = self.samples_per_channel;
        let bounds = self.bounds;
        let clip = ClipTransform::from_bounds(bounds);
        let trace = bounds.shrink(iced::padding::vertical(edge_inset.min(bounds.height * 0.5)));
        let baseline = amplitude_y(trace, 0.0);
        let step = bounds.width.max(1.0) / (samples_per_channel - 1) as f32;

        let vertices = &mut scratch.instances;
        let positions = &mut scratch.points;

        for channel_idx in self.channels.clone().rev() {
            let start = channel_idx * samples_per_channel;
            let channel_samples = &self.samples[start..start + samples_per_channel];
            let color = self.colors[self.slots[channel_idx]];

            positions.clear();
            positions.extend(
                channel_samples
                    .iter()
                    .enumerate()
                    .filter(|(_, sample)| sample.is_finite())
                    .map(|(i, &sample)| {
                        (
                            bounds.x + i as f32 * step,
                            amplitude_y(trace, sample.clamp(-1.0, 1.0)),
                        )
                    }),
            );
            decimate_line(positions, line_point_budget(bounds.width));

            // The trace dissolves at both ends instead of stopping at the pane's edge.
            extend_filled_line_faded(
                vertices,
                positions,
                baseline,
                stroke_width,
                color,
                [
                    rgba_scale_alpha(color, FILL_ALPHA),
                    rgba_scale_alpha(color, 0.0),
                ],
                clip,
                END_FADE,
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
            channels: 0..1,
            samples_per_channel: 4096,
            slots: [0, 1],
            samples: (0..4096).map(|i| [1.0, -1.0][i % 2]).collect(),
            colors: [[1.0; 4]; TRACE_COUNT],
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
