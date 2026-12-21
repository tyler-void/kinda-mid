// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 Maika Namuo

use iced::Rectangle;
use std::ops::Deref;
use std::sync::Arc;

use super::processor::{BAND_COUNT, FULL_BAND};
use crate::util::{
    color::{color_to_rgba, lerp_rgba, rgba_scale_alpha},
    lerp,
};
use crate::visuals::options::{
    CorrelationMeterMode, CorrelationMeterSide, StereometerMode, StereometerScale,
};
use crate::visuals::palettes::stereometer::{SIZE as PALETTE_SIZE, slot};
use crate::visuals::render::common::{
    ClipTransform, RadialDotTemplate, SdfInstance, amplitude_y, bounds_fingerprint,
    gradient_quad_instance, line_instance, quad_instance, sdf_primitive,
};
use iced::Color;

// For length >= f32::EPSILON: radius = min((0.66834 * length)^0.3, 1).
const SCALED_MODE_MIN_SQUARED: f32 = f32::EPSILON * f32::EPSILON;
const SCALED_MODE_SATURATION_SQUARED: f32 = 2.238_747_4;
const SCALED_MODE_SCALE: f32 = 0.886_133_7;
const SCALED_MODE_EXPONENT: f32 = -0.35;
const LINEAR_GUIDE_LEVELS: [f32; 3] = [1.0 / 3.0, 2.0 / 3.0, 1.0];
// -48, -24, -12, and 0 dBFS.
const SCALED_GUIDE_LEVELS: [f32; 4] = [0.0039810717, 0.06309573, 0.25118864, 1.0];
const GRID_SEGMENTS: usize = 16;
const GRID_LINE_WIDTH: f32 = 1.0;
const GRID_CORNERS: [(f32, f32); 4] = [(1.0, 1.0), (-1.0, 1.0), (-1.0, -1.0), (1.0, -1.0)];
const GRID_AXES: [((f32, f32), (f32, f32)); 2] =
    [((1.0, 1.0), (-1.0, -1.0)), ((1.0, -1.0), (-1.0, 1.0))];

const CORR_W: f32 = 28.0;
const CORR_PAD: f32 = 4.0;
pub(super) const CORR_LABEL_GAP: f32 = 5.0;
pub(super) const CORR_LABEL_H: f32 = 12.0;
pub(super) const CORR_LABEL_W: f32 = 16.0;
pub(super) const CORR_TRAIL_LEN: usize = 32;
pub(super) const CORR_TRAIL_STEP: f32 = 1.0 / 60.0;
const CORR_VPAD_RATIO: f32 = 5.0 / 64.0;
const CORR_EDGE: f32 = 6.0;

// StereoField (docs/design/desk-deltas.md). The bands' dots: Catppuccin Mocha peach, pink and
// mauve (band-bass, band-mid, band-treble), bass to treble, at 55%. The theme's band slots stay
// 0.1's: a palette's size is fixed by the theme files already written.
const FIELD_BAND_COLORS: [Color; BAND_COUNT] = [
    Color::from_rgb8(0xFA, 0xB3, 0x87),
    Color::from_rgb8(0xF5, 0xC2, 0xE7),
    Color::from_rgb8(0xCB, 0xA6, 0xF7),
];
const FIELD_BAND_ALPHA: f32 = 0.55;
// The rim's stroke (px) and alpha: base + per unit of loudness.
// The rim reads as texture behind the scope (docs/design/desk-deltas.md's hierarchy): at most
// 3 px at 40%. It was 8.2 px at 75%, the loudest thing on screen.
const RIM_WIDTH: (f32, f32) = (1.0, 2.0);
const RIM_ALPHA: (f32, f32) = (0.18, 0.22);
// The widest rim's half: the disc is drawn this much smaller, so the rim is never cut.
const RIM_INSET: f32 = (RIM_WIDTH.0 + RIM_WIDTH.1) * 0.5;
const RIM_SEGMENTS_PER_HALF_TURN: usize = 64;
pub(super) const FIELD_LABEL_GAP: f32 = 3.0;

// A field dot's opacity by its age in samples (0 the newest): full through the window, then
// fading to nothing across the trail.
fn field_fade(age: usize, window: usize, trail: usize) -> f32 {
    match age.checked_sub(window) {
        None => 1.0,
        Some(age) => 1.0 - (age + 1) as f32 / (trail + 1) as f32,
    }
}

