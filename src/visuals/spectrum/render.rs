// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 Maika Namuo

use iced::{Point, Rectangle};
use std::sync::Arc;

use super::afterglow::{self, Afterglow};
use crate::util::color::{lerp_rgba, ramp_segment, rgba_scale_alpha};
use crate::util::lerp;
use crate::visuals::options::SpectrumDisplayMode;
use crate::visuals::palettes::spectrum::DEFAULT_POSITIONS;

/// The keyline under the spectrum line, px in a 1440-px-tall window (docs/design/desk-deltas.md).
pub(in crate::visuals) const KEYLINE_WIDTH: f32 = 5.0;
use crate::visuals::render::common::{
    ClipTransform, GeometryFingerprint, GeometryScratch, QuarterTurn, SdfInstance, SdfPipeline,
    baseline_segment_instance, decimate_line, extend_aa_line_list, extend_keyline,
    gradient_quad_instance, keyline_color, line_point_budget, pack_f32_pair, quad_instance,
    turn_instances,
};

pub(super) const RAMP_SIZE: usize = DEFAULT_POSITIONS.len();
const MIN_BAR_COUNT: usize = 4;
const LINE_THICKNESS: f32 = 1.0;
const SECONDARY_LINE_THICKNESS: f32 = 0.75;
const FLOOR_DROP: f32 = LINE_THICKNESS * 0.5 + 1.0;
// Curve segments drawn between two neighbouring knots of a smooth trace.
const SMOOTH_SUBDIVISIONS: usize = 6;

#[derive(Debug, Clone)]
pub struct SpectrumParams {
    pub bounds: Rectangle,
    pub normalized_points: Arc<Vec<[f32; 2]>>,
    pub secondary_points: Arc<Vec<[f32; 2]>>,
    pub geometry: crate::visuals::GeometryKey,
    pub line_color: [f32; 4],
    pub secondary_line_color: [f32; 4],
    pub ramp: [[f32; 4]; RAMP_SIZE],
    pub stop_positions: [f32; RAMP_SIZE],
    pub stop_spreads: [f32; RAMP_SIZE],
    pub display_mode: SpectrumDisplayMode,
    pub turn: QuarterTurn,
    pub bar_count: usize,
    pub bar_gap: f32,
    pub line_width: f32,
    /// The keyline's width (px) under the main line, if it is on.
    pub keyline: Option<f32>,
    // The plot's share of the height; the curve may sink below it into the rest.
    pub plot_fraction: f32,
    // Draws the line's afterglow under it (line modes only).
    pub afterglow: bool,
}

impl SpectrumParams {
    pub(super) fn geometry_fingerprint(&self) -> GeometryFingerprint {
        [
            self.geometry.revision,
            pack_f32_pair(self.bounds.width, self.bounds.height),
            pack_f32_pair(self.line_color[0], self.line_color[1]),
            pack_f32_pair(self.line_color[2], self.line_color[3]),
            pack_f32_pair(self.secondary_line_color[0], self.secondary_line_color[1]),
            pack_f32_pair(self.secondary_line_color[2], self.secondary_line_color[3])
                ^ u64::from(self.line_width.to_bits())
                ^ (u64::from(self.keyline.map_or(0, f32::to_bits)) << 32),
        ]
    }

    // The unturned frame and the plot inside it: levels map onto the plot, and anything below
    // its floor lands in the space under it.
    fn frame_and_plot(&self) -> (Rectangle, Rectangle) {
        let frame = self.turn.frame(self.bounds);
        let plot = Rectangle {
            height: frame.height * self.plot_fraction,
            ..frame
        };
        (frame, plot)
    }

    fn build_vertices(&self, scratch: &mut GeometryScratch) {
        let (frame, bounds) = self.frame_and_plot();
        let clip = ClipTransform::from_bounds(frame);

        match self.display_mode {
            SpectrumDisplayMode::Line => self.build_lines(scratch, clip, bounds, false),
            SpectrumDisplayMode::Smooth => self.build_lines(scratch, clip, bounds, true),
            SpectrumDisplayMode::Bar => self.build_bars(&mut scratch.instances, clip, bounds),
        }
        turn_instances(&mut scratch.instances, self.turn);
    }

