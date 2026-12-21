// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 Maika Namuo

use iced::{Color, Point, Rectangle};
use std::collections::VecDeque;
use std::sync::Arc;

use super::afterglow::{self, Afterglow};
use crate::util::color::{color_to_rgba, lerp_rgba, ramp_segment, rgba_scale_alpha};
use crate::util::lerp;
use crate::visuals::options::SpectrumDisplayMode;
use crate::visuals::palettes::spectrum::DEFAULT_POSITIONS;

/// The keyline under the spectrum line, px in a 1440-px-tall window (docs/design/desk-deltas.md).
pub(in crate::visuals) const KEYLINE_WIDTH: f32 = 5.0;
use crate::visuals::render::common::{
    ClipTransform, GeometryFingerprint, GeometryScratch, QuarterTurn, RadialDotTemplate,
    SdfInstance, SdfPipeline, Sink, baseline_segment_instance, decimate_line, extend_aa_line_list,
    extend_coloured_line, extend_keyline_sunk, extend_sunk_line, gradient_quad_instance,
    keyline_color, line_instance, line_point_budget, pack_f32_pair, quad_instance, turn_instances,
};

pub(super) const RAMP_SIZE: usize = DEFAULT_POSITIONS.len();
const MIN_BAR_COUNT: usize = 4;
const LINE_THICKNESS: f32 = 1.0;
const SECONDARY_LINE_THICKNESS: f32 = 0.75;
const FLOOR_DROP: f32 = LINE_THICKNESS * 0.5 + 1.0;
// Curve segments drawn between two neighbouring knots of a smooth trace.
const SMOOTH_SUBDIVISIONS: usize = 6;

// MelodyThread (docs/design/desk-deltas.md). Lengths are in the 1720x1440 reference window's
// pixels, scaled by the spectrum's bounds height (in the stacked layout it spans the window).
const REFERENCE_HEIGHT: f32 = 1440.0;
/// On the open floor, how far below the plot's floor (px of a 1440-px-tall window) the line has
/// faded out: the floor is at 806, the scope's loud swings reach up to about 875.
const SINK_DEPTH: f32 = 40.0;
// `contour-lavender`, already the voice's colour in 0.1 (the backdrop's lips).
const THREAD_COLOR: Color = Color::from_rgb8(180, 190, 254);
const THREAD_ALPHA: f32 = 0.85;
const BEAD_ALPHA: f32 = 0.95;
// How far a point falls each second, and how long the thread lives, thinning and fading.
const THREAD_FALL: f32 = 74.0;
const THREAD_LIFE_S: f32 = 3.4;
// The thread's width from the quietest to the loudest voice.
const THREAD_WIDTH: (f32, f32) = (0.9, 4.3);
// The bead's radius past half the thread's fresh width.
const BEAD_MARGIN: f32 = 1.0;
// A voice gone for less than this is still the same phrase: the thread carries on unbroken.
const THREAD_BRIDGE_S: f32 = 0.1;
// Curve segments between two neighbouring points of the thread, once they lie apart.
const THREAD_SUBDIVISIONS: usize = 3;
const THREAD_SUBDIVIDE_PX: f32 = 2.0;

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
    // The open floor: the line fades out within SINK_DEPTH below the plot's floor, where the
    // scope's lane is, instead of sinking through it as 0.1's stacked layout lets it.
    pub sink_fade: bool,
    // The main line in the scope's band colours, when that option is on.
    pub band_colours: Option<BandColours>,
    // MelodyThread, when it is on.
    pub melody: Option<MelodyParams>,
}

/// The main line coloured by band, as the scope's segments are: `colors` left to right, joined
/// at `edges` (normalized x across the plot, ascending).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct BandColours {
    pub edges: [f32; 2],
    pub colors: [[f32; 4]; 3],
}

/// Half the width (px of a 1440-px-tall window) over which one band colour turns into the next.
const BAND_BLEND: f32 = 14.0;

impl BandColours {
    /// The colour at normalized `x`, its alpha `alpha`: each edge a short smooth blend over
    /// `blend` (normalized) either side.
    fn at(&self, x: f32, blend: f32, alpha: f32) -> [f32; 4] {
        let step = |edge: f32| {
            let t = ((x - edge) / blend.max(1e-6) * 0.5 + 0.5).clamp(0.0, 1.0);
            t * t * (3.0 - 2.0 * t)
        };
        let [a, b, c] = self.colors;
        let color = lerp_rgba(lerp_rgba(a, b, step(self.edges[0])), c, step(self.edges[1]));
        [color[0], color[1], color[2], alpha]
    }
}