fn rim_width(loudness: f32) -> f32 {
    RIM_WIDTH.0 + RIM_WIDTH.1 * loudness.clamp(0.0, 1.0)
}

// `ink` while L and R agree, toward `out_of_phase` only as they cancel (correlation below 0):
// music's correlation is nearly always positive, so an in-phase tint would be on all the time.
// Its alpha scaled by 0.18 + 0.22 x loudness.
fn rim_color(ink: [f32; 4], out_of_phase: [f32; 4], correlation: f32, loudness: f32) -> [f32; 4] {
    let color = lerp_rgba(ink, out_of_phase, cancelling(correlation));
    rgba_scale_alpha(color, RIM_ALPHA.0 + RIM_ALPHA.1 * loudness.clamp(0.0, 1.0))
}

// How far L and R cancel: 0 for any positive correlation, 1 fully out of phase.
fn cancelling(correlation: f32) -> f32 {
    (-correlation).clamp(0.0, 1.0)
}

fn corr_opacity(age: usize, trail_len: usize) -> f32 {
    (1.0 - (age + 1) as f32 / trail_len as f32).powf(2.4)
}

fn scaled_point(x: f32, y: f32) -> (f32, f32) {
    let squared = x * x + y * y;
    if squared < SCALED_MODE_MIN_SQUARED {
        return (0.0, 0.0);
    }
    let scale = if squared < SCALED_MODE_SATURATION_SQUARED {
        SCALED_MODE_SCALE * squared.powf(SCALED_MODE_EXPONENT)
    } else if squared.is_finite() {
        squared.sqrt().recip()
    } else {
        let len = x.hypot(y);
        return (x / len, y / len);
    };
    (x * scale, y * scale)
}

#[derive(Debug, Clone, Copy, Default)]
pub struct FixedTrail([f32; CORR_TRAIL_LEN], usize);

impl FixedTrail {
    pub(super) fn advance(&mut self, value: f32, steps: usize) {
        let steps = steps.min(CORR_TRAIL_LEN);
        self.1 = (self.1 + steps).clamp(1, CORR_TRAIL_LEN);
        self.0[..self.1].rotate_right(steps);
        self.0[..steps.max(1)].fill(value);
    }
}

impl Deref for FixedTrail {
    type Target = [f32];
    fn deref(&self) -> &Self::Target {
        &self.0[..self.1]
    }
}

// What the field draws with, beside the points.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct FieldParams {
    // Samples in the window and in the trail before it.
    pub window: usize,
    pub trail: usize,
    pub loudness: f32,
    pub correlation: f32,
}

#[derive(Debug, Clone)]
pub struct StereometerParams {
    pub geometry: crate::visuals::GeometryKey,
    pub grid: crate::visuals::GeometryKey,
    pub bounds: Rectangle,
    pub points: [Arc<[(f32, f32)]>; BAND_COUNT + 1],
    pub palette: [[f32; 4]; PALETTE_SIZE],
    pub mode: StereometerMode,
    pub scale: StereometerScale,
    pub dot_radius: f32,
    pub rotation: i8,
    pub flip: bool,
    pub unipolar: bool,
    pub correlation_meter: CorrelationMeterMode,
    pub correlation_meter_side: CorrelationMeterSide,
    pub trails: [FixedTrail; BAND_COUNT + 1],
    // StereoField, in place of the mode's trace and the correlation bar.
    pub field: Option<FieldParams>,
}

#[derive(Debug, Clone, Copy)]
struct Projection {
    cx: f32,
    cy: f32,
    sin_t: f32,
    cos_t: f32,
    fit: f32,
    radius: f32,
    flip: bool,
    unipolar: bool,
    scale: StereometerScale,
}

impl Projection {
    fn from_params(p: &StereometerParams, bounds: Rectangle) -> Self {
        let scale = if p.mode == StereometerMode::Lissajous && p.field.is_none() {
            StereometerScale::Linear
        } else {
            p.scale
        };
        let mut projection = Self::new(scale, p.rotation, p.flip, p.unipolar, bounds);
        if p.field.is_some() {
            projection.radius = (projection.radius - RIM_INSET).max(0.0);
        }
        projection
    }