    fn build_lines(
        &self,
        scratch: &mut GeometryScratch,
        clip: ClipTransform,
        bounds: Rectangle,
        smooth: bool,
    ) {
        let pixel_budget = line_point_budget(bounds.width);
        let GeometryScratch {
            instances: vertices,
            points,
            points2,
            scalars: spans,
        } = scratch;
        let baseline = normalized_to_cartesian(bounds, [0.0, 0.0]).1;
        project_line(
            points,
            &self.normalized_points,
            bounds,
            smooth,
            pixel_budget,
        );
        project_line(
            points2,
            &self.secondary_points,
            bounds,
            smooth,
            pixel_budget,
        );

        let ramp =
            |point: (f32, f32)| self.ramp_color((baseline - point.1) / (baseline - bounds.y));
        let mut c0 = points.first().copied().map_or([0.0; 4], ramp);
        // The fill stops at the floor: where the curve sinks below it, only the line goes on.
        let above = |p: (f32, f32)| (p.0, p.1.min(baseline));
        for &[p0, p1] in points.array_windows() {
            let (p0, p1) = (above(p0), above(p1));
            let c1 = ramp(p1);
            if c0[3] > 0.0 || c1[3] > 0.0 {
                // The fill fades out toward the floor, so it glows under the line and leaves
                // no hard bottom edge to the plot.
                let color = lerp_rgba(c0, c1, 0.5);
                vertices.push(baseline_segment_instance(
                    p0,
                    p1,
                    baseline,
                    clip,
                    [color, rgba_scale_alpha(color, 0.0)],
                    true,
                    [1.0, 1.0],
                ));
            }
            c0 = c1;
        }
        extend_aa_line_list(
            vertices,
            points2,
            SECONDARY_LINE_THICKNESS,
            self.secondary_line_color,
            clip,
        );
        // The keyline: the line's own path in crust, under it, as the union of its stroke.
        if let Some(width) = self.keyline {
            extend_keyline(vertices, spans, points, width, keyline_color(), clip, 0.0);
        }
        extend_aa_line_list(vertices, points, self.line_width, self.line_color, clip);
    }

    fn build_bars(&self, verts: &mut Vec<SdfInstance>, clip: ClipTransform, bounds: Rectangle) {
        let pixel_budget = line_point_budget(bounds.width);
        let bar_count = self
            .bar_count
            .clamp(MIN_BAR_COUNT, pixel_budget.max(MIN_BAR_COUNT));
        let unit = bounds.width / bar_count as f32;
        let (bar_w, offset) = (unit * (1.0 - self.bar_gap), unit * self.bar_gap * 0.5);
        let y_at = |amp: f32| normalized_to_cartesian(bounds, [0.0, amp]).1;
        let baseline = y_at(0.0);

        for i in 0..bar_count {
            let [t0, t1] = [i, i + 1].map(|edge| edge as f32 / bar_count as f32);
            let amp = sample_max(&self.normalized_points, t0, t1);
            let x0 = bounds.x + i as f32 * unit + offset;
            let x1 = x0 + bar_w;
            if amp >= 1e-4 {
                let y = y_at(amp);
                let color = self.ramp_color(amp);
                verts.push(gradient_quad_instance(
                    x0,
                    y,
                    x1,
                    baseline,
                    clip,
                    rgba_scale_alpha(color, 0.82),
                    rgba_scale_alpha(color, 0.22),
                ));
            }

            if !self.secondary_points.is_empty() {
                let sec_y = y_at(sample_max(&self.secondary_points, t0, t1));
                let h = SECONDARY_LINE_THICKNESS.max(1.0) * 0.5;
                verts.push(quad_instance(
                    x0,
                    sec_y - h,
                    x1,
                    sec_y + h,
                    clip,
                    self.secondary_line_color,
                ));
            }
        }
    }

    fn ramp_color(&self, amp: f32) -> [f32; 4] {
        let (lo, hi, blend) = ramp_segment(&self.stop_positions, &self.stop_spreads, amp);
        lerp_rgba(self.ramp[lo], self.ramp[hi], blend)
    }
}

/// Appends the trace through `normalized` points, mapped onto `bounds` and decimated to
/// `budget` points; `smooth` threads a spline through them.
fn project_line(
    out: &mut Vec<(f32, f32)>,
    normalized: &[[f32; 2]],
    bounds: Rectangle,
    smooth: bool,
    budget: usize,
) {
    if smooth {
        let curve = spline(normalized);
        out.extend(curve.iter().map(|&p| normalized_to_cartesian(bounds, p)));
    } else {
        out.extend(
            normalized
                .iter()
                .map(|&p| normalized_to_cartesian(bounds, p)),
        );
    }
    decimate_line(out, budget);
}