/// One point the melody left on the spectrum line.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct ThreadPoint {
    // Where it left the line: across the plot, and the line's level there (normalized).
    pub at: [f32; 2],
    // Seconds since then; it has fallen `THREAD_FALL` reference pixels each second.
    pub age: f32,
    // The voice's loudness then, 0..=1, which sets the width.
    pub loudness: f32,
    // Points of one run are threaded together; the next run starts after the voice stopped.
    pub run: u32,
}

/// The last `THREAD_LIFE_S` seconds of the melody's points, oldest first.
#[derive(Debug, Clone, Default)]
pub struct MelodyThread {
    points: VecDeque<ThreadPoint>,
    run: u32,
    // Seconds since the voice was last heard; None until it is.
    silent_for: Option<f32>,
    // Where the voice was last heard (normalized x) and how loud.
    last: Option<(f32, f32)>,
}

impl MelodyThread {
    /// Ages every point by `elapsed` seconds, drops those past the thread's life, and leaves
    /// `drop` (where the voice sits on the line now, and how loud it is), if it sings.
    pub(super) fn advance(&mut self, elapsed: f32, drop: Option<([f32; 2], f32)>) {
        let elapsed = elapsed.max(0.0);
        for point in &mut self.points {
            point.age += elapsed;
        }
        while self
            .points
            .front()
            .is_some_and(|point| point.age >= THREAD_LIFE_S)
        {
            self.points.pop_front();
        }
        let silent_for = self.silent_for.map(|silent| silent + elapsed);
        let Some((at, loudness)) = drop else {
            self.silent_for = silent_for;
            return;
        };
        if silent_for.is_none_or(|silent| silent > THREAD_BRIDGE_S) {
            self.run = self.run.wrapping_add(1);
        }
        self.points.push_back(ThreadPoint {
            at,
            age: 0.0,
            loudness,
            run: self.run,
        });
        self.silent_for = Some(0.0);
        self.last = Some((at[0], loudness));
    }

    /// Where the bead sits across the plot and how loud the voice is, while it sings.
    pub(super) fn bead(&self) -> Option<(f32, f32)> {
        self.last.filter(|_| {
            self.silent_for
                .is_some_and(|silent| silent <= THREAD_BRIDGE_S)
        })
    }

    pub(super) fn points(&self) -> impl Iterator<Item = &ThreadPoint> {
        self.points.iter()
    }

    pub(super) fn is_empty(&self) -> bool {
        self.points.is_empty()
    }

    pub(super) fn clear(&mut self) {
        *self = Self::default();
    }
}