    fn new(
        scale: StereometerScale,
        rotation: i8,
        flip: bool,
        unipolar: bool,
        bounds: Rectangle,
    ) -> Self {
        let half_w = bounds.width * 0.5;
        let half_h = bounds.height * 0.5;
        let cx = bounds.x + half_w;
        let (cy, extent) = if unipolar {
            (bounds.y + bounds.height, half_w.min(bounds.height))
        } else {
            (bounds.y + half_h, half_w.min(half_h))
        };
        let (sin_t, cos_t) = (f32::from(rotation) * std::f32::consts::FRAC_PI_4).sin_cos();
        let fit = match scale {
            StereometerScale::Linear => (cos_t.abs() + sin_t.abs()).recip(),
            StereometerScale::Scaled => 1.0,
        };
        Self {
            cx,
            cy,
            sin_t,
            cos_t,
            fit,
            radius: (extent - 2.0).max(0.0),
            flip,
            unipolar,
            scale,
        }
    }

    fn project(self, l: f32, r: f32) -> (f32, f32) {
        self.to_screen(self.visible(self.unit(l, r)))
    }

    fn visible(self, (x, y): (f32, f32)) -> (f32, f32) {
        if self.unipolar && y > 0.0 {
            (-x, -y)
        } else {
            (x, y)
        }
    }

    fn segment(self, a: (f32, f32), b: (f32, f32)) -> Option<((f32, f32), (f32, f32))> {
        let (a, b) = (self.unit(a.0, a.1), self.unit(b.0, b.1));
        let (a, b) = if self.unipolar {
            clip_segment_to_visible_unipolar_half(a, b)?
        } else {
            (a, b)
        };
        Some((self.to_screen(a), self.to_screen(b)))
    }

    fn rotated(self, l: f32, r: f32) -> (f32, f32) {
        let (l, r) = if self.flip { (r, l) } else { (l, r) };
        (
            l * self.cos_t + r * self.sin_t,
            l * self.sin_t - r * self.cos_t,
        )
    }

    fn unit(self, l: f32, r: f32) -> (f32, f32) {
        let (x, y) = self.rotated(l, r);
        match self.scale {
            StereometerScale::Linear => (x * self.fit, y * self.fit),
            StereometerScale::Scaled => scaled_point(x, y),
        }
    }

    fn to_screen(self, (x, y): (f32, f32)) -> (f32, f32) {
        (self.cx + x * self.radius, self.cy + y * self.radius)
    }
}

fn clip_segment_to_visible_unipolar_half(
    a: (f32, f32),
    b: (f32, f32),
) -> Option<((f32, f32), (f32, f32))> {
    let boundary = || (lerp(a.0, b.0, a.1 / (a.1 - b.1)), 0.0);
    match (a.1 > 0.0, b.1 > 0.0) {
        (true, true) => None,
        (true, false) => Some((boundary(), b)),
        (false, true) => Some((a, boundary())),
        (false, false) => Some((a, b)),
    }
}

// Each point with its opacity; the newest is the most opaque.
fn fading(points: &[(f32, f32)], alpha: f32) -> impl Iterator<Item = (f32, f32, f32)> + '_ {
    let count = points.len() as f32;
    points
        .iter()
        .zip(1..)
        .map(move |(&(l, r), age)| (l, r, alpha * age as f32 / count))
}

impl StereometerParams {
    fn add_grid_vertices(
        &self,
        vertices: &mut Vec<SdfInstance>,
        projection: Projection,
        clip: ClipTransform,
    ) {
        let color = self.palette[slot::GRID];
        if color[3] < f32::EPSILON {
            return;
        }

        let levels: &[f32] = match projection.scale {
            StereometerScale::Linear => &LINEAR_GUIDE_LEVELS,
            StereometerScale::Scaled => &SCALED_GUIDE_LEVELS,
        };
        let mut add_line = |a: (f32, f32), b: (f32, f32)| {
            for seg in 0..GRID_SEGMENTS {
                let t0 = seg as f32 / GRID_SEGMENTS as f32;
                let t1 = (seg + 1) as f32 / GRID_SEGMENTS as f32;
                if let Some((p0, p1)) = projection.segment(
                    (lerp(a.0, b.0, t0), lerp(a.1, b.1, t0)),
                    (lerp(a.0, b.0, t1), lerp(a.1, b.1, t1)),
                ) {
                    vertices.push(line_instance(p0, p1, color, color, GRID_LINE_WIDTH, clip));
                }
            }
        };
        for &radius in levels {
            for (edge, &(x, y)) in GRID_CORNERS.iter().enumerate() {
                let (nx, ny) = GRID_CORNERS[(edge + 1) % GRID_CORNERS.len()];
                add_line((x * radius, y * radius), (nx * radius, ny * radius));
            }
        }

        let axes = 1 + usize::from(self.mode != StereometerMode::Lissajous || self.field.is_some());
        GRID_AXES[..axes].iter().for_each(|&(a, b)| add_line(a, b));
    }