pub(super) fn normalized_to_cartesian(b: Rectangle, [x, y]: [f32; 2]) -> (f32, f32) {
    (b.x + b.width * x, b.y + (b.height + FLOOR_DROP) * (1.0 - y))
}

pub(super) fn cartesian_to_normalized(b: Rectangle, p: Point) -> [f32; 2] {
    [
        (p.x - b.x) / b.width,
        1.0 - (p.y - b.y) / (b.height + FLOOR_DROP),
    ]
}

fn sample_max(pts: &[[f32; 2]], lo: f32, hi: f32) -> f32 {
    let start = pts.partition_point(|p| p[0] < lo);
    let hi_index = pts.partition_point(|p| p[0] < hi);
    let end = pts.partition_point(|p| p[0] <= hi);
    let at = |x, next| interpolate(x, next, pts.len(), |i| pts[i]);
    pts[start..end]
        .iter()
        .map(|p| p[1])
        .fold(at(lo, start).max(at(hi, hi_index)), f32::max)
}

/// Threads a Catmull-Rom curve through a smooth trace's band points (the state builds them as
/// Easy Effects does, and Easy Effects draws them as a spline). Expects points sorted by x; the
/// curve passes through every point and stays within their x span and 0..=1 in y.
fn spline(knots: &[[f32; 2]]) -> Vec<[f32; 2]> {
    let (Some(&first), Some(&last)) = (knots.first(), knots.last()) else {
        return Vec::new();
    };
    if knots.len() < 3 {
        return knots.to_vec();
    }

    let mut out = Vec::with_capacity((knots.len() - 1) * SMOOTH_SUBDIVISIONS + 1);
    for i in 0..knots.len() - 1 {
        let p0 = knots[i.saturating_sub(1)];
        let (p1, p2) = (knots[i], knots[i + 1]);
        let p3 = knots[(i + 2).min(knots.len() - 1)];
        for step in 0..SMOOTH_SUBDIVISIONS {
            let t = step as f32 / SMOOTH_SUBDIVISIONS as f32;
            let [x, y] = catmull_rom(p0, p1, p2, p3, t);
            // Knots below the floor (negative) stay below it; the top stays inside.
            let floor = p1[1].min(p2[1]).min(0.0);
            out.push([x.clamp(first[0], last[0]), y.clamp(floor, 1.0)]);
        }
    }
    out.push(last);
    out
}

/// A point on the uniform Catmull-Rom segment from `p1` to `p2`, at `t` in `0..=1`.
fn catmull_rom(p0: [f32; 2], p1: [f32; 2], p2: [f32; 2], p3: [f32; 2], t: f32) -> [f32; 2] {
    let (t2, t3) = (t * t, t * t * t);
    std::array::from_fn(|k| {
        0.5 * (2.0 * p1[k]
            + (p2[k] - p0[k]) * t
            + (2.0 * p0[k] - 5.0 * p1[k] + 4.0 * p2[k] - p3[k]) * t2
            + (3.0 * p1[k] - p0[k] - 3.0 * p2[k] + p3[k]) * t3)
    })
}

/// Interpolates linearly between the `[x, y]` samples around `x`, holding the end values past
/// either end. `next` is the first sample at or past `x`.
pub(super) fn interpolate(
    x: f32,
    next: usize,
    len: usize,
    sample: impl Fn(usize) -> [f32; 2],
) -> f32 {
    if next == 0 || next >= len {
        return sample(next.min(len - 1))[1];
    }
    let ([x0, y0], [x1, y1]) = (sample(next - 1), sample(next));
    lerp(y0, y1, (x - x0) / (x1 - x0).max(1e-6))
}

/// The spectrum's SDF geometry and, once a spectrum shows its afterglow, the afterglow's
/// passes and buffers.
pub struct SpectrumPipeline {
    sdf: SdfPipeline,
    afterglow: Option<Afterglow>,
    format: wgpu::TextureFormat,
    line: Vec<(f32, f32)>,
}