/// What the spectrum draws of the melody this frame.
#[derive(Debug, Clone)]
pub struct MelodyParams {
    pub points: Arc<Vec<ThreadPoint>>,
    // The bead on the line (normalized) and the voice's loudness.
    pub bead: Option<([f32; 2], f32)>,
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
        if let Some(melody) = &self.melody {
            self.build_thread(vertices, clip, bounds, &melody.points);
        }
        let sink = self.sink_fade.then(|| Sink {
            floor: baseline,
            depth: SINK_DEPTH * self.reference_scale(),
        });
        match sink {
            Some(sink) => extend_sunk_line(
                vertices,
                points2,
                SECONDARY_LINE_THICKNESS,
                self.secondary_line_color,
                clip,
                sink,
            ),
            None => extend_aa_line_list(
                vertices,
                points2,
                SECONDARY_LINE_THICKNESS,
                self.secondary_line_color,
                clip,
            ),
        }
        // The keyline: the line's own path in crust, under it, as the union of its stroke.
        if let Some(width) = self.keyline {
            extend_keyline_sunk(
                vertices,
                spans,
                points,
                width,
                keyline_color(),
                clip,
                0.0,
                sink,
            );
        }
        match (self.band_colours, sink) {
            (Some(bands), sink) => {
                let blend = BAND_BLEND * self.reference_scale() / bounds.width.max(1.0);
                let alpha = self.line_color[3];
                let color = |p: (f32, f32)| {
                    let x = (p.0 - bounds.x) / bounds.width.max(1.0);
                    let color = bands.at(x, blend, alpha);
                    sink.map_or(color, |sink| rgba_scale_alpha(color, sink.weight(p.1)))
                };
                extend_coloured_line(vertices, points, self.line_width, clip, color);
            }
            (None, Some(sink)) => {
                extend_sunk_line(
                    vertices,
                    points,
                    self.line_width,
                    self.line_color,
                    clip,
                    sink,
                );
            }
            (None, None) => {
                extend_aa_line_list(vertices, points, self.line_width, self.line_color, clip);
            }
        }
        if let Some((at, loudness)) = self.melody.as_ref().and_then(|melody| melody.bead) {
            let scale = self.reference_scale();
            let (x, y) = normalized_to_cartesian(bounds, at);
            let radius = (0.5 * thread_width(loudness) + BEAD_MARGIN) * scale;
            let color = color_to_rgba(THREAD_COLOR.scale_alpha(BEAD_ALPHA));
            vertices.push(
                RadialDotTemplate::new([x, y, 1.0], 0.0, radius, clip, false)
                    .instance((0.0, 0.0), color),
            );
        }
    }

    // Reference-window pixels to logical pixels.
    fn reference_scale(&self) -> f32 {
        self.bounds.height / REFERENCE_HEIGHT
    }

    /// The thread through `points` as a Catmull-Rom curve, each run on its own, every piece its
    /// own width and alpha (the SDF line has butt ends, so neighbours barely overlap).
    fn build_thread(
        &self,
        out: &mut Vec<SdfInstance>,
        clip: ClipTransform,
        plot: Rectangle,
        points: &[ThreadPoint],
    ) {
        let scale = self.reference_scale();
        let color = color_to_rgba(THREAD_COLOR);
        let knots: Vec<ThreadKnot> = points
            .iter()
            .map(|point| thread_knot(point, plot, scale))
            .collect();
        for run in knots.chunk_by(|a, b| a.run == b.run) {
            for i in 0..run.len().saturating_sub(1) {
                let (k1, k2) = (run[i], run[i + 1]);
                let k0 = run[i.saturating_sub(1)];
                let k3 = run[(i + 2).min(run.len() - 1)];
                let (dx, dy) = (k2.at[0] - k1.at[0], k2.at[1] - k1.at[1]);
                let steps = if dx * dx + dy * dy > THREAD_SUBDIVIDE_PX * THREAD_SUBDIVIDE_PX {
                    THREAD_SUBDIVISIONS
                } else {
                    1
                };
                let along = |t: f32| {
                    let [x, y] = catmull_rom(k0.at, k1.at, k2.at, k3.at, t);
                    let color = rgba_scale_alpha(color, lerp(k1.alpha, k2.alpha, t));
                    ((x, y), color)
                };
                let mut from = along(0.0);
                for step in 1..=steps {
                    let t = step as f32 / steps as f32;
                    let to = along(t);
                    let width = lerp(k1.width, k2.width, t - 0.5 / steps as f32);
                    if width > 0.0 {
                        out.push(line_instance(from.0, to.0, from.1, to.1, width, clip));
                    }
                    from = to;
                }
            }
        }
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

#[derive(Debug, Clone, Copy)]
struct ThreadKnot {
    at: [f32; 2],
    width: f32,
    alpha: f32,
    run: u32,
}

// A fresh thread's width in reference pixels at `loudness`.
fn thread_width(loudness: f32) -> f32 {
    lerp(THREAD_WIDTH.0, THREAD_WIDTH.1, loudness.clamp(0.0, 1.0))
}

// Where `point` is now in `plot` (it has fallen since it left the line), how wide and how opaque.
fn thread_knot(point: &ThreadPoint, plot: Rectangle, scale: f32) -> ThreadKnot {
    let (x, y) = normalized_to_cartesian(plot, point.at);
    let left = (1.0 - point.age / THREAD_LIFE_S).clamp(0.0, 1.0);
    ThreadKnot {
        at: [x, y + point.age * THREAD_FALL * scale],
        width: thread_width(point.loudness) * scale * left,
        alpha: THREAD_ALPHA * left,
        run: point.run,
    }
}

/// The level the drawn line shows at `x` (normalized): `points`' polyline, or for a smooth trace
/// the spline `build_lines` draws through them. None off the trace's ends.
pub(super) fn line_level_at(points: &[[f32; 2]], x: f32, smooth: bool) -> Option<f32> {
    let (first, last) = (points.first()?, points.last()?);
    if !(first[0]..=last[0]).contains(&x) {
        return None;
    }
    let next = points.partition_point(|p| p[0] < x);
    if !smooth || points.len() < 3 || next == 0 {
        return Some(interpolate(x, next, points.len(), |i| points[i]));
    }
    // The spline's pieces between the two knots around `x`, as `spline` builds them.
    let i = next - 1;
    let (p1, p2) = (points[i], points[i + 1]);
    let (p0, p3) = (
        points[i.saturating_sub(1)],
        points[(i + 2).min(points.len() - 1)],
    );
    let floor = p1[1].min(p2[1]).min(0.0);
    let piece: Vec<[f32; 2]> = (0..=SMOOTH_SUBDIVISIONS)
        .map(|step| {
            let [px, py] = catmull_rom(p0, p1, p2, p3, step as f32 / SMOOTH_SUBDIVISIONS as f32);
            [px.clamp(first[0], last[0]), py.clamp(floor, 1.0)]
        })
        .collect();
    let next = piece.partition_point(|p| p[0] < x);
    Some(interpolate(x, next, piece.len(), |k| piece[k]))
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
    fn band_colours_hold_each_band_and_blend_only_at_the_edges() {
        let [peach, pink, mauve] = [
            [1.0, 0.0, 0.0, 1.0],
            [0.0, 1.0, 0.0, 1.0],
            [0.0, 0.0, 1.0, 1.0],
        ];
        let bands = BandColours {
            edges: [0.366, 0.767],
            colors: [peach, pink, mauve],
        };
        let at = |x| bands.at(x, 0.01, 0.9);
        assert_eq!(at(0.0), [1.0, 0.0, 0.0, 0.9]);
        assert_eq!(at(0.355), [1.0, 0.0, 0.0, 0.9]);
        assert_eq!(at(0.5), [0.0, 1.0, 0.0, 0.9]);
        assert_eq!(at(1.0), [0.0, 0.0, 1.0, 0.9]);
        // Halfway at an edge, and the alpha is always the line's.
        let edge = at(0.366);
        assert!(
            (edge[0] - 0.5).abs() < 1e-5 && (edge[1] - 0.5).abs() < 1e-5,
            "{edge:?}"
        );
        assert_eq!(edge[3], 0.9);
    }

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

    const FRAME_S: f32 = 1.0 / 47.0;

    fn sung(thread: &mut MelodyThread, seconds: f32, x: f32) {
        for _ in 0..(seconds / FRAME_S).round() as usize {
            thread.advance(FRAME_S, Some(([x, 0.6], 0.5)));
        }
    }

    fn silent(thread: &mut MelodyThread, seconds: f32) {
        for _ in 0..(seconds / FRAME_S).round() as usize {
            thread.advance(FRAME_S, None);
        }
    }

    #[test]
    fn thread_points_fall_74_reference_pixels_a_second_and_thin_out() {
        let plot = Rectangle::new(Point::new(0.0, 0.0), iced::Size::new(1720.0, 864.0));
        let point = |age| ThreadPoint {
            at: [0.5, 0.6],
            age,
            loudness: 1.0,
            run: 0,
        };
        for (height, scale) in [(1440.0, 1.0), (720.0, 0.5)] {
            let fresh = thread_knot(&point(0.0), plot, height / REFERENCE_HEIGHT);
            let fallen = thread_knot(&point(1.0), plot, height / REFERENCE_HEIGHT);
            assert_eq!(
                fresh.at,
                [860.0, normalized_to_cartesian(plot, [0.5, 0.6]).1]
            );
            assert!((fallen.at[1] - fresh.at[1] - 74.0 * scale).abs() < 1e-3);
            assert_eq!(fallen.at[0], fresh.at[0]);
            assert!((fresh.width - 4.3 * scale).abs() < 1e-5);
            assert!(fallen.width < fresh.width && fallen.alpha < fresh.alpha);
        }
        let quiet = thread_knot(
            &ThreadPoint {
                loudness: 0.0,
                ..point(0.0)
            },
            plot,
            1.0,
        );
        assert!((quiet.width - 0.9).abs() < 1e-5);
    }

    #[test]
    fn thread_points_drop_out_after_3_4_seconds() {
        let mut thread = MelodyThread::default();
        thread.advance(0.0, Some(([0.3, 0.5], 1.0)));
        silent(&mut thread, 3.3);
        let ages: Vec<f32> = thread.points().map(|point| point.age).collect();
        assert_eq!(ages.len(), 1);
        assert!((ages[0] - 3.3).abs() < 0.03, "{ages:?}");
        silent(&mut thread, 0.15);
        assert!(thread.is_empty());

        // A held note keeps 3.4 s of points, each where the line was when it left.
        sung(&mut thread, 6.0, 0.4);
        let oldest = thread.points().next().unwrap().age;
        assert!(oldest < THREAD_LIFE_S && oldest > THREAD_LIFE_S - 2.0 * FRAME_S);
        assert!(thread.points().all(|point| point.at == [0.4, 0.6]));
    }

    #[test]
    fn thread_breaks_when_the_voice_stops_and_bridges_a_dropout() {
        let mut thread = MelodyThread::default();
        sung(&mut thread, 0.5, 0.3);
        assert_eq!(thread.bead(), Some((0.3, 0.5)));
        // One unvoiced frame is not the singing stopping.
        silent(&mut thread, FRAME_S);
        sung(&mut thread, 0.2, 0.35);
        let runs = |thread: &MelodyThread| {
            let mut runs: Vec<u32> = thread.points().map(|point| point.run).collect();
            runs.dedup();
            runs.len()
        };
        assert_eq!(runs(&thread), 1);

        silent(&mut thread, 0.3);
        assert_eq!(thread.bead(), None, "the bead leaves with the voice");
        let before = thread.points().count();
        sung(&mut thread, 0.2, 0.7);
        assert_eq!(runs(&thread), 2);
        assert_eq!(thread.points().count(), before + 9);

        // Runs are threaded apart: two lone points draw nothing, one run of them a curve.
        let params = |points: Vec<ThreadPoint>| SpectrumParams {
            bounds: Rectangle::new(Point::new(0.0, 0.0), iced::Size::new(1720.0, 1440.0)),
            normalized_points: Arc::new(Vec::new()),
            secondary_points: Arc::new(Vec::new()),
            geometry: crate::visuals::GeometryKey::new(),
            line_color: [1.0; 4],
            secondary_line_color: [1.0; 4],
            ramp: [[1.0; 4]; RAMP_SIZE],
            stop_positions: DEFAULT_POSITIONS,
            stop_spreads: [1.0; RAMP_SIZE],
            display_mode: SpectrumDisplayMode::Line,
            turn: QuarterTurn::new(0),
            bar_count: 64,
            bar_gap: 0.1,
            line_width: 1.0,
            plot_fraction: 0.6,
            keyline: None,
            afterglow: false,
            sink_fade: false,
            band_colours: None,
            melody: Some(MelodyParams {
                points: Arc::new(points),
                bead: None,
            }),
        };
        let drawn = |points: Vec<ThreadPoint>| {
            let params = params(points.clone());
            let mut out = Vec::new();
            let frame = params.bounds;
            let clip = ClipTransform::from_bounds(frame);
            params.build_thread(&mut out, clip, frame, &points);
            out.len()
        };
        let point = |x, run| ThreadPoint {
            at: [x, 0.5],
            age: 0.5,
            loudness: 0.5,
            run,
        };
        assert_eq!(drawn(vec![point(0.2, 1), point(0.6, 2)]), 0);
        assert_eq!(
            drawn(vec![point(0.2, 1), point(0.6, 1)]),
            THREAD_SUBDIVISIONS
        );
    }

    #[test]
    fn line_level_follows_the_drawn_line() {
        let knots = [[0.0, 0.0], [0.2, 0.8], [0.5, 0.1], [0.7, 0.6], [1.0, 0.2]];
        let level = line_level_at(&knots, 0.35, false).unwrap();
        assert!((level - 0.45).abs() < 1e-6, "{level}");
        assert_eq!(line_level_at(&knots, 1.2, false), None);
        let curve = spline(&knots);
        for x in [0.05, 0.33, 0.5, 0.61, 0.99] {
            let next = curve.partition_point(|p| p[0] < x);
            let drawn = interpolate(x, next, curve.len(), |i| curve[i]);
            let level = line_level_at(&knots, x, true).unwrap();
            assert!((level - drawn).abs() < 1e-5, "{x}: {level} vs {drawn}");
        }
    }

    #[test]
    fn spline_passes_short_traces_through() {
        assert!(spline(&[]).is_empty());
        let two = [[0.0, 0.3], [1.0, 0.6]];
        assert_eq!(spline(&two), two.to_vec());
    }
}