    pub(super) fn meter_layout(&self) -> (Rectangle, Option<Rectangle>) {
        // The arc (open floor) and the field's rim are drawn on the vector's own rim: neither
        // takes room beside it.
        let has_meter = self.correlation_meter != CorrelationMeterMode::Off
            && self.field.is_none()
            && self.correlation_meter_side != CorrelationMeterSide::Arc;
        let left = self.correlation_meter_side == CorrelationMeterSide::Left;
        let scale = match self.correlation_meter {
            CorrelationMeterMode::SingleBand => 0.5,
            _ => 1.0,
        };
        let available_height = self.bounds.height.max(0.0);
        let width = (available_height * 5.0 / 32.0).min(CORR_W) * scale;
        let margin = if has_meter {
            CORR_EDGE + width + CORR_LABEL_GAP + CORR_LABEL_W + CORR_PAD
        } else {
            0.0
        };
        let vector = Rectangle {
            x: self.bounds.x + if left { margin } else { 0.0 },
            width: (self.bounds.width - margin).max(0.0),
            ..self.bounds
        };
        let meter = has_meter.then(|| {
            let x = if left {
                self.bounds.x + CORR_EDGE
            } else {
                (self.bounds.x + self.bounds.width - width - CORR_EDGE).max(self.bounds.x)
            };
            let vpad = (available_height * CORR_VPAD_RATIO)
                .max(CORR_LABEL_H * 0.5)
                .min(available_height * 0.5);
            Rectangle {
                x,
                y: self.bounds.y + vpad,
                width,
                height: (available_height - 2.0 * vpad).max(0.0),
            }
        });
        (vector, meter)
    }

    fn add_trace_vertices(
        &self,
        out: &mut Vec<SdfInstance>,
        projection: Projection,
        clip: ClipTransform,
    ) {
        let [cr, cg, cb, ca] = self.palette[slot::TRACE];
        let radial_scale = match projection.scale {
            StereometerScale::Linear => projection.fit,
            StereometerScale::Scaled => -1.0,
        };
        let dots = RadialDotTemplate::new(
            [projection.cx, projection.cy, projection.radius],
            radial_scale,
            self.dot_radius,
            clip,
            self.mode == StereometerMode::DotCloudBands && self.field.is_none(),
        );
        let dot = |l, r, color| dots.instance(projection.visible(projection.rotated(l, r)), color);

        if let Some(field) = self.field {
            // Every sample of each band, oldest first, so the newest dots lie on top.
            for (points, color) in self.points[1..].iter().zip(FIELD_BAND_COLORS) {
                let [r, g, b, a] = color_to_rgba(color);
                let alpha = a * FIELD_BAND_ALPHA;
                let newest = points.len().saturating_sub(1);
                out.extend(points.iter().enumerate().map(|(index, &(left, right))| {
                    let fade = field_fade(newest - index, field.window, field.trail);
                    dot(left, right, [r, g, b, alpha * fade])
                }));
            }
            return;
        }

        let points = &self.points[FULL_BAND];
        match self.mode {
            StereometerMode::DotCloud => {
                out.extend(fading(points, ca).map(|(l, r, alpha)| dot(l, r, [cr, cg, cb, alpha])));
            }
            StereometerMode::Lissajous => {
                if points.len() >= 2 {
                    let last = (points.len() - 1) as f32;
                    let color_at = |i: usize| [cr, cg, cb, ca * (i as f32 / last)];
                    out.extend(points.array_windows().enumerate().map(
                        |(i, &[(l0, r0), (l1, r1)])| {
                            let p0 = projection.project(l0, r0);
                            let p1 = projection.project(l1, r1);
                            line_instance(p0, p1, color_at(i), color_at(i + 1), 1.5, clip)
                        },
                    ));
                }
            }
            StereometerMode::DotCloudBands => {
                let bands = &self.palette[slot::BANDS..];
                for (points, [r, g, b, a]) in self.points[1..].iter().zip(bands) {
                    out.extend(fading(points, *a).map(|(left, right, factor)| {
                        dot(left, right, [r * factor, g * factor, b * factor, 0.0])
                    }));
                }
            }
        }
    }