impl iced_wgpu::primitive::Pipeline for SpectrumPipeline {
    fn new(device: &wgpu::Device, queue: &wgpu::Queue, format: wgpu::TextureFormat) -> Self {
        Self {
            sdf: <SdfPipeline as iced_wgpu::primitive::Pipeline>::new(device, queue, format),
            afterglow: None,
            format,
            line: Vec::new(),
        }
    }

    fn trim(&mut self) {
        iced_wgpu::primitive::Pipeline::trim(&mut self.sdf);
        if let Some(afterglow) = &mut self.afterglow {
            afterglow.trim();
        }
    }
}

impl iced_wgpu::primitive::Primitive for SpectrumParams {
    type Pipeline = SpectrumPipeline;

    fn prepare(
        &self,
        pipeline: &mut Self::Pipeline,
        device: &wgpu::Device,
        queue: &wgpu::Queue,
        _bounds: &Rectangle,
        viewport: &iced::advanced::graphics::Viewport,
    ) {
        let key = self.geometry.id;
        let fingerprint = Some(self.geometry_fingerprint());
        pipeline
            .sdf
            .prepare_layer(device, queue, "Spectrum", key, fingerprint, |scratch| {
                self.build_vertices(scratch);
            });
        if !self.afterglow {
            return;
        }
        let format = pipeline.format;
        let glow = pipeline
            .afterglow
            .get_or_insert_with(|| Afterglow::new(device, format));
        let (frame, plot) = self.frame_and_plot();
        let scale = viewport.scale_factor();
        // Two points per texel column of the third-resolution buffer.
        let budget = line_point_budget(frame.width * scale / 3.0);
        let smooth = self.display_mode == SpectrumDisplayMode::Smooth;
        pipeline.line.clear();
        project_line(
            &mut pipeline.line,
            &self.normalized_points,
            plot,
            smooth,
            budget,
        );
        let line = afterglow::Line {
            bounds: self.bounds,
            frame,
            plot,
            points: &pipeline.line,
            turn: self.turn,
            scale,
        };
        glow.prepare(device, queue, key, &line);
    }

    fn draw(&self, pipeline: &Self::Pipeline, pass: &mut wgpu::RenderPass<'_>) -> bool {
        // The afterglow needs passes of its own before the frame's, so it draws in `render`.
        if self.afterglow
            && let Some(glow) = &pipeline.afterglow
            && glow.has(self.geometry.id)
        {
            return false;
        }
        pipeline.sdf.draw_layers(pass, &[self.geometry.id]);
        true
    }

    fn render(
        &self,
        pipeline: &Self::Pipeline,
        encoder: &mut wgpu::CommandEncoder,
        target: &wgpu::TextureView,
        clip_bounds: &Rectangle<u32>,
    ) {
        let Some(glow) = &pipeline.afterglow else {
            return;
        };
        glow.render(encoder, target, clip_bounds, self.geometry.id, |pass| {
            pipeline.sdf.draw_layers(pass, &[self.geometry.id]);
        });
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn range_max_handles_interpolation_and_duplicate_positions() {
        let points = [[0.0, 0.1], [0.25, 0.8], [0.25, 0.4], [0.6, 0.3], [1.0, 0.9]];

        for (lo, hi, expected) in [
            (0.1, 0.2, 0.66),
            (0.25, 0.25, 0.8),
            (0.2, 0.6, 0.8),
            (0.6, 0.9, 0.75),
        ] {
            let actual = sample_max(&points, lo, hi);
            assert!((actual - expected).abs() < 1.0e-6, "{lo}..{hi}: {actual}");
        }
    }

    #[test]
    fn spline_passes_through_every_knot_within_bounds() {
        let knots = [[0.0, 0.0], [0.05, 1.0], [0.1, 0.0], [0.6, 0.9], [1.0, 0.1]];
        let curve = spline(&knots);
        assert_eq!(curve.len(), (knots.len() - 1) * SMOOTH_SUBDIVISIONS + 1);
        for (i, knot) in knots.iter().enumerate() {
            assert_eq!(curve[i * SMOOTH_SUBDIVISIONS], *knot, "knot {i}");
        }
        assert!(
            curve
                .iter()
                .all(|&[x, y]| (0.0..=1.0).contains(&x) && (0.0..=1.0).contains(&y))
        );
    }

    #[test]
    fn spline_passes_short_traces_through() {
        assert!(spline(&[]).is_empty());
        let two = [[0.0, 0.3], [1.0, 0.6]];
        assert_eq!(spline(&two), two.to_vec());
    }
}