    // The half-disc's rim (the whole circle when not unipolar) as the meter: its width and
    // alpha follow the loudness, its colour the correlation.
    fn add_rim_vertices(
        &self,
        out: &mut Vec<SdfInstance>,
        projection: Projection,
        field: FieldParams,
        clip: ClipTransform,
    ) {
        let palette = &self.palette;
        let color = rim_color(
            palette[slot::CORR_CENTER],
            palette[slot::CORR_NEGATIVE],
            field.correlation,
            field.loudness,
        );
        if color[3] < f32::EPSILON || projection.radius <= 0.0 {
            return;
        }
        let width = rim_width(field.loudness);
        let (start, turn) = if projection.unipolar {
            (std::f32::consts::PI, std::f32::consts::PI)
        } else {
            (0.0, std::f32::consts::TAU)
        };
        let segments = RIM_SEGMENTS_PER_HALF_TURN * if projection.unipolar { 1 } else { 2 };
        let point = |step: usize| {
            let (sin, cos) = (start + turn * step as f32 / segments as f32).sin_cos();
            (
                projection.cx + cos * projection.radius,
                projection.cy + sin * projection.radius,
            )
        };
        out.extend(
            (0..segments)
                .map(|step| line_instance(point(step), point(step + 1), color, color, width, clip)),
        );
    }

    // Where the faint L and R go: inside the rim at the ends of the base, each on the side
    // its channel leans toward. Returns the base's y, its inner left and right x, and whether
    // L is on the left.
    pub(super) fn field_base(&self) -> Option<(f32, [f32; 2], bool)> {
        self.field?;
        let projection = Projection::from_params(self, self.meter_layout().0);
        let reach = projection.radius - RIM_INSET - FIELD_LABEL_GAP;
        if reach <= 0.0 {
            return None;
        }
        let left_is_l = projection.project(1.0, 0.0).0 <= projection.cx;
        Some((
            projection.cy,
            [projection.cx - reach, projection.cx + reach],
            left_is_l,
        ))
    }

    /// The correlation as the tint of the vector's outer arc (docs/design/desk-deltas.md,
    /// Layout): toward the in-phase colour as L and R agree, toward the out-of-phase colour as
    /// they cancel, its alpha 0.10 + 0.22 x |correlation|, 1.2 px.
    fn add_correlation_arc(
        &self,
        out: &mut Vec<SdfInstance>,
        projection: Projection,
        clip: ClipTransform,
    ) {
        const SEGMENTS: usize = 96;
        let correlation = self.trails[FULL_BAND]
            .first()
            .copied()
            .unwrap_or(0.0)
            .clamp(-1.0, 1.0);
        // Faint ink while L and R agree; redder and stronger only as they cancel.
        let cancel = cancelling(correlation);
        let base = lerp_rgba(
            self.palette[slot::CORR_CENTER],
            self.palette[slot::CORR_NEGATIVE],
            cancel,
        );
        let color = [base[0], base[1], base[2], 0.10 + 0.22 * cancel];
        // The upper half circle for a unipolar vector, the whole circle otherwise.
        let sweep = if projection.unipolar {
            std::f32::consts::PI
        } else {
            std::f32::consts::TAU
        };
        let point = |i: usize| {
            let angle = sweep * i as f32 / SEGMENTS as f32;
            projection.to_screen((angle.cos(), -angle.sin()))
        };
        out.extend(
            (0..SEGMENTS).map(|i| line_instance(point(i), point(i + 1), color, color, 1.2, clip)),
        );
    }

    fn add_correlation_vertices(
        &self,
        out: &mut Vec<SdfInstance>,
        alpha: &mut Vec<f32>,
        bounds: Rectangle,
        clip: ClipTransform,
    ) {
        if bounds.width <= 0.0 || bounds.height <= 0.0 {
            return;
        }

        let val_y = |value| amplitude_y(bounds, value);
        let center = val_y(0.0);
        let marker_h = (self.bounds.height / 128.0).clamp(1.0, 3.0) * 0.5;
        let y_min = bounds.y as i32;
        let height = (bounds.height as i32 + 1).max(0) as usize;
        let y_max = y_min + height as i32 - 1;

        let (trails, palette) = (&self.trails, &self.palette);

        let quad =
            |y0, y1, color| quad_instance(bounds.x, y0, bounds.x + bounds.width, y1, clip, color);
        out.push(quad(
            bounds.y,
            bounds.y + bounds.height,
            palette[slot::CORR_BACKGROUND],
        ));
        for y in [val_y(1.0), center, val_y(-1.0)] {
            out.push(quad(y - 0.5, y + 0.5, palette[slot::CORR_CENTER]));
        }

        let mut draw_trail =
            |x: f32, width: f32, trail: &[f32], positive: [f32; 4], negative: [f32; 4]| {
                let inset = (width * 0.5).min(0.25);
                let (x0, x1) = (x + inset, x + width - inset);
                let color = |is_negative| if is_negative { negative } else { positive };
                if trail.len() > 1 {
                    alpha.clear();
                    alpha.resize(height, 0.0);
                    for (age, &[newer, older]) in trail.array_windows().enumerate() {
                        let opacity = corr_opacity(age, trail.len());
                        let (y0, y1) = (val_y(newer), val_y(older));
                        let (top, bottom) = (y0.min(y1) as i32, (y0.max(y1) + 2.0) as i32);
                        for y in top.max(y_min)..=bottom.min(y_max) {
                            let index = (y - y_min) as usize;
                            alpha[index] = alpha[index].max(opacity);
                        }
                    }
                    for (index, &[top_alpha, bottom_alpha]) in alpha.array_windows().enumerate() {
                        if top_alpha > 0.0 || bottom_alpha > 0.0 {
                            let y0 = (y_min + index as i32) as f32;
                            let y1 = y0 + 1.0;
                            let top = rgba_scale_alpha(color(y0 > center), top_alpha);
                            let bottom = rgba_scale_alpha(color(y1 > center), bottom_alpha);
                            out.push(gradient_quad_instance(x0, y0, x1, y1, clip, top, bottom));
                        }
                    }
                }
                if let Some(&current) = trail.first() {
                    let y = val_y(current);
                    let (top, bottom) = (y - marker_h, y + marker_h);
                    let color = color(current < 0.0);
                    out.push(quad_instance(x0, top, x1, bottom, clip, color));
                }
            };

        let full = &trails[FULL_BAND];
        if self.correlation_meter == CorrelationMeterMode::MultiBand {
            let color = rgba_scale_alpha(palette[slot::CORR_CENTER], 0.25);
            draw_trail(bounds.x, bounds.width, full, color, color);
            let width = bounds.width / BAND_COUNT as f32;
            for band in 0..BAND_COUNT {
                let (x, color) = (bounds.x + band as f32 * width, palette[slot::BANDS + band]);
                draw_trail(x, width, &trails[band + 1], color, color);
            }
        } else {
            let (positive, negative) = (palette[slot::CORR_POSITIVE], palette[slot::CORR_NEGATIVE]);
            draw_trail(bounds.x, bounds.width, full, positive, negative);
        }
    }
}

sdf_primitive!(
    StereometerParams,
    "Stereometer",
    layers |self, scratch| {
        (self.grid.id, Some(bounds_fingerprint(self.grid.revision, self.bounds))) => {
            self.add_grid_vertices(
                &mut scratch.instances,
                Projection::from_params(self, self.meter_layout().0),
                ClipTransform::from_bounds(self.bounds),
            );
        },
        (self.geometry.id, Some(bounds_fingerprint(self.geometry.revision, self.bounds))) => {
            let clip = ClipTransform::from_bounds(self.bounds);
            let (vector, correlation) = self.meter_layout();
            let projection = Projection::from_params(self, vector);
            if let Some(field) = self.field {
                self.add_rim_vertices(&mut scratch.instances, projection, field, clip);
            }
            self.add_trace_vertices(&mut scratch.instances, projection, clip);
            if let Some(meter) = correlation {
                self.add_correlation_vertices(
                    &mut scratch.instances, &mut scratch.scalars, meter, clip,
                );
            }
            // With the field on, its rim is the meter, so no second arc.
            if self.correlation_meter_side == CorrelationMeterSide::Arc
                && self.correlation_meter != CorrelationMeterMode::Off
                && self.field.is_none()
            {
                self.add_correlation_arc(&mut scratch.instances, projection, clip);
            }
        },
    }
);

#[cfg(test)]
mod tests {
    use super::*;
    use StereometerScale::{Linear, Scaled};

    #[test]
    fn sdf_shader_mirrors_the_scaled_curve() {
        use crate::visuals::render::common::{shader_constant, shader_module};
        let module = shader_module(include_str!("../render/shaders/sdf.wgsl"));
        for (name, value) in [
            ("SCALED_MODE_MIN_SQUARED", SCALED_MODE_MIN_SQUARED),
            (
                "SCALED_MODE_SATURATION_SQUARED",
                SCALED_MODE_SATURATION_SQUARED,
            ),
            ("SCALED_MODE_SCALE", SCALED_MODE_SCALE),
            ("SCALED_MODE_EXPONENT", SCALED_MODE_EXPONENT),
        ] {
            let mirrored = shader_constant(&module, name);
            assert_eq!(mirrored, wgpu::naga::Literal::F32(value), "{name}");
        }
    }

    const EPS: f32 = 1e-4;
    const BOUNDS: Rectangle = Rectangle {
        x: 0.0,
        y: 0.0,
        width: 200.0,
        height: 100.0,
    };
    const FULL_SCALE: [(f32, f32); 6] = [
        (-1.0, -1.0),
        (-1.0, 1.0),
        (1.0, -1.0),
        (1.0, 1.0),
        (1.0, 0.0),
        (0.0, 1.0),
    ];

    fn assert_close((ax, ay): (f32, f32), (bx, by): (f32, f32)) {
        assert!(
            (ax - bx).abs() <= EPS && (ay - by).abs() <= EPS,
            "({ax}, {ay}) != ({bx}, {by})"
        );
    }

    fn assert_inside((x, y): (f32, f32)) {
        assert!(
            (-EPS..=BOUNDS.width + EPS).contains(&x) && (-EPS..=BOUNDS.height + EPS).contains(&y),
            "({x}, {y}) outside {BOUNDS:?}"
        );
    }

    #[test]
    fn field_dots_hold_through_the_window_and_fade_across_the_trail() {
        let (window, trail) = (960, 2_880);
        assert!((0..window).all(|age| field_fade(age, window, trail) == 1.0));
        let fades: Vec<_> = (window..window + trail)
            .map(|age| field_fade(age, window, trail))
            .collect();
        assert!(fades.array_windows().all(|[newer, older]| older < newer));
        assert!(fades[0] < 1.0 && fades[trail - 1] > 0.0);
        assert!((field_fade(window + trail / 2, window, trail) - 0.5).abs() < 1e-3);
    }

    #[test]
    fn rim_follows_loudness_and_correlation() {
        let ink = [0.4, 0.4, 0.5, 1.0];
        let red = [0.9, 0.5, 0.6, 1.0];
        let rim = |correlation, loudness| rim_color(ink, red, correlation, loudness);
        // In phase, or anywhere L and R agree, it stays ink.
        assert_eq!(rim(1.0, 0.0), [0.4, 0.4, 0.5, 0.18]);
        assert_eq!(rim(0.6, 1.0), [0.4, 0.4, 0.5, 0.40]);
        assert_eq!(rim(-1.0, 0.0), [0.9, 0.5, 0.6, 0.18]);
        let halfway = rim(-0.5, 0.5);
        for (channel, expected) in halfway.iter().zip([0.65, 0.45, 0.55, 0.29]) {
            assert!((channel - expected).abs() < 1e-6, "{halfway:?}");
        }
        assert_eq!(rim(2.0, 3.0), rim(1.0, 1.0));
        assert_eq!((rim_width(0.0), rim_width(1.0)), (1.0, 3.0));
        assert_eq!(rim_width(-1.0), 1.0);
    }

    #[test]
    fn field_puts_l_and_r_where_their_channels_lean() {
        let field = FieldParams {
            window: 1,
            trail: 0,
            loudness: 0.0,
            correlation: 0.0,
        };
        let params = |rotation, flip, field| StereometerParams {
            geometry: crate::visuals::GeometryKey::new(),
            grid: crate::visuals::GeometryKey::new(),
            bounds: BOUNDS,
            points: Default::default(),
            palette: [[0.0; 4]; PALETTE_SIZE],
            mode: StereometerMode::DotCloud,
            scale: Scaled,
            dot_radius: 1.0,
            rotation,
            flip,
            unipolar: true,
            correlation_meter: CorrelationMeterMode::SingleBand,
            correlation_meter_side: CorrelationMeterSide::Right,
            trails: Default::default(),
            field,
        };
        assert!(params(-1, true, None).field_base().is_none());
        // 0.1's view: L leans left. Unflipped, it leans right.
        for (flip, left_is_l) in [(true, true), (false, false)] {
            let field = params(-1, flip, Some(field));
            // The field drops the correlation bar: the disc takes the whole pane.
            assert!(field.meter_layout().1.is_none());
            let (y, [left, right], l) = field.field_base().unwrap();
            assert_eq!(l, left_is_l);
            assert_eq!(y, BOUNDS.height);
            assert!(left < BOUNDS.width * 0.5 && right > BOUNDS.width * 0.5);
            assert!((left + right - BOUNDS.width).abs() < EPS);
        }
    }

    #[test]
    fn fixed_trail_is_newest_first_and_bounded() {
        let mut trail = FixedTrail::default();
        for value in 0..CORR_TRAIL_LEN + 2 {
            trail.advance(value as f32, 1);
        }
        assert_eq!(trail.len(), CORR_TRAIL_LEN);
        assert_eq!((trail[0], trail[CORR_TRAIL_LEN - 1]), (33.0, 2.0));
        trail.advance(40.0, 0);
        trail.advance(41.0, 2);
        assert_eq!(trail[..4], [41.0, 41.0, 40.0, 32.0]);
    }

    #[test]
    fn projection_centers_fits_and_flips() {
        for scale in [Linear, Scaled] {
            for rotation in -4_i8..=4 {
                for unipolar in [false, true] {
                    let normal = Projection::new(scale, rotation, false, unipolar, BOUNDS);
                    let flipped = Projection::new(scale, rotation, true, unipolar, BOUNDS);

                    for p in [normal, flipped] {
                        assert_close(p.project(0.0, 0.0), (p.cx, p.cy));
                        for (l, r) in FULL_SCALE {
                            assert_inside(p.project(l, r));
                        }
                    }

                    for (l, r) in [(-0.75, 0.25), (0.2, -0.9), (1.0, 0.0)] {
                        assert_close(flipped.project(l, r), normal.project(r, l));
                    }
                }
            }
        }
    }

    #[test]
    fn scaled_projection_matches_radial_definition() {
        let reference = |x: f32, y: f32| {
            let len = x.hypot(y);
            if len < f32::EPSILON {
                return (0.0, 0.0);
            }
            let radius = (len * 0.66834).powf(0.3).min(1.0);
            (x * radius / len, y * radius / len)
        };
        for x in -32..=32 {
            for y in -32..=32 {
                let point = (x as f32 / 16.0, y as f32 / 16.0);
                assert_close(scaled_point(point.0, point.1), reference(point.0, point.1));
            }
        }
    }

    #[test]
    fn unipolar_clip_rejects_hidden_segments_and_trims_crossings() {
        assert!(clip_segment_to_visible_unipolar_half((-1.0, 1.0), (1.0, 1.0)).is_none());

        for (input, expected) in [
            (((-1.0, -1.0), (1.0, 1.0)), ((-1.0, -1.0), (0.0, 0.0))),
            (((-1.0, 1.0), (1.0, -1.0)), ((0.0, 0.0), (1.0, -1.0))),
        ] {
            let got = clip_segment_to_visible_unipolar_half(input.0, input.1).unwrap();
            assert_close(got.0, expected.0);
            assert_close(got.1, expected.1);
        }
    }
}
